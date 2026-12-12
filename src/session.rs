//! One stretch of protection: covers the monitors, watches for wake input, then cleans up.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::PhysicalKey;
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId, WindowLevel};

use crate::logic::{self, WakeDetector};
use crate::platform;
use crate::render::{self, Canvas, Fonts};
use crate::settings::{SceneKind, Settings};

/// A borderless window that covers one monitor and paints its scene.
struct Cover {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    canvas: Canvas,
    configured: SceneKind,
    showing: SceneKind,
    seed: i32,
    last_paint_ms: i64,
    /// Top-left of the monitor in screen pixels; turns window coordinates into screen coordinates.
    origin: (i32, i32),
    focused: bool,
}

pub struct Session {
    settings: Settings,
    clock: Instant,
    covers: Vec<Cover>,
    wake: WakeDetector,
    fonts: Fonts,
    layout: String,
    opacity: f32,
    last_slow_check_ms: i64,
    closing_since: Option<i64>,
    display_off_sent: bool,
    keep_awake: Option<platform::KeepAwake>,
    finished: bool,
}

fn layout_of(monitors: &[MonitorHandle]) -> String {
    monitors.iter().map(|m| format!("{:?}{:?}", m.position(), m.size())).collect::<Vec<_>>().join("|")
}

impl Session {
    pub fn start(el: &ActiveEventLoop, settings: Settings) -> Session {
        let mut session = Session {
            wake: WakeDetector::new(&settings),
            keep_awake: platform::KeepAwake::start(settings.keep_awake),
            settings,
            clock: Instant::now(),
            covers: Vec::new(),
            fonts: Fonts::new(),
            layout: String::new(),
            opacity: 1.0,
            last_slow_check_ms: 0,
            closing_since: None,
            display_off_sent: false,
            finished: false,
        };
        session.build_covers(el);
        if session.covers.is_empty() {
            session.finish(); // nothing could be covered, so don't sit there waiting for a wake that can't come
        }
        session
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    fn ms(&self) -> i64 {
        self.clock.elapsed().as_millis() as i64
    }

    fn build_covers(&mut self, el: &ActiveEventLoop) {
        self.covers.clear();
        let monitors: Vec<MonitorHandle> = el.available_monitors().collect();
        self.layout = layout_of(&monitors);
        let primary = el.primary_monitor().and_then(|p| monitors.iter().position(|m| *m == p));
        let overrides = logic::scene_overrides(&self.settings.monitor_scenes);
        let opacity = self.current_opacity(self.ms());

        for i in logic::pick_monitors(&self.settings.monitors, monitors.len(), primary) {
            let monitor = &monitors[i];
            let scene = overrides.get(&(i + 1)).copied().unwrap_or(self.settings.scene);
            let (pos, size) = (monitor.position(), monitor.size());

            let mut attrs = Window::default_attributes()
                .with_title("Umbra")
                .with_decorations(false)
                .with_resizable(false)
                .with_visible(false)
                .with_position(pos)
                .with_inner_size(size)
                .with_window_level(if self.settings.top_most { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            #[cfg(windows)]
            {
                use winit::platform::windows::WindowAttributesExtWindows;
                attrs = attrs.with_skip_taskbar(true);
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                // A Wayland compositor decides where windows go; asking for full screen on a monitor is the only way to place one.
                attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(Some(monitor.clone()))));
            }

            let Ok(window) = el.create_window(attrs) else { continue };
            let window = Rc::new(window);
            let Ok(surface) = softbuffer::Context::new(window.clone()).and_then(|c| softbuffer::Surface::new(&c, window.clone()))
            else {
                continue;
            };

            if opacity < 1.0 {
                platform::set_opacity(&window, opacity);
            }
            window.set_visible(true);
            #[cfg(windows)]
            {
                // Re-assert after show: mixed-DPI setups can nudge the first placement.
                window.set_outer_position(PhysicalPosition::new(pos.x, pos.y));
                let _ = window.request_inner_size(PhysicalSize::new(size.width, size.height));
            }
            #[cfg(target_os = "macos")]
            {
                use winit::platform::macos::WindowExtMacOS;
                window.set_simple_fullscreen(true); // covers the menu bar and Dock without the Spaces animation
            }
            if self.settings.hide_cursor {
                window.set_cursor_visible(false);
            }

            self.covers.push(Cover {
                window,
                surface,
                canvas: Canvas::new(0, 0),
                configured: scene,
                showing: logic::effective_scene(scene, self.ms() as f64 / 60_000.0, self.settings.black_after_minutes),
                seed: i as i32 + 1,
                last_paint_ms: 0,
                origin: (pos.x, pos.y),
                focused: false,
            });
        }
        self.opacity = opacity;
        for i in 0..self.covers.len() {
            self.paint(i);
        }
        if let Some(first) = self.covers.first() {
            first.window.focus_window();
        }
    }

    fn current_opacity(&self, ms: i64) -> f32 {
        if !platform::CAN_FADE {
            return if self.closing_since.is_some() { 0.0 } else { 1.0 };
        }
        let ramp = |elapsed: i64, total: i32| (elapsed as f32 / total as f32).clamp(0.0, 1.0);
        match self.closing_since {
            Some(_) if self.settings.fade_out_ms <= 0 => 0.0,
            Some(since) => 1.0 - ramp(ms - since, self.settings.fade_out_ms),
            None if self.settings.fade_in_ms <= 0 => 1.0,
            None => ramp(ms, self.settings.fade_in_ms),
        }
    }

    fn paint(&mut self, index: usize) {
        let seconds = self.clock.elapsed().as_secs_f64();
        let cover = &mut self.covers[index];
        let size = cover.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        cover.canvas.resize(size.width as usize, size.height as usize);
        let now = chrono::Local::now().naive_local();
        render::draw(&mut cover.canvas, cover.showing, &self.settings, seconds, cover.seed, &now, &mut self.fonts);
        if cover.surface.resize(w, h).is_err() {
            return;
        }
        if let Ok(mut buffer) = cover.surface.buffer_mut() {
            if buffer.len() == cover.canvas.px.len() {
                buffer.copy_from_slice(&cover.canvas.px);
                let _ = buffer.present();
            }
        }
    }

    pub fn window_event(&mut self, id: WindowId, event: &WindowEvent) {
        if self.finished {
            return;
        }
        let Some(index) = self.covers.iter().position(|c| c.window.id() == id) else { return };
        let ms = self.ms();
        let mut wake = false;
        match event {
            WindowEvent::RedrawRequested | WindowEvent::Resized(_) => self.paint(index),
            WindowEvent::Focused(focused) => self.covers[index].focused = *focused,
            WindowEvent::KeyboardInput { event, .. } => match event.state {
                ElementState::Pressed => {
                    let code = match event.physical_key {
                        PhysicalKey::Code(code) => format!("{code:?}"),
                        PhysicalKey::Unidentified(_) => "Unidentified".to_string(),
                    };
                    wake = self.wake.on_key_down(&code, ms);
                }
                ElementState::Released => self.wake.on_key_up(),
            },
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } => {
                wake = self.wake.on_click(ms);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let origin = self.covers[index].origin;
                wake = self.wake.on_mouse((origin.0 + position.x as i32, origin.1 + position.y as i32), ms);
            }
            // CloseRequested is ignored on purpose, so Alt+F4 and friends can't bypass the wake rules.
            _ => {}
        }
        if wake {
            self.begin_wake();
        }
    }

