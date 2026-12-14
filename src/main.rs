mod config;
mod data;
mod input;
mod protocol;
mod render;

use chrono::Local;
use config::{
    apply_action_config_row, build_action_config_rows, trigger_action_config_button,
    ConfigSideEffect, DashboardConfig, GeoResult, GlobalSettings, InspectorUiState, SectionId,
    SlotKey, WidgetKind, ACTION_ID, PLUGIN_ID,
};
use data::mpris::{
    adjust_mpris_volume, adjust_system_volume, connect_mpris_session, fetch_media_art,
    poll_all_mpris_players, query_system_volume, send_mpris_transport, toggle_mpris_mute,
    toggle_system_mute, BusPlayerInfo, MprisStore, VisualizerEngine,
};
use data::sysmon::SystemTelemetry;
use data::weather::{fetch_forecast, search_locations, WeatherCache, WeatherData};
use input::{spawn_host_command, InputAction, StripInputState};
use protocol::{BridgeActionMeta, BridgeCommand, BridgeEvent, HostEmitter};
use render::draw::{
    parse_hex_rgba, pixmap_region_to_straight_rgba, pixmap_to_straight_rgba, AssetImageCache,
};
use render::fonts::FontStore;
use render::widgets::RenderContext;
use render::{render_dashboard, GlowOverlayState};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use zbus::Connection;

enum AsyncResult {
    WeatherFetched {
        lat: String,
        lon: String,
        unit_idx: usize,
        data: WeatherData,
    },
    GeoResults {
        slot: String,
        slot_key: SlotKey,
        results: Vec<GeoResult>,
    },
    MprisPolled {
        players: Vec<BusPlayerInfo>,
        timed_out: Vec<String>,
        from_periodic: bool,
    },
    ArtFetched {
        url: String,
        image: Option<image::RgbaImage>,
    },
    VolumeSynced {
        slot: String,
        pct: u32,
        muted: bool,
        saved_mpris: Option<f64>,
    },
}

struct StripInstance {
    slot: String,
    device_key: String,
    strip_width: u32,
    strip_height: u32,
    dial_count: usize,
    cfg: DashboardConfig,
    ui: InspectorUiState,
    input: StripInputState,
    vis: VisualizerEngine,
    has_sent_full_frame: bool,
    last_static_sig: String,
    prev_hud_or_glow: bool,
}

impl StripInstance {
    fn new(
        slot: String,
        raw_settings: HashMap<String, serde_json::Value>,
        strip_width: u32,
        strip_height: u32,
        dial_count: usize,
    ) -> (Self, bool) {
        let device_key = slot
            .split_once("::")
            .map(|(dk, _)| dk.to_string())
            .unwrap_or_default();
        let (cfg, applied_default) = DashboardConfig::from_raw(raw_settings);
        let inst = Self {
            slot,
            device_key,
            strip_width: strip_width.max(200),
            strip_height: strip_height.max(50),
            dial_count: dial_count.max(4),
            cfg,
            ui: InspectorUiState::default(),
            input: StripInputState::default(),
            vis: VisualizerEngine::new(),
            has_sent_full_frame: false,
            last_static_sig: String::new(),
            prev_hud_or_glow: false,
        };
        (inst, applied_default)
    }

    fn is_any_media_playing(&self, mpris: &MprisStore) -> bool {
        for (sk, kind) in self.cfg.active_slots() {
            if kind == WidgetKind::Media {
                let pid = self.cfg.get_str(&sk.key_str(), "media_player_id", "auto");
                if mpris.resolve_for_player_id(&pid).status == "Playing" {
                    return true;
                }
            }
        }
        false
    }

    /// Returns the single section containing a Media widget if dirty-rect partial animation updates
    /// are safe (only one section animating, no glow border active).
    fn single_media_section(&self) -> Option<SectionId> {
        let mut found: Option<SectionId> = None;
        for (sk, kind) in self.cfg.active_slots() {
            if kind == WidgetKind::Media {
                match found {
                    None => found = Some(sk.section),
                    Some(prev) if prev == sk.section => {}
                    Some(_) => return None,
                }
            }
        }
        found
    }

    fn compute_static_sig(
        &self,
        now: &chrono::DateTime<Local>,
        sysmon: &SystemTelemetry,
        weather: &WeatherCache,
        mpris: &MprisStore,
        accent: [u8; 4],
        glow_count: usize,
        inspector_rect: Option<config::Rect>,
    ) -> String {
        let time_sig = if self.cfg.any_seconds_displayed() {
            now.format("%Y-%m-%d %H:%M:%S").to_string()
        } else if self.cfg.has_widget(WidgetKind::Time)
            || self.cfg.has_widget(WidgetKind::StackedDateTime)
            || self.cfg.has_widget(WidgetKind::WorldClock)
        {
            now.format("%Y-%m-%d %H:%M").to_string()
        } else if self.cfg.has_widget(WidgetKind::Date) {
            now.format("%Y-%m-%d").to_string()
        } else {
            "static".to_string()
        };

        let cpu_sig = if self.cfg.has_widget(WidgetKind::Cpu) {
            format!(
                "{:.1}|{}",
                sysmon.latest_cpu(),
                sysmon.process_count
            )
        } else {
            String::new()
        };
        let ram_sig = if self.cfg.has_widget(WidgetKind::Ram) {
            format!("{:.1}|{:.1}", sysmon.latest_ram(), sysmon.ram_used_gb)
        } else {
            String::new()
        };
        let net_sig = if self.cfg.has_widget(WidgetKind::Network) {
            format!("{:.0}|{:.0}", sysmon.net_rx_bps / 100.0, sysmon.net_tx_bps / 100.0)
        } else {
            String::new()
        };
        let mut media_sig = String::new();
        for pid in self.cfg.media_player_ids_in_use() {
            let st = mpris.resolve_for_player_id(&pid);
            let (ps, ls) = st.pos_len_strings();
            media_sig.push_str(&format!(
                "{}|{}|{}|{}|{}|{}|{};",
                pid, st.status, st.title, st.artist, st.art_url, ps, ls
            ));
        }
        let w_sig = if self.cfg.has_widget(WidgetKind::Weather) {
            weather.signature()
        } else {
            String::new()
        };

        format!(
            "{time_sig}#{cpu_sig}#{ram_sig}#{net_sig}#{media_sig}#{w_sig}#{:?}#{:?}#{}#{}#{}#{}#{}",
            accent,
            inspector_rect,
            glow_count,
            self.input.is_volume_hud_active(),
            self.input.current_vol_pct,
            self.input.current_is_muted,
            self.cfg.raw.len()
        )
    }
}

