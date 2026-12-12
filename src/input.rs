use crate::config::{
    DashboardConfig, Rect, SectionId, SlotKey, SubSlot, WidgetKind, DATE_FORMAT_OPTIONS,
    WORLDCLOCK_CITIES,
};
use serde_json::json;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum InputAction {
    PersistAndRedraw,
    RedrawOnly,
    MediaTransport {
        player_id: String,
        cmd: &'static str,
    },
    AdjustVolume {
        delta_pct: i32,
        vol_target: usize,
        player_id: String,
    },
    ToggleMute {
        vol_target: usize,
        player_id: String,
    },
    AdjustBrightness {
        delta: i16,
    },
    ForceRefreshWeather,
    LaunchCommand(String),
}

#[derive(Debug, Clone)]
pub struct PendingClick {
    pub due: Instant,
    pub section: SectionId,
    pub focus: SubSlot,
}

#[derive(Debug, Clone)]
pub struct StripInputState {
    pub sec_a_focus: SubSlot,
    pub sec_c_focus: SubSlot,
    pub glow_until: HashMap<SlotKey, Instant>,
    pub volume_hud_until: Option<Instant>,
    pub current_vol_pct: u32,
    pub current_is_muted: bool,
    pub vol_initialized: bool,
    last_dial_ev: Option<(usize, &'static str, Instant)>,
    last_push_time: HashMap<usize, Instant>,
    pub pending_clicks: HashMap<usize, PendingClick>,
}

impl Default for StripInputState {
    fn default() -> Self {
        Self {
            sec_a_focus: SubSlot::Top,
            sec_c_focus: SubSlot::Top,
            glow_until: HashMap::new(),
            volume_hud_until: None,
            current_vol_pct: 50,
            current_is_muted: false,
            vol_initialized: false,
            last_dial_ev: None,
            last_push_time: HashMap::new(),
            pending_clicks: HashMap::new(),
        }
    }
}

impl StripInputState {
    pub fn is_volume_hud_active(&self) -> bool {
        self.volume_hud_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }

    pub fn active_glow_rects(&mut self, strip_w: u32, strip_h: u32) -> Vec<Rect> {
        let now = Instant::now();
        self.glow_until.retain(|_, until| *until > now);
        self.glow_until
            .keys()
            .map(|sk| {
                let r = sk.bounds(strip_w, strip_h);
                Rect::new(
                    r.x_min + 2,
                    r.y_min + 2,
                    r.x_max.saturating_sub(2),
                    r.y_max.saturating_sub(2),
                )
            })
            .collect()
    }

    pub fn has_active_glow(&self) -> bool {
        let now = Instant::now();
        self.glow_until.values().any(|&until| until > now)
    }

    pub fn set_glow(&mut self, slot: SlotKey, dur_ms: u64) {
        self.glow_until
            .insert(slot, Instant::now() + Duration::from_millis(dur_ms));
    }

    pub fn arm_volume_hud(&mut self) {
        self.volume_hud_until = Some(Instant::now() + Duration::from_secs(3));
    }

    fn check_debounce(&mut self, dial_idx: usize, kind: &'static str, window_ms: u64) -> bool {
        let now = Instant::now();
        if let Some((ld, lk, lt)) = self.last_dial_ev {
            if ld == dial_idx && lk == kind && now.duration_since(lt) < Duration::from_millis(window_ms)
            {
                return true;
            }
        }
        self.last_dial_ev = Some((dial_idx, kind, now));
        false
    }

    /// Processes any matured single-click timers (after the 320ms double-click window).
    pub fn poll_pending_clicks(
        &mut self,
        cfg: &mut DashboardConfig,
        disk_mounts: &[(String, String)],
    ) -> Vec<InputAction> {
        let now = Instant::now();
        let due_keys: Vec<usize> = self
            .pending_clicks
            .iter()
            .filter(|(_, p)| p.due <= now)
            .map(|(&k, _)| k)
            .collect();
        let mut actions = Vec::new();
        for k in due_keys {
            if let Some(p) = self.pending_clicks.remove(&k) {
                let slot = SlotKey::new(p.section, p.focus);
                let widget = cfg.slot_widget(slot);
                actions.extend(dispatch_to_slot(
                    cfg,
                    slot,
                    widget,
                    false,
                    true,
                    1,
                    "media_dial_single",
                    disk_mounts,
                ));
            }
        }
        actions
    }

