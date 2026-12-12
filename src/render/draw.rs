use crate::config::Rect;
use crate::render::fonts::{draw_styled_text, measure_text_width, FontStore, TextAnchor, TextStyle};
use image::imageops::FilterType;
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub fn parse_hex_rgba(hex: &str, default: [u8; 4]) -> [u8; 4] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return [r, g, b, 255];
        }
    } else if clean.len() == 8 {
        if let (Ok(r), Ok(g), Ok(b), Ok(a)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
            u8::from_str_radix(&clean[6..8], 16),
        ) {
            return [r, g, b, a];
        }
    }
    default
}

pub fn rgba_color(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

pub fn lerp_rgba(c1: [u8; 4], c2: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        (c1[0] as f32 + (c2[0] as f32 - c1[0] as f32) * t).round() as u8,
        (c1[1] as f32 + (c2[1] as f32 - c1[1] as f32) * t).round() as u8,
        (c1[2] as f32 + (c2[2] as f32 - c1[2] as f32) * t).round() as u8,
        (c1[3] as f32 + (c2[3] as f32 - c1[3] as f32) * t).round() as u8,
    ]
}

pub fn interpolate_gradient_3(start: [u8; 4], mid: [u8; 4], end: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.5 {
        lerp_rgba(start, mid, t * 2.0)
    } else {
        lerp_rgba(mid, end, (t - 0.5) * 2.0)
    }
}

/// Converts a `tiny-skia` premultiplied RGBA8888 `Pixmap` into straight (unpremultiplied) RGBA8888
/// required by Ballista's `SetFrame` (`MemoryFormat::R8g8b8a8` and hardware backdrop compositor).
pub fn pixmap_to_straight_rgba(pm: &Pixmap) -> Vec<u8> {
    let src = pm.data();
    let mut out = vec![0u8; src.len()];
    unpremul_slice(src, &mut out);
    out
}

/// Extracts and unpremultiplies a sub-rectangle `(rx, ry, rw, rh)` from `pm` for fast dirty-rect `SetFrame`.
pub fn pixmap_region_to_straight_rgba(pm: &Pixmap, rx: u32, ry: u32, rw: u32, rh: u32) -> Vec<u8> {
    let pw = pm.width();
    let ph = pm.height();
    let x0 = rx.min(pw);
    let y0 = ry.min(ph);
    let w = rw.min(pw.saturating_sub(x0));
    let h = rh.min(ph.saturating_sub(y0));
    let src = pm.data();
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    for row in 0..h {
        let src_start = (((y0 + row) * pw + x0) * 4) as usize;
        let src_end = src_start + (w as usize) * 4;
        let dst_start = (row as usize) * (w as usize) * 4;
        let dst_end = dst_start + (w as usize) * 4;
        unpremul_slice(&src[src_start..src_end], &mut out[dst_start..dst_end]);
    }
    out
}

