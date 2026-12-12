//! Pure decisions: when to wake, what to show, where to draw it. No windows, no clock of its own.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDateTime, Timelike};

use crate::settings::{DriftMode, SceneKind, Settings};

/// Decides when input should end protection. Feed it events and a millisecond clock.
pub struct WakeDetector {
    s: Settings,
    wake_code: Option<String>,
    origin: Option<(i32, i32)>,
    last: (i32, i32),
    last_move_ms: i64,
    hold_start: Option<i64>,
}

impl WakeDetector {
    const STILL_RESET_MS: i64 = 1000;

    pub fn new(settings: &Settings) -> Self {
        WakeDetector {
            wake_code: key_code(&settings.wake_key),
            s: settings.clone(),
            origin: None,
            last: (0, 0),
            last_move_ms: 0,
            hold_start: None,
        }
    }

    fn in_grace(&self, ms: i64) -> bool {
        ms < self.s.start_grace_ms as i64
    }

    /// Feed the current pointer position. True when it travelled far enough in one motion.
    pub fn on_mouse(&mut self, p: (i32, i32), ms: i64) -> bool {
        if !self.s.wake_on_mouse_move || self.in_grace(ms) {
            return false;
        }
        let Some(origin) = self.origin else {
            self.origin = Some(p);
            self.last = p;
            self.last_move_ms = ms;
            return false;
        };
        let mut origin = origin;
        if p != self.last {
            self.last = p;
            self.last_move_ms = ms;
        } else if ms - self.last_move_ms >= Self::STILL_RESET_MS {
            // A rest ends the motion, so small bumps never add up.
            origin = p;
            self.origin = Some(p);
        }
        let (dx, dy) = ((p.0 - origin.0) as f64, (p.1 - origin.1) as f64);
        (dx * dx + dy * dy).sqrt() >= self.s.mouse_move_threshold_px as f64
    }

    /// Feed a key press by its physical key code, e.g. `KeyA` or `Escape`.
    pub fn on_key_down(&mut self, code: &str, ms: i64) -> bool {
        if !self.s.wake_on_key || self.in_grace(ms) {
            return false;
        }
        if let Some(wanted) = &self.wake_code {
            if !wanted.eq_ignore_ascii_case(code) {
                return false;
            }
        }
        if self.s.wake_hold_ms <= 0 {
            return true;
        }
        let start = *self.hold_start.get_or_insert(ms);
        ms - start >= self.s.wake_hold_ms as i64
    }

    pub fn on_key_up(&mut self) {
        self.hold_start = None;
    }

    pub fn on_click(&self, ms: i64) -> bool {
        self.s.wake_on_mouse_click && !self.in_grace(ms)
    }

    /// Call regularly so a held key wakes even without auto-repeat events.
    pub fn on_tick(&self, ms: i64) -> bool {
        self.hold_start.is_some_and(|start| ms - start >= self.s.wake_hold_ms as i64)
    }
}

/// The scene actually shown after `elapsed_minutes` of protection.
pub fn effective_scene(configured: SceneKind, elapsed_minutes: f64, black_after_minutes: i32) -> SceneKind {
    if black_after_minutes > 0 && elapsed_minutes >= black_after_minutes as f64 {
        SceneKind::Black
    } else {
        configured
    }
}

/// Milliseconds between repaints; 0 means the scene never needs repainting.
pub fn frame_interval_ms(scene: SceneKind, drift: DriftMode, fps: i32) -> i64 {
    let per_frame = 1000 / fps.max(1) as i64;
    match scene {
        SceneKind::Black => 0,
        SceneKind::Stars | SceneKind::Wash => per_frame,
        SceneKind::Clock | SceneKind::Message => {
            if drift == DriftMode::Glide {
                per_frame
            } else {
                1000
            }
        }
    }
}