    /// Handles a physical rotary dial turn/press on a 4-dial (SD+) or 6-dial (SD+ XL) deck.
    pub fn handle_dial_event(
        &mut self,
        cfg: &mut DashboardConfig,
        dial_count: usize,
        dial_idx: usize,
        event: &str,
        delta: i32,
        disk_mounts: &[(String, String)],
    ) -> Vec<InputAction> {
        let is_turn = event == "dial_turn";
        let is_press = event == "dial_press";
        if !is_turn && !is_press {
            return Vec::new();
        }

        let debounce_ms = if is_press { 50 } else { 30 };
        if self.check_debounce(dial_idx, if is_press { "press" } else { "turn" }, debounce_ms) {
            return Vec::new();
        }

        // Map physical dial index -> (Section, is_second_dial_in_section, section_has_dual_dials)
        let (sec, is_right_dial, dual) = if dial_count >= 6 {
            match dial_idx {
                0 => (SectionId::SecA, false, true),
                1 => (SectionId::SecA, true, true),
                2 => (SectionId::SecB, false, true),
                3 => (SectionId::SecB, true, true),
                4 => (SectionId::SecC, false, true),
                5 => (SectionId::SecC, true, true),
                _ => return Vec::new(),
            }
        } else {
            match dial_idx {
                0 => (SectionId::SecA, false, false),
                1 => (SectionId::SecB, false, true),
                2 => (SectionId::SecB, true, true),
                3 => (SectionId::SecC, false, false),
                _ => return Vec::new(),
            }
        };

        let is_split = cfg.section_is_split(sec);
        let dial_mode_key = if !dual {
            "media_dial_single"
        } else if is_right_dial {
            "media_dial_right"
        } else {
            "media_dial_left"
        };

        if !is_split {
            let slot = SlotKey::new(sec, SubSlot::Full);
            let widget = cfg.slot_widget(slot);
            return dispatch_to_slot(
                cfg,
                slot,
                widget,
                is_turn,
                is_press,
                if is_turn { delta } else { 1 },
                dial_mode_key,
                disk_mounts,
            );
        }

        // Split mode with 2 dedicated dials (Section B on SD+, or ALL sections on SD+ XL):
        // Left dial -> Top sub-slot; Right dial -> Bottom sub-slot (instant, zero double-click delay!)
        if dual {
            let sub = if is_right_dial {
                SubSlot::Bot
            } else {
                SubSlot::Top
            };
            let slot = SlotKey::new(sec, sub);
            let widget = cfg.slot_widget(slot);
            self.set_glow(slot, 1000);
            let mut out = vec![InputAction::RedrawOnly];
            out.extend(dispatch_to_slot(
                cfg,
                slot,
                widget,
                is_turn,
                is_press,
                if is_turn { delta } else { 1 },
                dial_mode_key,
                disk_mounts,
            ));
            return out;
        }

        // Split mode with 1 shared dial (Sections A & C on 4-dial SD+):
        // Double-click toggles focus between Top & Bottom; single-click executes focused widget.
        let focus = match sec {
            SectionId::SecA => self.sec_a_focus,
            _ => self.sec_c_focus,
        };

        if is_press {
            let now = Instant::now();
            if let Some(&prev) = self.last_push_time.get(&dial_idx) {
                let dt = now.duration_since(prev);
                if dt > Duration::from_millis(60) && dt < Duration::from_millis(380) {
                    // Double-click -> toggle focus
                    self.last_push_time.remove(&dial_idx);
                    self.pending_clicks.remove(&dial_idx);
                    let next_focus = if focus == SubSlot::Top {
                        SubSlot::Bot
                    } else {
                        SubSlot::Top
                    };
                    match sec {
                        SectionId::SecA => self.sec_a_focus = next_focus,
                        _ => self.sec_c_focus = next_focus,
                    }
                    self.set_glow(SlotKey::new(sec, next_focus), 1400);
                    return vec![InputAction::RedrawOnly];
                }
            }
            self.last_push_time.insert(dial_idx, now);
            self.pending_clicks.insert(
                dial_idx,
                PendingClick {
                    due: now + Duration::from_millis(320),
                    section: sec,
                    focus,
                },
            );
            return Vec::new();
        }

        // Turn controls currently focused sub-slot
        let slot = SlotKey::new(sec, focus);
        let widget = cfg.slot_widget(slot);
        dispatch_to_slot(cfg, slot, widget, true, false, delta, "media_dial_single", disk_mounts)
    }

