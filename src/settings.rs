//! Every knob Umbra has. Flat on purpose: one name per setting, usable from JSON, `--set` and the settings window.

use std::path::{Path, PathBuf};

use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};

use crate::logic;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b }
    }

    /// Parses `#RRGGBB`, `#RGB` or a basic colour name.
    pub fn parse(text: &str) -> Option<Color> {
        let t = text.trim();
        if let Some(hex) = t.strip_prefix('#') {
            let wide: String = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect(),
                6 => hex.to_string(),
                _ => return None,
            };
            let n = u32::from_str_radix(&wide, 16).ok()?;
            return Some(Color::rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        }
        Some(match t.to_ascii_lowercase().as_str() {
            "white" => Color::WHITE,
            "black" => Color::rgb(0, 0, 0),
            "red" => Color::rgb(255, 0, 0),
            "green" => Color::rgb(0, 128, 0),
            "lime" => Color::rgb(0, 255, 0),
            "blue" => Color::rgb(0, 0, 255),
            "yellow" => Color::rgb(255, 255, 0),
            "cyan" | "aqua" => Color::rgb(0, 255, 255),
            "magenta" | "fuchsia" => Color::rgb(255, 0, 255),
            "orange" => Color::rgb(255, 165, 0),
            "purple" => Color::rgb(128, 0, 128),
            "gray" | "grey" => Color::rgb(128, 128, 128),
            _ => return None,
        })
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Scales the colour to `percent` of its brightness.
    pub fn dim(self, percent: i32) -> Color {
        let p = percent.clamp(0, 100) as u32;
        Color::rgb((self.r as u32 * p / 100) as u8, (self.g as u32 * p / 100) as u8, (self.b as u32 * p / 100) as u8)
    }

    /// The pixel value used by the canvas: `0x00RRGGBB`.
    pub fn pixel(self) -> u32 {
        (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Color::parse(&text).ok_or_else(|| D::Error::custom(format!("'{text}' is not a colour such as #FFFFFF")))
    }
}

/// How a setting is edited and parsed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    Int,
    Bool,
    Color,
    Choice(&'static [&'static str]),
}

/// A type a setting can have: convertible to and from text.
pub trait Value: Sized {
    const KIND: Kind;
    fn parse(text: &str) -> Option<Self>;
    fn show(&self) -> String;
}

impl Value for String {
    const KIND: Kind = Kind::Text;
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_string())
    }
    fn show(&self) -> String {
        self.clone()
    }
}

impl Value for i32 {
    const KIND: Kind = Kind::Int;
    fn parse(text: &str) -> Option<Self> {
        text.trim().parse().ok()
    }
    fn show(&self) -> String {
        self.to_string()
    }
}

impl Value for bool {
    const KIND: Kind = Kind::Bool;
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        }
    }
    fn show(&self) -> String {
        self.to_string()
    }
}

impl Value for Color {
    const KIND: Kind = Kind::Color;
    fn parse(text: &str) -> Option<Self> {
        Color::parse(text)
    }
    fn show(&self) -> String {
        self.hex()
    }
}

macro_rules! choice {
    ($name:ident { $($variant:ident),+ }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub const NAMES: &'static [&'static str] = &[$(stringify!($variant)),+];

            pub fn name(self) -> &'static str {
                Self::NAMES[self as usize]
            }

            /// Case-insensitive lookup by name.
            pub fn from_name(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name().eq_ignore_ascii_case(text.trim()))
            }
        }

        impl Value for $name {
            const KIND: Kind = Kind::Choice(Self::NAMES);
            fn parse(text: &str) -> Option<Self> {
                Self::from_name(text)
            }
            fn show(&self) -> String {
                self.name().to_string()
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.name())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let text = String::deserialize(d)?;
                Self::from_name(&text)
                    .ok_or_else(|| D::Error::custom(format!("'{text}' is not one of: {}", Self::NAMES.join(", "))))
            }
        }
    };
}

choice!(SceneKind { Black, Clock, Stars, Message, Wash });
choice!(DriftMode { Jump, Glide });
choice!(KeepAwakeMode { Off, System, SystemAndDisplay });

/// One setting's metadata.
#[derive(Clone, Copy, Debug)]
pub struct Knob {
    /// The Rust field name, e.g. `max_brightness_percent`.
    pub field: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub kind: Kind,
}

impl Knob {
    /// The public name used in JSON and `--set`, e.g. `MaxBrightnessPercent`.
    pub fn name(&self) -> String {
        self.field
            .split('_')
            .map(|part| {
                let mut chars = part.chars();
                chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
            })
            .collect()
    }
}

