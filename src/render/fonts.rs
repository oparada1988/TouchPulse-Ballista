use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use tiny_skia::Pixmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAnchor {
    LeftMiddle,
    CenterMiddle,
}

#[derive(Debug, Clone)]
pub struct ParsedFontDesc {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub size_px: f32,
}

/// Parses a GTK/Pango font description string (e.g. `"DejaVu Sans Bold 25"`,
/// `"Cantarell Bold Italic 18"`, `"Ubuntu 14"`).
pub fn parse_pango_font_desc(desc: &str, default_size: f32, scale_factor: f32) -> ParsedFontDesc {
    let trimmed = desc.trim();
    if trimmed.is_empty() {
        return ParsedFontDesc {
            family: "DejaVu Sans".to_string(),
            bold: true,
            italic: false,
            size_px: (default_size * scale_factor).round().max(6.0),
        };
    }

    let mut tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut raw_size = default_size;
    if let Some(last) = tokens.last() {
        let cleaned = last.trim_end_matches("px").trim_end_matches("pt");
        if let Ok(parsed) = cleaned.parse::<f32>() {
            if parsed > 0.0 {
                raw_size = parsed;
                tokens.pop();
            }
        }
    }

    let mut bold = false;
    let mut italic = false;
    let mut family_tokens: Vec<&str> = Vec::new();
    for tok in tokens {
        match tok.to_ascii_lowercase().as_str() {
            "bold" | "semibold" | "semi-bold" | "demibold" | "extrabold" | "extra-bold"
            | "heavy" | "black" | "ultrabold" => {
                bold = true;
            }
            "italic" | "oblique" => {
                italic = true;
            }
            "regular" | "normal" | "book" | "medium" | "light" | "thin" | "condensed"
            | "semi-condensed" | "expanded" => {}
            _ => family_tokens.push(tok),
        }
    }

    let family = if family_tokens.is_empty() {
        "DejaVu Sans".to_string()
    } else {
        family_tokens.join(" ")
    };

    ParsedFontDesc {
        family,
        bold,
        italic,
        size_px: (raw_size * scale_factor).round().max(6.0),
    }
}

pub struct FontStore {
    cache: HashMap<(String, bool, bool), FontArc>,
    fallback_bold: Option<FontArc>,
    fallback_reg: Option<FontArc>,
}

impl Default for FontStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FontStore {
    pub fn new() -> Self {
        let fallback_bold = load_first_existing(&[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/adwaita/AdwaitaSans-Regular.ttf",
        ]);
        let fallback_reg = load_first_existing(&[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/adwaita/AdwaitaSans-Regular.ttf",
        ])
        .or_else(|| fallback_bold.clone());

        Self {
            cache: HashMap::new(),
            fallback_bold,
            fallback_reg,
        }
    }

    pub fn resolve(&mut self, desc_str: &str, default_size: f32, scale_factor: f32) -> (Option<FontArc>, f32) {
        let parsed = parse_pango_font_desc(desc_str, default_size, scale_factor);
        let key = (parsed.family.clone(), parsed.bold, parsed.italic);
        if let Some(f) = self.cache.get(&key) {
            return (Some(f.clone()), parsed.size_px);
        }

        let font = resolve_via_fc_match(&parsed.family, parsed.bold, parsed.italic)
            .or_else(|| {
                if parsed.bold {
                    self.fallback_bold.clone()
                } else {
                    self.fallback_reg.clone()
                }
            })
            .or_else(|| self.fallback_bold.clone());

        if let Some(ref f) = font {
            if self.cache.len() > 64 {
                self.cache.clear();
            }
            self.cache.insert(key, f.clone());
        }
        (font, parsed.size_px)
    }
}

