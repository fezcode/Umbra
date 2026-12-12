//! The event loop: runs one protection session and exits, or stays resident in the tray.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime};

use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use crate::platform;
use crate::session::Session;
use crate::settings::{SceneKind, Settings};
use crate::tray::Tray;

#[derive(Debug, Clone)]
pub enum UserEvent {
    /// Start protection: the hotkey, a tray double-click, or another launch asking for it.
    Protect,
    /// A tray menu item was chosen.
    Menu(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Protect now, exit on wake.
    OneShot,
    /// Stay in the tray: hotkey, idle auto-start, settings menu.
    Tray,
}

struct App {
    mode: Mode,
    settings: Settings,
    config_path: PathBuf,
    proxy: EventLoopProxy<UserEvent>,
    session: Option<Session>,
    tray: Option<Tray>,
    started: bool,
    idle_armed: bool,
    next_housekeeping: Instant,
    config_stamp: Option<SystemTime>,
    settings_window: Option<Child>,
}

fn stamp(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Runs the event loop until protection ends (one-shot) or the user exits (tray). Returns the exit code.
pub fn run(mode: Mode, settings: Settings, config_path: PathBuf) -> i32 {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(target_os = "macos")]
    if mode == Mode::Tray {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder.with_activation_policy(ActivationPolicy::Accessory); // no Dock icon for the tray instance
    }
    let event_loop = match builder.build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("Umbra could not start: {e}");
            return 1;
        }
    };
    let proxy = event_loop.create_proxy();

    let _resident = if mode == Mode::Tray {
        let signal = proxy.clone();
        match platform::become_resident(move || drop(signal.send_event(UserEvent::Protect))) {
            Some(resident) => Some(resident),
            None => return 0, // already resident
        }
    } else {
        None
    };

    let mut app = App {
        mode,
        config_stamp: stamp(&config_path),
        settings,
        config_path,
        proxy,
        session: None,
        tray: None,
        started: false,
        idle_armed: true,
        next_housekeeping: Instant::now(),
        settings_window: None,
    };
    match event_loop.run_app(&mut app) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Umbra stopped: {e}");
            1
        }
    }
}

impl App {
    fn protect(&mut self, el: &ActiveEventLoop) {
        if self.session.is_none() {
            self.session = Some(Session::start(el, self.settings.clone()));
        }
    }

    fn menu(&mut self, el: &ActiveEventLoop, id: &str) {
        match id {
            "protect" => self.protect(el),
            "settings" => self.show_settings(),
            "file" => {
                if !self.config_path.exists() {
                    let _ = self.settings.save(&self.config_path);
                }
                let _ = open::that(&self.config_path);
            }
            "exit" => {
                if let Some(session) = &mut self.session {
                    session.finish();
                }
                el.exit();
            }
            _ => {
                if let Some(scene) = id.strip_prefix("scene:").and_then(SceneKind::from_name) {
                    self.settings.scene = scene;
                    let _ = self.settings.save(&self.config_path);
                    self.config_stamp = stamp(&self.config_path);
                    if let Some(tray) = &mut self.tray {
                        tray.refresh(&self.settings);
                    }
                }
            }
        }
    }

    /// The settings window runs as its own process; saving there is picked up by `housekeeping`.
    fn show_settings(&mut self) {
        if let Some(child) = &mut self.settings_window {
            if matches!(child.try_wait(), Ok(None)) {
                return; // still open
            }
        }
        self.settings_window = std::env::current_exe()
            .and_then(|exe| Command::new(exe).arg("--settings").arg("--config").arg(&self.config_path).spawn())
            .ok();
    }

    /// Once a second in tray mode: reload changed settings and start protection when idle long enough.
    fn housekeeping(&mut self, el: &ActiveEventLoop) {
        let current = stamp(&self.config_path);
        if current != self.config_stamp {
            self.config_stamp = current;
            let (settings, error) = Settings::load(&self.config_path);
            if error.is_none() {
                self.settings = settings;
                if let Some(tray) = &mut self.tray {
                    tray.refresh(&self.settings);
                }
            }
        }

        let Some(idle_ms) = platform::idle_ms() else { return };
        let limit = self.settings.idle_start_minutes as u64 * 60_000;
        if idle_ms < limit {
            self.idle_armed = true; // re-arm once the user is active again
            return;
        }
        if limit == 0 || !self.idle_armed || self.session.is_some() {
            return;
        }
        if self.settings.skip_idle_when_fullscreen && platform::fullscreen_app_running() {
            return;
        }
        self.idle_armed = false;
        self.protect(el);
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        if cause == StartCause::Init && self.mode == Mode::Tray {
            match Tray::new(&self.settings, self.proxy.clone()) {
                Ok(tray) => self.tray = Some(tray),
                Err(e) => {
                    eprintln!("Umbra could not create its tray icon: {e}");
                    el.exit();
                }
            }
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if !self.started && self.mode == Mode::OneShot {
            self.protect(el);
        }
        self.started = true;
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Protect => self.protect(el),
            UserEvent::Menu(id) => self.menu(el, &id),
        }
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(session) = &mut self.session {
            session.window_event(id, &event);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(session) = &mut self.session {
            session.tick(el);
            if session.finished() {
                self.session = None;
                if self.mode == Mode::OneShot {
                    el.exit();
                    return;
                }
            }
        }
        let now = Instant::now();
        if self.session.is_some() {
            el.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(15)));
        } else if self.mode == Mode::Tray {
            if now >= self.next_housekeeping {
                self.next_housekeeping = now + Duration::from_secs(1);
                self.housekeeping(el);
            }
            let wait = if self.session.is_some() { now + Duration::from_millis(15) } else { self.next_housekeeping };
            el.set_control_flow(ControlFlow::WaitUntil(wait));
        }
    }
}