struct AppState {
    plugin_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    accent: [u8; 4],
    global: GlobalSettings,
    slots: HashMap<String, StripInstance>,
    sleeping_devices: HashSet<String>,
    sysmon: SystemTelemetry,
    weather: WeatherCache,
    mpris: MprisStore,
    mpris_poll_in_flight: bool,
    fonts: FontStore,
    assets: AssetImageCache,
    http: reqwest::Client,
    dbus: Option<Connection>,
    emitter: HostEmitter,
    async_tx: mpsc::UnboundedSender<AsyncResult>,
}

impl AppState {
    fn emit_plugin_initialized(&self) {
        let sym_path = self.plugin_dir.join("assets").join("touchpulse-symbolic.svg");
        let (icon_path, icon_name) = if sym_path.is_file() {
            (sym_path.to_string_lossy().to_string(), String::new())
        } else {
            (String::new(), "view-dual-symbolic".to_string())
        };
        self.emitter.emit(&BridgeEvent::PluginInitialized {
            plugin_id: PLUGIN_ID.to_string(),
            plugin_name: "TouchPulse".to_string(),
            has_settings: true,
            selector_icon_path: icon_path.clone(),
            selector_icon_name: icon_name.clone(),
            actions: vec![BridgeActionMeta {
                action_id: ACTION_ID.to_string(),
                action_name: "TouchPulse".to_string(),
                icon_path,
                icon_name,
                supports_key: false,
                supports_dial: false,
                supports_touchscreen: false,
                supports_touch_strip: true,
                states: Vec::new(),
            }],
        });
    }

    fn emit_config_rows_for(&self, slot: &str) {
        if let Some(inst) = self.slots.get(slot) {
            let rows = build_action_config_rows(
                &inst.cfg,
                &inst.ui,
                inst.dial_count,
                &self.sysmon.disk_mounts,
                &self.mpris.available_players,
            );
            self.emitter.action_config_rows(slot, rows);
        }
    }

    fn sync_highlights_for(&self, slot: &str) {
        if let Some(inst) = self.slots.get(slot) {
            let (_, dials) =
                inst.ui
                    .active_highlight(&inst.cfg, inst.strip_width, inst.strip_height, inst.dial_count);
            self.emitter.highlight_dials(slot, dials);
        }
    }

    fn spawn_weather_fetches(&self, force: bool) {
        let mut seen = HashSet::new();
        for inst in self.slots.values() {
            if self.sleeping_devices.contains(&inst.device_key) {
                continue;
            }
            for (lat, lon, name, unit_idx, interval_sec) in inst.cfg.weather_targets() {
                let key = WeatherCache::cache_key(&lat, &lon, unit_idx);
                if !seen.insert(key) {
                    continue;
                }
                if !force && !self.weather.needs_refresh(&lat, &lon, unit_idx, interval_sec) {
                    continue;
                }
                let client = self.http.clone();
                let tx = self.async_tx.clone();
                tokio::spawn(async move {
                    match fetch_forecast(&client, &lat, &lon, unit_idx, &name).await {
                        Ok(data) => {
                            let _ = tx.send(AsyncResult::WeatherFetched {
                                lat,
                                lon,
                                unit_idx,
                                data,
                            });
                        }
                        Err(e) => eprintln!("TouchPulse weather fetch failed for {name}: {e}"),
                    }
                });
            }
        }
    }