fn unpremul_slice(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = s[3];
        if a == 0 {
            d[0] = 0;
            d[1] = 0;
            d[2] = 0;
            d[3] = 0;
        } else if a == 255 {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = 255;
        } else {
            let a32 = a as u32;
            d[0] = ((s[0] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            d[1] = ((s[1] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            d[2] = ((s[2] as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            d[3] = a;
        }
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.1 || h <= 0.1 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    if r > 0.0 {
        pb.quad_to(x + w, y, x + w, y + r);
    }
    pb.line_to(x + w, y + h - r);
    if r > 0.0 {
        pb.quad_to(x + w, y + h, x + w - r, y + h);
    }
    pb.line_to(x + r, y + h);
    if r > 0.0 {
        pb.quad_to(x, y + h, x, y + h - r);
    }
    pb.line_to(x, y + r);
    if r > 0.0 {
        pb.quad_to(x, y, x + r, y);
    }
    pb.close();
    pb.finish()
}

pub fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, col: [u8; 4]) {
    fill_rounded_rect(pm, x, y, w, h, 0.0, col);
}

pub fn fill_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: [u8; 4]) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_rounded_rect(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    col: [u8; 4],
    stroke_w: f32,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
    if r <= 0.1 {
        return;
    }
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: [u8; 4], stroke_w: f32) {
    if r <= 0.1 {
        return;
    }
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        ..Stroke::default()
    };
    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn fill_polygon(pm: &mut Pixmap, pts: &[(f32, f32)], col: [u8; 4]) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for &(x, y) in &pts[1..] {
        pb.line_to(x, y);
    }
    pb.close();
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_line(pm: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, col: [u8; 4], width: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn stroke_polyline(pm: &mut Pixmap, pts: &[(f32, f32)], col: [u8; 4], width: f32) {
    if pts.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for &(x, y) in &pts[1..] {
        pb.line_to(x, y);
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_arc(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    sweep_deg: f32,
    col: [u8; 4],
    stroke_w: f32,
) {
    if sweep_deg.abs() < 0.4 || r <= 0.5 {
        return;
    }
    let steps = ((sweep_deg.abs() / 5.0).ceil() as usize).clamp(4, 64);
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let rad = (start_deg + sweep_deg * t).to_radians();
        let x = cx + r * rad.cos();
        let y = cy + r * rad.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(rgba_color(col));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

/// Blits a straight-alpha RGBA image at top-left `(dx0, dy0)` onto a premultiplied `Pixmap`.
pub fn blit_straight_rgba(pm: &mut Pixmap, img: &RgbaImage, dx0: i32, dy0: i32) {
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    let sw = img.width() as i32;
    let sh = img.height() as i32;
    let src = img.as_raw();
    let dst = pm.data_mut();

    for sy in 0..sh {
        let dy = dy0 + sy;
        if dy < 0 || dy >= ph {
            continue;
        }
        let s_row = (sy as usize * sw as usize) * 4;
        let d_row = (dy as usize * pw as usize) * 4;
        for sx in 0..sw {
            let dx = dx0 + sx;
            if dx < 0 || dx >= pw {
                continue;
            }
            let si = s_row + (sx as usize) * 4;
            let sa = src[si + 3];
            if sa == 0 {
                continue;
            }
            let a = sa as f32 / 255.0;
            let inv = 1.0 - a;
            let di = d_row + (dx as usize) * 4;
            let new_a = (255.0 * a + dst[di + 3] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            dst[di] = (src[si] as f32 * a + dst[di] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 1] = (src[si + 1] as f32 * a + dst[di + 1] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 2] = (src[si + 2] as f32 * a + dst[di + 2] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 3] = new_a;
        }
    }
}

/// Porter-Duff `SRC_OVER` blits a premultiplied `Pixmap` onto another premultiplied `Pixmap`.
pub fn blit_premul_pixmap(pm: &mut Pixmap, src_pm: &Pixmap, dx0: i32, dy0: i32) {
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    let sw = src_pm.width() as i32;
    let sh = src_pm.height() as i32;
    let src = src_pm.data();
    let dst = pm.data_mut();

    for sy in 0..sh {
        let dy = dy0 + sy;
        if dy < 0 || dy >= ph {
            continue;
        }
        let s_row = (sy as usize * sw as usize) * 4;
        let d_row = (dy as usize * pw as usize) * 4;
        for sx in 0..sw {
            let dx = dx0 + sx;
            if dx < 0 || dx >= pw {
                continue;
            }
            let si = s_row + (sx as usize) * 4;
            let sa = src[si + 3];
            if sa == 0 {
                continue;
            }
            let inv = 1.0 - (sa as f32 / 255.0);
            let di = d_row + (dx as usize) * 4;
            let new_a = (sa as f32 + dst[di + 3] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            dst[di] = (src[si] as f32 + dst[di] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 1] = (src[si + 1] as f32 + dst[di + 1] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 2] = (src[si + 2] as f32 + dst[di + 2] as f32 * inv)
                .round()
                .clamp(0.0, new_a as f32) as u8;
            dst[di + 3] = new_a;
        }
    }
}

/// Center-crops an image to a square, resizes to `(size, size)`, and applies smooth anti-aliased rounded corners.
pub fn crop_round_square_art(raw: &RgbaImage, size: u32, radius: f32) -> RgbaImage {
    let (iw, ih) = raw.dimensions();
    let min_dim = iw.min(ih).max(1);
    let cx = (iw - min_dim) / 2;
    let cy = (ih - min_dim) / 2;
    let cropped = image::imageops::crop_imm(raw, cx, cy, min_dim, min_dim).to_image();
    let mut resized = image::imageops::resize(&cropped, size, size, FilterType::Lanczos3);

    let r = radius.min(size as f32 * 0.5);
    let sz_f = size as f32;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = if fx < r {
                r - fx
            } else if fx > sz_f - r {
                fx - (sz_f - r)
            } else {
                0.0
            };
            let dy = if fy < r {
                r - fy
            } else if fy > sz_f - r {
                fy - (sz_f - r)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 {
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (r - dist + 0.5).clamp(0.0, 1.0);
                let px = resized.get_pixel_mut(x, y);
                px[3] = ((px[3] as f32) * cov).round() as u8;
            }
        }
    }
    resized
}

pub struct AssetImageCache {
    assets_dir: PathBuf,
    raw_cache: HashMap<String, Option<RgbaImage>>,
    scaled_cache: HashMap<(String, u32, u32), RgbaImage>,
    art_cache: HashMap<(String, u32, u32), RgbaImage>,
}

impl AssetImageCache {
    pub fn new(plugin_dir: &Path) -> Self {
        Self {
            assets_dir: plugin_dir.join("assets"),
            raw_cache: HashMap::new(),
            scaled_cache: HashMap::new(),
            art_cache: HashMap::new(),
        }
    }

    pub fn load_icon_by_height(&mut self, rel_path: &str, target_h: u32) -> Option<RgbaImage> {
        let target_h = target_h.max(1);
        let key = (rel_path.to_string(), 0, target_h);
        if let Some(img) = self.scaled_cache.get(&key) {
            return Some(img.clone());
        }
        let raw = self.load_raw(rel_path)?;
        let aspect = raw.width() as f32 / raw.height().max(1) as f32;
        let target_w = ((target_h as f32 * aspect).round() as u32).max(1);
        let resized = image::imageops::resize(&raw, target_w, target_h, FilterType::Lanczos3);
        if self.scaled_cache.len() > 128 {
            self.scaled_cache.clear();
        }
        self.scaled_cache.insert(key, resized.clone());
        Some(resized)
    }

    pub fn load_icon_exact(&mut self, rel_path: &str, w: u32, h: u32) -> Option<RgbaImage> {
        let key = (rel_path.to_string(), w.max(1), h.max(1));
        if let Some(img) = self.scaled_cache.get(&key) {
            return Some(img.clone());
        }
        let raw = self.load_raw(rel_path)?;
        let resized = image::imageops::resize(&raw, w.max(1), h.max(1), FilterType::Lanczos3);
        if self.scaled_cache.len() > 128 {
            self.scaled_cache.clear();
        }
        self.scaled_cache.insert(key, resized.clone());
        Some(resized)
    }

    pub fn get_rounded_art(
        &mut self,
        cache_tag: &str,
        raw_opt: Option<&RgbaImage>,
        size: u32,
        radius: u32,
    ) -> RgbaImage {
        let key = (cache_tag.to_string(), size, radius);
        if !cache_tag.is_empty() {
            if let Some(cached) = self.art_cache.get(&key) {
                return cached.clone();
            }
        }
        let rounded = if let Some(raw) = raw_opt {
            crop_round_square_art(raw, size, radius as f32)
        } else if let Some(placeholder) = self.load_raw("media_placeholder.png") {
            crop_round_square_art(&placeholder, size, radius as f32)
        } else {
            let mut pm = Pixmap::new(size.max(1), size.max(1)).unwrap();
            fill_rounded_rect(&mut pm, 0.0, 0.0, size as f32, size as f32, radius as f32, [35, 39, 42, 255]);
            let c = size as f32 * 0.5;
            fill_circle(&mut pm, c, c, size as f32 * 0.40, [20, 20, 20, 255]);
            stroke_circle(&mut pm, c, c, size as f32 * 0.40, [100, 100, 100, 255], 2.0);
            fill_circle(&mut pm, c, c, size as f32 * 0.12, [230, 70, 70, 255]);
            let straight = pixmap_to_straight_rgba(&pm);
            RgbaImage::from_raw(size.max(1), size.max(1), straight).unwrap()
        };

        if !cache_tag.is_empty() && raw_opt.is_some() {
            if self.art_cache.len() > 32 {
                self.art_cache.clear();
            }
            self.art_cache.insert(key, rounded.clone());
        }
        rounded
    }

    fn load_raw(&mut self, rel_path: &str) -> Option<RgbaImage> {
        if let Some(cached) = self.raw_cache.get(rel_path) {
            return cached.clone();
        }
        let full = self.assets_dir.join(rel_path);
        let loaded = image::open(&full).ok().map(|i| i.to_rgba8());
        self.raw_cache.insert(rel_path.to_string(), loaded.clone());
        loaded
    }
}

/// Renders floating luminescent vertical accent dividers at section boundaries (transparent elsewhere).
pub fn draw_section_separators(pm: &mut Pixmap, strip_w: u32, strip_h: u32, accent: [u8; 4]) {
    let ar = accent[0];
    let ag = accent[1];
    let ab = accent[2];
    let core_r = (ar as f32 * 1.25 + 35.0).min(255.0) as u8;
    let core_g = (ag as f32 * 1.25 + 35.0).min(255.0) as u8;
    let core_b = (ab as f32 * 1.25 + 35.0).min(255.0) as u8;

    let y_top = (strip_h as f32 * 0.18).round() as u32;
    let y_bot = (strip_h as f32 * 0.82).round() as u32;
    let fade_len = 10.0f32;
    let x1 = strip_w / 4;
    let x2 = strip_w - x1;

    for div_x in [x1, x2] {
        for y in y_top..=y_bot {
            let dist = (y - y_top).min(y_bot - y) as f32;
            let factor = (dist / fade_len).min(1.0);
            let a_glow = (40.0 * factor).round() as u8;
            let a_core = (200.0 * factor).round() as u8;
            fill_rect(pm, (div_x as f32) - 1.0, y as f32, 3.0, 1.0, [ar, ag, ab, a_glow]);
            fill_rect(pm, div_x as f32, y as f32, 1.0, 1.0, [core_r, core_g, core_b, a_core]);
        }
    }
}

/// Renders the glowing inward-fade accent border around an expanded/focused slot.
pub fn draw_slot_glow(pm: &mut Pixmap, rect: Rect, accent: [u8; 4]) {
    let ar = accent[0];
    let ag = accent[1];
    let ab = accent[2];
    let core_r = (ar as f32 * 1.25 + 35.0).min(255.0) as u8;
    let core_g = (ag as f32 * 1.25 + 35.0).min(255.0) as u8;
    let core_b = (ab as f32 * 1.25 + 35.0).min(255.0) as u8;

    let x1 = rect.x_min as f32;
    let y1 = rect.y_min as f32;
    let w = rect.width() as f32;
    let h = rect.height() as f32;
    if w < 10.0 || h < 10.0 {
        return;
    }

    let fade_depth = 14usize;
    for d in 0..fade_depth {
        let df = d as f32;
        if w <= df * 2.0 + 2.0 || h <= df * 2.0 + 2.0 {
            break;
        }
        let t = df / fade_depth as f32;
        let alpha = (115.0 * (1.0 - t).powf(1.8)).round() as u8;
        let rad = (6.0 - df / 3.0).max(2.0);
        stroke_rounded_rect(
            pm,
            x1 + df,
            y1 + df,
            w - df * 2.0,
            h - df * 2.0,
            rad,
            [ar, ag, ab, alpha],
            1.0,
        );
    }

    stroke_rounded_rect(pm, x1 - 1.0, y1 - 1.0, w + 2.0, h + 2.0, 7.0, [ar, ag, ab, 145], 1.5);
    stroke_rounded_rect(pm, x1, y1, w, h, 6.0, [core_r, core_g, core_b, 255], 2.0);
}

pub fn draw_history_graph(
    pm: &mut Pixmap,
    box_rect: Rect,
    history: &[f32],
    max_val: f32,
    color: [u8; 4],
) {
    let gw = box_rect.width() as f32;
    let gh = box_rect.height() as f32;
    if gw < 10.0 || gh < 10.0 || history.len() < 2 {
        return;
    }
    let gx_min = box_rect.x_min as f32;
    let gy_max = box_rect.y_max as f32;
    let step_x = gw / (history.len() - 1) as f32;
    let denom = max_val.max(1.0);

    let mut pts = Vec::with_capacity(history.len());
    for (i, &val) in history.iter().enumerate() {
        let px = gx_min + i as f32 * step_x;
        let norm = (val / denom).clamp(0.0, 1.0);
        let py = gy_max - norm * gh;
        pts.push((px, py));
    }

    let mut poly = pts.clone();
    poly.push((box_rect.x_max as f32, gy_max));
    poly.push((gx_min, gy_max));
    fill_polygon(pm, &poly, [color[0], color[1], color[2], 65]);
    stroke_polyline(pm, &pts, color, 2.0);
}

pub fn draw_volume_meter_bar(
    pm: &mut Pixmap,
    fonts: &mut FontStore,
    box_rect: Rect,
    vol_pct: u32,
    is_muted: bool,
    accent: [u8; 4],
) {
    let bw = box_rect.width().max(10) as f32;
    let bh = box_rect.height().max(10) as f32;
    let x_min = box_rect.x_min as f32;
    let y_min = box_rect.y_min as f32;
    let x_max = x_min + bw;
    let vol = vol_pct.min(100);

    let cy = y_min + bh * 0.5;
    let track_h = (bh * 0.50).max(8.0);
    let ty1 = cy - track_h * 0.5;

    // 1. Left speaker / mute symbol
    let icon_w = bh * 0.75;
    let icon_col = if is_muted {
        [255, 80, 80, 255]
    } else {
        [accent[0], accent[1], accent[2], 255]
    };
    let spk_x1 = x_min + icon_w * 0.12;
    let spk_x2 = x_min + icon_w * 0.38;
    let spk_y1 = cy - track_h * 0.65;
    let spk_y2 = cy + track_h * 0.65;

    fill_polygon(
        pm,
        &[
            (spk_x1, cy - track_h * 0.30),
            (spk_x2, cy - track_h * 0.30),
            (x_min + icon_w * 0.62, spk_y1),
            (x_min + icon_w * 0.62, spk_y2),
            (spk_x2, cy + track_h * 0.30),
            (spk_x1, cy + track_h * 0.30),
        ],
        icon_col,
    );

    if is_muted {
        let mx = x_min + icon_w * 0.82;
        stroke_line(pm, mx - 4.0, cy - 4.0, mx + 4.0, cy + 4.0, [255, 80, 80, 255], 2.0);
        stroke_line(pm, mx - 4.0, cy + 4.0, mx + 4.0, cy - 4.0, [255, 80, 80, 255], 2.0);
    } else {
        let acx = x_min + icon_w * 0.62;
        if vol > 5 {
            stroke_arc(pm, acx, cy, 5.0, -55.0, 110.0, icon_col, 1.8);
        }
        if vol > 45 {
            stroke_arc(pm, acx, cy, 9.0, -55.0, 110.0, icon_col, 1.8);
        }
    }

    // 2. Right percentage / MUTED badge
    let badge_text = if is_muted {
        "MUTED".to_string()
    } else {
        format!("{vol}%")
    };
    let f_size = (bh * 0.46).max(11.0);
    let (font_opt, px) = fonts.resolve("DejaVu Sans Bold", f_size, 1.0);
    let badge_w = font_opt
        .as_ref()
        .map(|f| measure_text_width(f, &badge_text, px))
        .unwrap_or(badge_text.len() as f32 * f_size * 0.6);
    if let Some(ref f) = font_opt {
        let badge_x = x_max - badge_w * 0.5;
        draw_styled_text(
            pm,
            f,
            (badge_x, cy),
            &badge_text,
            px,
            TextStyle {
                fill_enabled: true,
                fill_color: if is_muted {
                    [255, 85, 85, 255]
                } else {
                    [255, 255, 255, 255]
                },
                outline_enabled: true,
                outline_color: [0, 0, 0, 255],
                outline_size: 2,
            },
            TextAnchor::CenterMiddle,
        );
    }

    // 3. Capsule progress track
    let tx1 = x_min + icon_w + 6.0;
    let tx2 = x_max - badge_w - 12.0;
    let tw = tx2 - tx1;
    if tw > 10.0 {
        let r = track_h * 0.5;
        fill_rounded_rect(pm, tx1, ty1, tw, track_h, r, [28, 28, 34, 225]);
        stroke_rounded_rect(pm, tx1, ty1, tw, track_h, r, [65, 65, 78, 240], 1.0);
        let fill_w = tw * (vol as f32 / 100.0);
        if fill_w > 2.0 && !is_muted {
            fill_rounded_rect(pm, tx1, ty1, fill_w.min(tw), track_h, r, [accent[0], accent[1], accent[2], 255]);
            if fill_w > r {
                stroke_line(
                    pm,
                    tx1 + r * 0.5,
                    ty1 + 1.5,
                    tx1 + fill_w - r * 0.5,
                    ty1 + 1.5,
                    [255, 255, 255, 115],
                    1.0,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixmap_unpremultiply_preserves_pure_transparency() {
        let mut pm = Pixmap::new(4, 2).unwrap();
        fill_rect(&mut pm, 0.0, 0.0, 1.0, 1.0, [200, 100, 50, 128]);
        let straight = pixmap_to_straight_rgba(&pm);
        // Pixel (0,0) unpremultiplies back close to (200, 100, 50, 128)
        assert!((straight[0] as i32 - 200).abs() <= 3);
        assert!((straight[1] as i32 - 100).abs() <= 3);
        assert!((straight[2] as i32 - 50).abs() <= 3);
        assert_eq!(straight[3], 128);
        // Untouched pixel (1,0) stays strictly transparent (0,0,0,0)
        assert_eq!(&straight[4..8], &[0, 0, 0, 0]);
    }
}