fn load_first_existing(paths: &[&str]) -> Option<FontArc> {
    for p in paths {
        if let Ok(bytes) = fs::read(p) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

fn resolve_via_fc_match(family: &str, bold: bool, italic: bool) -> Option<FontArc> {
    let style = match (bold, italic) {
        (true, true) => "Bold Italic",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (false, false) => "Regular",
    };

    for pattern in [format!("{family}:style={style}"), family.to_string()] {
        if let Ok(out) = Command::new("fc-match")
            .args(["-f", "%{file}", &pattern])
            .output()
        {
            if out.status.success() {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path.is_empty() {
                    if let Ok(bytes) = fs::read(&path) {
                        if let Ok(font) = FontArc::try_from_vec(bytes) {
                            return Some(font);
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn measure_text_width(font: &FontArc, text: &str, px_size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut w = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            w += scaled.kern(p, gid);
        }
        w += scaled.h_advance(gid);
        prev = Some(gid);
    }
    w
}

pub fn measure_text_height(font: &FontArc, px_size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px_size));
    let cap_h = (scaled.ascent() - scaled.descent()).abs();
    cap_h.max(px_size * 0.72)
}

pub fn fit_font_size_to_width(
    font: &FontArc,
    text: &str,
    start_px: f32,
    max_width: f32,
    min_px: f32,
) -> f32 {
    let mut sz = start_px;
    while sz > min_px && measure_text_width(font, text, sz) > max_width {
        sz -= 1.0;
    }
    sz.max(min_px)
}

fn blend_premul_pixel(pm: &mut Pixmap, x: i32, y: i32, r: u8, g: u8, b: u8, alpha: f32) {
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    if x < 0 || y < 0 || x >= pw || y >= ph || alpha <= 0.004 {
        return;
    }
    let idx = (y as usize * pm.width() as usize + x as usize) * 4;
    let data = pm.data_mut();
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    let new_a = (255.0 * a + data[idx + 3] as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    data[idx] = (r as f32 * a + data[idx] as f32 * inv)
        .round()
        .clamp(0.0, new_a as f32) as u8;
    data[idx + 1] = (g as f32 * a + data[idx + 1] as f32 * inv)
        .round()
        .clamp(0.0, new_a as f32) as u8;
    data[idx + 2] = (b as f32 * a + data[idx + 2] as f32 * inv)
        .round()
        .clamp(0.0, new_a as f32) as u8;
    data[idx + 3] = new_a;
}

fn rasterize_text_pass(
    pm: &mut Pixmap,
    font: &FontArc,
    text: &str,
    start_x: f32,
    baseline_y: f32,
    px_size: f32,
    col: [u8; 4],
) {
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut cursor_x = start_x;
    let mut prev = None;
    let base_alpha = col[3] as f32 / 255.0;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            cursor_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(
            PxScale::from(px_size),
            ab_glyph::point(cursor_x, baseline_y),
        );
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x.floor() as i32 + gx as i32;
                let py = bounds.min.y.floor() as i32 + gy as i32;
                blend_premul_pixel(pm, px, py, col[0], col[1], col[2], cov * base_alpha);
            });
        }
        cursor_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

/// Computes visual vertical baseline so text centered at `center_y` looks optically centered.
fn baseline_for_center_y(font: &FontArc, px_size: f32, center_y: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px_size));
    // Optical center for mixed/uppercase digits & text sits ~0.36 of ascent above baseline
    center_y + (scaled.ascent() + scaled.descent()) * 0.42
}

#[derive(Debug, Clone, Copy)]
pub struct TextStyle {
    pub fill_enabled: bool,
    pub fill_color: [u8; 4],
    pub outline_enabled: bool,
    pub outline_color: [u8; 4],
    pub outline_size: u32,
}

impl TextStyle {
    pub const fn solid_white() -> Self {
        Self {
            fill_enabled: true,
            fill_color: [255, 255, 255, 255],
            outline_enabled: false,
            outline_color: [0, 0, 0, 255],
            outline_size: 2,
        }
    }
}

/// Renders styled text (optional circular outline stroke, subtle legibility shadow when unstroked,
/// and solid fill) onto a premultiplied `Pixmap`.
pub fn draw_styled_text(
    pm: &mut Pixmap,
    font: &FontArc,
    pos: (f32, f32),
    text: &str,
    px_size: f32,
    style: TextStyle,
    anchor: TextAnchor,
) {
    if text.is_empty() {
        return;
    }
    let w = measure_text_width(font, text, px_size);
    let start_x = match anchor {
        TextAnchor::LeftMiddle => pos.0,
        TextAnchor::CenterMiddle => pos.0 - w * 0.5,
    };
    let baseline_y = baseline_for_center_y(font, px_size, pos.1);

    if style.outline_enabled && style.outline_size > 0 {
        let r = style.outline_size.min(10) as i32;
        let r2 = r * r + 1;
        for dx in -r..=r {
            for dy in -r..=r {
                if dx == 0 && dy == 0 {
                    continue;
                }
                if dx * dx + dy * dy <= r2 {
                    rasterize_text_pass(
                        pm,
                        font,
                        text,
                        start_x + dx as f32,
                        baseline_y + dy as f32,
                        px_size,
                        style.outline_color,
                    );
                }
            }
        }
    } else if style.fill_enabled {
        // Subtle crisp drop shadow so transparent overlay text stays legible over any Ballista wallpaper
        rasterize_text_pass(
            pm,
            font,
            text,
            start_x + 1.0,
            baseline_y + 1.2,
            px_size,
            [0, 0, 0, 155],
        );
    }

    if style.fill_enabled {
        rasterize_text_pass(pm, font, text, start_x, baseline_y, px_size, style.fill_color);
    }
}

/// Renders clipped single-line text, horizontally marquee-scrolling smoothly when wider than `max_w`
/// and media is actively playing.
#[allow(clippy::too_many_arguments)]
pub fn draw_marquee_text(
    pm: &mut Pixmap,
    font: &FontArc,
    x: f32,
    y_top: f32,
    max_w: f32,
    text: &str,
    px_size: f32,
    style: TextStyle,
    is_playing: bool,
    vis_tick: u64,
) {
    if text.is_empty() || max_w <= 4.0 {
        return;
    }
    let tw = measure_text_width(font, text, px_size);
    let th = measure_text_height(font, px_size);

    if tw <= max_w {
        draw_styled_text(
            pm,
            font,
            (x, y_top + th * 0.5),
            text,
            px_size,
            style,
            TextAnchor::LeftMiddle,
        );
        return;
    }

    let gap = 40.0f32;
    let loop_w = tw + gap;
    let hold_ticks = 30u64;
    let scroll_ticks = vis_tick.saturating_sub(hold_ticks);
    let scroll_offset = if is_playing {
        ((scroll_ticks as f32) * 1.2) % loop_w
    } else {
        0.0
    };

    let pad = if style.outline_enabled {
        (style.outline_size as f32 * 2.0).max(4.0)
    } else {
        4.0
    };
    let surf_w = (max_w.ceil() as u32).max(1);
    let surf_h = ((th + pad * 2.0).ceil() as u32).max(1);
    let Some(mut sub) = Pixmap::new(surf_w, surf_h) else {
        return;
    };

    let text_cy = surf_h as f32 * 0.5;
    draw_styled_text(
        &mut sub,
        font,
        (-scroll_offset, text_cy),
        text,
        px_size,
        style,
        TextAnchor::LeftMiddle,
    );
    if is_playing {
        draw_styled_text(
            &mut sub,
            font,
            (-scroll_offset + loop_w, text_cy),
            text,
            px_size,
            style,
            TextAnchor::LeftMiddle,
        );
    }

    let paste_x = x.round() as i32;
    let paste_y = (y_top - (surf_h as f32 - th) * 0.5).round() as i32;
    crate::render::draw::blit_premul_pixmap(pm, &sub, paste_x, paste_y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pango_font_descriptions() {
        let f1 = parse_pango_font_desc("DejaVu Sans Bold 25", 20.0, 1.0);
        assert_eq!(f1.family, "DejaVu Sans");
        assert!(f1.bold);
        assert!(!f1.italic);
        assert_eq!(f1.size_px, 25.0);

        let f2 = parse_pango_font_desc("Cantarell Italic 18", 20.0, 0.75);
        assert_eq!(f2.family, "Cantarell");
        assert!(!f2.bold);
        assert!(f2.italic);
        assert_eq!(f2.size_px, 14.0);
    }
}
