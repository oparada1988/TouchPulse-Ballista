use crate::config::{
    DashboardConfig, Rect, SlotKey, WidgetKind, DATE_FORMAT_OPTIONS, WORLDCLOCK_CITIES,
};
use crate::data::mpris::{MediaTrackState, MprisStore, VisualizerEngine};
use crate::data::sysmon::SystemTelemetry;
use crate::data::weather::{weather_condition_text, weather_icon_filename, WeatherCache};
use crate::render::draw::{
    blit_straight_rgba, draw_history_graph, draw_volume_meter_bar, fill_circle, fill_polygon,
    fill_rect, fill_rounded_rect, interpolate_gradient_3, parse_hex_rgba, stroke_circle,
    stroke_line, stroke_polyline, stroke_rounded_rect, AssetImageCache,
};
use crate::render::fonts::{
    draw_marquee_text, draw_styled_text, fit_font_size_to_width, measure_text_height,
    measure_text_width, FontStore, TextAnchor, TextStyle,
};
use chrono::{DateTime, Datelike, Local, Offset, Timelike, Utc};
use chrono_tz::Tz;
use tiny_skia::Pixmap;

pub struct RenderContext<'a> {
    pub cfg: &'a DashboardConfig,
    pub accent: [u8; 4],
    pub now: DateTime<Local>,
    pub sysmon: &'a mut SystemTelemetry,
    pub weather: &'a WeatherCache,
    pub mpris: &'a MprisStore,
    pub vis: &'a VisualizerEngine,
    pub vol_hud_active: bool,
    pub current_vol_pct: u32,
    pub current_is_muted: bool,
    pub fonts: &'a mut FontStore,
    pub assets: &'a mut AssetImageCache,
}

fn slot_text_style(
    cfg: &DashboardConfig,
    sk: &str,
    prefix: &str,
    default_fill: &str,
) -> TextStyle {
    TextStyle {
        fill_enabled: cfg.get_bool(sk, &format!("{prefix}_fill_enabled"), true),
        fill_color: parse_hex_rgba(
            &cfg.get_str(sk, &format!("{prefix}_font_color"), default_fill),
            [255, 255, 255, 255],
        ),
        outline_enabled: cfg.get_bool(sk, &format!("{prefix}_outline_enabled"), false),
        outline_color: parse_hex_rgba(
            &cfg.get_str(sk, &format!("{prefix}_outline_color"), "#000000FF"),
            [0, 0, 0, 255],
        ),
        outline_size: cfg.get_usize(sk, &format!("{prefix}_outline_size"), 2) as u32,
    }
}

pub fn render_slot_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    slot: SlotKey,
    widget: WidgetKind,
    rect: Rect,
) {
    let sk = slot.key_str();
    let is_full = slot.sub.is_full();
    let align_center = slot.section.align_center();

    match widget {
        WidgetKind::Blank => {}
        WidgetKind::Cpu => draw_cpu_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Ram => draw_ram_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Disk => draw_disk_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Network => draw_net_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Date => draw_date_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Time => draw_time_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::StackedDateTime => draw_stacked_date_time(pm, ctx, rect, &sk, align_center),
        WidgetKind::Weather => draw_weather_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::WorldClock => draw_worldclock_widget(pm, ctx, rect, &sk, is_full, align_center),
        WidgetKind::Media => draw_media_widget(pm, ctx, rect, &sk, is_full),
    }
}

fn format_clock_time(hour: u32, minute: u32, second: u32, use_24h: bool, show_sec: bool) -> String {
    if use_24h {
        if show_sec {
            format!("{hour:02}:{minute:02}:{second:02}")
        } else {
            format!("{hour:02}:{minute:02}")
        }
    } else {
        let (is_pm, h12) = match hour {
            0 => (false, 12),
            1..=11 => (false, hour),
            12 => (true, 12),
            _ => (true, hour - 12),
        };
        let suffix = if is_pm { "PM" } else { "AM" };
        if show_sec {
            format!("{h12}:{minute:02}:{second:02} {suffix}")
        } else {
            format!("{h12}:{minute:02} {suffix}")
        }
    }
}

fn draw_cpu_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let mode = ctx.cfg.get_usize(sk, "cpu_mode_idx", 0);
    let icon_h = (bh * 0.65).round() as u32;
    let icon = ctx.assets.load_icon_by_height("cpu_icon.png", icon_h);
    let latest_cpu = ctx.sysmon.latest_cpu().round() as i32;

    if mode == 2 {
        let graph_box = layout_icon_and_graph(pm, rect, icon.as_ref(), align_center);
        draw_history_graph(pm, graph_box, &ctx.sysmon.cpu_history, 100.0, [0, 200, 255, 255]);
        return;
    }

    let main_sz = if is_full { 20.0 } else { 13.0 };
    let sub_sz = if is_full { 14.0 } else { 11.0 };
    let (font_main_opt, _) = ctx.fonts.resolve("DejaVu Sans Bold", main_sz, 1.0);
    let Some(font_main) = font_main_opt else {
        return;
    };

    if mode == 1 {
        let top_str = format!("CPU {latest_cpu}%");
        let bot_str = format!("{} Procs", ctx.sysmon.process_count);
        draw_icon_two_lines(
            pm,
            rect,
            icon.as_ref(),
            &font_main,
            main_sz,
            sub_sz,
            &top_str,
            &bot_str,
            TextStyle::solid_white(),
            align_center,
        );
    } else {
        let main_str = format!("CPU {latest_cpu}%");
        draw_icon_single_line(
            pm,
            rect,
            icon.as_ref(),
            &font_main,
            main_sz,
            &main_str,
            TextStyle::solid_white(),
            align_center,
            bw,
        );
    }
}

fn draw_ram_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let mode = ctx.cfg.get_usize(sk, "ram_mode_idx", 0);
    let icon_h = (bh * 0.65).round() as u32;
    let icon = ctx.assets.load_icon_by_height("ram_icon.png", icon_h);

    if mode == 2 {
        let graph_box = layout_icon_and_graph(pm, rect, icon.as_ref(), align_center);
        draw_history_graph(pm, graph_box, &ctx.sysmon.ram_history, 100.0, [255, 170, 0, 255]);
        return;
    }

    let main_sz = if is_full { 20.0 } else { 13.0 };
    let (font_opt, _) = ctx.fonts.resolve("DejaVu Sans Bold", main_sz, 1.0);
    let Some(font) = font_opt else {
        return;
    };

    let text = if mode == 1 {
        format!("{:.1}/{:.1} GB", ctx.sysmon.ram_used_gb, ctx.sysmon.ram_total_gb)
    } else {
        format!("RAM {}%", ctx.sysmon.latest_ram().round() as i32)
    };
    draw_icon_single_line(
        pm,
        rect,
        icon.as_ref(),
        &font,
        main_sz,
        &text,
        TextStyle::solid_white(),
        align_center,
        bw,
    );
}

