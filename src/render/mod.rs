pub mod draw;
pub mod fonts;
pub mod showcase;
pub mod widgets;

use crate::config::{Rect, SectionId, SlotKey, SubSlot};
use crate::render::draw::{draw_section_separators, draw_slot_glow};
use crate::render::widgets::{render_slot_widget, RenderContext};
use tiny_skia::Pixmap;

#[derive(Debug, Default, Clone)]
pub struct GlowOverlayState {
    pub focus_rects: Vec<Rect>,
    pub inspector_rect: Option<Rect>,
}

/// Renders the entire panoramic TouchPulse dashboard onto a **100% transparent `(0,0,0,0)`**
/// RGBA `Pixmap` so Ballista composites static or animated Touch Strip wallpapers underneath.
pub fn render_dashboard(
    strip_w: u32,
    strip_h: u32,
    ctx: &mut RenderContext<'_>,
    glows: &GlowOverlayState,
) -> Pixmap {
    let w = strip_w.max(200);
    let h = strip_h.max(50);
    // Pixmap::new initializes every pixel to pure transparent (0, 0, 0, 0)
    let mut pm = Pixmap::new(w, h).expect("valid strip pixmap dimensions");

    for sec in SectionId::ALL {
        if !ctx.cfg.section_is_split(sec) {
            let slot = SlotKey::new(sec, SubSlot::Full);
            let widget = ctx.cfg.slot_widget(slot);
            let rect = slot.bounds(w, h);
            render_slot_widget(&mut pm, ctx, slot, widget, rect);
        } else {
            let top = SlotKey::new(sec, SubSlot::Top);
            let bot = SlotKey::new(sec, SubSlot::Bot);
            render_slot_widget(&mut pm, ctx, top, ctx.cfg.slot_widget(top), top.bounds(w, h));
            render_slot_widget(&mut pm, ctx, bot, ctx.cfg.slot_widget(bot), bot.bounds(w, h));
        }
    }

    if ctx.cfg.show_section_separators() {
        draw_section_separators(&mut pm, w, h, ctx.accent);
    }

    for &rect in &glows.focus_rects {
        draw_slot_glow(&mut pm, rect, ctx.accent);
    }

    if let Some(rect) = glows.inspector_rect {
        draw_slot_glow(&mut pm, rect, ctx.accent);
    }

    pm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DashboardConfig;
    use crate::data::mpris::{MprisStore, VisualizerEngine};
    use crate::data::sysmon::SystemTelemetry;
    use crate::data::weather::WeatherCache;
    use crate::render::draw::{pixmap_to_straight_rgba, AssetImageCache};
    use crate::render::fonts::FontStore;
    use chrono::Local;
    use std::collections::HashMap;
    use std::path::Path;

    #[test]
    fn rendered_dashboard_preserves_transparent_background_pixels() {
        let (cfg, _) = DashboardConfig::from_raw(HashMap::new());
        let mut sysmon = SystemTelemetry::new();
        let weather = WeatherCache::default();
        let mpris = MprisStore::new();
        let vis = VisualizerEngine::new();
        let mut fonts = FontStore::new();
        let mut assets = AssetImageCache::new(Path::new("."));

        let mut ctx = RenderContext {
            cfg: &cfg,
            accent: [145, 70, 255, 255],
            now: Local::now(),
            sysmon: &mut sysmon,
            weather: &weather,
            mpris: &mpris,
            vis: &vis,
            vol_hud_active: false,
            current_vol_pct: 50,
            current_is_muted: false,
            fonts: &mut fonts,
            assets: &mut assets,
        };
        let pm = render_dashboard(800, 100, &mut ctx, &GlowOverlayState::default());
        let rgba = pixmap_to_straight_rgba(&pm);
        // Corner pixels (0,0) and (799, 99) must be strictly transparent (alpha == 0)
        assert_eq!(rgba[3], 0, "top-left corner must be transparent");
        let last_a = rgba[((99 * 800 + 799) * 4) + 3];
        assert_eq!(last_a, 0, "bottom-right corner must be transparent");
        // Verify majority of strip background remains transparent for Ballista wallpaper visibility
        let transparent_px = rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert!(
            transparent_px > (800 * 100) / 2,
            "expected >50% transparent pixels, got {transparent_px}"
        );
    }
}