macro_rules! settings {
    ($( $category:literal { $( $field:ident : $ty:ty = $default:expr, $description:literal; )+ } )+) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        pub struct Settings {
            $($( pub $field: $ty, )+)+
        }

        impl Default for Settings {
            fn default() -> Self {
                Settings { $($( $field: $default.into(), )+)+ }
            }
        }

        /// Every setting, in the order it is listed and saved.
        pub static KNOBS: &[Knob] = &[
            $($( Knob {
                field: stringify!($field),
                category: $category,
                description: $description,
                kind: <$ty as Value>::KIND,
            }, )+)+
        ];

        impl Settings {
            /// The value of a field as text.
            pub fn get(&self, field: &str) -> String {
                match field {
                    $($( stringify!($field) => self.$field.show(), )+)+
                    _ => String::new(),
                }
            }

            /// Sets a field from text. False if the text doesn't parse as the field's type.
            pub fn assign(&mut self, field: &str, value: &str) -> bool {
                match field {
                    $($( stringify!($field) => match <$ty as Value>::parse(value) {
                        Some(v) => { self.$field = v; true }
                        None => false,
                    }, )+)+
                    _ => false,
                }
            }
        }
    };
}

/// Font family used when none is configured. Empty means the built-in font.
#[cfg(windows)]
pub const DEFAULT_FONT: &str = "Segoe UI Light";
#[cfg(not(windows))]
pub const DEFAULT_FONT: &str = "";

settings! {
    "1. Scene" {
        scene: SceneKind = SceneKind::Black,
            "What covers the screen. Black lights no pixels at all, which is the only scene with zero OLED wear.";
        monitors: String = "all",
            "Which monitors to cover: all, primary, or a list of monitor numbers such as 1,3.";
        monitor_scenes: String = "",
            "Per-monitor scene overrides, e.g. 2=Clock;3=Stars. Monitors not listed use Scene.";
    }
    "2. Protection" {
        max_brightness_percent: i32 = 12,
            "Brightness cap (1-100) applied to everything a scene draws.";
        drift: DriftMode = DriftMode::Glide,
            "How lit content moves: Jump to a new spot every interval, or Glide continuously.";
        drift_interval_seconds: i32 = 30,
            "Seconds between jumps, or seconds per sweep across the screen when gliding.";
        frame_rate: i32 = 10,
            "Frames per second for moving scenes (1-60). Lower is gentler on CPU.";
        black_after_minutes: i32 = 15,
            "Minutes until any scene falls back to pure black. 0 = never.";
        display_off_after_minutes: i32 = 0,
            "Minutes until the displays are powered off. 0 = never. Some DisplayPort monitors rearrange windows when powered off.";
    }
    "3. Clock scene" {
        clock_format: String = "HH:mm",
            "Time format, e.g. HH:mm, HH:mm:ss, h:mm tt.";
        clock_show_date: bool = true,
            "Show a date line under the time.";
        clock_date_format: String = "dddd d MMMM",
            "Date format for the date line, e.g. dddd d MMMM, yyyy-MM-dd.";
        clock_font: String = DEFAULT_FONT,
            "Font family for the clock. Empty, or a family that isn't installed, uses the built-in font.";
        clock_size_percent: i32 = 12,
            "Clock height as a percentage of screen height (1-50).";
        clock_color: Color = Color::WHITE,
            "Clock colour before the brightness cap.";
    }
    "4. Stars scene" {
        star_count: i32 = 60,
            "Stars visible at once (1-2000).";
        star_lifetime_seconds: i32 = 8,
            "Seconds each star takes to fade in and out before it reappears somewhere else.";
        star_size: i32 = 2,
            "Star diameter in pixels (1-20).";
        star_color: Color = Color::WHITE,
            "Star colour before the brightness cap.";
    }
    "5. Message scene" {
        message_text: String = "Back soon",
            "Text to show.";
        message_font: String = DEFAULT_FONT,
            "Font family for the message. Empty, or a family that isn't installed, uses the built-in font.";
        message_size_percent: i32 = 6,
            "Message height as a percentage of screen height (1-50).";
        message_color: Color = Color::WHITE,
            "Message colour before the brightness cap.";
    }
    "6. Wash scene" {
        wash_cycle_seconds: i32 = 60,
            "Seconds for one full trip round the colour wheel. Wash lights every pixel evenly; it spreads wear rather than avoiding it.";
    }
    "7. Wake" {
        wake_on_key: bool = true,
            "A key press ends protection.";
        wake_key: String = "Any",
            "Any, or one key name such as Escape, Space, F12. Other keys are ignored.";
        wake_hold_ms: i32 = 0,
            "Milliseconds the key must be held before waking. 0 = a tap is enough.";
        wake_on_mouse_move: bool = true,
            "Moving the mouse ends protection.";
        mouse_move_threshold_px: i32 = 40,
            "Pixels the mouse must travel in one motion to count. Raise it if desk bumps wake the screen.";
        wake_on_mouse_click: bool = true,
            "A mouse click or wheel turn ends protection.";
        start_grace_ms: i32 = 1500,
            "Milliseconds after start during which input is ignored, so the launch click or hotkey doesn't wake it.";
        lock_on_wake: bool = false,
            "Lock the session when protection ends, so waking lands on the sign-in screen.";
    }
    "8. Behaviour" {
        fade_in_ms: i32 = 800,
            "Fade to the scene over this many milliseconds. 0 = instant.";
        fade_out_ms: i32 = 250,
            "Fade back to the desktop over this many milliseconds. 0 = instant.";
        hide_cursor: bool = true,
            "Hide the mouse pointer over covered monitors.";
        top_most: bool = true,
            "Keep the cover above every other window, including docks and overlays that keep raising themselves.";
        reclaim_focus: bool = true,
            "Take keyboard focus back if another window grabs it, so stray typing can't reach apps underneath.";
        keep_awake: KeepAwakeMode = KeepAwakeMode::Off,
            "Off lets the system sleep and turn displays off as usual. System keeps the computer awake. SystemAndDisplay also keeps the displays powered.";
    }
    "9. Tray mode" {
        idle_start_minutes: i32 = 5,
            "Start protection automatically after this many idle minutes. 0 = only on demand.";
        skip_idle_when_fullscreen: bool = true,
            "Don't auto-start while a full-screen game, video or presentation is running.";
        hotkey: String = "Ctrl+Alt+B",
            "Global hotkey that starts protection, e.g. Ctrl+Alt+B. Empty = none.";
        start_at_login: bool = false,
            "Launch Umbra in the tray when you sign in.";
    }
}