fn draw_net_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bh = rect.height() as f32;
    let mode = ctx.cfg.get_usize(sk, "net_mode_idx", 0);
    let unit = ctx.cfg.get_usize(sk, "net_unit_idx", 0);
    let icon_h = (bh * 0.65).round() as u32;
    let icon = ctx.assets.load_icon_by_height("net_icon.png", icon_h);

    if mode == 1 {
        let graph_box = layout_icon_and_graph(pm, rect, icon.as_ref(), align_center);
        let max_r = ctx
            .sysmon
            .net_history
            .iter()
            .copied()
            .fold(50.0f32, f32::max);
        draw_history_graph(pm, graph_box, &ctx.sysmon.net_history, max_r, [100, 255, 100, 255]);
        return;
    }

    let (rx_str, tx_str) = if unit == 1 {
        let rx_b = ctx.sysmon.net_rx_bps * 8.0;
        let tx_b = ctx.sysmon.net_tx_bps * 8.0;
        let r = if rx_b < 1_000_000.0 {
            format!("↓ {:.1} Kbps", rx_b / 1000.0)
        } else {
            format!("↓ {:.1} Mbps", rx_b / 1_000_000.0)
        };
        let t = if tx_b < 1_000_000.0 {
            format!("↑ {:.1} Kbps", tx_b / 1000.0)
        } else {
            format!("↑ {:.1} Mbps", tx_b / 1_000_000.0)
        };
        (r, t)
    } else {
        let r = if ctx.sysmon.net_rx_bps < 1_048_576.0 {
            format!("↓ {:.1} KB/s", ctx.sysmon.net_rx_bps / 1024.0)
        } else {
            format!("↓ {:.1} MB/s", ctx.sysmon.net_rx_bps / 1_048_576.0)
        };
        let t = if ctx.sysmon.net_tx_bps < 1_048_576.0 {
            format!("↑ {:.1} KB/s", ctx.sysmon.net_tx_bps / 1024.0)
        } else {
            format!("↑ {:.1} MB/s", ctx.sysmon.net_tx_bps / 1_048_576.0)
        };
        (r, t)
    };

    let main_sz = if is_full { 19.0 } else { 13.0 };
    let sub_sz = if is_full { 15.0 } else { 11.0 };
    let (font_opt, _) = ctx.fonts.resolve("DejaVu Sans Bold", main_sz, 1.0);
    let Some(font) = font_opt else {
        return;
    };

    draw_icon_two_lines(
        pm,
        rect,
        icon.as_ref(),
        &font,
        main_sz,
        sub_sz,
        &rx_str,
        &tx_str,
        TextStyle::solid_white(),
        align_center,
    );
}

fn draw_disk_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let mode = ctx.cfg.get_usize(sk, "disk_mode_idx", 0);
    let mount_path = ctx.cfg.get_str(sk, "disk_mount_path", "/");
    let disp_name = ctx.sysmon.disk_display_name(&mount_path);
    let stats = ctx.sysmon.disk_usage(&mount_path);

    let icon_h = (bh * 0.65).round() as u32;
    let icon = ctx.assets.load_icon_by_height("disk_icon.png", icon_h);

    let total_gb = stats.used_gb + stats.free_gb;
    let (used_str, total_str) = if total_gb >= 1000.0 {
        let u = if stats.used_gb >= 1000.0 {
            format!("{:.1}TB", stats.used_gb / 1024.0)
        } else {
            format!("{:.0}GB", stats.used_gb)
        };
        (u, format!("{:.1}TB", total_gb / 1024.0))
    } else {
        (format!("{:.0}GB", stats.used_gb), format!("{:.0}GB", total_gb))
    };

    let margin_x = (bw * 0.08).round();
    let content_x = if let Some(ref ic) = icon {
        let ix = rect.x_min as i32 + margin_x as i32;
        let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
        blit_straight_rgba(pm, ic, ix, iy);
        rect.x_min as f32 + margin_x + ic.width() as f32 + margin_x * 0.8
    } else {
        rect.x_min as f32 + margin_x
    };
    let max_avail_w = ((rect.x_max as f32 - margin_x) - content_x).max(20.0);

    let main_sz = if is_full { 19.0 } else { 13.0 };
    let sub_sz = if is_full { 14.0 } else { 11.0 };
    let (font_opt, _) = ctx.fonts.resolve("DejaVu Sans Bold", main_sz, 1.0);
    let Some(font) = font_opt else {
        return;
    };

    let anchor = if align_center {
        TextAnchor::CenterMiddle
    } else {
        TextAnchor::LeftMiddle
    };
    let text_x = if align_center {
        content_x + max_avail_w * 0.5
    } else {
        content_x
    };

    if mode == 2 {
        let ar = ctx.accent[0];
        let ag = ctx.accent[1];
        let ab = ctx.accent[2];
        let gx_min = content_x;
        let gx_max = rect.x_max as f32 - margin_x;
        let gw = (gx_max - gx_min).max(12.0);

        if is_full {
            let top_str = disp_name;
            let sub_str = format!("{used_str} / {total_str} ({}%)", stats.pct.round() as i32);
            let f_top = fit_font_size_to_width(&font, &top_str, main_sz, max_avail_w, 9.0);
            let f_sub = fit_font_size_to_width(&font, &sub_str, sub_sz, max_avail_w, 8.0);
            let th = measure_text_height(&font, f_top);
            let sh = measure_text_height(&font, f_sub);
            let bar_h = (bh * 0.16).max(6.0);
            let sp = (bh * 0.04).max(2.0);
            let total_h = th + sp + sh + sp + bar_h;
            let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
            draw_styled_text(pm, &font, (text_x, start_y + th * 0.5), &top_str, f_top, TextStyle::solid_white(), anchor);
            draw_styled_text(pm, &font, (text_x, start_y + th + sp + sh * 0.5), &sub_str, f_sub, TextStyle::solid_white(), anchor);
            let bar_y = start_y + th + sp + sh + sp;
            fill_rounded_rect(pm, gx_min, bar_y, gw, bar_h, 2.0, [255, 255, 255, 32]);
            stroke_rounded_rect(pm, gx_min, bar_y, gw, bar_h, 2.0, [ar, ag, ab, 95], 1.0);
            let fw = gw * (stats.pct as f32 / 100.0).clamp(0.0, 1.0);
            if fw > 1.0 {
                fill_rounded_rect(pm, gx_min, bar_y, fw, bar_h, 2.0, [ar, ag, ab, 225]);
            }
        } else {
            let top_str = format!("{disp_name} • {used_str}/{total_str}");
            let f_top = fit_font_size_to_width(&font, &top_str, sub_sz, max_avail_w, 8.0);
            let th = measure_text_height(&font, f_top);
            let bar_h = (bh * 0.16).max(5.0);
            let sp = (bh * 0.06).max(2.0);
            let total_h = th + sp + bar_h;
            let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
            draw_styled_text(pm, &font, (text_x, start_y + th * 0.5), &top_str, f_top, TextStyle::solid_white(), anchor);
            let bar_y = start_y + th + sp;
            fill_rounded_rect(pm, gx_min, bar_y, gw, bar_h, 2.0, [255, 255, 255, 32]);
            stroke_rounded_rect(pm, gx_min, bar_y, gw, bar_h, 2.0, [ar, ag, ab, 95], 1.0);
            let fw = gw * (stats.pct as f32 / 100.0).clamp(0.0, 1.0);
            if fw > 1.0 {
                fill_rounded_rect(pm, gx_min, bar_y, fw, bar_h, 2.0, [ar, ag, ab, 225]);
            }
        }
    } else {
        let bot_str = if mode == 1 {
            format!("{used_str} / {total_str} ({}%)", stats.pct.round() as i32)
        } else {
            format!("{}% Used", stats.pct.round() as i32)
        };
        let f_top = fit_font_size_to_width(&font, &disp_name, main_sz, max_avail_w, 9.0);
        let f_bot = fit_font_size_to_width(&font, &bot_str, sub_sz, max_avail_w, 8.0);
        let th = measure_text_height(&font, f_top);
        let sh = measure_text_height(&font, f_bot);
        let sp = (bh * 0.04).max(1.0);
        let total_h = th + sp + sh;
        let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
        let cx = if mode == 0 {
            content_x + max_avail_w * 0.5
        } else {
            text_x
        };
        let eff_anchor = if mode == 0 {
            TextAnchor::CenterMiddle
        } else {
            anchor
        };
        draw_styled_text(pm, &font, (cx, start_y + th * 0.5), &disp_name, f_top, TextStyle::solid_white(), eff_anchor);
        draw_styled_text(pm, &font, (cx, start_y + th + sp + sh * 0.5), &bot_str, f_bot, TextStyle::solid_white(), eff_anchor);
    }
}