/// Zero-based monitor indices to cover. Falls back to all monitors if the spec selects none.
pub fn pick_monitors(spec: &str, count: usize, primary: Option<usize>) -> Vec<usize> {
    let all: Vec<usize> = (0..count).collect();
    let spec = spec.trim();
    if spec.is_empty() || spec.eq_ignore_ascii_case("all") {
        return all;
    }
    if spec.eq_ignore_ascii_case("primary") {
        return match primary {
            Some(i) if i < count => vec![i],
            _ => all,
        };
    }
    let mut picked: Vec<usize> = spec
        .split([',', ';', ' '])
        .filter_map(|t| t.trim().parse::<usize>().ok())
        .filter(|n| (1..=count).contains(n))
        .map(|n| n - 1)
        .collect();
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() {
        all
    } else {
        picked
    }
}

/// Parses `2=Clock;3=Stars` into monitor number (1-based) to scene. Bad entries are skipped.
pub fn scene_overrides(spec: &str) -> HashMap<usize, SceneKind> {
    spec.split([';', ','])
        .filter_map(|part| {
            let (n, scene) = part.split_once('=')?;
            Some((n.trim().parse().ok()?, SceneKind::from_name(scene)?))
        })
        .collect()
}

/// Deterministic value in [0,1) from three integers.
pub fn hash01(a: i32, b: i64, c: i32) -> f64 {
    let mut x = (a as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (c as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^= x >> 33;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn triangle(u: f64) -> f64 {
    let u = u % 2.0;
    if u <= 1.0 {
        u
    } else {
        2.0 - u
    }
}

/// Top-left position of drifting content inside the free space left around it.
pub fn drift_position(mode: DriftMode, t: f64, interval_seconds: f64, seed: i32, free_w: i32, free_h: i32) -> (i32, i32) {
    let (free_w, free_h) = (free_w.max(0) as f64, free_h.max(0) as f64);
    let interval = interval_seconds.max(0.001);
    if mode == DriftMode::Jump {
        let step = (t / interval).floor() as i64;
        return ((hash01(seed, step, 1) * free_w) as i32, (hash01(seed, step, 2) * free_h) as i32);
    }
    // Two different sweep periods so the path covers the whole area instead of retracing one diagonal.
    let (ox, oy) = (hash01(seed, 0, 3) * 2.0, hash01(seed, 0, 4) * 2.0);
    ((triangle(t / interval + ox) * free_w) as i32, (triangle(t / (interval * 0.73) + oy) * free_h) as i32)
}

const NAMED_KEYS: &[&str] = &[
    "Escape", "Space", "Enter", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
    "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Pause", "CapsLock", "NumLock", "ScrollLock", "PrintScreen",
    "Minus", "Equal", "Comma", "Period", "Slash", "Backslash", "Semicolon", "Quote", "Backquote", "BracketLeft",
    "BracketRight", "NumpadAdd", "NumpadSubtract", "NumpadMultiply", "NumpadDivide", "NumpadDecimal", "NumpadEnter",
];

const KEY_ALIASES: &[(&str, &str)] = &[
    ("esc", "Escape"), ("return", "Enter"), ("back", "Backspace"), ("del", "Delete"), ("ins", "Insert"),
    ("prior", "PageUp"), ("pgup", "PageUp"), ("next", "PageDown"), ("pgdn", "PageDown"),
    ("left", "ArrowLeft"), ("right", "ArrowRight"), ("up", "ArrowUp"), ("down", "ArrowDown"),
    ("capital", "CapsLock"), ("scroll", "ScrollLock"),
];

/// Turns a key name the user typed (`B`, `F12`, `Escape`, `D1`, `KeyB`) into its physical key code
/// (`KeyB`, `F12`, `Escape`, `Digit1`). None if the name isn't a key.
pub fn key_code(name: &str) -> Option<String> {
    let lower = name.trim().to_ascii_lowercase();
    let digits = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten();

    if lower.len() == 1 {
        let c = lower.chars().next()?;
        return match c {
            'a'..='z' => Some(format!("Key{}", c.to_ascii_uppercase())),
            '0'..='9' => Some(format!("Digit{c}")),
            _ => None,
        };
    }
    if let Some(letter) = lower.strip_prefix("key").filter(|l| l.len() == 1 && l.bytes().all(|b| b.is_ascii_lowercase())) {
        return Some(format!("Key{}", letter.to_ascii_uppercase()));
    }
    if let Some(n) = lower.strip_prefix("digit").or_else(|| lower.strip_prefix('d')).and_then(digits) {
        return (n <= 9).then(|| format!("Digit{n}"));
    }
    if let Some(n) = lower.strip_prefix("numpad").and_then(digits) {
        return (n <= 9).then(|| format!("Numpad{n}"));
    }
    if let Some(n) = lower.strip_prefix('f').and_then(digits) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    if let Some((_, code)) = KEY_ALIASES.iter().find(|(alias, _)| *alias == lower) {
        return Some(code.to_string());
    }
    NAMED_KEYS.iter().find(|k| k.eq_ignore_ascii_case(&lower)).map(|k| k.to_string())
}

pub const MOD_ALT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

/// Parses `Ctrl+Alt+B` into modifier bits and a physical key code. None for empty or unparseable text.
pub fn parse_hotkey(text: &str) -> Option<(u32, String)> {
    let mut modifiers = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers |= MOD_CTRL,
            "alt" | "option" => modifiers |= MOD_ALT,
            "shift" => modifiers |= MOD_SHIFT,
            "win" | "windows" | "cmd" | "command" | "super" | "meta" => modifiers |= MOD_WIN,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(key_code(part)?);
            }
        }
    }
    Some((modifiers, key?))
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];

