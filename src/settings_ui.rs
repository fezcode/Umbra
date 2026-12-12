//! The settings window: every setting in one searchable list, with its description underneath.

use std::path::PathBuf;
use std::process::Command;

use eframe::egui;

use crate::platform;
use crate::render;
use crate::settings::{Color, Kind, Settings, KNOBS};

const ACCENT: egui::Color32 = egui::Color32::from_rgb(150, 185, 255);

struct SettingsWindow {
    path: PathBuf,
    settings: Settings,
    search: String,
    status: String,
}

/// Opens the settings window and blocks until it closes. Returns the exit code.
pub fn run(path: PathBuf) -> i32 {
    let (settings, error) = Settings::load(&path);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Umbra settings")
            .with_inner_size([620.0, 760.0])
            .with_min_inner_size([460.0, 400.0])
            .with_icon(egui::IconData { rgba: render::icon_rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    let window = SettingsWindow { path, settings, search: String::new(), status: error.unwrap_or_default() };
    let result = eframe::run_native(
        "Umbra settings",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = egui::Color32::from_rgb(14, 15, 19);
            visuals.extreme_bg_color = egui::Color32::from_rgb(6, 7, 9);
            visuals.selection.bg_fill = egui::Color32::from_rgb(52, 74, 122);
            visuals.hyperlink_color = ACCENT;
            cc.egui_ctx.set_visuals(visuals);
            Ok(Box::new(window))
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Umbra could not open the settings window: {e}");
            1
        }
    }
}

impl SettingsWindow {
    fn save(&mut self, ui: &egui::Ui) {
        self.settings.validate();
        let saved = self
            .settings
            .save(&self.path)
            .and_then(|()| platform::set_start_at_login(self.settings.start_at_login));
        match saved {
            Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }

    /// Runs a protection session with the values on screen, without saving them.
    fn try_it(&mut self) {
        self.settings.validate();
        let scratch = platform::preview_config_path();
        let started = self
            .settings
            .save(&scratch)
            .and_then(|()| std::env::current_exe())
            .and_then(|exe| Command::new(exe).arg("--config").arg(&scratch).spawn());
        self.status = match started {
            Ok(_) => String::new(),
            Err(e) => format!("Could not start the preview: {e}"),
        };
    }

    fn knob_rows(&mut self, ui: &mut egui::Ui) {
        let query = self.search.trim().to_lowercase();
        let mut last_category = "";
        let mut shown = 0;
        for knob in KNOBS {
            let name = knob.name();
            if !query.is_empty()
                && !name.to_lowercase().contains(&query)
                && !knob.description.to_lowercase().contains(&query)
                && !knob.category.to_lowercase().contains(&query)
            {
                continue;
            }
            shown += 1;
            if knob.category != last_category {
                last_category = knob.category;
                ui.add_space(14.0);
                ui.label(egui::RichText::new(knob.category).size(16.0).color(ACCENT));
                ui.separator();
            }

            let mut value = self.settings.get(knob.field);
            let before = value.clone();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                // Pad every name to the same width so the controls line up in a column.
                let label = ui.label(egui::RichText::new(&name).strong());
                ui.add_space((200.0 - label.rect.width()).max(0.0));
                match knob.kind {
                    Kind::Bool => {
                        let mut on = value == "true";
                        ui.checkbox(&mut on, "");
                        value = on.to_string();
                    }
                    Kind::Int => {
                        let mut number: i32 = value.parse().unwrap_or(0);
                        ui.add(egui::DragValue::new(&mut number));
                        value = number.to_string();
                    }
                    Kind::Choice(names) => {
                        egui::ComboBox::from_id_salt(knob.field).selected_text(value.clone()).show_ui(ui, |ui| {
                            for choice in names {
                                ui.selectable_value(&mut value, choice.to_string(), *choice);
                            }
                        });
                    }
                    Kind::Color => {
                        let color = Color::parse(&value).unwrap_or(Color::WHITE);
                        let mut rgb = [color.r, color.g, color.b];
                        ui.color_edit_button_srgb(&mut rgb);
                        value = Color::rgb(rgb[0], rgb[1], rgb[2]).hex();
                        ui.label(egui::RichText::new(&value).monospace().weak());
                    }
                    Kind::Text if knob.field == "message_text" => {
                        ui.add(egui::TextEdit::multiline(&mut value).desired_rows(2).desired_width(f32::INFINITY));
                    }
                    Kind::Text => {
                        ui.add(egui::TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                    }
                }
            });
            if value != before {
                self.settings.assign(knob.field, &value);
            }
            ui.label(egui::RichText::new(knob.description).small().weak());
        }
        if shown == 0 {
            ui.add_space(24.0);
            ui.label(egui::RichText::new("No setting matches the search.").weak());
        }
        ui.add_space(12.0);
    }
}

impl eframe::App for SettingsWindow {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if !self.status.is_empty() {
                    ui.label(egui::RichText::new(&self.status).color(egui::Color32::from_rgb(255, 170, 120)));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(egui::RichText::new("  Save  ").strong()).clicked() {
                        self.save(ui);
                    }
                    if ui.button("  Try it  ").on_hover_text("Run protection with these values without saving").clicked() {
                        self.try_it();
                    }
                    if ui.button("  Defaults  ").clicked() {
                        self.settings = Settings::default();
                    }
                });
            });
            ui.add_space(8.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Umbra").size(22.0).color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search settings").desired_width(220.0));
                });
            });
            ui.label(egui::RichText::new(self.path.display().to_string()).small().weak());
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.knob_rows(ui));
        });
    }
}