fn draw_date_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let ar = ctx.accent[0];
    let ag = ctx.accent[1];
    let ab = ctx.accent[2];

    // 1. Left accent calendar tile with inset dark day plate
    let badge_sz = (bh * 0.70).round();
    let margin_x = (bw * 0.06).round();
    let cal_x = rect.x_min as f32 + margin_x;
    let cal_y = rect.y_min as f32 + (bh - badge_sz) * 0.5;
    let banner_h = (badge_sz * 0.28).max(6.0);
    let inner_pad = (badge_sz * 0.06).max(2.0);

    fill_rounded_rect(pm, cal_x, cal_y, badge_sz, badge_sz, 4.0, [ar, ag, ab, 240]);
    stroke_rounded_rect(pm, cal_x, cal_y, badge_sz, badge_sz, 4.0, [ar, ag, ab, 255], 1.0);
    let inner_top = cal_y + banner_h;
    let inner_h = (badge_sz - banner_h - inner_pad).max(6.0);
    fill_rounded_rect(
        pm,
        cal_x + inner_pad,
        inner_top,
        badge_sz - inner_pad * 2.0,
        inner_h,
        3.0,
        [24, 26, 38, 255],
    );

    let day_str = ctx.now.day().to_string();
    let day_px = (badge_sz * 0.45).max(8.0);
    if let (Some(day_font), px) = ctx.fonts.resolve("DejaVu Sans Bold", day_px, 1.0) {
        draw_styled_text(
            pm,
            &day_font,
            (cal_x + badge_sz * 0.5, inner_top + inner_h * 0.5),
            &day_str,
            px,
            TextStyle::solid_white(),
            TextAnchor::CenterMiddle,
        );
    }

    // 2. Right weekday + formatted date column
    let left_text_x = cal_x + badge_sz + (bw * 0.04).round();
    let avail_w = ((rect.x_max as f32 - margin_x) - left_text_x).max(20.0);

    let weekday_str = ctx.now.format("%A").to_string();
    let fmt_idx = ctx
        .cfg
        .get_usize(sk, "date_format_idx", 0)
        .min(DATE_FORMAT_OPTIONS.len() - 1);
    let date_str = ctx.now.format(DATE_FORMAT_OPTIONS[fmt_idx].0).to_string();

    let def_font = if is_full {
        "DejaVu Sans Bold 20"
    } else {
        "DejaVu Sans Bold 14"
    };
    let font_str = ctx.cfg.get_str(sk, "date_font_str", def_font);
    let (fw_opt, fw_px) = ctx
        .fonts
        .resolve(&font_str, if is_full { 24.0 } else { 15.0 }, if is_full { 1.1 } else { 1.0 });
    let (fd_opt, fd_px) = ctx
        .fonts
        .resolve(&font_str, if is_full { 18.0 } else { 11.0 }, if is_full { 0.8 } else { 0.75 });
    let (Some(fw), Some(fd)) = (fw_opt, fd_opt) else {
        return;
    };

    let sz_top = fit_font_size_to_width(&fw, &weekday_str, fw_px, avail_w, 9.0);
    let sz_bot = fit_font_size_to_width(&fd, &date_str, fd_px, avail_w, 8.0);
    let th = measure_text_height(&fw, sz_top);
    let bh_t = measure_text_height(&fd, sz_bot);
    let sp = (bh * 0.04).max(1.0);
    let total_h = th + sp + bh_t;
    let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
    let style = slot_text_style(ctx.cfg, sk, "date", "#FFFFFFFF");

    let (tx, anchor) = if align_center {
        (left_text_x + avail_w * 0.5, TextAnchor::CenterMiddle)
    } else {
        (left_text_x, TextAnchor::LeftMiddle)
    };
    draw_styled_text(pm, &fw, (tx, start_y + th * 0.5), &weekday_str, sz_top, style, anchor);
    draw_styled_text(pm, &fd, (tx, start_y + th + sp + bh_t * 0.5), &date_str, sz_bot, style, anchor);
}

fn draw_stacked_date_time(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;

    let fmt_idx = ctx
        .cfg
        .get_usize(sk, "date_format_idx", 0)
        .min(DATE_FORMAT_OPTIONS.len() - 1);
    let date_str = ctx.now.format(DATE_FORMAT_OPTIONS[fmt_idx].0).to_string();
    let d_font_str = ctx.cfg.get_str(sk, "date_font_str", "DejaVu Sans Bold 25");
    let d_style = slot_text_style(ctx.cfg, sk, "date", "#AAC8E6FF");

    let use_24h = ctx.cfg.get_bool(sk, "use_24h", false);
    let show_sec = ctx.cfg.get_bool(sk, "show_seconds", false);
    let time_str = format_clock_time(
        ctx.now.hour(),
        ctx.now.minute(),
        ctx.now.second(),
        use_24h,
        show_sec,
    );
    let t_font_str = ctx.cfg.get_str(sk, "time_font_str", "DejaVu Sans Bold 45");
    let t_style = slot_text_style(ctx.cfg, sk, "time", "#FFFFFFFF");

    let (fd_opt, fd_px) = ctx.fonts.resolve(&d_font_str, 25.0, 1.0);
    let (ft_opt, ft_px) = ctx.fonts.resolve(&t_font_str, 45.0, 1.0);
    let (Some(fd), Some(ft)) = (fd_opt, ft_opt) else {
        return;
    };

    let avail_w = (bw * 0.88).max(20.0);
    let sz_d = fit_font_size_to_width(&fd, &date_str, fd_px, avail_w, 9.0);
    let sz_t = fit_font_size_to_width(&ft, &time_str, ft_px, avail_w, 10.0);
    let dh = measure_text_height(&fd, sz_d);
    let th = measure_text_height(&ft, sz_t);
    let sp = (bh * 0.04).max(2.0);
    let total_h = dh + sp + th;
    let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;

    let (cx, anchor) = if align_center {
        (rect.x_min as f32 + bw * 0.5, TextAnchor::CenterMiddle)
    } else {
        (rect.x_min as f32 + bw * 0.08, TextAnchor::LeftMiddle)
    };
    draw_styled_text(pm, &fd, (cx, start_y + dh * 0.5), &date_str, sz_d, d_style, anchor);
    draw_styled_text(pm, &ft, (cx, start_y + dh + sp + th * 0.5), &time_str, sz_t, t_style, anchor);
}