/// Formats a time with the pattern letters the settings use: `HH:mm`, `h:mm tt`, `dddd d MMMM`, `yyyy-MM-dd`.
/// Text in quotes and characters after a backslash are copied as they are.
pub fn format_time(pattern: &str, now: &NaiveDateTime) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            if let Some(next) = chars.get(i + 1) {
                out.push(*next);
            }
            i += 2;
            continue;
        }
        if c == '\'' || c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != c {
                out.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|x| **x == c).count();
        i += run;
        let hour12 = if now.hour() % 12 == 0 { 12 } else { now.hour() % 12 };
        let day = DAYS[now.weekday().num_days_from_monday() as usize];
        let month = MONTHS[now.month0() as usize];
        let two = |n: u32| if run >= 2 { format!("{n:02}") } else { n.to_string() };
        match c {
            'H' => out.push_str(&two(now.hour())),
            'h' => out.push_str(&two(hour12)),
            'm' => out.push_str(&two(now.minute())),
            's' => out.push_str(&two(now.second())),
            't' => {
                let text = if now.hour() < 12 { "AM" } else { "PM" };
                out.push_str(if run >= 2 { text } else { &text[..1] });
            }
            'd' => match run {
                1 | 2 => out.push_str(&two(now.day())),
                3 => out.push_str(&day[..3]),
                _ => out.push_str(day),
            },
            'M' => match run {
                1 | 2 => out.push_str(&two(now.month())),
                3 => out.push_str(&month[..3]),
                _ => out.push_str(month),
            },
            'y' => {
                if run <= 2 {
                    out.push_str(&format!("{:02}", now.year().rem_euclid(100)));
                } else {
                    out.push_str(&format!("{:04}", now.year()));
                }
            }
            _ => out.extend(std::iter::repeat(c).take(run)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(tweak: impl FnOnce(&mut Settings)) -> Settings {
        let mut s = Settings { start_grace_ms: 1000, mouse_move_threshold_px: 40, ..Settings::default() };
        tweak(&mut s);
        s
    }

    #[test]
    fn input_during_grace_is_ignored() {
        let mut w = WakeDetector::new(&settings(|_| {}));
        assert!(!w.on_key_down("KeyA", 500));
        assert!(!w.on_click(999));
        assert!(!w.on_mouse((0, 0), 100));
        assert!(!w.on_mouse((900, 900), 900));
        assert!(w.on_key_down("KeyA", 1000));
    }

    #[test]
    fn mouse_must_travel_the_threshold_from_where_it_was_after_grace() {
        let mut w = WakeDetector::new(&settings(|_| {}));
        assert!(!w.on_mouse((500, 500), 1000)); // origin
        assert!(!w.on_mouse((520, 520), 1100)); // ~28px
        assert!(w.on_mouse((530, 530), 1200)); // ~42px
    }

    #[test]
    fn small_bumps_separated_by_rests_never_add_up() {
        let mut w = WakeDetector::new(&settings(|_| {}));
        let mut ms = 1000;
        let mut p = (500, 500);
        assert!(!w.on_mouse(p, ms));
        for _ in 0..10 {
            p.0 += 25;
            ms += 50;
            assert!(!w.on_mouse(p, ms)); // bump
            ms += 1500;
            assert!(!w.on_mouse(p, ms)); // rest
        }
    }

    #[test]
    fn specific_wake_key_ignores_other_keys() {
        let mut w = WakeDetector::new(&settings(|s| s.wake_key = "escape".into()));
        assert!(!w.on_key_down("KeyA", 2000));
        assert!(w.on_key_down("Escape", 2000));
    }

    #[test]
    fn hold_requires_the_key_to_stay_down() {
        let mut w = WakeDetector::new(&settings(|s| s.wake_hold_ms = 800));
        assert!(!w.on_key_down("Space", 2000));
        assert!(!w.on_tick(2500));
        w.on_key_up();
        assert!(!w.on_tick(3000)); // released early: no wake
        assert!(!w.on_key_down("Space", 4000));
        assert!(w.on_tick(4800));
    }

    #[test]
    fn disabled_methods_never_wake() {
        let mut w = WakeDetector::new(&settings(|s| {
            s.wake_on_key = false;
            s.wake_on_mouse_click = false;
            s.wake_on_mouse_move = false;
        }));
        assert!(!w.on_key_down("KeyA", 5000));
        assert!(!w.on_click(5000));
        w.on_mouse((0, 0), 5000);
        assert!(!w.on_mouse((999, 999), 5100));
    }

    #[test]
    fn scene_falls_back_to_black_on_schedule() {
        assert_eq!(effective_scene(SceneKind::Clock, 14.9, 15), SceneKind::Clock);
        assert_eq!(effective_scene(SceneKind::Clock, 15.0, 15), SceneKind::Black);
        assert_eq!(effective_scene(SceneKind::Stars, 9999.0, 0), SceneKind::Stars);
    }

    #[test]
    fn frame_interval_matches_what_the_scene_needs() {
        assert_eq!(frame_interval_ms(SceneKind::Black, DriftMode::Glide, 10), 0);
        assert_eq!(frame_interval_ms(SceneKind::Clock, DriftMode::Jump, 10), 1000);
        assert_eq!(frame_interval_ms(SceneKind::Clock, DriftMode::Glide, 10), 100);
        assert_eq!(frame_interval_ms(SceneKind::Stars, DriftMode::Jump, 20), 50);
    }

    #[test]
    fn pick_selects_monitors() {
        let cases: [(&str, &[usize]); 7] = [
            ("all", &[0, 1, 2]),
            ("", &[0, 1, 2]),
            ("primary", &[1]),
            ("3, 1", &[0, 2]),
            ("2;2;9", &[1]),
            ("7", &[0, 1, 2]), // selects nothing, so cover everything rather than nothing
            ("garbage", &[0, 1, 2]),
        ];
        for (spec, expected) in cases {
            assert_eq!(pick_monitors(spec, 3, Some(1)), expected, "{spec}");
        }
        assert_eq!(pick_monitors("primary", 3, None), [0, 1, 2]);
    }

    #[test]
    fn scene_overrides_parse_and_skip_bad_entries() {
        let map = scene_overrides("2=clock; 3=Stars; x=Wash; 4=Disco; 5");
        assert_eq!(map.len(), 2);
        assert_eq!(map[&2], SceneKind::Clock);
        assert_eq!(map[&3], SceneKind::Stars);
    }

    #[test]
    fn position_stays_inside_the_free_area_and_moves() {
        for mode in [DriftMode::Jump, DriftMode::Glide] {
            let mut seen = std::collections::HashSet::new();
            let mut t = 0.0;
            while t < 600.0 {
                let (x, y) = drift_position(mode, t, 20.0, 3, 800, 400);
                assert!((0..=800).contains(&x) && (0..=400).contains(&y));
                seen.insert((x, y));
                t += 0.37;
            }
            assert!(seen.len() >= 25, "only {} distinct positions", seen.len());
        }
    }

    #[test]
    fn jump_holds_still_within_an_interval() {
        let at = |t| drift_position(DriftMode::Jump, t, 20.0, 1, 500, 500);
        assert_eq!(at(20.1), at(39.9));
        assert_ne!(at(39.9), at(40.1));
    }

    #[test]
    fn content_larger_than_the_screen_pins_to_the_corner() {
        assert_eq!(drift_position(DriftMode::Glide, 123.0, 20.0, 1, -50, -10), (0, 0));
    }

    #[test]
    fn key_names_map_to_physical_codes() {
        for (name, code) in [
            ("B", "KeyB"), ("b", "KeyB"), ("KeyB", "KeyB"), ("7", "Digit7"), ("D7", "Digit7"), ("f12", "F12"),
            ("Escape", "Escape"), ("esc", "Escape"), ("space", "Space"), ("Return", "Enter"), ("Left", "ArrowLeft"),
            ("NumPad3", "Numpad3"), ("pagedown", "PageDown"),
        ] {
            assert_eq!(key_code(name).as_deref(), Some(code), "{name}");
        }
        for name in ["", "Nope", "F25", "F0", "D12", "++"] {
            assert_eq!(key_code(name), None, "{name}");
        }
    }

    #[test]
    fn hotkey_parses_modifiers_and_key() {
        assert_eq!(parse_hotkey("Ctrl+Alt+B"), Some((MOD_CTRL | MOD_ALT, "KeyB".to_string())));
        assert_eq!(parse_hotkey(" win + shift + f12 "), Some((MOD_WIN | MOD_SHIFT, "F12".to_string())));
    }

    #[test]
    fn hotkey_rejects_incomplete_or_invalid() {
        for spec in ["", "Ctrl+Alt", "Ctrl+Nope", "A+B"] {
            assert_eq!(parse_hotkey(spec), None, "{spec}");
        }
    }

    #[test]
    fn time_patterns_format_like_the_settings_promise() {
        let evening = chrono::NaiveDate::from_ymd_opt(2026, 12, 12).unwrap().and_hms_opt(21, 7, 5).unwrap();
        let morning = chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap().and_hms_opt(0, 30, 0).unwrap();
        assert_eq!(format_time("HH:mm", &evening), "21:07");
        assert_eq!(format_time("HH:mm:ss", &evening), "21:07:05");
        assert_eq!(format_time("h:mm tt", &evening), "9:07 PM");
        assert_eq!(format_time("h:mm tt", &morning), "12:30 AM");
        assert_eq!(format_time("dddd d MMMM", &evening), "Saturday 12 December");
        assert_eq!(format_time("ddd dd MMM yyyy", &morning), "Sun 01 Mar 2026");
        assert_eq!(format_time("yyyy-MM-dd", &morning), "2026-03-01");
        assert_eq!(format_time("'at' H\\h", &evening), "at 21h");
    }
}
