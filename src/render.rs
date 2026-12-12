//! Draws one frame of a scene into a pixel buffer. Stateless: the picture depends only on the inputs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use chrono::NaiveDateTime;
use fontdue::{Font, FontSettings};

use crate::logic::{drift_position, format_time, hash01};
use crate::settings::{Color, SceneKind, Settings};

/// A frame of `0x00RRGGBB` pixels, row by row.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![0; w * h] }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            *self = Canvas::new(w, h);
        }
    }

    pub fn fill(&mut self, color: Color) {
        self.px.fill(color.pixel());
    }

    /// Mixes `color` over the pixel at (x, y) with the given coverage. Off-canvas pixels are ignored.
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || coverage <= 0.0 {
            return;
        }
        let a = coverage.min(1.0);
        let i = y as usize * self.w + x as usize;
        let old = self.px[i];
        let mix = |old: u32, new: u8| (old as f32 * (1.0 - a) + new as f32 * a).round() as u32;
        self.px[i] = mix(old >> 16 & 255, color.r) << 16 | mix(old >> 8 & 255, color.g) << 8 | mix(old & 255, color.b);
    }

    /// An anti-aliased disc whose bounding box starts at (x, y).
    fn fill_circle(&mut self, x: f32, y: f32, diameter: f32, color: Color) {
        let r = diameter / 2.0;
        let (cx, cy) = (x + r, y + r);
        for py in (y.floor() as i32 - 1)..=((y + diameter).ceil() as i32 + 1) {
            for px in (x.floor() as i32 - 1)..=((x + diameter).ceil() as i32 + 1) {
                let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                self.blend(px, py, color, r - (dx * dx + dy * dy).sqrt() + 0.5);
            }
        }
    }
}

static BUILTIN_FONT: &[u8] = include_bytes!("../assets/Lato-Light.ttf");

/// Finds fonts by family name, falling back to the font built into the executable.
pub struct Fonts {
    builtin: Arc<Font>,
    system: Option<fontdb::Database>,
    named: HashMap<String, Arc<Font>>,
}

impl Fonts {
    pub fn new() -> Fonts {
        let builtin = Font::from_bytes(BUILTIN_FONT, FontSettings::default()).expect("the built-in font is valid");
        Fonts { builtin: Arc::new(builtin), system: None, named: HashMap::new() }
    }

    /// The font for a family name. Unknown or empty names give the built-in font.
    pub fn get(&mut self, family: &str) -> Arc<Font> {
        let family = family.trim();
        if family.is_empty() {
            return self.builtin.clone();
        }
        if let Some(font) = self.named.get(family) {
            return font.clone();
        }
        let font = self.load_system(family).map(Arc::new).unwrap_or_else(|| self.builtin.clone());
        self.named.insert(family.to_string(), font.clone());
        font
    }

    fn load_system(&mut self, family: &str) -> Option<Font> {
        let db = self.system.get_or_insert_with(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            db
        });
        // "Segoe UI Light" may be its own family or the Light weight of "Segoe UI", depending on the platform.
        let (base, weight) = match family.rsplit_once(' ') {
            Some((base, style)) => match style.to_ascii_lowercase().as_str() {
                "thin" => (base, fontdb::Weight::THIN),
                "light" => (base, fontdb::Weight::LIGHT),
                "medium" => (base, fontdb::Weight::MEDIUM),
                "semibold" => (base, fontdb::Weight::SEMIBOLD),
                "bold" => (base, fontdb::Weight::BOLD),
                "black" => (base, fontdb::Weight::BLACK),
                _ => (family, fontdb::Weight::NORMAL),
            },
            None => (family, fontdb::Weight::NORMAL),
        };
        let find = |name: &str, weight| {
            db.query(&fontdb::Query { families: &[fontdb::Family::Name(name)], weight, ..Default::default() })
        };
        let id = find(family, fontdb::Weight::NORMAL).or_else(|| find(base, weight))?;
        db.with_face_data(id, |data, index| {
            Font::from_bytes(data, FontSettings { collection_index: index, ..FontSettings::default() }).ok()
        })?
    }
}

