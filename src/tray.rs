//! The tray icon, its menu and the global hotkey.

use std::str::FromStr;
use std::sync::Arc;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::event_loop::EventLoopProxy;

use crate::app::UserEvent;
use crate::logic;
use crate::render;
use crate::settings::{SceneKind, Settings};

pub struct Tray {
    icon: TrayIcon,
    hotkeys: Option<GlobalHotKeyManager>,
    registered: Option<(String, HotKey)>,
}

fn build_menu(settings: &Settings) -> Result<Menu, tray_icon::menu::Error> {
    let menu = Menu::new();
    let scenes = Submenu::new("Scene", true);
    for kind in SceneKind::ALL {
        let id = format!("scene:{}", kind.name());
        scenes.append(&CheckMenuItem::with_id(id, kind.name(), true, settings.scene == *kind, None))?;
    }
    menu.append(&MenuItem::with_id("protect", "Protect now", true, None))?;
    menu.append(&scenes)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("settings", "Settings...", true, None))?;
    menu.append(&MenuItem::with_id("file", "Open settings file", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("exit", "Exit", true, None))?;
    Ok(menu)
}

impl Tray {
    /// Creates the tray icon. Must run on the main thread once the event loop is running.
    pub fn new(settings: &Settings, proxy: EventLoopProxy<UserEvent>) -> Result<Tray, String> {
        let menu_proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let _ = menu_proxy.send_event(UserEvent::Menu(event.id.0.clone()));
        })));
        let click_proxy = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                let _ = click_proxy.send_event(UserEvent::Protect);
            }
        }));
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                let _ = proxy.send_event(UserEvent::Protect);
            }
        }));

        let image = Icon::from_rgba(render::icon_rgba(32), 32, 32).map_err(|e| e.to_string())?;
        let icon = TrayIconBuilder::new()
            .with_icon(image)
            .with_tooltip("Umbra")
            .with_menu(Box::new(build_menu(settings).map_err(|e| e.to_string())?))
            .build()
            .map_err(|e| e.to_string())?;

        let mut tray = Tray { icon, hotkeys: GlobalHotKeyManager::new().ok(), registered: None };
        tray.apply_hotkey(settings);
        Ok(tray)
    }

    /// Brings the menu, hotkey and tooltip in line with the settings.
    pub fn refresh(&mut self, settings: &Settings) {
        if let Ok(menu) = build_menu(settings) {
            self.icon.set_menu(Some(Box::new(menu)));
        }
        self.apply_hotkey(settings);
    }

    fn apply_hotkey(&mut self, settings: &Settings) {
        let spec = settings.hotkey.trim();
        if self.registered.as_ref().is_some_and(|(current, _)| current == spec) {
            return;
        }
        if let (Some(manager), Some((_, old))) = (&self.hotkeys, self.registered.take()) {
            let _ = manager.unregister(old);
        }
        let mut problem = None;
        if !spec.is_empty() {
            let hotkey = logic::parse_hotkey(spec).and_then(|(mods, code)| {
                let mut modifiers = Modifiers::empty();
                modifiers.set(Modifiers::CONTROL, mods & logic::MOD_CTRL != 0);
                modifiers.set(Modifiers::ALT, mods & logic::MOD_ALT != 0);
                modifiers.set(Modifiers::SHIFT, mods & logic::MOD_SHIFT != 0);
                modifiers.set(Modifiers::META, mods & logic::MOD_WIN != 0);
                Some(HotKey::new(Some(modifiers), Code::from_str(&code).ok()?))
            });
            match (hotkey, &self.hotkeys) {
                (Some(hotkey), Some(manager)) if manager.register(hotkey).is_ok() => {
                    self.registered = Some((spec.to_string(), hotkey));
                }
                (None, _) => problem = Some(format!("hotkey '{spec}' is not valid")),
                (_, None) => problem = Some("global hotkeys are not available in this session".to_string()),
                _ => problem = Some(format!("hotkey '{spec}' is already in use")),
            }
        }
        let tooltip = match &problem {
            Some(problem) => format!("Umbra ({problem})"),
            None => "Umbra".to_string(),
        };
        let _ = self.icon.set_tooltip(Some(tooltip));
        if let Some(problem) = problem {
            eprintln!("Umbra: {problem}.");
        }
    }
}