fn draw_time_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;

    let use_24h = ctx.cfg.get_bool(sk, "use_24h", false);
    let show_sec = ctx.cfg.get_bool(sk, "show_seconds", false);
    let time_str = format_clock_time(
        ctx.now.hour(),
        ctx.now.minute(),
        ctx.now.second(),
        use_24h,
        show_sec,
    );

    let (default_font, default_sz) = if is_full {
        ("DejaVu Sans Bold 45", 45.0)
    } else if show_sec {
        ("DejaVu Sans Bold 27", 27.0)
    } else {
        ("DejaVu Sans Bold 36", 36.0)
    };
    let mut font_str = ctx.cfg.get_str(sk, "time_font_str", default_font);
    if !is_full && show_sec && font_str == "DejaVu Sans Bold 36" {
        font_str = "DejaVu Sans Bold 27".to_string();
    } else if !is_full && !show_sec && font_str == "DejaVu Sans Bold 27" {
        font_str = "DejaVu Sans Bold 36".to_string();
    }

    let (font_opt, px) = ctx.fonts.resolve(&font_str, default_sz, 1.0);
    let Some(font) = font_opt else {
        return;
    };
    let avail_w = (bw * 0.88).max(20.0);
    let fit_px = fit_font_size_to_width(&font, &time_str, px, avail_w, 10.0);
    let style = slot_text_style(ctx.cfg, sk, "time", "#FFFFFFFF");

    let (cx, anchor) = if align_center {
        (rect.x_min as f32 + bw * 0.5, TextAnchor::CenterMiddle)
    } else {
        (rect.x_min as f32 + bw * 0.08, TextAnchor::LeftMiddle)
    };
    draw_styled_text(pm, &font, (cx, rect.y_min as f32 + bh * 0.5), &time_str, fit_px, style, anchor);
}

fn draw_weather_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;

    let lat = ctx.cfg.get_str(sk, "weather_lat", "25.7617");
    let lon = ctx.cfg.get_str(sk, "weather_lon", "-80.1918");
    let loc_default = ctx.cfg.get_str(sk, "weather_location_name", "Miami");
    let unit_idx = ctx.cfg.get_usize(sk, "weather_unit_idx", 0).min(1);

    let (temp_str, wmo_code, is_day, loc_str) =
        if let Some(d) = ctx.weather.get(&lat, &lon, unit_idx) {
            (
                d.temp_str.clone(),
                d.wmo_code,
                d.is_day,
                if d.location.is_empty() {
                    loc_default
                } else {
                    d.location.clone()
                },
            )
        } else {
            ("--°".to_string(), 0, 1, loc_default)
        };

    let icon_rel = format!("weather-icons/{}", weather_icon_filename(wmo_code, is_day));
    let target_icon_h = (bh * 0.74).round() as u32;
    let icon = ctx.assets.load_icon_by_height(&icon_rel, target_icon_h);

    let margin_x = (bw * 0.06).round();
    let left_text_x = if let Some(ref ic) = icon {
        let ix = rect.x_min as i32 + margin_x as i32;
        let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
        blit_straight_rgba(pm, ic, ix, iy);
        rect.x_min as f32 + margin_x + ic.width() as f32 + (bw * 0.04).round()
    } else {
        rect.x_min as f32 + margin_x
    };
    let avail_w = ((rect.x_max as f32 - margin_x) - left_text_x).max(20.0);

    let top_str = if loc_str.is_empty() {
        temp_str
    } else {
        format!("{temp_str} • {loc_str}")
    };
    let bot_str = weather_condition_text(wmo_code).to_string();

    let w_font_str = ctx.cfg.get_str(sk, "weather_font_str", "DejaVu Sans Bold 22");
    let (ft_opt, ft_px) = ctx
        .fonts
        .resolve(&w_font_str, 22.0, if is_full { 1.4 } else { 1.0 });
    let (fb_opt, fb_px) = ctx
        .fonts
        .resolve(&w_font_str, 22.0, if is_full { 1.0 } else { 0.75 });
    let (Some(ft), Some(fb)) = (ft_opt, fb_opt) else {
        return;
    };

    let sz_top = fit_font_size_to_width(&ft, &top_str, ft_px, avail_w, 9.0);
    let sz_bot = fit_font_size_to_width(&fb, &bot_str, fb_px, avail_w, 8.0);
    let th = measure_text_height(&ft, sz_top);
    let bh_t = measure_text_height(&fb, sz_bot);
    let sp = (bh * 0.04).max(1.0);
    let total_h = th + sp + bh_t;
    let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
    let style = slot_text_style(ctx.cfg, sk, "weather", "#FFFFFFFF");

    let (tx, anchor) = if align_center {
        (left_text_x + avail_w * 0.5, TextAnchor::CenterMiddle)
    } else {
        (left_text_x, TextAnchor::LeftMiddle)
    };
    draw_styled_text(pm, &ft, (tx, start_y + th * 0.5), &top_str, sz_top, style, anchor);
    draw_styled_text(pm, &fb, (tx, start_y + th + sp + bh_t * 0.5), &bot_str, sz_bot, style, anchor);
}

