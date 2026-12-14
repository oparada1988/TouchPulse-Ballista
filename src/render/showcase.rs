use crate::config::DashboardConfig;
use crate::data::mpris::{BusPlayerInfo, MediaTrackState, MprisStore, VisualizerEngine};
use crate::data::sysmon::SystemTelemetry;
use crate::data::weather::{WeatherCache, WeatherData};
use crate::render::draw::{
    blit_straight_rgba, fill_circle, fill_rounded_rect, pixmap_to_straight_rgba, stroke_circle,
    stroke_line, stroke_rounded_rect, AssetImageCache,
};
use crate::render::fonts::{draw_styled_text, measure_text_width, FontStore, TextAnchor, TextStyle};
use crate::render::widgets::RenderContext;
use crate::render::{render_dashboard, GlowOverlayState};
use chrono::{Local, TimeZone};
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point,
    RadialGradient, SpreadMode, Transform,
};

const SLIDE_W: u32 = 1920;
const SLIDE_H: u32 = 1080;

#[derive(Clone, Copy)]
enum WallpaperPreset {
    AuroraPurpleTeal,
    DuskIndigoSapphire,
    EmeraldMidnightViolet,
    ObsidianPlumAmber,
}

fn fill_linear_grad_rect(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    p0: (f32, f32),
    p1: (f32, f32),
    stops: &[(f32, [u8; 4])],
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let gstops: Vec<GradientStop> = stops
        .iter()
        .map(|&(pos, c)| GradientStop::new(pos, Color::from_rgba8(c[0], c[1], c[2], c[3])))
        .collect();
    let Some(shader) = LinearGradient::new(
        Point::from_xy(p0.0, p0.1),
        Point::from_xy(p1.0, p1.1),
        gstops,
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.shader = shader;
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn fill_radial_glow(pm: &mut Pixmap, cx: f32, cy: f32, radius: f32, col: [u8; 4]) {
    let Some(path) = PathBuilder::from_circle(cx, cy, radius) else {
        return;
    };
    let Some(shader) = RadialGradient::new(
        Point::from_xy(cx, cy),
        Point::from_xy(cx, cy),
        radius,
        vec![
            GradientStop::new(0.0, Color::from_rgba8(col[0], col[1], col[2], col[3])),
            GradientStop::new(1.0, Color::from_rgba8(col[0], col[1], col[2], 0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.shader = shader;
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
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

fn make_slide_canvas(
    fonts: &mut FontStore,
    eyebrow: &str,
    eyebrow_col: [u8; 4],
    title: &str,
    subtitle: &str,
) -> Pixmap {
    let mut pm = Pixmap::new(SLIDE_W, SLIDE_H).expect("1920x1080 pixmap");

    // Deep Midnight Studio backdrop
    fill_linear_grad_rect(
        &mut pm,
        0.0,
        0.0,
        SLIDE_W as f32,
        SLIDE_H as f32,
        0.0,
        (0.0, 0.0),
        (SLIDE_W as f32, SLIDE_H as f32),
        &[
            (0.0, [10, 11, 20, 255]),
            (0.55, [14, 16, 30, 255]),
            (1.0, [11, 18, 34, 255]),
        ],
    );

    // Soft studio ambient radial glows
    fill_radial_glow(&mut pm, 260.0, 120.0, 620.0, [145, 70, 255, 42]);
    fill_radial_glow(&mut pm, 1680.0, 960.0, 680.0, [0, 200, 255, 32]);
    fill_radial_glow(&mut pm, 980.0, 520.0, 760.0, [92, 54, 180, 18]);

    // Header typography
    draw_text_simple(&mut pm, fonts, "DejaVu Sans Bold", 21.0, (88.0, 78.0), eyebrow, eyebrow_col, TextAnchor::LeftMiddle);
    draw_text_simple(&mut pm, fonts, "DejaVu Sans Bold", 50.0, (88.0, 128.0), title, [255, 255, 255, 255], TextAnchor::LeftMiddle);
    draw_text_simple(&mut pm, fonts, "DejaVu Sans", 23.0, (88.0, 178.0), subtitle, [182, 196, 224, 235], TextAnchor::LeftMiddle);

    pm
}

fn draw_text_simple(
    pm: &mut Pixmap,
    fonts: &mut FontStore,
    font_desc: &str,
    size_px: f32,
    pos: (f32, f32),
    text: &str,
    color: [u8; 4],
    anchor: TextAnchor,
) {
    if let (Some(font), _) = fonts.resolve(font_desc, size_px, 1.0) {
        draw_styled_text(
            pm,
            &font,
            pos,
            text,
            size_px,
            TextStyle {
                fill_enabled: true,
                fill_color: color,
                outline_enabled: false,
                outline_color: [0, 0, 0, 255],
                outline_size: 1,
            },
            anchor,
        );
    }
}

fn draw_pill_badge(
    pm: &mut Pixmap,
    fonts: &mut FontStore,
    x: f32,
    cy: f32,
    label: &str,
    bg: [u8; 4],
    border: [u8; 4],
    text_col: [u8; 4],
    font_size: f32,
) -> f32 {
    let tw = if let (Some(font), _) = fonts.resolve("DejaVu Sans Bold", font_size, 1.0) {
        measure_text_width(&font, label, font_size)
    } else {
        label.len() as f32 * font_size * 0.6
    };
    let pad_x = 14.0;
    let h = font_size + 14.0;
    let w = tw + pad_x * 2.0;
    let y = cy - h * 0.5;
    fill_rounded_rect(pm, x, y, w, h, h * 0.5, bg);
    stroke_rounded_rect(pm, x, y, w, h, h * 0.5, border, 1.5);
    draw_text_simple(
        pm,
        fonts,
        "DejaVu Sans Bold",
        font_size,
        (x + w * 0.5, cy),
        label,
        text_col,
        TextAnchor::CenterMiddle,
    );
    w
}

/// Draws a sleek anodized metallic Stream Deck + rotary dial knob.
fn draw_rotary_dial(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, accent_ring: Option<[u8; 4]>) {
    // Soft drop shadow
    fill_circle(pm, cx, cy + 4.0, r + 4.0, [0, 0, 0, 120]);
    // Outer knurled rim
    fill_circle(pm, cx, cy, r, [26, 30, 42, 255]);
    stroke_circle(
        pm,
        cx,
        cy,
        r,
        accent_ring.unwrap_or([255, 255, 255, 44]),
        if accent_ring.is_some() { 2.0 } else { 1.4 },
    );

    // Metallic bevel gradient inside knob
    let inner_r = r * 0.80;
    if let Some(path) = PathBuilder::from_circle(cx, cy, inner_r) {
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(cx - inner_r, cy - inner_r),
            Point::from_xy(cx + inner_r, cy + inner_r),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(82, 90, 112, 255)),
                GradientStop::new(0.45, Color::from_rgba8(32, 36, 48, 255)),
                GradientStop::new(1.0, Color::from_rgba8(54, 60, 78, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let mut paint = Paint::default();
            paint.shader = shader;
            paint.anti_alias = true;
            pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    // Center cap
    fill_circle(pm, cx, cy, r * 0.58, [22, 25, 34, 255]);
    stroke_circle(pm, cx, cy, r * 0.58, [255, 255, 255, 28], 1.0);

    // Top indicator notch
    let notch_col = accent_ring.unwrap_or([210, 222, 244, 210]);
    stroke_line(
        pm,
        cx,
        cy - r * 0.44,
        cx,
        cy - r * 0.22,
        notch_col,
        2.6,
    );
}

fn sample_wallpaper_rgb(preset: WallpaperPreset, tx: f32, ty: f32) -> (u8, u8, u8) {
    let wave = ((tx * std::f32::consts::TAU * 1.4 + ty * 2.1).sin() * 0.5 + 0.5).powf(1.3);
    match preset {
        WallpaperPreset::AuroraPurpleTeal => {
            let r = 18.0 + 58.0 * (1.0 - tx).powf(1.3) + 22.0 * wave * (1.0 - ty);
            let g = 14.0 + 34.0 * tx + 26.0 * wave * tx;
            let b = 38.0 + 78.0 * (0.4 + 0.6 * tx) + 24.0 * (1.0 - ty);
            (r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8)
        }
        WallpaperPreset::DuskIndigoSapphire => {
            let r = 20.0 + 46.0 * (1.0 - tx) + 28.0 * ty * (1.0 - tx);
            let g = 16.0 + 36.0 * tx + 22.0 * wave;
            let b = 46.0 + 82.0 * tx + 26.0 * (1.0 - ty);
            (r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8)
        }
        WallpaperPreset::EmeraldMidnightViolet => {
            let r = 12.0 + 48.0 * tx.powf(1.2) + 18.0 * ty;
            let g = 24.0 + 48.0 * (1.0 - tx) + 14.0 * wave;
            let b = 36.0 + 68.0 * tx + 22.0 * (1.0 - ty);
            (r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8)
        }
        WallpaperPreset::ObsidianPlumAmber => {
            let r = 28.0 + 52.0 * (1.0 - tx * 0.5) + 18.0 * wave;
            let g = 16.0 + 24.0 * tx + 16.0 * ty;
            let b = 36.0 + 54.0 * (1.0 - tx) + 16.0 * (1.0 - ty);
            (r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8)
        }
    }
}

/// Composites a transparent TouchPulse `Pixmap` over a Ballista-style wallpaper gradient,
/// scales cleanly with Lanczos3, and applies anti-aliased rounded corners.
fn render_composited_strip_rounded(
    strip_pm: &Pixmap,
    preset: WallpaperPreset,
    target_w: u32,
    target_h: u32,
    corner_r: f32,
) -> RgbaImage {
    let sw = strip_pm.width();
    let sh = strip_pm.height();
    let straight = pixmap_to_straight_rgba(strip_pm);
    let mut comp = RgbaImage::new(sw, sh);
    for y in 0..sh {
        let ty = y as f32 / sh.max(1) as f32;
        for x in 0..sw {
            let tx = x as f32 / sw.max(1) as f32;
            let (br, bg, bb) = sample_wallpaper_rgb(preset, tx, ty);
            let idx = ((y * sw + x) * 4) as usize;
            let a = straight[idx + 3] as f32 / 255.0;
            let inv = 1.0 - a;
            let r = (straight[idx] as f32 * a + br as f32 * inv).round().clamp(0.0, 255.0) as u8;
            let g = (straight[idx + 1] as f32 * a + bg as f32 * inv).round().clamp(0.0, 255.0) as u8;
            let b = (straight[idx + 2] as f32 * a + bb as f32 * inv).round().clamp(0.0, 255.0) as u8;
            comp.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    let mut resized = image::imageops::resize(&comp, target_w, target_h, FilterType::Lanczos3);
    apply_rounded_corners(&mut resized, corner_r);
    resized
}

fn apply_rounded_corners(img: &mut RgbaImage, radius: f32) {
    let (w, h) = img.dimensions();
    let wf = w as f32;
    let hf = h as f32;
    let r = radius.min(wf * 0.5).min(hf * 0.5);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = if fx < r {
                r - fx
            } else if fx > wf - r {
                fx - (wf - r)
            } else {
                0.0
            };
            let dy = if fy < r {
                r - fy
            } else if fy > hf - r {
                fy - (hf - r)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 {
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (r - dist + 0.5).clamp(0.0, 1.0);
                let px = img.get_pixel_mut(x, y);
                px[3] = ((px[3] as f32) * cov).round() as u8;
            }
        }
    }
}

/// Generates crisp procedural synthwave album artwork so preview screenshots pop visually.
fn make_synth_album_art(variant: u8) -> RgbaImage {
    let sz = 160u32;
    let mut img = RgbaImage::new(sz, sz);
    for y in 0..sz {
        let ty = y as f32 / sz as f32;
        for x in 0..sz {
            let tx = x as f32 / sz as f32;
            let (mut r, mut g, mut b) = if variant == 0 {
                // Neon Magenta -> Violet -> Cyan
                (
                    (236.0 * (1.0 - ty) + 34.0 * ty + 20.0 * (1.0 - tx)).min(255.0),
                    (58.0 * (1.0 - ty) + 196.0 * ty).min(255.0),
                    (172.0 * (1.0 - ty) + 248.0 * ty).min(255.0),
                )
            } else {
                // Sunset Coral -> Deep Violet -> Midnight Cyan
                (
                    (255.0 * (1.0 - ty * 0.9) + 28.0 * tx).min(255.0),
                    (92.0 * (1.0 - ty) + 178.0 * ty * tx).min(255.0),
                    (118.0 * (1.0 - ty) + 235.0 * ty).min(255.0),
                )
            };

            // Geometric neon disc + horizon lines
            let dx = tx - 0.5;
            let dy = ty - 0.44;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 0.25 {
                let glow = (1.0 - dist / 0.25).powf(0.5);
                if ty < 0.50 || ((ty * 34.0) as i32) % 2 == 0 {
                    r = (r * 0.35 + 255.0 * 0.65 * glow + 40.0).min(255.0);
                    g = (g * 0.35 + 235.0 * 0.65 * glow + 20.0).min(255.0);
                    b = (b * 0.35 + 255.0 * 0.65 * glow + 30.0).min(255.0);
                }
            }
            // Subtle glossy ring
            if (dist - 0.28).abs() < 0.015 {
                r = (r + 70.0).min(255.0);
                g = (g + 70.0).min(255.0);
                b = (b + 70.0).min(255.0);
            }
            img.put_pixel(x, y, Rgba([r as u8, g as u8, b as u8, 255]));
        }
    }
    img
}

fn draw_bezel_frame(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    glow_col: [u8; 4],
) {
    // Subtle drop shadow behind hardware bezel
    fill_rounded_rect(pm, x - 2.0, y + 6.0, w + 4.0, h + 4.0, r + 2.0, [0, 0, 0, 125]);
    // Outer chassis recessed screen frame
    fill_rounded_rect(pm, x, y, w, h, r, [8, 10, 16, 255]);
    stroke_rounded_rect(pm, x, y, w, h, r, glow_col, 2.2);
}

fn demo_now() -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 12, 14, 19, 20, 44)
        .single()
        .unwrap_or_else(Local::now)
}

fn build_demo_telemetry() -> (SystemTelemetry, WeatherCache, MprisStore, VisualizerEngine) {
    let mut sysmon = SystemTelemetry::new();
    sysmon.cpu_history = vec![
        18.0, 22.0, 28.0, 24.0, 35.0, 42.0, 38.0, 48.0, 52.0, 44.0, 39.0, 46.0, 61.0, 58.0, 49.0,
        42.0, 37.0, 44.0, 51.0, 46.0,
    ];
    sysmon.ram_history = vec![
        44.0, 46.0, 48.0, 49.0, 51.0, 54.0, 52.0, 56.0, 58.0, 57.0, 60.0, 62.0, 61.0, 59.0, 63.0,
        65.0, 64.0, 66.0, 63.0, 62.0,
    ];
    sysmon.ram_used_gb = 19.8;
    sysmon.ram_total_gb = 32.0;
    sysmon.process_count = 312;
    sysmon.net_history = vec![
        120.0, 240.0, 510.0, 380.0, 640.0, 920.0, 1420.0, 1180.0, 860.0, 720.0, 980.0, 1650.0,
        1890.0, 1410.0, 940.0, 1120.0, 1520.0, 1740.0, 1360.0, 1210.0,
    ];
    sysmon.net_rx_bps = 14.8 * 1_048_576.0;
    sysmon.net_tx_bps = 3.2 * 1_048_576.0;

    let mut weather = WeatherCache::default();
    weather.insert(
        "25.7617",
        "-80.1918",
        0,
        WeatherData {
            temp_str: "78°".to_string(),
            wmo_code: 2,
            is_day: 1,
            location: "Miami".to_string(),
            fetched_at: std::time::Instant::now(),
        },
    );

    let mut mpris = MprisStore::new();
    mpris
        .art_raw_cache
        .insert("https://demo.touchpulse/art1".to_string(), make_synth_album_art(0));
    mpris
        .art_raw_cache
        .insert("https://demo.touchpulse/art2".to_string(), make_synth_album_art(1));
    mpris.bus_players.push(BusPlayerInfo {
        bus_name: "org.mpris.MediaPlayer2.spotify".to_string(),
        short_id: "spotify".to_string(),
        identity: "Spotify".to_string(),
        state: MediaTrackState {
            title: "Midnight City (Live Studio Mix)".to_string(),
            artist: "M83".to_string(),
            album: "Hurry Up, We're Dreaming".to_string(),
            art_url: "https://demo.touchpulse/art1".to_string(),
            status: "Playing".to_string(),
            identity: "Spotify".to_string(),
            bus_name: Some("org.mpris.MediaPlayer2.spotify".to_string()),
            position_sec: 142.0,
            length_sec: 244.0,
            polled_at: std::time::Instant::now(),
        },
    });

    let mut vis = VisualizerEngine::new();
    for _ in 0..26 {
        vis.step(true);
    }
    // Sculpt a rich, balanced live-music spectrum contour so stepped bars and wave curves pop
    let rich_curve: [f32; 28] = [
        0.34, 0.56, 0.78, 0.62, 0.44, 0.68, 0.92, 0.84, 0.58, 0.40, 0.64, 0.88, 0.96, 0.74,
        0.52, 0.36, 0.58, 0.82, 0.90, 0.70, 0.48, 0.62, 0.86, 0.76, 0.54, 0.38, 0.66, 0.46,
    ];
    for (i, slot) in vis.heights.iter_mut().enumerate() {
        *slot = rich_curve[i % rich_curve.len()];
    }

    (sysmon, weather, mpris, vis)
}

/// Generates 3 crisp 1920x1080 (16:9) Ballista Market storefront showcase screenshots:
/// - `01-overview.png`
/// - `02-widgets-and-visualizers.png`
/// - `03-sections-and-controls.png`
pub fn generate_store_showcase_slides(plugin_dir: &Path) {
    let out_dir = plugin_dir.join("store").join("screenshots");
    let _ = std::fs::create_dir_all(&out_dir);

    let mut fonts = FontStore::new();
    let mut assets = AssetImageCache::new(plugin_dir);
    let (mut sysmon, weather, mut mpris, vis) = build_demo_telemetry();
    let now = demo_now();

    // =========================================================================
    // Slide 1: 01-overview.png (Stream Deck + 800x100 & Stream Deck + XL 1200x100)
    // =========================================================================
    {
        let mut slide = make_slide_canvas(
            &mut fonts,
            "TOUCHPULSE FOR BALLISTA",
            [168, 128, 255, 255],
            "Transparent Panoramic Touch Strip Dashboard",
            "Native Rust overlay for Ballista wallpapers  ·  Stream Deck + (800×100) & Stream Deck + XL (1200×100)",
        );

        // Start from the full default TouchPulse preset (empty map triggers default seeding),
        // then enhance Media Player visualizer with a vibrant 3-color gradient for Slide 1.
        let (mut def_cfg, _) = DashboardConfig::from_raw(HashMap::new());
        def_cfg.raw.insert("sec_b_full_media_color_mode_idx".into(), serde_json::json!(2));
        def_cfg.raw.insert("sec_b_full_media_grad_start".into(), serde_json::json!("#00E5FFFF"));
        def_cfg.raw.insert("sec_b_full_media_grad_mid".into(), serde_json::json!("#9146FFFF"));
        def_cfg.raw.insert("sec_b_full_media_grad_end".into(), serde_json::json!("#FF4DC4FF"));

        // Clean untruncated title for 800x100 Stream Deck + showcase
        if let Some(p) = mpris.bus_players.first_mut() {
            p.state.artist = "M83 · Spotify".to_string();
            p.state.title = "Midnight City".to_string();
            p.state.art_url = "https://demo.touchpulse/art1".to_string();
            p.state.position_sec = 142.0;
            p.state.length_sec = 244.0;
        }

        // --- Top Card: Stream Deck + (800x100, 4 Dials) ---
        fill_rounded_rect(&mut slide, 88.0, 224.0, 1744.0, 390.0, 24.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 224.0, 1744.0, 390.0, 24.0, [255, 255, 255, 26], 1.5);

        let pw1 = draw_pill_badge(
            &mut slide,
            &mut fonts,
            122.0,
            258.0,
            "STREAM DECK +",
            [145, 70, 255, 48],
            [168, 112, 255, 195],
            [236, 224, 255, 255],
            15.0,
        );
        draw_text_simple(
            &mut slide,
            &mut fonts,
            "DejaVu Sans Bold",
            17.0,
            (122.0 + pw1 + 14.0, 258.0),
            "800 × 100 Touch Strip  ·  4 Rotary Dials",
            [225, 232, 248, 235],
            TextAnchor::LeftMiddle,
        );
        let note1 = "Time & Weather  ·  Media & Stepped EQ  ·  Date & Net Graph";
        if let (Some(f), _) = fonts.resolve("DejaVu Sans", 15.0, 1.0) {
            let nw = measure_text_width(&f, note1, 15.0);
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans",
                15.0,
                (1798.0 - nw, 258.0),
                note1,
                [158, 176, 210, 220],
                TextAnchor::LeftMiddle,
            );
        }

        // Render genuine 800x100 strip
        let mut ctx_sd = RenderContext {
            cfg: &def_cfg,
            accent: [145, 70, 255, 255],
            now,
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: false,
            current_vol_pct: 68,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let strip_800 = render_dashboard(800, 100, &mut ctx_sd, &GlowOverlayState::default());
        let img_800 = render_composited_strip_rounded(
            &strip_800,
            WallpaperPreset::AuroraPurpleTeal,
            1600,
            200,
            14.0,
        );

        draw_bezel_frame(&mut slide, 152.0, 286.0, 1616.0, 216.0, 18.0, [145, 70, 255, 130]);
        blit_straight_rgba(&mut slide, &img_800, 160, 294);

        // 4 Metallic Rotary Dials aligned cleanly below Section A (1), Section B (2,3), Section C (4)
        let dial_labels_4 = [
            ("DIAL 1 · SECTION A", [168, 128, 255, 215]),
            ("DIAL 2 · TRACK CONTROL", [94, 218, 255, 215]),
            ("DIAL 3 · VOLUME & MUTE", [94, 218, 255, 215]),
            ("DIAL 4 · SECTION C", [76, 224, 168, 215]),
        ];
        for (i, &(lbl, ring_col)) in dial_labels_4.iter().enumerate() {
            let cx = 160.0 + (i as f32 + 0.5) * 400.0;
            draw_rotary_dial(&mut slide, cx, 550.0, 28.0, Some(ring_col));
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans Bold",
                13.5,
                (cx, 594.0),
                lbl,
                [172, 188, 218, 225],
                TextAnchor::CenterMiddle,
            );
        }

        // --- Bottom Card: Stream Deck + XL (1200x100, 6 Dials) ---
        fill_rounded_rect(&mut slide, 88.0, 638.0, 1744.0, 378.0, 24.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 638.0, 1744.0, 378.0, 24.0, [255, 255, 255, 26], 1.5);

        let pw2 = draw_pill_badge(
            &mut slide,
            &mut fonts,
            122.0,
            674.0,
            "STREAM DECK + XL",
            [6, 182, 212, 46],
            [56, 214, 245, 195],
            [212, 248, 255, 255],
            15.0,
        );
        draw_text_simple(
            &mut slide,
            &mut fonts,
            "DejaVu Sans Bold",
            17.0,
            (122.0 + pw2 + 14.0, 674.0),
            "1200 × 100 Panoramic Strip  ·  6 Rotary Dials",
            [225, 232, 248, 235],
            TextAnchor::LeftMiddle,
        );
        let note2 = "Proportional 300px / 600px / 300px Sections  ·  Dedicated Top/Bottom Split Dials";
        if let (Some(f), _) = fonts.resolve("DejaVu Sans", 15.0, 1.0) {
            let nw = measure_text_width(&f, note2, 15.0);
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans",
                15.0,
                (1798.0 - nw, 674.0),
                note2,
                [158, 176, 210, 220],
                TextAnchor::LeftMiddle,
            );
        }

        // Showcase the full untruncated extended title on the wider 1200x100 XL strip
        if let Some(p) = mpris.bus_players.first_mut() {
            p.state.title = "Midnight City (Live Studio Mix)".to_string();
        }

        // Render genuine 1200x100 strip
        let mut ctx_xl = RenderContext {
            cfg: &def_cfg,
            accent: [0, 210, 255, 255],
            now,
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: false,
            current_vol_pct: 68,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let strip_1200 = render_dashboard(1200, 100, &mut ctx_xl, &GlowOverlayState::default());
        let img_1200 = render_composited_strip_rounded(
            &strip_1200,
            WallpaperPreset::DuskIndigoSapphire,
            1656,
            138,
            12.0,
        );

        draw_bezel_frame(&mut slide, 124.0, 704.0, 1672.0, 154.0, 16.0, [0, 210, 255, 130]);
        blit_straight_rgba(&mut slide, &img_1200, 132, 712);

        // 6 Metallic Rotary Dials aligned cleanly below XL strip
        let dial_labels_6 = [
            ("D1 · SEC A TOP", [168, 128, 255, 210]),
            ("D2 · SEC A BOT", [168, 128, 255, 210]),
            ("D3 · TRACK", [56, 214, 245, 210]),
            ("D4 · VOLUME", [56, 214, 245, 210]),
            ("D5 · SEC C TOP", [76, 224, 168, 210]),
            ("D6 · SEC C BOT", [76, 224, 168, 210]),
        ];
        for (i, &(lbl, ring_col)) in dial_labels_6.iter().enumerate() {
            let cx = 132.0 + (i as f32 + 0.5) * (1656.0 / 6.0);
            draw_rotary_dial(&mut slide, cx, 922.0, 27.0, Some(ring_col));
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans Bold",
                13.0,
                (cx, 976.0),
                lbl,
                [172, 188, 218, 225],
                TextAnchor::CenterMiddle,
            );
        }

        let path = out_dir.join("01-overview.png");
        let _ = slide.save_png(&path);
        eprintln!("Generated {}", path.display());
    }

    // =========================================================================
    // Slide 2: 02-widgets-and-visualizers.png (10 Modular Widgets, Graphs & Visualizers)
    // =========================================================================
    {
        let mut slide = make_slide_canvas(
            &mut fonts,
            "10 MODULAR WIDGETS  ·  UP TO 6 LIVE SLOTS",
            [56, 214, 245, 255],
            "Mix, Stack & Customize Every Section",
            "Live Linux /proc Graphs  ·  Flowing Wave & Stepped Visualizers  ·  Analog World Clocks  ·  Interactive Volume HUD",
        );

        // Update MPRIS track to a crisp untruncated demo track with vibrant sunset art
        if let Some(p) = mpris.bus_players.first_mut() {
            p.state.artist = "Daft Punk · Spotify".to_string();
            p.state.title = "Instant Crush".to_string();
            p.state.art_url = "https://demo.touchpulse/art2".to_string();
            p.state.position_sec = 198.0;
            p.state.length_sec = 337.0;
        }

        // --- Strip 1: Analog World Clock + Flowing Wave Curves + CPU Graph & Disk Bar ---
        fill_rounded_rect(&mut slide, 88.0, 222.0, 1744.0, 286.0, 22.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 222.0, 1744.0, 286.0, 22.0, [255, 255, 255, 26], 1.5);

        let b1 = draw_pill_badge(
            &mut slide,
            &mut fonts,
            122.0,
            254.0,
            "WAVE CURVES + TELEMETRY",
            [6, 182, 212, 44],
            [56, 214, 245, 185],
            [212, 248, 255, 255],
            14.0,
        );
        draw_text_simple(
            &mut slide,
            &mut fonts,
            "DejaVu Sans Bold",
            16.5,
            (122.0 + b1 + 14.0, 254.0),
            "Analog World Clock (Tokyo)  ·  Flowing Wave 3-Color Gradient  ·  CPU Activity Graph & Disk Bar",
            [212, 224, 246, 235],
            TextAnchor::LeftMiddle,
        );

        let mut alt1 = HashMap::new();
        alt1.insert("sec_a_mode".into(), serde_json::json!(0));
        alt1.insert("sec_a_full_widget".into(), serde_json::json!(10)); // World Clock
        alt1.insert("sec_a_full_worldclock_city_idx".into(), serde_json::json!(5)); // Tokyo
        alt1.insert("sec_a_full_worldclock_view".into(), serde_json::json!(1)); // Analog
        alt1.insert("sec_b_mode".into(), serde_json::json!(0));
        alt1.insert("sec_b_full_widget".into(), serde_json::json!(4)); // Media Player
        alt1.insert("sec_b_full_media_vis_style_idx".into(), serde_json::json!(1)); // Wave Curves
        alt1.insert("sec_b_full_media_color_mode_idx".into(), serde_json::json!(2)); // 3-color gradient
        alt1.insert("sec_c_mode".into(), serde_json::json!(1));
        alt1.insert("sec_c_top_widget".into(), serde_json::json!(1)); // CPU
        alt1.insert("sec_c_top_cpu_mode_idx".into(), serde_json::json!(2)); // Live Graph
        alt1.insert("sec_c_bottom_widget".into(), serde_json::json!(3)); // Disk
        alt1.insert("sec_c_bot_disk_mode_idx".into(), serde_json::json!(2)); // Mini Bar
        alt1.insert("general_show_section_separators".into(), serde_json::json!(true));
        let (cfg1, _) = DashboardConfig::from_raw(alt1);

        let mut ctx1 = RenderContext {
            cfg: &cfg1,
            accent: [0, 210, 255, 255],
            now,
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: false,
            current_vol_pct: 74,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let pm1 = render_dashboard(800, 100, &mut ctx1, &GlowOverlayState::default());
        let img1 = render_composited_strip_rounded(
            &pm1,
            WallpaperPreset::EmeraldMidnightViolet,
            1600,
            200,
            14.0,
        );
        draw_bezel_frame(&mut slide, 152.0, 280.0, 1616.0, 216.0, 18.0, [0, 210, 255, 125]);
        blit_straight_rgba(&mut slide, &img1, 160, 288);

        // --- Strip 2: Stacked Date & Time + Active Volume HUD + RAM Graph & Net Rates ---
        fill_rounded_rect(&mut slide, 88.0, 528.0, 1744.0, 286.0, 22.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 528.0, 1744.0, 286.0, 22.0, [255, 255, 255, 26], 1.5);

        let b2 = draw_pill_badge(
            &mut slide,
            &mut fonts,
            122.0,
            560.0,
            "LIVE VOLUME HUD + METRICS",
            [145, 70, 255, 48],
            [168, 112, 255, 190],
            [236, 224, 255, 255],
            14.0,
        );
        draw_text_simple(
            &mut slide,
            &mut fonts,
            "DejaVu Sans Bold",
            16.5,
            (122.0 + b2 + 14.0, 560.0),
            "Stacked Date & Time  ·  On-Strip 3-Second Volume HUD  ·  RAM Memory Graph & Live RX / TX Rates",
            [212, 224, 246, 235],
            TextAnchor::LeftMiddle,
        );

        let mut alt2 = HashMap::new();
        alt2.insert("sec_a_mode".into(), serde_json::json!(0));
        alt2.insert("sec_a_full_widget".into(), serde_json::json!(7)); // Stacked Date & Time
        alt2.insert("sec_a_full_date_format_idx".into(), serde_json::json!(2)); // Mon, Dec 14
        alt2.insert("sec_b_mode".into(), serde_json::json!(0));
        alt2.insert("sec_b_full_widget".into(), serde_json::json!(4)); // Media Player
        alt2.insert("sec_c_mode".into(), serde_json::json!(1));
        alt2.insert("sec_c_top_widget".into(), serde_json::json!(6)); // RAM Usage
        alt2.insert("sec_c_top_ram_mode_idx".into(), serde_json::json!(2)); // Live Memory Graph
        alt2.insert("sec_c_bottom_widget".into(), serde_json::json!(5)); // Network Activity
        alt2.insert("sec_c_bot_net_mode_idx".into(), serde_json::json!(0)); // Download / Upload Rates
        alt2.insert("general_show_section_separators".into(), serde_json::json!(true));
        let (cfg2, _) = DashboardConfig::from_raw(alt2);

        let mut ctx2 = RenderContext {
            cfg: &cfg2,
            accent: [168, 85, 247, 255],
            now,
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: true,
            current_vol_pct: 72,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let pm2 = render_dashboard(800, 100, &mut ctx2, &GlowOverlayState::default());
        let img2 = render_composited_strip_rounded(
            &pm2,
            WallpaperPreset::ObsidianPlumAmber,
            1600,
            200,
            14.0,
        );
        draw_bezel_frame(&mut slide, 152.0, 586.0, 1616.0, 216.0, 18.0, [168, 85, 247, 130]);
        blit_straight_rgba(&mut slide, &img2, 160, 594);

        // --- Bottom 4 Feature Cards ---
        let feature_cards = [
            (
                [145, 70, 255, 255],
                "System Monitors",
                "CPU %, Processes & Live Graph",
                "RAM GB, Disk Partitions & Net I/O",
            ),
            (
                [0, 210, 255, 255],
                "MPRIS2 Media & EQ",
                "Stepped Bars & Wave Curves",
                "Spotify Badge, Marquee & Vol HUD",
            ),
            (
                [245, 168, 42, 255],
                "Weather & Clocks",
                "Zero-API Open-Meteo Forecasts",
                "15+ Analog & Digital World Clocks",
            ),
            (
                [34, 211, 148, 255],
                "Deep Styling",
                "Custom Fonts, Colors & Outlines",
                "Live 18 FPS / 30 FPS Selector",
            ),
        ];

        for (i, &(dot_col, heading, line1, line2)) in feature_cards.iter().enumerate() {
            let cx = 88.0 + i as f32 * 442.0;
            let cw = 418.0;
            let cy = 838.0;
            let ch = 178.0;
            fill_rounded_rect(&mut slide, cx, cy, cw, ch, 18.0, [18, 22, 36, 235]);
            stroke_rounded_rect(&mut slide, cx, cy, cw, ch, 18.0, [255, 255, 255, 24], 1.4);
            // Top accent highlight bar
            fill_rounded_rect(&mut slide, cx + 22.0, cy + 20.0, 42.0, 5.0, 2.5, dot_col);
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans Bold",
                22.0,
                (cx + 22.0, cy + 58.0),
                heading,
                [255, 255, 255, 255],
                TextAnchor::LeftMiddle,
            );
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans",
                16.5,
                (cx + 22.0, cy + 104.0),
                line1,
                [188, 202, 228, 235],
                TextAnchor::LeftMiddle,
            );
            draw_text_simple(
                &mut slide,
                &mut fonts,
                "DejaVu Sans",
                16.5,
                (cx + 22.0, cy + 136.0),
                line2,
                [152, 168, 200, 225],
                TextAnchor::LeftMiddle,
            );
        }

        let path = out_dir.join("02-widgets-and-visualizers.png");
        let _ = slide.save_png(&path);
        eprintln!("Generated {}", path.display());
    }

    // =========================================================================
    // Slide 3: 03-sections-and-controls.png (Proportional Geometry, Dials & Transparent Overlay)
    // =========================================================================
    {
        let mut slide = make_slide_canvas(
            &mut fonts,
            "PROPORTIONAL ARCHITECTURE  ·  HARDWARE DIALS  ·  PURE RGBA",
            [52, 211, 153, 255],
            "Three Modular Sections with Direct Dial & Touch Control",
            "Adaptive 25% / 50% / 25% geometry across Stream Deck + & + XL  ·  Double-click split focus  ·  Zero wallpaper override",
        );

        // --- Top Card: Clean Dark Blueprint Diagram + 4 Dials ---
        fill_rounded_rect(&mut slide, 88.0, 222.0, 1744.0, 466.0, 24.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 222.0, 1744.0, 466.0, 24.0, [255, 255, 255, 26], 1.5);

        // Outer hardware screen bezel for blueprint
        draw_bezel_frame(&mut slide, 152.0, 254.0, 1616.0, 224.0, 18.0, [255, 255, 255, 40]);

        // Section A (25% = 392px)
        let sx_a = 164.0;
        let sw_a = 392.0;
        let sy = 266.0;
        let sh = 200.0;
        fill_rounded_rect(&mut slide, sx_a, sy, sw_a, sh, 12.0, [145, 70, 255, 34]);
        stroke_rounded_rect(&mut slide, sx_a, sy, sw_a, sh, 12.0, [168, 112, 255, 220], 2.2);
        // Dashed center split line
        for step in 0..16 {
            let x0 = sx_a + 16.0 + step as f32 * 23.0;
            stroke_line(&mut slide, x0, sy + 100.0, (x0 + 12.0).min(sx_a + sw_a - 16.0), sy + 100.0, [168, 112, 255, 130], 1.8);
        }
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 22.0, (sx_a + sw_a * 0.5, sy + 36.0), "SECTION A  (25%)", [238, 226, 255, 255], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 15.5, (sx_a + sw_a * 0.5, sy + 70.0), "SD+: 200×100   ·   XL: 300×100", [198, 184, 232, 235], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 15.0, (sx_a + sw_a * 0.5, sy + 136.0), "Full 100px  or  Split 2×50px", [220, 212, 245, 240], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 14.0, (sx_a + sw_a * 0.5, sy + 166.0), "Top & Bottom independent slots", [176, 168, 214, 215], TextAnchor::CenterMiddle);

        // Section B (50% = 784px)
        let sx_b = 568.0;
        let sw_b = 784.0;
        fill_rounded_rect(&mut slide, sx_b, sy, sw_b, sh, 12.0, [6, 182, 212, 32]);
        stroke_rounded_rect(&mut slide, sx_b, sy, sw_b, sh, 12.0, [56, 214, 245, 225], 2.2);
        for step in 0..32 {
            let x0 = sx_b + 18.0 + step as f32 * 23.8;
            stroke_line(&mut slide, x0, sy + 100.0, (x0 + 12.0).min(sx_b + sw_b - 18.0), sy + 100.0, [56, 214, 245, 115], 1.8);
        }
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 24.0, (sx_b + sw_b * 0.5, sy + 38.0), "SECTION B  ·  CENTER STAGE  (50%)", [216, 250, 255, 255], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 16.5, (sx_b + sw_b * 0.5, sy + 72.0), "Stream Deck +: 400×100 px    ·    Stream Deck + XL: 600×100 px", [174, 226, 242, 235], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 16.0, (sx_b + sw_b * 0.5, sy + 136.0), "Full-Width Media Player & Visualizer  or  Split 2×50px Dual Widgets", [220, 246, 255, 240], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 14.5, (sx_b + sw_b * 0.5, sy + 166.0), "Dual Rotary Dials: Track Navigation (Left)  +  Volume & Mute HUD (Right)", [164, 214, 232, 220], TextAnchor::CenterMiddle);

        // Section C (25% = 392px) with active split focus highlight on top half
        let sx_c = 1364.0;
        let sw_c = 392.0;
        fill_rounded_rect(&mut slide, sx_c, sy, sw_c, sh, 12.0, [16, 185, 129, 30]);
        stroke_rounded_rect(&mut slide, sx_c, sy, sw_c, sh, 12.0, [52, 211, 153, 215], 2.2);
        // Active focus glow on top half of Section C
        fill_rounded_rect(&mut slide, sx_c + 6.0, sy + 6.0, sw_c - 12.0, 90.0, 9.0, [52, 211, 153, 42]);
        stroke_rounded_rect(&mut slide, sx_c + 6.0, sy + 6.0, sw_c - 12.0, 90.0, 9.0, [86, 245, 186, 245], 2.2);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 22.0, (sx_c + sw_c * 0.5, sy + 36.0), "SECTION C  (25%)", [220, 255, 240, 255], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 13.5, (sx_c + sw_c * 0.5, sy + 70.0), "ACTIVE FOCUS RING  (2× CLICK TOGGLE)", [126, 252, 202, 255], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 15.0, (sx_c + sw_c * 0.5, sy + 136.0), "SD+: 200×100   ·   XL: 300×100", [210, 244, 230, 235], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 14.0, (sx_c + sw_c * 0.5, sy + 166.0), "Tap Top or Bottom directly on glass", [164, 218, 198, 220], TextAnchor::CenterMiddle);

        // Connecting guide lines + 4 dials beneath
        let dial_specs = [
            (360.0, [168, 112, 255, 235], "Dial 1 · Section A", "Turn / Press · 2× Click Focus"),
            (760.0, [56, 214, 245, 235], "Dial 2 · Center Left", "Prev / Next · Play / Pause"),
            (1160.0, [56, 214, 245, 235], "Dial 3 · Center Right", "Volume Adjust · Press Mute"),
            (1560.0, [52, 211, 153, 235], "Dial 4 · Section C", "Turn / Press · 2× Click Focus"),
        ];
        for &(cx, col, l1, l2) in &dial_specs {
            stroke_line(&mut slide, cx, 478.0, cx, 520.0, [col[0], col[1], col[2], 150], 2.0);
            fill_circle(&mut slide, cx, 478.0, 4.5, col);
            draw_rotary_dial(&mut slide, cx, 558.0, 32.0, Some(col));
            draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 17.5, (cx, 616.0), l1, [242, 246, 255, 255], TextAnchor::CenterMiddle);
            draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 14.5, (cx, 646.0), l2, [166, 184, 216, 230], TextAnchor::CenterMiddle);
        }

        // --- Bottom Left Panel: True Transparent Overlay Compositing ---
        fill_rounded_rect(&mut slide, 88.0, 714.0, 858.0, 302.0, 22.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 88.0, 714.0, 858.0, 302.0, 22.0, [255, 255, 255, 26], 1.5);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 24.0, (122.0, 756.0), "True Transparent RGBA Compositing", [255, 255, 255, 255], TextAnchor::LeftMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 16.0, (122.0, 790.0), "Ballista static PNG & animated GIF wallpapers shine directly underneath", [168, 186, 218, 230], TextAnchor::LeftMiddle);

        // Build half-transparent-checkerboard / half-aurora-wallpaper comparison strip
        if let Some(p) = mpris.bus_players.first_mut() {
            p.state.artist = "M83 · Spotify".to_string();
            p.state.title = "Midnight City".to_string();
            p.state.art_url = "https://demo.touchpulse/art1".to_string();
            p.state.position_sec = 142.0;
            p.state.length_sec = 244.0;
        }
        let (mut def_cfg, _) = DashboardConfig::from_raw(HashMap::new());
        def_cfg.raw.insert("sec_b_full_media_color_mode_idx".into(), serde_json::json!(2));
        def_cfg.raw.insert("sec_b_full_media_grad_start".into(), serde_json::json!("#00E5FFFF"));
        def_cfg.raw.insert("sec_b_full_media_grad_mid".into(), serde_json::json!("#9146FFFF"));
        def_cfg.raw.insert("sec_b_full_media_grad_end".into(), serde_json::json!("#FF4DC4FF"));
        let mut ctx_t = RenderContext {
            cfg: &def_cfg,
            accent: [145, 70, 255, 255],
            now,
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: false,
            current_vol_pct: 68,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let raw_strip = render_dashboard(800, 100, &mut ctx_t, &GlowOverlayState::default());
        let raw_rgba = pixmap_to_straight_rgba(&raw_strip);
        let mut split_comp = RgbaImage::new(800, 100);
        for y in 0..100u32 {
            let ty = y as f32 / 100.0;
            for x in 0..800u32 {
                let tx = x as f32 / 800.0;
                let (br, bg, bb) = if x < 400 {
                    // Subtle dark alpha checkerboard
                    let cell = ((x / 10) + (y / 10)) % 2;
                    if cell == 0 { (24u8, 28u8, 42u8) } else { (38u8, 44u8, 64u8) }
                } else {
                    sample_wallpaper_rgb(WallpaperPreset::AuroraPurpleTeal, tx, ty)
                };
                let idx = ((y * 800 + x) * 4) as usize;
                let a = raw_rgba[idx + 3] as f32 / 255.0;
                let inv = 1.0 - a;
                let r = (raw_rgba[idx] as f32 * a + br as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let g = (raw_rgba[idx + 1] as f32 * a + bg as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let b = (raw_rgba[idx + 2] as f32 * a + bb as f32 * inv).round().clamp(0.0, 255.0) as u8;
                split_comp.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let mut split_scaled = image::imageops::resize(&split_comp, 784, 98, FilterType::Lanczos3);
        apply_rounded_corners(&mut split_scaled, 10.0);
        draw_bezel_frame(&mut slide, 118.0, 826.0, 798.0, 112.0, 14.0, [145, 70, 255, 110]);
        blit_straight_rgba(&mut slide, &split_scaled, 125, 833);
        // Glowing vertical split handle in center of mini demo
        stroke_line(&mut slide, 517.0, 826.0, 517.0, 938.0, [255, 255, 255, 225], 2.5);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 14.0, (320.0, 974.0), "PURE TRANSPARENT RGBA OVERLAY", [176, 192, 224, 225], TextAnchor::CenterMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 14.0, (714.0, 974.0), "+ LIVE BALLISTA WALLPAPER", [136, 224, 255, 240], TextAnchor::CenterMiddle);

        // --- Bottom Right Panel: Zero-Overhead Native Rust Engine ---
        fill_rounded_rect(&mut slide, 974.0, 714.0, 858.0, 302.0, 22.0, [16, 19, 32, 232]);
        stroke_rounded_rect(&mut slide, 974.0, 714.0, 858.0, 302.0, 22.0, [255, 255, 255, 26], 1.5);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 24.0, (1008.0, 756.0), "Zero-Overhead Native Rust Engine", [255, 255, 255, 255], TextAnchor::LeftMiddle);
        draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 16.0, (1008.0, 790.0), "Compiled binary for Ballista v0.1.18+ with zero Python bridge overhead", [168, 186, 218, 230], TextAnchor::LeftMiddle);

        let specs = [
            ([145, 70, 255, 255], "Direct SetFrame RGBA", "Zero disk writes · Dirty-rect streaming"),
            ([0, 210, 255, 255], "Direct Glass Tap", "Tap any section or split half directly"),
            ([245, 168, 42, 255], "18 / 30 FPS Toggle", "Live refresh rate in Plugin Settings"),
            ([52, 211, 153, 255], "0% Sleep CPU Usage", "Auto-pauses on hardware device_sleep"),
        ];
        for (i, &(col, h, sub)) in specs.iter().enumerate() {
            let col_idx = (i % 2) as f32;
            let row_idx = (i / 2) as f32;
            let tx = 1008.0 + col_idx * 404.0;
            let ty = 824.0 + row_idx * 88.0;
            fill_rounded_rect(&mut slide, tx, ty, 386.0, 74.0, 12.0, [24, 28, 44, 240]);
            stroke_rounded_rect(&mut slide, tx, ty, 386.0, 74.0, 12.0, [255, 255, 255, 22], 1.2);
            fill_circle(&mut slide, tx + 20.0, ty + 25.0, 5.0, col);
            draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans Bold", 16.5, (tx + 36.0, ty + 25.0), h, [246, 249, 255, 255], TextAnchor::LeftMiddle);
            draw_text_simple(&mut slide, &mut fonts, "DejaVu Sans", 13.5, (tx + 20.0, ty + 52.0), sub, [164, 182, 214, 230], TextAnchor::LeftMiddle);
        }

        let path = out_dir.join("03-sections-and-controls.png");
        let _ = slide.save_png(&path);
        eprintln!("Generated {}", path.display());
    }
}