/// Draws one frame. `t` is seconds since protection began; `seed` separates one monitor from the next.
pub fn draw(c: &mut Canvas, scene: SceneKind, s: &Settings, t: f64, seed: i32, now: &NaiveDateTime, fonts: &mut Fonts) {
    match scene {
        SceneKind::Black => c.fill(Color::rgb(0, 0, 0)),
        SceneKind::Wash => c.fill(wash_color(t, s)),
        SceneKind::Clock => {
            c.fill(Color::rgb(0, 0, 0));
            let px = c.h as f32 * s.clock_size_percent as f32 / 100.0;
            let mut lines = vec![(format_time(&s.clock_format, now), px)];
            if s.clock_show_date {
                lines.push((format_time(&s.clock_date_format, now), px * 0.3));
            }
            draw_text(c, &lines, &s.clock_font, s.clock_color, s, t, seed, fonts);
        }
        SceneKind::Message => {
            c.fill(Color::rgb(0, 0, 0));
            let px = c.h as f32 * s.message_size_percent as f32 / 100.0;
            let lines: Vec<_> = s.message_text.replace('\r', "").split('\n').map(|l| (l.to_string(), px)).collect();
            draw_text(c, &lines, &s.message_font, s.message_color, s, t, seed, fonts);
        }
        SceneKind::Stars => {
            c.fill(Color::rgb(0, 0, 0));
            draw_stars(c, s, t, seed);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(c: &mut Canvas, lines: &[(String, f32)], family: &str, color: Color, s: &Settings, t: f64, seed: i32, fonts: &mut Fonts) {
    let font = fonts.get(family);
    let fallback = fonts.get("");
    // A glyph the chosen font lacks comes from the built-in font instead of drawing an empty box.
    let font_for = |ch: char| if font.lookup_glyph_index(ch) != 0 { &font } else { &fallback };

    struct Line {
        px: f32,
        width: f32,
        ascent: f32,
        height: f32,
    }
    let measured: Vec<Line> = lines
        .iter()
        .map(|(text, px)| {
            let px = px.max(4.0);
            let width = text.chars().map(|ch| font_for(ch).metrics(ch, px).advance_width).sum();
            let (ascent, height) = match font.horizontal_line_metrics(px) {
                Some(m) => (m.ascent, m.ascent - m.descent),
                None => (px * 0.8, px),
            };
            Line { px, width, ascent, height }
        })
        .collect();

    let block_w = measured.iter().map(|l| l.width).fold(0.0, f32::max);
    let block_h: f32 = measured.iter().map(|l| l.height).sum();
    let free = (c.w as i32 - block_w.ceil() as i32, c.h as i32 - block_h.ceil() as i32);
    let (left, top) = drift_position(s.drift, t, s.drift_interval_seconds as f64, seed, free.0, free.1);

    let ink = color.dim(s.max_brightness_percent);
    let mut y = top as f32;
    for ((text, _), line) in lines.iter().zip(&measured) {
        let mut pen = left as f32 + (block_w - line.width) / 2.0;
        let baseline = (y + line.ascent).round() as i32;
        for ch in text.chars() {
            let (m, bitmap) = font_for(ch).rasterize(ch, line.px);
            let (gx, gy) = (pen.round() as i32 + m.xmin, baseline - m.height as i32 - m.ymin);
            for (i, coverage) in bitmap.iter().enumerate().filter(|(_, v)| **v > 0) {
                c.blend(gx + (i % m.width) as i32, gy + (i / m.width) as i32, ink, *coverage as f32 / 255.0);
            }
            pen += m.advance_width;
        }
        y += line.height;
    }
}

fn draw_stars(c: &mut Canvas, s: &Settings, t: f64, seed: i32) {
    let life = s.star_lifetime_seconds as f64;
    let size = s.star_size as f64;
    for i in 0..s.star_count {
        let local = t + hash01(seed, i as i64, 7) * life; // stagger so stars don't pulse together
        let cycle = (local / life).floor();
        let glow = (std::f64::consts::PI * (local / life - cycle)).sin();
        let percent = (s.max_brightness_percent as f64 * glow).round() as i32;
        if percent <= 0 {
            continue;
        }
        // A new spot every cycle: no pixel is ever lit for more than one lifetime.
        let star = seed.wrapping_add(i.wrapping_mul(31));
        let x = hash01(star, cycle as i64, 8) * (c.w as f64 - size);
        let y = hash01(star, cycle as i64, 9) * (c.h as f64 - size);
        c.fill_circle(x as f32, y as f32, size as f32, s.star_color.dim(percent));
    }
}

/// The colour the Wash scene shows at time `t`: a slow trip round the colour wheel under the brightness cap.
pub fn wash_color(t: f64, s: &Settings) -> Color {
    let h = (t / s.wash_cycle_seconds as f64).rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as i32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let v = 255.0 * s.max_brightness_percent as f64 / 100.0;
    Color::rgb((r * v) as u8, (g * v) as u8, (b * v) as u8)
}

/// Renders a frame to a PNG without touching the screen.
pub fn save_shot(path: &Path, size: (u32, u32), scene: SceneKind, s: &Settings, t: f64, now: &NaiveDateTime) -> Result<(), String> {
    let mut canvas = Canvas::new(size.0 as usize, size.1 as usize);
    draw(&mut canvas, scene, s, t, 0, now, &mut Fonts::new());

    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = canvas.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

/// Writes the app icon as a square PNG with a transparent background.
pub fn save_icon(path: &Path, size: u32) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&icon_rgba(size)).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

/// The app icon as RGBA bytes: a crescent on a dark disc, drawn at runtime so no icon file ships.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let k = size as f32 / 32.0;
    let disc = [20.0, 22.0, 28.0];
    let moon = [150.0, 185.0, 255.0];
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            // How much of this pixel a circle given by its box (left, top, diameter) covers.
            let cover = |left: f32, top: f32, diameter: f32| {
                let r = diameter * k / 2.0;
                let (dx, dy) = (x as f32 + 0.5 - (left * k + r), y as f32 + 0.5 - (top * k + r));
                (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
            };
            // The moon is a disc with a second disc bitten out of it; nothing is drawn outside the dark disc.
            let crescent = cover(7.0, 6.0, 20.0) * (1.0 - cover(13.0, 3.0, 18.0));
            let channel = |i: usize| (disc[i] * (1.0 - crescent) + moon[i] * crescent) as u8;
            out.extend([channel(0), channel(1), channel(2), (cover(1.0, 1.0, 30.0) * 255.0) as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DriftMode;

    const W: usize = 480;
    const H: usize = 270;

    fn now() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 12).unwrap().and_hms_opt(21, 47, 0).unwrap()
    }

    /// Lit pixel count, brightest channel, and the bounding box (left, top, right, bottom) of what was drawn.
    fn render(scene: SceneKind, s: &Settings, t: f64) -> (usize, u32, (usize, usize, usize, usize)) {
        let mut c = Canvas::new(W, H);
        draw(&mut c, scene, s, t, 1, &now(), &mut Fonts::new());
        let (mut lit, mut max) = (0, 0);
        let mut bounds = (usize::MAX, usize::MAX, 0, 0);
        for (i, p) in c.px.iter().enumerate().filter(|(_, p)| **p != 0) {
            let (x, y) = (i % W, i / W);
            lit += 1;
            max = max.max(p >> 16 & 255).max(p >> 8 & 255).max(p & 255);
            bounds = (bounds.0.min(x), bounds.1.min(y), bounds.2.max(x + 1), bounds.3.max(y + 1));
        }
        (lit, max, bounds)
    }

    #[test]
    fn black_lights_no_pixel_at_all() {
        assert_eq!(render(SceneKind::Black, &Settings::default(), 5.0).0, 0);
    }

    #[test]
    fn lit_scenes_draw_something_small_and_under_the_brightness_cap() {
        let s = Settings { max_brightness_percent: 20, ..Settings::default() };
        for scene in [SceneKind::Clock, SceneKind::Message, SceneKind::Stars] {
            let (lit, max, _) = render(scene, &s, 3.0);
            assert!(lit > 0, "{scene:?}: nothing drawn");
            assert!(lit < W * H / 4, "{scene:?}: {lit} lit pixels is too many");
            assert!((1..=255 * 20 / 100).contains(&max), "{scene:?}: brightest channel {max}");
        }
    }

    #[test]
    fn text_scenes_work_with_the_built_in_font_and_with_a_missing_family() {
        for family in ["", "No Such Font Family 123"] {
            let s = Settings { clock_font: family.into(), ..Settings::default() };
            assert!(render(SceneKind::Clock, &s, 3.0).0 > 200, "family '{family}'");
        }
    }

    #[test]
    fn clock_moves_over_time_and_stays_fully_on_screen() {
        for mode in [DriftMode::Jump, DriftMode::Glide] {
            let s = Settings { drift: mode, drift_interval_seconds: 10, clock_font: String::new(), ..Settings::default() };
            let mut corners = std::collections::HashSet::new();
            let mut widths = std::collections::HashSet::new();
            let mut t = 0.0;
            while t < 200.0 {
                let (_, _, b) = render(SceneKind::Clock, &s, t);
                assert!(b.2 <= W && b.3 <= H);
                corners.insert((b.0, b.1));
                widths.insert(b.2 - b.0);
                t += 13.0;
            }
            assert!(corners.len() >= 8, "only {} distinct positions", corners.len());
            assert!(widths.len() <= 2, "the clock was clipped at an edge: widths {widths:?}");
        }
    }

    #[test]
    fn stars_do_not_stay_on_the_same_pixels() {
        let s = Settings { star_lifetime_seconds: 4, ..Settings::default() };
        assert_ne!(render(SceneKind::Stars, &s, 2.0).2, render(SceneKind::Stars, &s, 30.0).2);
    }

    #[test]
    fn wash_fills_the_screen_evenly_under_the_cap_and_changes_hue() {
        let s = Settings { max_brightness_percent: 10, wash_cycle_seconds: 60, ..Settings::default() };
        let (lit, max, _) = render(SceneKind::Wash, &s, 0.0);
        assert_eq!(lit, W * H);
        assert!((1..=26).contains(&max));
        assert_ne!(wash_color(0.0, &s), wash_color(20.0, &s));
    }

    #[test]
    fn shot_writes_a_png_of_the_requested_size() {
        let path = std::env::temp_dir().join(format!("umbra-shot-{}.png", std::process::id()));
        save_shot(&path, (320, 200), SceneKind::Clock, &Settings::default(), 1.0, &now()).unwrap();
        let reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap())).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (320, 200));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn icon_is_a_square_of_rgba_with_a_transparent_corner() {
        let icon = icon_rgba(32);
        assert_eq!(icon.len(), 32 * 32 * 4);
        assert_eq!(icon[3], 0);
        assert_eq!(icon[(16 * 32 + 16) * 4 + 3], 255);
    }
}