fn draw_worldclock_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;

    let city_idx = ctx
        .cfg
        .get_usize(sk, "worldclock_city_idx", 0)
        .min(WORLDCLOCK_CITIES.len() - 1);
    let clock_view = ctx.cfg.worldclock_view(sk);
    let custom_label = ctx.cfg.worldclock_custom_label(sk);
    let custom_tz = ctx.cfg.worldclock_custom_tz(sk);
    let show_sec = ctx.cfg.get_bool(sk, "worldclock_show_seconds", false);
    let show_offset = ctx.cfg.get_bool(sk, "worldclock_show_offset", true);
    let use_24h = ctx.cfg.get_bool(sk, "use_24h", false);

    let (_, tz_preset, default_short) = WORLDCLOCK_CITIES[city_idx];
    let (tz_str, default_label) = if tz_preset == "custom" {
        let t = if custom_tz.trim().is_empty() {
            "UTC".to_string()
        } else {
            custom_tz.trim().to_string()
        };
        let lbl = t
            .rsplit('/')
            .next()
            .unwrap_or("Custom")
            .replace('_', " ");
        (t, lbl)
    } else {
        (tz_preset.to_string(), default_short.to_string())
    };
    let disp_city = if custom_label.trim().is_empty() {
        default_label
    } else {
        custom_label.trim().to_string()
    };

    let tz: Tz = tz_str.parse().unwrap_or(chrono_tz::UTC);
    let city_now = Utc::now().with_timezone(&tz);
    let time_str = format_clock_time(
        city_now.hour(),
        city_now.minute(),
        city_now.second(),
        use_24h,
        show_sec,
    );

    let offset_str = if show_offset {
        let city_off = city_now.offset().fix().local_minus_utc();
        let local_off = ctx.now.offset().fix().local_minus_utc();
        let diff_h = (city_off - local_off) as f64 / 3600.0;
        let diff_fmt = if diff_h.abs() < 0.01 {
            "Same time".to_string()
        } else if (diff_h - diff_h.round()).abs() < 0.01 {
            format!("{:+}h", diff_h.round() as i32)
        } else {
            format!("{diff_h:+.1}h")
        };
        let c_date = city_now.date_naive();
        let l_date = ctx.now.date_naive();
        if c_date > l_date {
            format!("Tomorrow ({diff_fmt})")
        } else if c_date < l_date {
            format!("Yesterday ({diff_fmt})")
        } else {
            diff_fmt
        }
    } else {
        String::new()
    };

    let wc_font_str = ctx.cfg.get_str(sk, "worldclock_font_str", "DejaVu Sans Bold 22");
    let (fc_opt, fc_px) = ctx
        .fonts
        .resolve(&wc_font_str, if is_full { 20.0 } else { 15.0 }, if is_full { 0.85 } else { 0.72 });
    let (ft_opt, ft_px) = ctx
        .fonts
        .resolve(&wc_font_str, if is_full { 28.0 } else { 14.0 }, if is_full { 1.15 } else { 0.65 });
    let (fs_opt, fs_px) = ctx
        .fonts
        .resolve(&wc_font_str, 14.0, 0.62);
    let (Some(fc), Some(ft), Some(fs)) = (fc_opt, ft_opt, fs_opt) else {
        return;
    };
    let style = slot_text_style(ctx.cfg, sk, "worldclock", "#FFFFFFFF");

    if clock_view == 1 {
        // Analog clock dial + city/time/offset beside it
        let dial_r = if is_full {
            ((bh - 14.0).min(bw * 0.44)) * 0.5
        } else {
            ((bh - 8.0).min(bw * 0.35)) * 0.5
        };
        let pad = if is_full { 14.0 } else { 8.0 };
        let cx = rect.x_min as f32 + dial_r + pad;
        let cy = rect.y_min as f32 + bh * 0.5;
        let col = style.fill_color;

        stroke_circle(pm, cx, cy, dial_r, col, if is_full { 2.0 } else { 1.2 });
        for i in 0..12 {
            let ang = (i as f32 * 30.0).to_radians();
            let card = i % 3 == 0;
            let tick_len = if is_full {
                if card { 6.0 } else { 3.0 }
            } else if card {
                4.0
            } else {
                2.0
            };
            let tick_w = if card { 2.0 } else { 1.0 };
            stroke_line(
                pm,
                cx + (dial_r - tick_len) * ang.sin(),
                cy - (dial_r - tick_len) * ang.cos(),
                cx + (dial_r - 1.0) * ang.sin(),
                cy - (dial_r - 1.0) * ang.cos(),
                col,
                tick_w,
            );
        }

        let h12 = (city_now.hour() % 12) as f32;
        let min = city_now.minute() as f32;
        let sec = city_now.second() as f32;
        let h_ang = ((h12 + min / 60.0) * 30.0).to_radians();
        let m_ang = ((min + sec / 60.0) * 6.0).to_radians();
        let s_ang = (sec * 6.0).to_radians();

        stroke_line(
            pm,
            cx,
            cy,
            cx + dial_r * 0.50 * h_ang.sin(),
            cy - dial_r * 0.50 * h_ang.cos(),
            col,
            (dial_r * 0.09).max(2.0),
        );
        stroke_line(
            pm,
            cx,
            cy,
            cx + dial_r * 0.76 * m_ang.sin(),
            cy - dial_r * 0.76 * m_ang.cos(),
            col,
            (dial_r * 0.05).max(1.2),
        );
        if show_sec {
            let sec_col = if col == [255, 85, 85, 255] {
                [255, 153, 0, 255]
            } else {
                [255, 85, 85, 255]
            };
            stroke_line(
                pm,
                cx,
                cy,
                cx + dial_r * 0.85 * s_ang.sin(),
                cy - dial_r * 0.85 * s_ang.cos(),
                sec_col,
                1.0,
            );
        }
        fill_circle(pm, cx, cy, if is_full { 3.0 } else { 2.0 }, col);

        let text_start = cx + dial_r + if is_full { 10.0 } else { 6.0 };
        let avail_w = (rect.x_max as f32 - text_start - 10.0).max(20.0);
        let text_cx = text_start + avail_w * 0.5;

        if is_full {
            let sz_c = fit_font_size_to_width(&fc, &disp_city, fc_px, avail_w, 9.0);
            let sz_t = fit_font_size_to_width(&fs, &time_str, fs_px, avail_w, 9.0);
            let sz_o = fit_font_size_to_width(&fs, &offset_str, fs_px, avail_w, 8.0);
            let ch = measure_text_height(&fc, sz_c);
            let th = measure_text_height(&fs, sz_t);
            let oh = if offset_str.is_empty() { 0.0 } else { measure_text_height(&fs, sz_o) };
            let sp = (bh * 0.03).max(1.0);
            let total_h = ch + sp + th + if offset_str.is_empty() { 0.0 } else { sp + oh };
            let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
            draw_styled_text(pm, &fc, (text_cx, start_y + ch * 0.5), &disp_city, sz_c, style, TextAnchor::CenterMiddle);
            draw_styled_text(pm, &fs, (text_cx, start_y + ch + sp + th * 0.5), &time_str, sz_t, style, TextAnchor::CenterMiddle);
            if !offset_str.is_empty() {
                draw_styled_text(pm, &fs, (text_cx, start_y + ch + sp + th + sp + oh * 0.5), &offset_str, sz_o, style, TextAnchor::CenterMiddle);
            }
        } else {
            let line = if offset_str.is_empty() {
                disp_city
            } else {
                format!("{disp_city} ({offset_str})")
            };
            let sz = fit_font_size_to_width(&fs, &line, fs_px, avail_w, 8.0);
            draw_styled_text(pm, &fs, (text_cx, cy), &line, sz, style, TextAnchor::CenterMiddle);
        }
    } else {
        // Digital World Clock
        let (cx, anchor, avail_w) = if align_center {
            (rect.x_min as f32 + bw * 0.5, TextAnchor::CenterMiddle, bw * 0.88)
        } else {
            let mx = bw * 0.08;
            (rect.x_min as f32 + mx, TextAnchor::LeftMiddle, bw - mx * 1.5)
        };

        if is_full {
            let sz_c = fit_font_size_to_width(&fc, &disp_city, fc_px, avail_w, 9.0);
            let sz_t = fit_font_size_to_width(&ft, &time_str, ft_px, avail_w, 10.0);
            let sz_o = fit_font_size_to_width(&fs, &offset_str, fs_px, avail_w, 8.0);
            let ch = measure_text_height(&fc, sz_c);
            let th = measure_text_height(&ft, sz_t);
            let oh = if offset_str.is_empty() { 0.0 } else { measure_text_height(&fs, sz_o) };
            let sp = (bh * 0.03).max(1.0);
            let total_h = ch + sp + th + if offset_str.is_empty() { 0.0 } else { sp + oh };
            let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
            draw_styled_text(pm, &fc, (cx, start_y + ch * 0.5), &disp_city, sz_c, style, anchor);
            draw_styled_text(pm, &ft, (cx, start_y + ch + sp + th * 0.5), &time_str, sz_t, style, anchor);
            if !offset_str.is_empty() {
                draw_styled_text(pm, &fs, (cx, start_y + ch + sp + th + sp + oh * 0.5), &offset_str, sz_o, style, anchor);
            }
        } else {
            let full_line = if offset_str.is_empty() {
                time_str
            } else {
                format!("{time_str} ({offset_str})")
            };
            let sz_c = fit_font_size_to_width(&fc, &disp_city, fc_px, avail_w, 8.0);
            let sz_t = fit_font_size_to_width(&fs, &full_line, fs_px, avail_w, 8.0);
            let ch = measure_text_height(&fc, sz_c);
            let th = measure_text_height(&fs, sz_t);
            let sp = (bh * 0.04).max(1.0);
            let total_h = ch + sp + th;
            let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;
            draw_styled_text(pm, &fc, (cx, start_y + ch * 0.5), &disp_city, sz_c, style, anchor);
            draw_styled_text(pm, &fs, (cx, start_y + ch + sp + th * 0.5), &full_line, sz_t, style, anchor);
        }
    }
}

