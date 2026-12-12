//! Umbra: an OLED screen protector. Covers every monitor in true black until you come back.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod cli;
mod logic;
mod platform;
mod render;
mod session;
mod settings;
mod settings_ui;
mod tray;

use std::io::Write;

use cli::{CliOptions, RunMode};
use settings::Settings;

/// Writes to the launching terminal.
fn say(text: &str, error: bool) {
    platform::attach_console();
    let _ = if error { writeln!(std::io::stderr(), "{text}") } else { writeln!(std::io::stdout(), "{text}") };
}

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = match CliOptions::parse(&args) {
        Ok(opt) => opt,
        Err(message) => {
            say(&message, true);
            return 2;
        }
    };
    let config_path = opt.config.clone().unwrap_or_else(Settings::default_path);

    let reads_config = !matches!(opt.mode, RunMode::Help | RunMode::HelpConfig | RunMode::Version | RunMode::Icon);
    let (mut settings, load_error) = if reads_config { Settings::load(&config_path) } else { (Settings::default(), None) };
    for (key, value) in &opt.sets {
        if let Err(message) = settings.set(key, value) {
            say(&message, true);
            return 2;
        }
    }
    settings.validate();

    match opt.mode {
        RunMode::Help => {
            say(cli::HELP, false);
            0
        }
        RunMode::HelpConfig => {
            say(&format!("Settings file: {}\n{}", Settings::default_path().display(), Settings::describe()), false);
            0
        }
        RunMode::Version => {
            say(concat!("Umbra ", env!("CARGO_PKG_VERSION")), false);
            0
        }
        RunMode::PrintConfig => {
            if let Some(error) = &load_error {
                say(error, true);
            }
            say(&settings.to_json(), false);
            load_error.is_some() as i32
        }
        RunMode::Shot => {
            let scene = logic::effective_scene(settings.scene, opt.shot_at / 60.0, settings.black_after_minutes);
            let now = chrono::Local::now().naive_local();
            match render::save_shot(&opt.shot_path, opt.shot_size, scene, &settings, opt.shot_at, &now) {
                Ok(()) => 0,
                Err(e) => {
                    say(&format!("Could not write {}: {e}", opt.shot_path.display()), true);
                    1
                }
            }
        }
        RunMode::Icon => {
            // --size defaults to a screen size, which makes no sense for a logo, so only a custom width is used.
            let size = if opt.shot_size == (1920, 1080) { 256 } else { opt.shot_size.0 };
            match render::save_icon(&opt.shot_path, size) {
                Ok(()) => 0,
                Err(e) => {
                    say(&format!("Could not write {}: {e}", opt.shot_path.display()), true);
                    1
                }
            }
        }
        RunMode::Settings => settings_ui::run(config_path),
        RunMode::Tray => {
            if let Some(error) = &load_error {
                say(error, true);
            }
            app::run(app::Mode::Tray, settings, config_path)
        }
        RunMode::Now => {
            if let Some(error) = &load_error {
                say(error, true);
            }
            // Hand off to the tray instance when there is one and this launch carries no overrides of its own.
            if opt.sets.is_empty() && opt.config.is_none() && platform::signal_resident() {
                return 0;
            }
            app::run(app::Mode::OneShot, settings, config_path)
        }
    }
}