    fn spawn_mpris_poll(&mut self) {
        if self.mpris_poll_in_flight {
            return;
        }
        let has_media = self
            .slots
            .values()
            .any(|i| !self.sleeping_devices.contains(&i.device_key) && i.cfg.has_widget(WidgetKind::Media));
        if !has_media {
            return;
        }
        self.mpris_poll_in_flight = true;
        let skip_buses = self.mpris.active_backoff_buses();
        let conn_opt = self.dbus.clone();
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let conn = match conn_opt {
                Some(c) => c,
                None => match connect_mpris_session().await {
                    Some(c) => c,
                    None => {
                        let _ = tx.send(AsyncResult::MprisPolled {
                            players: Vec::new(),
                            timed_out: Vec::new(),
                            from_periodic: true,
                        });
                        return;
                    }
                },
            };
            let (players, timed_out) = poll_all_mpris_players(&conn, &skip_buses).await;
            let _ = tx.send(AsyncResult::MprisPolled {
                players,
                timed_out,
                from_periodic: true,
            });
        });
    }

    fn queue_missing_media_art(&mut self) {
        let mut urls = Vec::new();
        for inst in self.slots.values() {
            for pid in inst.cfg.media_player_ids_in_use() {
                let st = self.mpris.resolve_for_player_id(&pid);
                if let Some(norm) = self.mpris.should_fetch_art(&st.art_url) {
                    urls.push(norm);
                }
            }
        }
        for url in urls {
            self.mpris.art_in_flight.insert(url.clone());
            let client = self.http.clone();
            let cache_dir = self.cache_dir.clone();
            let tx = self.async_tx.clone();
            tokio::spawn(async move {
                let image = fetch_media_art(&client, &cache_dir, &url).await;
                let _ = tx.send(AsyncResult::ArtFetched { url, image });
            });
        }
    }

    fn render_slot(&mut self, slot: &str, force_full: bool, anim_only: bool) {
        let Some(inst) = self.slots.get_mut(slot) else {
            return;
        };
        if self.sleeping_devices.contains(&inst.device_key) {
            return;
        }

        let now = Local::now();
        let focus_rects = inst.input.active_glow_rects(inst.strip_width, inst.strip_height);
        let (inspector_rect, _) =
            inst.ui
                .active_highlight(&inst.cfg, inst.strip_width, inst.strip_height, inst.dial_count);

        let static_sig = inst.compute_static_sig(
            &now,
            &self.sysmon,
            &self.weather,
            &self.mpris,
            self.accent,
            focus_rects.len(),
            inspector_rect,
        );

        let static_changed = force_full || !inst.has_sent_full_frame || static_sig != inst.last_static_sig;
        if !static_changed && !anim_only {
            return;
        }

        let glows = GlowOverlayState {
            focus_rects: focus_rects.clone(),
            inspector_rect,
        };

        let mut ctx = RenderContext {
            cfg: &inst.cfg,
            accent: self.accent,
            now,
            sysmon: &mut self.sysmon,
            weather: &self.weather,
            mpris: &self.mpris,
            vis: &inst.vis,
            vol_hud_active: inst.input.is_volume_hud_active(),
            current_vol_pct: inst.input.current_vol_pct,
            current_is_muted: inst.input.current_is_muted,
            fonts: &mut self.fonts,
            assets: &mut self.assets,
        };

        let pm = render_dashboard(inst.strip_width, inst.strip_height, &mut ctx, &glows);

        // Use fast dirty-rect SetFrame when only the single Media section visualizer is animating
        if anim_only
            && !static_changed
            && inst.has_sent_full_frame
            && focus_rects.is_empty()
            && inspector_rect.is_none()
        {
            if let Some(media_sec) = inst.single_media_section() {
                let bounds = media_sec.bounds(inst.strip_width, inst.strip_height);
                // Inset 2px from internal section separator lines so luminescent dividers stay untouched
                let rx = if bounds.x_min > 0 { bounds.x_min + 2 } else { 0 };
                let rx_max = if bounds.x_max < inst.strip_width {
                    bounds.x_max.saturating_sub(2)
                } else {
                    inst.strip_width
                };
                let rw = rx_max.saturating_sub(rx);
                if rw >= 16 {
                    let region_rgba =
                        pixmap_region_to_straight_rgba(&pm, rx, 0, rw, inst.strip_height);
                    self.emitter.set_frame_region_rgba(
                        &inst.slot,
                        rx as u16,
                        0,
                        rw,
                        inst.strip_height,
                        &region_rgba,
                    );
                    return;
                }
            }
        }

        let full_rgba = pixmap_to_straight_rgba(&pm);
        self.emitter
            .set_frame_rgba(&inst.slot, inst.strip_width, inst.strip_height, &full_rgba);
        inst.has_sent_full_frame = true;
        inst.last_static_sig = static_sig;
    }

    fn execute_input_actions(&mut self, slot: &str, actions: Vec<InputAction>) {
        let mut need_persist = false;
        let mut need_redraw = false;
        let mut need_weather = false;

        for act in actions {
            match act {
                InputAction::PersistAndRedraw => {
                    need_persist = true;
                    need_redraw = true;
                }
                InputAction::RedrawOnly => {
                    need_redraw = true;
                }
                InputAction::AdjustBrightness { delta } => {
                    self.emitter.set_brightness_delta(slot, delta);
                }
                InputAction::ForceRefreshWeather => {
                    need_weather = true;
                }
                InputAction::LaunchCommand(cmd) => {
                    spawn_host_command(&cmd);
                }
                InputAction::MediaTransport { player_id, cmd } => {
                    if let Some(bus_name) = self.mpris.resolve_bus_name(&player_id) {
                        let skip_buses = self.mpris.active_backoff_buses();
                        let conn_opt = self.dbus.clone();
                        let tx = self.async_tx.clone();
                        tokio::spawn(async move {
                            let conn = match conn_opt {
                                Some(c) => c,
                                None => match connect_mpris_session().await {
                                    Some(c) => c,
                                    None => return,
                                },
                            };
                            send_mpris_transport(&conn, &bus_name, cmd).await;
                            tokio::time::sleep(Duration::from_millis(120)).await;
                            let (players, timed_out) =
                                poll_all_mpris_players(&conn, &skip_buses).await;
                            let _ = tx.send(AsyncResult::MprisPolled {
                                players,
                                timed_out,
                                from_periodic: false,
                            });
                        });
                    }
                }
                InputAction::AdjustVolume {
                    delta_pct,
                    vol_target,
                    player_id,
                } => {
                    if let Some(inst) = self.slots.get_mut(slot) {
                        if !inst.input.vol_initialized && vol_target == 0 {
                            if let Some((pct, muted)) = query_system_volume() {
                                inst.input.current_vol_pct = pct;
                                inst.input.current_is_muted = muted;
                                inst.input.vol_initialized = true;
                            }
                        }
                        let next = (inst.input.current_vol_pct as i32 + delta_pct).clamp(0, 100) as u32;
                        inst.input.current_vol_pct = next;
                        inst.input.current_is_muted = false;
                        inst.input.arm_volume_hud();
                        need_redraw = true;
                    }
                    let slot_owned = slot.to_string();
                    let tx = self.async_tx.clone();
                    if vol_target == 0 {
                        tokio::task::spawn_blocking(move || {
                            adjust_system_volume(delta_pct);
                            if let Some((pct, muted)) = query_system_volume() {
                                let _ = tx.send(AsyncResult::VolumeSynced {
                                    slot: slot_owned,
                                    pct,
                                    muted,
                                    saved_mpris: None,
                                });
                            }
                        });
                    } else if let Some(bus_name) = self.mpris.resolve_bus_name(&player_id) {
                        let conn_opt = self.dbus.clone();
                        tokio::spawn(async move {
                            let conn = match conn_opt {
                                Some(c) => c,
                                None => match connect_mpris_session().await {
                                    Some(c) => c,
                                    None => return,
                                },
                            };
                            if let Some(pct) = adjust_mpris_volume(&conn, &bus_name, delta_pct).await
                            {
                                let _ = tx.send(AsyncResult::VolumeSynced {
                                    slot: slot_owned,
                                    pct,
                                    muted: false,
                                    saved_mpris: None,
                                });
                            }
                        });
                    }
                }
                InputAction::ToggleMute {
                    vol_target,
                    player_id,
                } => {
                    if let Some(inst) = self.slots.get_mut(slot) {
                        inst.input.current_is_muted = !inst.input.current_is_muted;
                        inst.input.arm_volume_hud();
                        need_redraw = true;
                    }
                    let slot_owned = slot.to_string();
                    let tx = self.async_tx.clone();
                    if vol_target == 0 {
                        tokio::task::spawn_blocking(move || {
                            toggle_system_mute();
                            if let Some((pct, muted)) = query_system_volume() {
                                let _ = tx.send(AsyncResult::VolumeSynced {
                                    slot: slot_owned,
                                    pct,
                                    muted,
                                    saved_mpris: None,
                                });
                            }
                        });
                    } else if let Some(bus_name) = self.mpris.resolve_bus_name(&player_id) {
                        let conn_opt = self.dbus.clone();
                        let saved = self.mpris.mpris_saved_vol;
                        tokio::spawn(async move {
                            let conn = match conn_opt {
                                Some(c) => c,
                                None => match connect_mpris_session().await {
                                    Some(c) => c,
                                    None => return,
                                },
                            };
                            if let Some((pct, muted, next_saved)) =
                                toggle_mpris_mute(&conn, &bus_name, saved).await
                            {
                                let _ = tx.send(AsyncResult::VolumeSynced {
                                    slot: slot_owned,
                                    pct,
                                    muted,
                                    saved_mpris: Some(next_saved),
                                });
                            }
                        });
                    }
                }
            }
        }

        if need_persist {
            if let Some(inst) = self.slots.get(slot) {
                self.emitter.set_settings(slot, inst.cfg.raw.clone());
            }
            self.emit_config_rows_for(slot);
        }
        if need_weather {
            self.spawn_weather_fetches(true);
        }
        if need_redraw {
            self.render_slot(slot, true, false);
        }
    }

    fn handle_command(&mut self, cmd: BridgeCommand) -> bool {
        match cmd.cmd.as_str() {
            "init_plugin" => {
                if let Some(p) = cmd.plugin_path {
                    self.plugin_dir = PathBuf::from(&p);
                    self.assets = AssetImageCache::new(&self.plugin_dir);
                }
                self.emit_plugin_initialized();
            }
            "create_action" => {
                let Some(slot) = cmd.slot else { return true; };
                let raw = cmd.settings.unwrap_or_default();
                let sw = cmd.strip_width.unwrap_or(800);
                let sh = cmd.strip_height.unwrap_or(100);
                let dc = cmd.dial_count.unwrap_or(if sw >= 1200 { 6 } else { 4 });
                let (mut inst, applied_default) = StripInstance::new(slot.clone(), raw, sw, sh, dc);
                if let Some((pct, muted)) = query_system_volume() {
                    inst.input.current_vol_pct = pct;
                    inst.input.current_is_muted = muted;
                    inst.input.vol_initialized = true;
                }
                let settings_to_persist = applied_default.then(|| inst.cfg.raw.clone());
                self.slots.insert(slot.clone(), inst);
                if let Some(preset) = settings_to_persist {
                    self.emitter.set_settings(&slot, preset);
                }
                self.emit_config_rows_for(&slot);
                self.spawn_weather_fetches(false);
                self.spawn_mpris_poll();
                self.render_slot(&slot, true, false);
            }
            "destroy_action" => {
                if let Some(slot) = cmd.slot {
                    self.slots.remove(&slot);
                    self.emitter.highlight_dials(&slot, Vec::new());
                }
            }
            "clear_device_actions" => {
                if let Some(dkey) = cmd.slot {
                    let prefix = format!("{dkey}::");
                    self.slots.retain(|s, _| !s.starts_with(&prefix));
                    self.sleeping_devices.remove(&dkey);
                }
            }
            "device_sleep" => {
                if let Some(dkey) = cmd.slot {
                    let sleeping = cmd.sleeping.unwrap_or(false);
                    if sleeping {
                        self.sleeping_devices.insert(dkey);
                    } else {
                        self.sleeping_devices.remove(&dkey);
                        let keys: Vec<String> = self
                            .slots
                            .iter()
                            .filter(|(_, i)| i.device_key == dkey)
                            .map(|(k, _)| k.clone())
                            .collect();
                        self.spawn_weather_fetches(false);
                        self.spawn_mpris_poll();
                        for s in keys {
                            self.render_slot(&s, true, false);
                        }
                    }
                }
            }
            "update_action_settings" => {
                if let (Some(slot), Some(raw)) = (cmd.slot, cmd.settings) {
                    if let Some(inst) = self.slots.get_mut(&slot) {
                        let (cfg, _) = DashboardConfig::from_raw(raw);
                        inst.cfg = cfg;
                    }
                    self.emit_config_rows_for(&slot);
                    self.spawn_weather_fetches(false);
                    self.render_slot(&slot, true, false);
                }
            }
            "refresh_slot" => {
                if let Some(slot) = cmd.slot {
                    self.render_slot(&slot, true, false);
                }
            }
            "get_action_config_rows" => {
                if let Some(slot) = cmd.slot {
                    self.emit_config_rows_for(&slot);
                }
            }
            "set_action_config_row" => {
                let (Some(slot), Some(index)) = (cmd.slot, cmd.index) else {
                    return true;
                };
                let eff = if let Some(inst) = self.slots.get_mut(&slot) {
                    apply_action_config_row(
                        &mut inst.cfg,
                        &mut inst.ui,
                        index,
                        cmd.selected,
                        cmd.active,
                        cmd.text,
                        cmd.color,
                        cmd.value,
                        &self.sysmon.disk_mounts,
                        &self.mpris.available_players,
                    )
                } else {
                    ConfigSideEffect::None
                };

                match eff {
                    ConfigSideEffect::None => {}
                    ConfigSideEffect::UpdateHighlightsOnly => {
                        self.emit_config_rows_for(&slot);
                        self.sync_highlights_for(&slot);
                        self.render_slot(&slot, true, false);
                    }
                    ConfigSideEffect::PersistAndRedraw => {
                        if let Some(inst) = self.slots.get(&slot) {
                            self.emitter.set_settings(&slot, inst.cfg.raw.clone());
                        }
                        self.emit_config_rows_for(&slot);
                        self.sync_highlights_for(&slot);
                        self.render_slot(&slot, true, false);
                    }
                    ConfigSideEffect::PersistRedrawAndRefreshWeather => {
                        if let Some(inst) = self.slots.get(&slot) {
                            self.emitter.set_settings(&slot, inst.cfg.raw.clone());
                        }
                        self.weather.clear();
                        self.emit_config_rows_for(&slot);
                        self.sync_highlights_for(&slot);
                        self.spawn_weather_fetches(true);
                        self.render_slot(&slot, true, false);
                    }
                    ConfigSideEffect::PollMprisNow => {
                        if let Some(inst) = self.slots.get(&slot) {
                            self.emitter.set_settings(&slot, inst.cfg.raw.clone());
                        }
                        self.emit_config_rows_for(&slot);
                        self.spawn_mpris_poll();
                        self.render_slot(&slot, true, false);
                    }
                    ConfigSideEffect::SearchWeather { .. } | ConfigSideEffect::RefreshDisks => {}
                }
            }
            "trigger_action_config_button" => {
                let (Some(slot), Some(index)) = (cmd.slot, cmd.index) else {
                    return true;
                };
                let eff = if let Some(inst) = self.slots.get(&slot) {
                    trigger_action_config_button(&inst.cfg, &inst.ui, index)
                } else {
                    ConfigSideEffect::None
                };
                match eff {
                    ConfigSideEffect::SearchWeather { slot_key, query } => {
                        let client = self.http.clone();
                        let tx = self.async_tx.clone();
                        let slot_owned = slot.clone();
                        tokio::spawn(async move {
                            match search_locations(&client, &query).await {
                                Ok(results) => {
                                    let _ = tx.send(AsyncResult::GeoResults {
                                        slot: slot_owned,
                                        slot_key,
                                        results,
                                    });
                                }
                                Err(e) => eprintln!("TouchPulse geocoding error for '{query}': {e}"),
                            }
                        });
                    }
                    ConfigSideEffect::RefreshDisks => {
                        self.sysmon.refresh_disk_mounts();
                        self.emit_config_rows_for(&slot);
                        self.render_slot(&slot, true, false);
                    }
                    _ => {}
                }
            }
            "get_plugin_settings_rows" => {
                self.emitter
                    .plugin_settings_rows(PLUGIN_ID, self.global.to_config_rows());
            }
            "set_plugin_settings_row" => {
                if cmd.index == Some(0) {
                    if let Some(sel) = cmd.selected {
                        self.global.animation_fps = if sel == 1 { 30 } else { 18 };
                        self.global.save(&self.data_dir);
                        self.emitter
                            .plugin_settings_rows(PLUGIN_ID, self.global.to_config_rows());
                    }
                }
            }
            "touch_strip_event" => {
                let (Some(slot), Some(ev)) = (cmd.slot, cmd.event) else {
                    return true;
                };
                let actions = if let Some(inst) = self.slots.get_mut(&slot) {
                    if matches!(ev.as_str(), "dial_turn" | "dial_press" | "dial_release") {
                        let dial_idx = cmd.dial_index.unwrap_or(0);
                        let delta = cmd.delta.unwrap_or(0);
                        inst.input.handle_dial_event(
                            &mut inst.cfg,
                            inst.dial_count,
                            dial_idx,
                            &ev,
                            delta,
                            &self.sysmon.disk_mounts,
                        )
                    } else {
                        let nx = cmd.norm_x.unwrap_or_else(|| {
                            cmd.x.unwrap_or(0) as f64 / inst.strip_width.max(1) as f64
                        });
                        let ny = cmd.norm_y.unwrap_or_else(|| {
                            cmd.y.unwrap_or(0) as f64 / inst.strip_height.max(1) as f64
                        });
                        inst.input.handle_touch_event(
                            &mut inst.cfg,
                            inst.dial_count,
                            &ev,
                            nx,
                            ny,
                            &self.sysmon.disk_mounts,
                        )
                    }
                } else {
                    Vec::new()
                };
                self.execute_input_actions(&slot, actions);
            }
            "theme_changed" => {
                if let Some(hex) = cmd.color {
                    self.accent = parse_hex_rgba(&hex, self.accent);
                    let keys: Vec<String> = self.slots.keys().cloned().collect();
                    for s in keys {
                        self.render_slot(&s, true, false);
                    }
                }
            }
            "shutdown" => {
                self.global.save(&self.data_dir);
                return false;
            }
            _ => {}
        }
        true
    }

    fn handle_async_result(&mut self, res: AsyncResult) {
        match res {
            AsyncResult::WeatherFetched {
                lat,
                lon,
                unit_idx,
                data,
            } => {
                self.weather.insert(&lat, &lon, unit_idx, data);
                let keys: Vec<String> = self.slots.keys().cloned().collect();
                for s in keys {
                    self.render_slot(&s, false, false);
                }
            }
            AsyncResult::GeoResults {
                slot,
                slot_key,
                results,
            } => {
                let mut should_fetch = false;
                if let Some(inst) = self.slots.get_mut(&slot) {
                    if let Some(first) = results.first().cloned() {
                        let sk = slot_key.key_str();
                        inst.cfg.set(&sk, "weather_location_name", serde_json::json!(first.name));
                        inst.cfg.set(&sk, "weather_lat", serde_json::json!(first.lat));
                        inst.cfg.set(&sk, "weather_lon", serde_json::json!(first.lon));
                        inst.ui.weather_search_query.insert(slot_key, first.name);
                        should_fetch = true;
                    }
                    inst.ui.weather_search_results.insert(slot_key, results);
                }
                if should_fetch {
                    if let Some(inst) = self.slots.get(&slot) {
                        self.emitter.set_settings(&slot, inst.cfg.raw.clone());
                    }
                    self.weather.clear();
                    self.spawn_weather_fetches(true);
                }
                self.emit_config_rows_for(&slot);
                self.render_slot(&slot, true, false);
            }
            AsyncResult::MprisPolled {
                players,
                timed_out,
                from_periodic,
            } => {
                if from_periodic {
                    self.mpris_poll_in_flight = false;
                }
                self.mpris.record_timed_out_buses(&timed_out);
                let prev_count = self.mpris.available_players.len();
                self.mpris.update_bus_players(players);
                self.queue_missing_media_art();
                let keys: Vec<String> = self.slots.keys().cloned().collect();
                for s in &keys {
                    if self.mpris.available_players.len() != prev_count {
                        self.emit_config_rows_for(s);
                    }
                    self.render_slot(s, false, false);
                }
            }
            AsyncResult::ArtFetched { url, image } => {
                self.mpris.art_in_flight.remove(&url);
                if let Some(img) = image {
                    self.mpris.art_failed_at.remove(&url);
                    if self.mpris.art_raw_cache.len() > 24 {
                        self.mpris.art_raw_cache.clear();
                    }
                    self.mpris.art_raw_cache.insert(url, img);
                    let keys: Vec<String> = self.slots.keys().cloned().collect();
                    for s in keys {
                        self.render_slot(&s, true, false);
                    }
                } else {
                    self.mpris
                        .art_failed_at
                        .insert(url, std::time::Instant::now());
                }
            }
            AsyncResult::VolumeSynced {
                slot,
                pct,
                muted,
                saved_mpris,
            } => {
                if let Some(sv) = saved_mpris {
                    self.mpris.mpris_saved_vol = sv;
                }
                if let Some(inst) = self.slots.get_mut(&slot) {
                    inst.input.current_vol_pct = pct;
                    inst.input.current_is_muted = muted;
                    inst.input.vol_initialized = true;
                }
                self.render_slot(&slot, true, false);
            }
        }
    }

    fn on_one_second_tick(&mut self) {
        let any_awake = self
            .slots
            .values()
            .any(|i| !self.sleeping_devices.contains(&i.device_key));
        if !any_awake {
            return;
        }
        self.sysmon.poll();
        self.spawn_weather_fetches(false);
        self.spawn_mpris_poll();
        let keys: Vec<String> = self.slots.keys().cloned().collect();
        for s in keys {
            self.render_slot(&s, false, false);
        }
    }

    fn on_anim_tick(&mut self) {
        let keys: Vec<String> = self.slots.keys().cloned().collect();
        for s in keys {
            let (awake, should_anim, should_full_clear, pending_acts) = {
                let Some(inst) = self.slots.get_mut(&s) else {
                    continue;
                };
                if self.sleeping_devices.contains(&inst.device_key) {
                    continue;
                }
                let acts = inst
                    .input
                    .poll_pending_clicks(&mut inst.cfg, &self.sysmon.disk_mounts);
                let playing = inst.is_any_media_playing(&self.mpris);
                let vis_moving = inst.vis.step(playing);
                let hud_or_glow = inst.input.is_volume_hud_active() || inst.input.has_active_glow();
                let just_expired = inst.prev_hud_or_glow && !hud_or_glow;
                inst.prev_hud_or_glow = hud_or_glow;
                (true, vis_moving || hud_or_glow, just_expired, acts)
            };
            if !awake {
                continue;
            }
            if !pending_acts.is_empty() {
                self.execute_input_actions(&s, pending_acts);
            }
            if should_full_clear {
                self.render_slot(&s, true, false);
            } else if should_anim {
                self.render_slot(&s, false, true);
            }
        }
    }
}