    /// Advances fades, wake checks and repaints. Call every few milliseconds.
    pub fn tick(&mut self, el: &ActiveEventLoop) {
        if self.finished {
            return;
        }
        let ms = self.ms();

        let opacity = self.current_opacity(ms);
        if (opacity - self.opacity).abs() > 0.001 {
            self.opacity = opacity;
            for cover in &self.covers {
                platform::set_opacity(&cover.window, opacity);
            }
        }
        if self.closing_since.is_some() {
            if opacity <= 0.0 {
                self.finish();
            }
            return;
        }

        let pointer_woke = platform::cursor_pos().is_some_and(|p| self.wake.on_mouse(p, ms));
        if pointer_woke || self.wake.on_tick(ms) {
            self.begin_wake();
            return;
        }
        if self.settings.top_most {
            let windows: Vec<&Window> = self.covers.iter().map(|c| &*c.window).collect();
            platform::keep_on_top(&windows);
        }

        let off_after = self.settings.display_off_after_minutes as i64 * 60_000;
        if !self.display_off_sent && off_after > 0 && ms >= off_after {
            self.display_off_sent = true;
            if let Some(first) = self.covers.first() {
                platform::display_off(&first.window);
            }
        }

        if ms - self.last_slow_check_ms >= 1000 {
            self.last_slow_check_ms = ms;
            let monitors: Vec<MonitorHandle> = el.available_monitors().collect();
            if layout_of(&monitors) != self.layout {
                self.build_covers(el); // a monitor was plugged in, removed or resized
                if self.covers.is_empty() {
                    self.finish();
                    return;
                }
            }
            if self.settings.reclaim_focus && !self.covers.iter().any(|c| c.focused) {
                if let Some(first) = self.covers.first() {
                    first.window.focus_window();
                }
            }
        }

        for cover in &mut self.covers {
            let scene = logic::effective_scene(cover.configured, ms as f64 / 60_000.0, self.settings.black_after_minutes);
            let interval = logic::frame_interval_ms(scene, self.settings.drift, self.settings.frame_rate);
            if scene != cover.showing || (interval > 0 && ms - cover.last_paint_ms >= interval) {
                cover.showing = scene;
                cover.last_paint_ms = ms;
                cover.window.request_redraw();
            }
        }
    }

    fn begin_wake(&mut self) {
        if self.closing_since.is_some() {
            return;
        }
        self.closing_since = Some(self.ms());
        if self.settings.fade_out_ms <= 0 || !platform::CAN_FADE {
            self.finish();
        }
    }

    /// Ends protection immediately, skipping the fade.
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.covers.clear();
        self.keep_awake = None;
        if self.settings.lock_on_wake {
            platform::lock_session();
        }
    }
}