    /// Handles a touchscreen tap, long tap, or swipe gesture using normalized coordinates (0..1)
    /// so it works seamlessly on both 800x100 (SD+) and 1200x100 (SD+ XL).
    pub fn handle_touch_event(
        &mut self,
        cfg: &mut DashboardConfig,
        dial_count: usize,
        event: &str,
        norm_x: f64,
        norm_y: f64,
        disk_mounts: &[(String, String)],
    ) -> Vec<InputAction> {
        if event == "swipe_left" || event == "swipe_right" {
            // Optional swipe support when user sets Ballista Touch Strip swipe mode to "Send to Action"
            let media_slot = cfg
                .active_slots()
                .into_iter()
                .find(|(_, k)| *k == WidgetKind::Media);
            if let Some((sk, _)) = media_slot {
                let pid = cfg.get_str(&sk.key_str(), "media_player_id", "auto");
                let cmd = if event == "swipe_right" {
                    "next"
                } else {
                    "previous"
                };
                return vec![InputAction::MediaTransport {
                    player_id: pid,
                    cmd,
                }];
            }
            return Vec::new();
        }

        if event != "tap" && event != "long_tap" {
            return Vec::new();
        }

        let sec = if norm_x < 0.25 {
            SectionId::SecA
        } else if norm_x < 0.75 {
            SectionId::SecB
        } else {
            SectionId::SecC
        };

        let is_split = cfg.section_is_split(sec);
        let dual = sec.has_dual_dials(dial_count);

        if !is_split {
            let slot = SlotKey::new(sec, SubSlot::Full);
            let widget = cfg.slot_widget(slot);
            let mode_key = if dual {
                "media_dial_left"
            } else {
                "media_dial_single"
            };
            return dispatch_to_slot(cfg, slot, widget, false, true, 1, mode_key, disk_mounts);
        }

        let sub = if norm_y < 0.5 {
            SubSlot::Top
        } else {
            SubSlot::Bot
        };
        let slot = SlotKey::new(sec, sub);
        if !dual {
            match sec {
                SectionId::SecA => self.sec_a_focus = sub,
                SectionId::SecC => self.sec_c_focus = sub,
                SectionId::SecB => {}
            }
        }
        self.set_glow(slot, 1200);
        let widget = cfg.slot_widget(slot);
        let mode_key = if !dual {
            "media_dial_single"
        } else if sub == SubSlot::Top {
            "media_dial_left"
        } else {
            "media_dial_right"
        };
        let mut out = vec![InputAction::RedrawOnly];
        out.extend(dispatch_to_slot(cfg, slot, widget, false, true, 1, mode_key, disk_mounts));
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_to_slot(
    cfg: &mut DashboardConfig,
    slot: SlotKey,
    widget: WidgetKind,
    is_turn: bool,
    is_push: bool,
    value: i32,
    dial_mode_key: &str,
    disk_mounts: &[(String, String)],
) -> Vec<InputAction> {
    let sk = slot.key_str();
    let step: isize = if value >= 0 { 1 } else { -1 };

    match widget {
        WidgetKind::Blank => Vec::new(),
        WidgetKind::Media => {
            let default_mode = if dial_mode_key == "media_dial_right" { 1 } else { 0 };
            let action_mode = cfg.get_usize(&sk, dial_mode_key, default_mode);
            let vol_step = cfg.get_usize(&sk, "media_vol_step", 5).clamp(1, 20) as i32;
            let vol_target = cfg.get_usize(&sk, "media_vol_target", 0);
            let player_id = cfg.get_str(&sk, "media_player_id", "auto");

            match action_mode {
                0 => {
                    // Track control
                    if is_turn {
                        let cmd = if value < 0 { "previous" } else { "next" };
                        vec![InputAction::MediaTransport { player_id, cmd }]
                    } else if is_push {
                        vec![InputAction::MediaTransport {
                            player_id,
                            cmd: "play_pause",
                        }]
                    } else {
                        Vec::new()
                    }
                }
                1 => {
                    // Volume control
                    if is_turn {
                        let mult = if value != 0 { value } else { 1 };
                        vec![InputAction::AdjustVolume {
                            delta_pct: vol_step * mult,
                            vol_target,
                            player_id,
                        }]
                    } else if is_push {
                        vec![InputAction::ToggleMute {
                            vol_target,
                            player_id,
                        }]
                    } else {
                        Vec::new()
                    }
                }
                _ => Vec::new(),
            }
        }
        WidgetKind::Cpu => {
            if is_turn {
                let cur = cfg.get_usize(&sk, "cpu_mode_idx", 0) as isize;
                let next = (cur + step).rem_euclid(3) as usize;
                cfg.set(&sk, "cpu_mode_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else if is_push {
                vec![InputAction::LaunchCommand("gnome-system-monitor".to_string())]
            } else {
                Vec::new()
            }
        }
        WidgetKind::Ram => {
            if is_turn {
                let cur = cfg.get_usize(&sk, "ram_mode_idx", 0) as isize;
                let next = (cur + step).rem_euclid(3) as usize;
                cfg.set(&sk, "ram_mode_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else if is_push {
                vec![InputAction::LaunchCommand("gnome-system-monitor".to_string())]
            } else {
                Vec::new()
            }
        }
        WidgetKind::Date => {
            if is_turn {
                let n = DATE_FORMAT_OPTIONS.len() as isize;
                let cur = cfg.get_usize(&sk, "date_format_idx", 0) as isize;
                let next = (cur + step).rem_euclid(n) as usize;
                cfg.set(&sk, "date_format_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else if is_push {
                let cmd = cfg.get_str(&sk, "date_app_cmd", "flatpak run org.gnome.Calendar");
                if cmd.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![InputAction::LaunchCommand(cmd)]
                }
            } else {
                Vec::new()
            }
        }
        WidgetKind::Disk => {
            if is_turn {
                if !disk_mounts.is_empty() {
                    let cur_p = cfg.get_str(&sk, "disk_mount_path", "/");
                    let cur_idx = disk_mounts
                        .iter()
                        .position(|(p, _)| p == &cur_p)
                        .unwrap_or(0) as isize;
                    let next_idx = (cur_idx + step).rem_euclid(disk_mounts.len() as isize) as usize;
                    let next_path = disk_mounts[next_idx].0.clone();
                    cfg.set(&sk, "disk_mount_idx", json!(next_idx));
                    cfg.set(&sk, "disk_mount_path", json!(next_path));
                    return vec![InputAction::PersistAndRedraw];
                }
                Vec::new()
            } else if is_push {
                let cur = cfg.get_usize(&sk, "disk_mode_idx", 0);
                let next = (cur + 1) % 3;
                cfg.set(&sk, "disk_mode_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else {
                Vec::new()
            }
        }
        WidgetKind::Network => {
            if is_turn {
                // Fixed legacy bug: net_mode_idx has 2 modes (0=Rates, 1=Live Graph)
                let cur = cfg.get_usize(&sk, "net_mode_idx", 0) as isize;
                let next = (cur + step).rem_euclid(2) as usize;
                cfg.set(&sk, "net_mode_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else if is_push {
                let cur = cfg.get_usize(&sk, "net_unit_idx", 0);
                cfg.set(&sk, "net_unit_idx", json!((cur + 1) % 2));
                vec![InputAction::PersistAndRedraw]
            } else {
                Vec::new()
            }
        }
        WidgetKind::Time | WidgetKind::StackedDateTime => {
            if is_turn {
                let delta = (step as i16) * 5;
                vec![InputAction::AdjustBrightness { delta }]
            } else if is_push {
                let cur = cfg.get_bool(&sk, "use_24h", false);
                cfg.set(&sk, "use_24h", json!(!cur));
                vec![InputAction::PersistAndRedraw]
            } else {
                Vec::new()
            }
        }
        WidgetKind::Weather => {
            if is_turn {
                let cur = cfg.get_usize(&sk, "weather_unit_idx", 0);
                cfg.set(&sk, "weather_unit_idx", json!((cur + 1) % 2));
                vec![InputAction::PersistAndRedraw, InputAction::ForceRefreshWeather]
            } else if is_push {
                vec![InputAction::ForceRefreshWeather]
            } else {
                Vec::new()
            }
        }
        WidgetKind::WorldClock => {
            if is_turn {
                // Cycle through the 15 preset cities (excluding "Custom Timezone...")
                let n = (WORLDCLOCK_CITIES.len().saturating_sub(1)).max(1) as isize;
                let cur = cfg.get_usize(&sk, "worldclock_city_idx", 0) as isize;
                let next = (cur + step).rem_euclid(n) as usize;
                cfg.set(&sk, "worldclock_city_idx", json!(next));
                vec![InputAction::PersistAndRedraw]
            } else if is_push {
                let cur = cfg.worldclock_view(&sk);
                cfg.set(&sk, "worldclock_view", json!(if cur == 0 { 1 } else { 0 }));
                vec![InputAction::PersistAndRedraw]
            } else {
                Vec::new()
            }
        }
    }
}

/// Spawns a detached host desktop application cleanly without blocking the plugin loop.
pub fn spawn_host_command(cmd_line: &str) {
    let trimmed = cmd_line.trim();
    if trimmed.is_empty() {
        return;
    }
    let parts = split_shell_words(trimmed);
    if parts.is_empty() {
        return;
    }
    let _ = Command::new(&parts[0])
        .args(&parts[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn split_shell_words(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in input.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_dial_split_routes_top_and_bottom_directly() {
        let (mut cfg, _) = DashboardConfig::from_raw(HashMap::new());
        let mut state = StripInputState::default();
        // On SD+ XL (6 dials), Dial 0 controls SecA Top (Time) and Dial 1 controls SecA Bot (Weather)
        let a0 = state.handle_dial_event(&mut cfg, 6, 0, "dial_turn", 1, &[]);
        assert!(a0.iter().any(|a| matches!(a, InputAction::AdjustBrightness { delta: 5 })));

        let a1 = state.handle_dial_event(&mut cfg, 6, 1, "dial_press", 0, &[]);
        assert!(a1.iter().any(|a| matches!(a, InputAction::ForceRefreshWeather)));
    }

    #[test]
    fn net_dial_turn_toggles_between_two_modes() {
        let (mut cfg, _) = DashboardConfig::from_raw(HashMap::new());
        let mut state = StripInputState::default();
        // Default SecC Bot is Network in mode 1 (Graph); turn on 6-dial Dial 5 -> mode 0 (Rates)
        let _ = state.handle_dial_event(&mut cfg, 6, 5, "dial_turn", 1, &[]);
        assert_eq!(cfg.get_usize("sec_c_bot", "net_mode_idx", 99), 0);
    }
}