/// Generates visual verification PNGs (pure transparent RGBA + composited over a dark studio
/// gradient wallpaper, for both Stream Deck + 800x100 and Stream Deck + XL 1200x100).
fn generate_preview_assets(plugin_dir: &Path) {
    let out_dir = plugin_dir.join("store").join("screenshots");
    let _ = std::fs::create_dir_all(&out_dir);

    let mut fonts = FontStore::new();
    let mut assets = AssetImageCache::new(plugin_dir);
    let mut sysmon = SystemTelemetry::new();
    sysmon.cpu_history = vec![
        18.0, 22.0, 28.0, 24.0, 35.0, 42.0, 38.0, 48.0, 52.0, 44.0, 39.0, 46.0, 61.0, 58.0, 49.0,
        42.0, 37.0, 44.0, 51.0, 46.0,
    ];
    sysmon.ram_history = vec![
        48.0, 49.0, 50.0, 51.0, 52.0, 54.0, 53.0, 55.0, 56.0, 56.0, 57.0, 58.0, 58.0, 57.0, 59.0,
        60.0, 60.0, 61.0, 60.0, 61.0,
    ];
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
    mpris.bus_players.push(BusPlayerInfo {
        bus_name: "org.mpris.MediaPlayer2.spotify".to_string(),
        short_id: "spotify".to_string(),
        identity: "Spotify".to_string(),
        state: data::mpris::MediaTrackState {
            title: "Midnight City (Live Studio Mix)".to_string(),
            artist: "M83".to_string(),
            album: "Hurry Up, We're Dreaming".to_string(),
            art_url: String::new(),
            status: "Playing".to_string(),
            identity: "Spotify".to_string(),
            bus_name: Some("org.mpris.MediaPlayer2.spotify".to_string()),
            position_sec: 142.0,
            length_sec: 244.0,
            polled_at: std::time::Instant::now(),
        },
    });

    let mut vis = VisualizerEngine::new();
    for _ in 0..24 {
        vis.step(true);
    }

    let (cfg, _) = DashboardConfig::from_raw(HashMap::new());
    let accent = [145, 70, 255, 255];

    // 1. Stream Deck + (800x100) transparent overlay + wallpaper preview
    for (label, w) in [("sd_plus_800x100", 800u32), ("sd_plus_xl_1200x100", 1200u32)] {
        let mut ctx = RenderContext {
            cfg: &cfg,
            accent,
            now: Local::now(),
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
        let pm = render_dashboard(w, 100, &mut ctx, &GlowOverlayState::default());
        let transparent_path = out_dir.join(format!("preview_{label}_transparent.png"));
        let _ = pm.save_png(&transparent_path);

        // Also composite over a vibrant Ballista-style gradient wallpaper to verify clean alpha
        let straight = pixmap_to_straight_rgba(&pm);
        let mut comp = image::RgbaImage::new(w, 100);
        for y in 0..100u32 {
            for x in 0..w {
                let tx = x as f32 / w as f32;
                let ty = y as f32 / 100.0;
                let br = (14.0 + 36.0 * (1.0 - tx) + 22.0 * ty) as u8;
                let bg = (16.0 + 20.0 * tx + 18.0 * (1.0 - ty)) as u8;
                let bb = (34.0 + 62.0 * tx + 24.0 * ty) as u8;
                let idx = ((y * w + x) * 4) as usize;
                let a = straight[idx + 3] as f32 / 255.0;
                let inv = 1.0 - a;
                let r = (straight[idx] as f32 * a + br as f32 * inv).round() as u8;
                let g = (straight[idx + 1] as f32 * a + bg as f32 * inv).round() as u8;
                let b = (straight[idx + 2] as f32 * a + bb as f32 * inv).round() as u8;
                comp.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            }
        }
        let comp_path = out_dir.join(format!("preview_{label}_wallpaper.png"));
        let _ = comp.save(&comp_path);
        eprintln!(
            "Generated {} and {}",
            transparent_path.display(),
            comp_path.display()
        );
    }

    // 2. Alternate layout preview showcasing CPU Graph, Analog World Clock, RAM, Disk, Wave Curves
    let mut alt_raw = HashMap::new();
    alt_raw.insert("sec_a_mode".into(), serde_json::json!(0));
    alt_raw.insert("sec_a_full_widget".into(), serde_json::json!(10)); // World Clock
    alt_raw.insert("sec_a_full_worldclock_city_idx".into(), serde_json::json!(5)); // Tokyo
    alt_raw.insert("sec_a_full_worldclock_view".into(), serde_json::json!(1)); // Analog
    alt_raw.insert("sec_b_mode".into(), serde_json::json!(0));
    alt_raw.insert("sec_b_full_widget".into(), serde_json::json!(4)); // Media Player
    alt_raw.insert("sec_b_full_media_vis_style_idx".into(), serde_json::json!(1)); // Wave Curves
    alt_raw.insert("sec_b_full_media_color_mode_idx".into(), serde_json::json!(2)); // 3-color gradient
    alt_raw.insert("sec_c_mode".into(), serde_json::json!(1));
    alt_raw.insert("sec_c_top_widget".into(), serde_json::json!(1)); // CPU
    alt_raw.insert("sec_c_top_cpu_mode_idx".into(), serde_json::json!(2)); // Live graph
    alt_raw.insert("sec_c_bottom_widget".into(), serde_json::json!(3)); // Disk
    alt_raw.insert("sec_c_bot_disk_mode_idx".into(), serde_json::json!(2)); // Mini bar
    alt_raw.insert("general_show_section_separators".into(), serde_json::json!(true));
    let (alt_cfg, _) = DashboardConfig::from_raw(alt_raw);

    let mut ctx = RenderContext {
        cfg: &alt_cfg,
        accent: [0, 210, 255, 255],
        now: Local::now(),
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
    let pm = render_dashboard(800, 100, &mut ctx, &GlowOverlayState::default());
    let straight = pixmap_to_straight_rgba(&pm);
    let mut comp = image::RgbaImage::new(800, 100);
    for y in 0..100u32 {
        for x in 0..800u32 {
            let tx = x as f32 / 800.0;
            let br = (12.0 + 18.0 * tx) as u8;
            let bg = (20.0 + 34.0 * (1.0 - tx)) as u8;
            let bb = (36.0 + 48.0 * tx) as u8;
            let idx = ((y * 800 + x) * 4) as usize;
            let a = straight[idx + 3] as f32 / 255.0;
            let inv = 1.0 - a;
            comp.put_pixel(
                x,
                y,
                image::Rgba([
                    (straight[idx] as f32 * a + br as f32 * inv).round() as u8,
                    (straight[idx + 1] as f32 * a + bg as f32 * inv).round() as u8,
                    (straight[idx + 2] as f32 * a + bb as f32 * inv).round() as u8,
                    255,
                ]),
            );
        }
    }
    let alt_path = out_dir.join("preview_alt_widgets_800x100.png");
    let _ = comp.save(&alt_path);
    eprintln!("Generated {}", alt_path.display());

    // 3. Generate the three 1920x1080 (16:9) Ballista Market showcase screenshots
    crate::render::showcase::generate_store_showcase_slides(plugin_dir);
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let plugin_dir = std::env::var("BALLISTA_PLUGIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if args.iter().any(|a| a == "--generate-assets" || a == "--preview") {
        generate_preview_assets(&plugin_dir);
        return;
    }

    let data_dir = std::env::var("BALLISTA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| plugin_dir.join("data"));
    let cache_dir = std::env::var("BALLISTA_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| plugin_dir.join("cache"));
    let accent = std::env::var("BALLISTA_ACCENT_COLOR")
        .ok()
        .map(|h| parse_hex_rgba(&h, [145, 70, 255, 255]))
        .unwrap_or([145, 70, 255, 255]);

    let (async_tx, mut async_rx) = mpsc::unbounded_channel::<AsyncResult>();
    let dbus = connect_mpris_session().await;
    let global = GlobalSettings::load(&data_dir);
    let mut anim_interval_ms = global.frame_interval_ms();

    let mut state = AppState {
        assets: AssetImageCache::new(&plugin_dir),
        plugin_dir,
        data_dir,
        cache_dir,
        accent,
        global,
        slots: HashMap::new(),
        sleeping_devices: HashSet::new(),
        sysmon: SystemTelemetry::new(),
        weather: WeatherCache::default(),
        mpris: MprisStore::new(),
        mpris_poll_in_flight: false,
        fonts: FontStore::new(),
        http: reqwest::Client::new(),
        dbus,
        emitter: HostEmitter::new(),
        async_tx,
    };

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<BridgeCommand>();
    tokio::spawn(async move {
        let stdin = tokio::io::stdin();
        let mut reader = BufReader::new(stdin).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<BridgeCommand>(trimmed) {
                Ok(cmd) => {
                    if cmd_tx.send(cmd).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    eprintln!("TouchPulse JSONL parse error: {e}");
                }
            }
        }
    });

    let mut one_sec = tokio::time::interval(Duration::from_secs(1));
    one_sec.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut anim_tick = tokio::time::interval(Duration::from_millis(anim_interval_ms));
    anim_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            cmd_opt = cmd_rx.recv() => {
                match cmd_opt {
                    Some(cmd) => {
                        if !state.handle_command(cmd) {
                            break;
                        }
                        let want_ms = state.global.frame_interval_ms();
                        if want_ms != anim_interval_ms {
                            anim_interval_ms = want_ms;
                            anim_tick = tokio::time::interval(Duration::from_millis(anim_interval_ms));
                            anim_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                        }
                    }
                    None => break,
                }
            }
            Some(res) = async_rx.recv() => {
                state.handle_async_result(res);
            }
            _ = one_sec.tick() => {
                state.on_one_second_tick();
            }
            _ = anim_tick.tick() => {
                state.on_anim_tick();
            }
        }
    }
}