fn draw_media_widget(
    pm: &mut Pixmap,
    ctx: &mut RenderContext<'_>,
    rect: Rect,
    sk: &str,
    is_full: bool,
) {
    let player_id = ctx.cfg.get_str(sk, "media_player_id", "auto");
    let track: MediaTrackState = ctx.mpris.resolve_for_player_id(&player_id);

    let vis_style = ctx.cfg.get_usize(sk, "media_vis_style_idx", 0);
    let color_mode = ctx.cfg.get_usize(sk, "media_color_mode_idx", 0);
    let solid_col = if color_mode == 0 {
        [ctx.accent[0], ctx.accent[1], ctx.accent[2], 255]
    } else {
        parse_hex_rgba(&ctx.cfg.get_str(sk, "media_solid_color", "#FFFFFFFF"), [255, 255, 255, 255])
    };
    let grad_start = parse_hex_rgba(&ctx.cfg.get_str(sk, "media_grad_start", "#00D2FFFF"), [0, 210, 255, 255]);
    let grad_mid = parse_hex_rgba(&ctx.cfg.get_str(sk, "media_grad_mid", "#7B2CBFFF"), [123, 44, 191, 255]);
    let grad_end = parse_hex_rgba(&ctx.cfg.get_str(sk, "media_grad_end", "#FF2A6DFF"), [255, 42, 109, 255]);

    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let art_size = ((bh * 0.76).round() as u32).max(16);
    let margin_x = (bw * 0.04).round().clamp(6.0, 20.0);
    let art_x = rect.x_min as i32 + margin_x as i32;
    let art_y = rect.y_min as i32 + ((rect.height() as i32 - art_size as i32) / 2);

    let raw_art = ctx.mpris.lookup_art(&track.art_url);
    let corner_r = if is_full { 10 } else { 6 };
    let art_img = ctx
        .assets
        .get_rounded_art(&track.art_url, raw_art, art_size, corner_r);
    blit_straight_rgba(pm, &art_img, art_x, art_y);

    let content_x = art_x as f32 + art_size as f32 + (bw * 0.035).round().clamp(6.0, 18.0);
    let content_max_x = rect.x_max as f32 - margin_x;

    if !is_full {
        let vis_box = Rect::new(
            content_x.round() as u32,
            rect.y_min + 4,
            (content_max_x.round() as u32).max(content_x.round() as u32 + 8),
            rect.y_max.saturating_sub(4),
        );
        if ctx.vol_hud_active {
            draw_volume_meter_bar(pm, ctx.fonts, vis_box, ctx.current_vol_pct, ctx.current_is_muted, ctx.accent);
        } else if vis_style == 1 {
            draw_wave_curves(
                pm,
                vis_box,
                &ctx.vis.heights,
                color_mode,
                solid_col,
                grad_start,
                grad_mid,
                grad_end,
                ctx.vis.tick as f32 * 0.15,
            );
        } else {
            draw_stepped_bars(pm, vis_box, &ctx.vis.heights, color_mode, solid_col, grad_start, grad_mid, grad_end);
        }
        return;
    }

    // Full mode: Volume badge + source icon in top-right corner
    let avail_w = (content_max_x - content_x).max(20.0);
    let mut text_avail_w = avail_w;

    if !ctx.vol_hud_active {
        let vol_str = if ctx.current_is_muted {
            "MUTED".to_string()
        } else {
            format!("VOL: {}%", ctx.current_vol_pct)
        };
        if let (Some(badge_font), px) = ctx.fonts.resolve("DejaVu Sans Bold", 9.5, 1.0) {
            let vw = measure_text_width(&badge_font, &vol_str, px);
            let vh = measure_text_height(&badge_font, px);
            let vb_w = vw + 14.0;
            let vb_h = vh + 6.0;
            let vb_x = content_max_x - vb_w;
            let vb_y = rect.y_min as f32 + 6.0;
            fill_rounded_rect(pm, vb_x, vb_y, vb_w, vb_h, 4.0, [10, 14, 24, 225]);
            stroke_rounded_rect(
                pm,
                vb_x,
                vb_y,
                vb_w,
                vb_h,
                4.0,
                [ctx.accent[0], ctx.accent[1], ctx.accent[2], 220],
                1.0,
            );
            draw_styled_text(
                pm,
                &badge_font,
                (vb_x + vb_w * 0.5, vb_y + vb_h * 0.5),
                &vol_str,
                px,
                TextStyle::solid_white(),
                TextAnchor::CenterMiddle,
            );
            text_avail_w = (vb_x - 8.0 - content_x).max(20.0);

            if track.identity.to_ascii_lowercase().contains("spotify") {
                if let Some(sp_ic) = ctx.assets.load_icon_exact("spotify_icon.png", 24, 24) {
                    let ix = (vb_x + (vb_w - 24.0) * 0.5).round() as i32;
                    let iy = (vb_y + vb_h + 2.0).round() as i32;
                    blit_straight_rgba(pm, &sp_ic, ix, iy);
                }
            }
        }
    }

    // Marquee artist & song title
    let is_playing = track.status == "Playing";
    let a_font_str = ctx.cfg.get_str(sk, "media_artist_font_str", "DejaVu Sans Bold 16");
    let s_font_str = ctx.cfg.get_str(sk, "media_song_font_str", "DejaVu Sans Bold 18");
    let a_style = slot_text_style(ctx.cfg, sk, "media_artist", "#FFFFFFFF");
    let s_style = slot_text_style(ctx.cfg, sk, "media_song", "#FFFFFFFF");

    if !track.artist.is_empty() {
        if let (Some(af), apx) = ctx.fonts.resolve(&a_font_str, 15.0, 0.82) {
            draw_marquee_text(
                pm,
                &af,
                content_x,
                rect.y_min as f32 + 6.0,
                text_avail_w,
                &track.artist,
                apx,
                a_style,
                is_playing,
                ctx.vis.tick,
            );
        }
    }
    if let (Some(sf), spx) = ctx.fonts.resolve(&s_font_str, 18.0, 1.0) {
        draw_marquee_text(
            pm,
            &sf,
            content_x,
            rect.y_min as f32 + 24.0,
            text_avail_w,
            &track.title,
            spx,
            s_style,
            is_playing,
            ctx.vis.tick,
        );
    }

    // Visualizer or Volume HUD
    let playing_or_paused = track.status == "Playing" || track.status == "Paused";
    let vis_box = if playing_or_paused && !ctx.vol_hud_active {
        Rect::new(
            content_x.round() as u32,
            rect.y_min + 50,
            (content_max_x.round() as u32).max(content_x.round() as u32 + 12),
            rect.y_min + 81,
        )
    } else {
        Rect::new(
            content_x.round() as u32,
            rect.y_min + (bh * 0.52).round() as u32,
            (content_max_x.round() as u32).max(content_x.round() as u32 + 12),
            rect.y_max.saturating_sub((bh * 0.08).round() as u32),
        )
    };

    if ctx.vol_hud_active {
        draw_volume_meter_bar(pm, ctx.fonts, vis_box, ctx.current_vol_pct, ctx.current_is_muted, ctx.accent);
    } else if vis_style == 1 {
        draw_wave_curves(
            pm,
            vis_box,
            &ctx.vis.heights,
            color_mode,
            solid_col,
            grad_start,
            grad_mid,
            grad_end,
            ctx.vis.tick as f32 * 0.15,
        );
    } else {
        draw_stepped_bars(pm, vis_box, &ctx.vis.heights, color_mode, solid_col, grad_start, grad_mid, grad_end);
    }

    // Progress bar + playhead + timestamp
    if playing_or_paused && !ctx.vol_hud_active {
        let (pos_s, len_s) = track.pos_len_strings();
        let label = format!("{pos_s} / {len_s}");
        if let (Some(tf), tpx) = ctx.fonts.resolve("DejaVu Sans Bold", 9.5, 1.0) {
            let tw = measure_text_width(&tf, &label, tpx);
            let bar_x1 = content_x;
            let bar_x2 = (content_max_x - tw - 10.0).max(bar_x1 + 30.0);
            let bar_y = rect.y_min as f32 + 90.0;

            stroke_line(pm, bar_x1, bar_y, bar_x2, bar_y, [255, 255, 255, 50], 3.0);
            let prog = track.progress_ratio() as f32;
            let fill_x = bar_x1 + (bar_x2 - bar_x1) * prog;
            if fill_x > bar_x1 {
                stroke_line(
                    pm,
                    bar_x1,
                    bar_y,
                    fill_x,
                    bar_y,
                    [ctx.accent[0], ctx.accent[1], ctx.accent[2], 240],
                    3.0,
                );
            }
            fill_circle(pm, fill_x, bar_y, 3.0, [255, 255, 255, 255]);
            stroke_circle(pm, fill_x, bar_y, 3.0, [ctx.accent[0], ctx.accent[1], ctx.accent[2], 255], 1.0);
            draw_styled_text(
                pm,
                &tf,
                (bar_x2 + 8.0, bar_y),
                &label,
                tpx,
                TextStyle {
                    fill_enabled: true,
                    fill_color: [195, 210, 235, 245],
                    outline_enabled: false,
                    outline_color: [0, 0, 0, 255],
                    outline_size: 1,
                },
                TextAnchor::LeftMiddle,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_stepped_bars(
    pm: &mut Pixmap,
    rect: Rect,
    heights: &[f32],
    color_mode: usize,
    solid_col: [u8; 4],
    start_col: [u8; 4],
    mid_col: [u8; 4],
    end_col: [u8; 4],
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    if bw <= 8.0 || bh <= 6.0 || heights.is_empty() {
        return;
    }
    let col_gap = 2.0f32;
    let num_cols = heights
        .len()
        .min((((bw + col_gap) / (5.0 + col_gap)) as usize).max(6));
    let col_w = ((bw - (num_cols - 1) as f32 * col_gap) / num_cols as f32).max(2.0);

    let step_gap = 1.0f32;
    let num_steps = (((bh + step_gap) / (3.0 + step_gap)) as usize).max(4);
    let step_h = ((bh - (num_steps - 1) as f32 * step_gap) / num_steps as f32).max(2.0);

    for i in 0..num_cols {
        let val = heights[i % heights.len()].clamp(0.0, 1.0);
        let norm_h = val.powf(0.82);
        let exact = norm_h * num_steps as f32;
        let full_steps = exact.floor() as usize;
        let frac = exact - full_steps as f32;

        let cx_min = rect.x_min as f32 + i as f32 * (col_w + col_gap);
        for s in 0..full_steps.min(num_steps) {
            let sy_max = rect.y_max as f32 - s as f32 * (step_h + step_gap);
            let sy_min = sy_max - step_h;
            let col = if color_mode == 2 {
                let t = s as f32 / (num_steps.saturating_sub(1).max(1) as f32);
                interpolate_gradient_3(start_col, mid_col, end_col, t)
            } else {
                solid_col
            };
            fill_rect(pm, cx_min, sy_min, col_w, step_h, col);
        }

        if full_steps < num_steps && frac > 0.08 {
            let sy_max = rect.y_max as f32 - full_steps as f32 * (step_h + step_gap);
            let sh = step_h * frac;
            let base = if color_mode == 2 {
                let t = full_steps as f32 / (num_steps.saturating_sub(1).max(1) as f32);
                interpolate_gradient_3(start_col, mid_col, end_col, t)
            } else {
                solid_col
            };
            let a = (base[3] as f32 * (frac * 1.2).min(1.0)).round() as u8;
            fill_rect(pm, cx_min, sy_max - sh, col_w, sh, [base[0], base[1], base[2], a]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wave_curves(
    pm: &mut Pixmap,
    rect: Rect,
    heights: &[f32],
    color_mode: usize,
    solid_col: [u8; 4],
    start_col: [u8; 4],
    mid_col: [u8; 4],
    end_col: [u8; 4],
    phase: f32,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    if bw <= 10.0 || bh <= 6.0 || heights.is_empty() {
        return;
    }

    let num_h = heights.len();
    let mut pts = Vec::with_capacity(rect.width() as usize + 1);
    for x in rect.x_min..=rect.x_max {
        let tx = (x as f32 - rect.x_min as f32) / bw;
        let idx_f = tx * (num_h - 1) as f32;
        let i0 = idx_f.floor() as usize;
        let i1 = (i0 + 1).min(num_h - 1);
        let frac = idx_f - i0 as f32;
        let smooth = frac * frac * (3.0 - 2.0 * frac);
        let amp = heights[i0] * (1.0 - smooth) + heights[i1] * smooth;

        let w1 = (tx * std::f32::consts::PI * 2.8 + phase).sin() * 0.40;
        let w2 = (tx * std::f32::consts::PI * 5.2 - phase * 0.75).cos() * 0.25;
        let w3 = (tx * std::f32::consts::PI * 8.0 + phase * 1.3).sin() * 0.10;
        let wave_mod = (0.45 + w1 + w2 + w3).clamp(0.08, 1.0);
        let val = (amp * wave_mod).clamp(0.05, 0.98).powf(0.85);
        let y = rect.y_max as f32 - val * (bh - 2.0);
        pts.push((x as f32, y));
    }

    if color_mode == 2 {
        for &(x, y) in &pts {
            let tx = (x - rect.x_min as f32) / bw;
            let col = interpolate_gradient_3(start_col, mid_col, end_col, tx);
            let fill_a = (col[3] as f32 * 0.70).round() as u8;
            let h = (rect.y_max as f32 - y).max(1.0);
            fill_rect(pm, x, y, 1.0, h, [col[0], col[1], col[2], fill_a]);
            fill_rect(pm, x, y, 1.0, 2.0, col);
        }
    } else {
        let mut poly = pts.clone();
        poly.push((rect.x_max as f32, rect.y_max as f32));
        poly.push((rect.x_min as f32, rect.y_max as f32));
        let fill_a = (solid_col[3] as f32 * 0.65).round() as u8;
        fill_polygon(pm, &poly, [solid_col[0], solid_col[1], solid_col[2], fill_a]);
        stroke_polyline(pm, &pts, solid_col, 2.0);
    }
}

fn layout_icon_and_graph(
    pm: &mut Pixmap,
    rect: Rect,
    icon: Option<&image::RgbaImage>,
    align_center: bool,
) -> Rect {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let margin_x = (bw * 0.08).round();
    let icon_w = icon.map(|i| i.width() as f32).unwrap_or(0.0);
    let gap = if icon.is_some() { (bw * 0.05).round() } else { 0.0 };
    let gy_min = rect.y_min + (bh * 0.15).round() as u32;
    let gy_max = rect.y_max.saturating_sub((bh * 0.15).round() as u32);

    if align_center {
        let gw = (bw * 0.75).min(bw - 40.0).max(20.0);
        let mut gx_min = rect.x_min as f32 + (bw - gw) * 0.5;
        if let Some(ic) = icon {
            let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
            blit_straight_rgba(pm, ic, gx_min.round() as i32, iy);
            gx_min += icon_w + gap;
        }
        let gx_max = (gx_min + gw - icon_w - gap).max(gx_min + 10.0);
        Rect::new(gx_min.round() as u32, gy_min, gx_max.round() as u32, gy_max)
    } else {
        let content_x = if let Some(ic) = icon {
            let ix = rect.x_min as i32 + margin_x as i32;
            let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
            blit_straight_rgba(pm, ic, ix, iy);
            rect.x_min as f32 + margin_x + icon_w + gap
        } else {
            rect.x_min as f32 + margin_x
        };
        Rect::new(
            content_x.round() as u32,
            gy_min,
            (rect.x_max as f32 - margin_x).max(content_x + 10.0).round() as u32,
            gy_max,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_single_line(
    pm: &mut Pixmap,
    rect: Rect,
    icon: Option<&image::RgbaImage>,
    font: &ab_glyph::FontArc,
    px_size: f32,
    text: &str,
    style: TextStyle,
    align_center: bool,
    bw: f32,
) {
    let icon_w = icon.map(|i| i.width() as f32).unwrap_or(0.0);
    let gap = if icon.is_some() { (bw * 0.05).round() } else { 0.0 };
    let margin = (bw * 0.08).round();
    let max_text_w = (bw - margin * 2.0 - icon_w - gap).max(20.0);
    let fit_px = fit_font_size_to_width(font, text, px_size, max_text_w, 9.0);
    let tw = measure_text_width(font, text, fit_px);
    let content_w = icon_w + gap + tw;
    let start_x = if align_center {
        rect.x_min as f32 + ((bw - content_w) * 0.5).max(0.0)
    } else {
        rect.x_min as f32 + margin
    };
    let content_x = if let Some(ic) = icon {
        let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
        blit_straight_rgba(pm, ic, start_x.round() as i32, iy);
        start_x + icon_w + gap
    } else {
        start_x
    };
    draw_styled_text(
        pm,
        font,
        (content_x + tw * 0.5, rect.y_min as f32 + rect.height() as f32 * 0.5),
        text,
        fit_px,
        style,
        TextAnchor::CenterMiddle,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_two_lines(
    pm: &mut Pixmap,
    rect: Rect,
    icon: Option<&image::RgbaImage>,
    font: &ab_glyph::FontArc,
    main_sz: f32,
    sub_sz: f32,
    top_str: &str,
    bot_str: &str,
    style: TextStyle,
    align_center: bool,
) {
    let bw = rect.width() as f32;
    let bh = rect.height() as f32;
    let icon_w = icon.map(|i| i.width() as f32).unwrap_or(0.0);
    let gap = if icon.is_some() { (bw * 0.05).round() } else { 0.0 };
    let margin = (bw * 0.08).round();
    let max_text_w = (bw - margin * 2.0 - icon_w - gap).max(20.0);

    let f_top = fit_font_size_to_width(font, top_str, main_sz, max_text_w, 9.0);
    let f_bot = fit_font_size_to_width(font, bot_str, sub_sz, max_text_w, 8.0);
    let tw = measure_text_width(font, top_str, f_top);
    let bw_t = measure_text_width(font, bot_str, f_bot);
    let text_col_w = tw.max(bw_t);
    let content_w = icon_w + gap + text_col_w;

    let start_x = if align_center {
        rect.x_min as f32 + ((bw - content_w) * 0.5).max(0.0)
    } else {
        rect.x_min as f32 + margin
    };
    let content_x = if let Some(ic) = icon {
        let iy = rect.y_min as i32 + ((rect.height() as i32 - ic.height() as i32) / 2);
        blit_straight_rgba(pm, ic, start_x.round() as i32, iy);
        start_x + icon_w + gap
    } else {
        start_x
    };

    let cx = content_x + text_col_w * 0.5;
    let th = measure_text_height(font, f_top);
    let sh = measure_text_height(font, f_bot);
    let sp = (bh * 0.04).max(1.0);
    let total_h = th + sp + sh;
    let start_y = rect.y_min as f32 + (bh - total_h) * 0.5;

    draw_styled_text(pm, font, (cx, start_y + th * 0.5), top_str, f_top, style, TextAnchor::CenterMiddle);
    draw_styled_text(pm, font, (cx, start_y + th + sp + sh * 0.5), bot_str, f_bot, style, TextAnchor::CenterMiddle);
}