impl Settings {
    /// Where settings live unless `--config` says otherwise.
    pub fn default_path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("fezcode").join("Umbra").join("settings.json")
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("settings always serialise")
    }

    /// Parses settings, tolerating comments, trailing commas and unknown keys.
    pub fn from_json(json: &str) -> Result<Settings, String> {
        let mut s: Settings = json5::from_str(json).map_err(|e| e.to_string())?;
        s.validate();
        Ok(s)
    }

    /// Loads settings, writing a defaults file on first run. A broken file is reported and left untouched.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        if !path.exists() {
            let fresh = Settings::default();
            let error = fresh.save(path).err().map(|e| format!("Could not create {}: {e}", path.display()));
            return (fresh, error);
        }
        match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| Settings::from_json(&text)) {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(format!("Could not read {}: {e}. Using defaults.", path.display()))),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_json())
    }

    /// Clamps everything into a usable range and guarantees there is always a way to wake.
    pub fn validate(&mut self) {
        self.max_brightness_percent = self.max_brightness_percent.clamp(1, 100);
        self.drift_interval_seconds = self.drift_interval_seconds.clamp(1, 3600);
        self.frame_rate = self.frame_rate.clamp(1, 60);
        self.black_after_minutes = self.black_after_minutes.max(0);
        self.display_off_after_minutes = self.display_off_after_minutes.max(0);
        self.clock_size_percent = self.clock_size_percent.clamp(1, 50);
        self.message_size_percent = self.message_size_percent.clamp(1, 50);
        self.star_count = self.star_count.clamp(1, 2000);
        self.star_lifetime_seconds = self.star_lifetime_seconds.clamp(1, 600);
        self.star_size = self.star_size.clamp(1, 20);
        self.wash_cycle_seconds = self.wash_cycle_seconds.clamp(1, 3600);
        self.wake_hold_ms = self.wake_hold_ms.clamp(0, 10_000);
        self.mouse_move_threshold_px = self.mouse_move_threshold_px.clamp(1, 5000);
        self.start_grace_ms = self.start_grace_ms.clamp(0, 30_000);
        self.fade_in_ms = self.fade_in_ms.clamp(0, 10_000);
        self.fade_out_ms = self.fade_out_ms.clamp(0, 10_000);
        self.idle_start_minutes = self.idle_start_minutes.max(0);
        if self.clock_format.trim().is_empty() {
            self.clock_format = "HH:mm".into();
        }
        if self.clock_date_format.trim().is_empty() {
            self.clock_date_format = "dddd d MMMM".into();
        }
        if !self.wake_key.trim().eq_ignore_ascii_case("Any") && logic::key_code(&self.wake_key).is_none() {
            self.wake_key = "Any".into();
        }
        if !self.wake_on_key && !self.wake_on_mouse_move && !self.wake_on_mouse_click {
            self.wake_on_key = true;
        }
    }

    /// Sets one setting from text (used by `--set Key=Value`). The error is ready to show to the user.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let knob = KNOBS
            .iter()
            .find(|k| k.name().eq_ignore_ascii_case(key.trim()))
            .ok_or_else(|| format!("Unknown setting '{key}'. Run with --help-config to list them."))?;
        if self.assign(knob.field, value) {
            return Ok(());
        }
        let hint = match knob.kind {
            Kind::Choice(names) => format!(" (one of: {})", names.join(", ")),
            _ => String::new(),
        };
        Err(format!("'{value}' is not a valid value for {}{hint}.", knob.name()))
    }

    /// One entry per setting: name, default and what it does.
    pub fn describe() -> String {
        let defaults = Settings::default();
        let mut out = String::new();
        let mut last = "";
        for knob in KNOBS {
            if knob.category != last {
                out.push_str(&format!("\n{}\n", knob.category));
                last = knob.category;
            }
            out.push_str(&format!("  {} = {}\n      {}\n", knob.name(), defaults.get(knob.field), knob.description));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_keeps_every_value() {
        let s = Settings {
            scene: SceneKind::Stars,
            clock_color: Color::rgb(0x12, 0x34, 0x56),
            star_count: 99,
            wake_key: "Escape".into(),
            ..Settings::default()
        };
        let back = Settings::from_json(&s.to_json()).unwrap();
        assert_eq!(s, back);
        assert!(s.to_json().contains("\"#123456\""));
        assert!(s.to_json().contains("\"Stars\""));
        assert!(s.to_json().contains("\"MaxBrightnessPercent\""));
    }

    #[test]
    fn json_tolerates_comments_trailing_commas_and_unknown_keys() {
        let s = Settings::from_json(
            r#"{ // my tweaks
                 "Scene": "clock", "Nonsense": 1, "StarCount": 5,
               }"#,
        )
        .unwrap();
        assert_eq!(s.scene, SceneKind::Clock);
        assert_eq!(s.star_count, 5);
    }

    #[test]
    fn load_creates_defaults_file_and_leaves_a_broken_file_alone() {
        let dir = std::env::temp_dir().join(format!("umbra-tests-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = std::fs::remove_dir_all(&dir);

        let (s, error) = Settings::load(&path);
        assert_eq!(error, None);
        assert!(path.exists());
        assert_eq!(s.scene, SceneKind::Black);

        std::fs::write(&path, "{ not json").unwrap();
        let (broken, error) = Settings::load(&path);
        assert!(error.is_some());
        assert_eq!(broken, Settings::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn set_converts_each_type_case_insensitively() {
        let mut s = Settings::default();
        s.set("scene", "wash").unwrap();
        s.set("StarCount", "250").unwrap();
        s.set("LOCKONWAKE", "yes").unwrap();
        s.set("ClockColor", "#FF8000").unwrap();
        s.set("MessageText", "a=b").unwrap();
        assert_eq!(s.scene, SceneKind::Wash);
        assert_eq!(s.star_count, 250);
        assert!(s.lock_on_wake);
        assert_eq!(s.clock_color, Color::rgb(255, 128, 0));
        assert_eq!(s.message_text, "a=b");
    }

    #[test]
    fn set_rejects_bad_input_with_a_useful_message() {
        for (key, value, expected) in [
            ("NoSuchThing", "1", "Unknown setting"),
            ("Scene", "Disco", "Black, Clock"),
            ("StarCount", "many", "not a valid value"),
            ("HideCursor", "maybe", "not a valid value"),
        ] {
            let error = Settings::default().set(key, value).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn validate_clamps_and_always_leaves_a_way_to_wake() {
        let mut s = Settings {
            max_brightness_percent: 500,
            frame_rate: 0,
            star_count: -3,
            wake_key: "NotAKey".into(),
            wake_on_key: false,
            wake_on_mouse_move: false,
            wake_on_mouse_click: false,
            ..Settings::default()
        };
        s.validate();
        assert_eq!(s.max_brightness_percent, 100);
        assert_eq!(s.frame_rate, 1);
        assert_eq!(s.star_count, 1);
        assert_eq!(s.wake_key, "Any");
        assert!(s.wake_on_key);
    }

    #[test]
    fn describe_lists_every_setting() {
        let text = Settings::describe();
        assert!(KNOBS.len() > 35);
        for knob in KNOBS {
            assert!(text.contains(&format!("  {} = ", knob.name())), "{}", knob.name());
        }
    }

    #[test]
    fn every_knob_reads_back_what_was_assigned() {
        let mut s = Settings::default();
        for knob in KNOBS {
            let value = s.get(knob.field);
            assert!(s.assign(knob.field, &value), "{}", knob.name());
        }
        assert_eq!(s, Settings::default());
    }
}
