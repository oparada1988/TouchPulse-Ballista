use crate::protocol::BridgeConfigRow;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub const PLUGIN_ID: &str = "com_oparada_TouchBarInfo";
pub const ACTION_ID: &str = "com_oparada_TouchBarInfo::TouchBarInfoAction";

pub const FULL_WIDGET_LABELS: &[&str] = &[
    "Blank / None",
    "CPU Usage",
    "Date",
    "Disk Usage",
    "Media Player",
    "Network Activity",
    "RAM Usage",
    "Stacked Date & Time",
    "Time",
    "Weather",
    "World Clock",
];

pub const SPLIT_WIDGET_LABELS: &[&str] = &[
    "Blank / None",
    "CPU Usage",
    "Date",
    "Disk Usage",
    "Media Player",
    "Network Activity",
    "RAM Usage",
    "Time",
    "Weather",
    "World Clock",
];

pub const SECTION_MODE_LABELS: &[&str] = &[
    "Full Section (100px)",
    "Split Top / Bottom (2x 50px)",
];

pub const DATE_FORMAT_OPTIONS: &[(&str, &str)] = &[
    ("%b %d, %Y", "Oct 24, 2026"),
    ("%B %d, %Y", "October 24, 2026"),
    ("%a, %b %d", "Mon, Oct 24"),
    ("%A, %b %d", "Monday, Oct 24"),
    ("%m/%d/%Y", "10/24/2026"),
    ("%d/%m/%Y", "24/10/2026"),
    ("%Y-%m-%d", "2026-10-24"),
];

pub const WEATHER_UNITS: &[&str] = &["Fahrenheit (°F)", "Celsius (°C)"];

pub const WEATHER_INTERVALS: &[(&str, u64)] = &[
    ("Every 5 minutes", 300),
    ("Every 10 minutes", 600),
    ("Every 15 minutes", 900),
    ("Every 30 minutes", 1800),
    ("Every 1 hour", 3600),
];

pub const CPU_MODES: &[&str] = &[
    "Percentage (%)",
    "Percentage & Process Count",
    "Live Activity Graph",
];

pub const NET_MODES: &[&str] = &["Download / Upload Rates", "Live Bandwidth Graph"];

pub const NET_UNITS: &[&str] = &["Bytes/s (KB/s, MB/s)", "Bits/s (Kbps, Mbps)"];

pub const RAM_MODES: &[&str] = &["Percentage (%)", "Used / Total GB", "Live Memory Graph"];

pub const DISK_MODES: &[&str] = &[
    "Percentage (%) Used",
    "Used / Total GB",
    "Mini Space Bar Graph",
];

pub const WORLDCLOCK_CITIES: &[(&str, &str, &str)] = &[
    ("London (UTC+0/+1)", "Europe/London", "London"),
    ("New York (UTC-5/-4)", "America/New_York", "New York"),
    ("Los Angeles (UTC-8/-7)", "America/Los_Angeles", "Los Angeles"),
    ("Chicago (UTC-6/-5)", "America/Chicago", "Chicago"),
    ("Denver (UTC-7/-6)", "America/Denver", "Denver"),
    ("Tokyo (UTC+9)", "Asia/Tokyo", "Tokyo"),
    ("Paris (UTC+1/+2)", "Europe/Paris", "Paris"),
    ("Berlin (UTC+1/+2)", "Europe/Berlin", "Berlin"),
    ("Sydney (UTC+10/+11)", "Australia/Sydney", "Sydney"),
    ("Auckland (UTC+12/+13)", "Pacific/Auckland", "Auckland"),
    ("Hong Kong (UTC+8)", "Asia/Hong_Kong", "Hong Kong"),
    ("Singapore (UTC+8)", "Asia/Singapore", "Singapore"),
    ("Dubai (UTC+4)", "Asia/Dubai", "Dubai"),
    ("Honolulu (UTC-10)", "Pacific/Honolulu", "Honolulu"),
    ("UTC (Universal Time)", "UTC", "UTC"),
    ("Custom Timezone...", "custom", "Custom"),
];

pub const WORLDCLOCK_VIEWS: &[&str] = &["Digital Clock Face", "Analog Clock Dial"];

pub const MEDIA_VIS_STYLES: &[&str] = &["Stepped Equalizer Bars", "Flowing Wave Curves"];

pub const MEDIA_COLOR_MODES: &[&str] = &[
    "Ballista Accent Color",
    "Custom Solid Color",
    "Dynamic Gradient (3 Colors)",
];

pub const MEDIA_DIAL_OPTIONS: &[&str] = &[
    "Media Player Control (Prev / Next / Play-Pause)",
    "Volume Control (Vol - / Vol + / Mute)",
    "Disabled (No Dial Action)",
];

pub const MEDIA_VOL_TARGETS: &[&str] = &[
    "System Master Volume (PipeWire / PulseAudio)",
    "Active Media Player (MPRIS)",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetKind {
    Blank,
    Cpu,
    Date,
    Disk,
    Media,
    Network,
    Ram,
    StackedDateTime,
    Time,
    Weather,
    WorldClock,
}

impl WidgetKind {
    pub fn from_index(idx: usize, is_full: bool) -> Self {
        if is_full {
            match idx {
                1 => Self::Cpu,
                2 => Self::Date,
                3 => Self::Disk,
                4 => Self::Media,
                5 => Self::Network,
                6 => Self::Ram,
                7 => Self::StackedDateTime,
                8 => Self::Time,
                9 => Self::Weather,
                10 => Self::WorldClock,
                _ => Self::Blank,
            }
        } else {
            match idx {
                1 => Self::Cpu,
                2 => Self::Date,
                3 => Self::Disk,
                4 => Self::Media,
                5 => Self::Network,
                6 => Self::Ram,
                7 => Self::Time,
                8 => Self::Weather,
                9 => Self::WorldClock,
                _ => Self::Blank,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionId {
    SecA,
    SecB,
    SecC,
}

impl SectionId {
    pub const ALL: [SectionId; 3] = [SectionId::SecA, SectionId::SecB, SectionId::SecC];

    pub fn prefix(self) -> &'static str {
        match self {
            Self::SecA => "sec_a",
            Self::SecB => "sec_b",
            Self::SecC => "sec_c",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::SecA => "Section A (Left)",
            Self::SecB => "Section B (Center)",
            Self::SecC => "Section C (Right)",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::SecA => "Left section widget layout and configuration",
            Self::SecB => "Center section widget layout and configuration",
            Self::SecC => "Right section widget layout and configuration",
        }
    }

    pub fn align_center(self) -> bool {
        matches!(self, Self::SecB)
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::SecA),
            1 => Some(Self::SecB),
            2 => Some(Self::SecC),
            _ => None,
        }
    }

    /// Physical dial indices mapped to this section (4-dial SD+ vs 6-dial SD+ XL).
    pub fn dial_indices(self, dial_count: usize) -> Vec<usize> {
        if dial_count >= 6 {
            match self {
                Self::SecA => vec![0, 1],
                Self::SecB => vec![2, 3],
                Self::SecC => vec![4, 5],
            }
        } else {
            match self {
                Self::SecA => vec![0],
                Self::SecB => vec![1, 2],
                Self::SecC => vec![3],
            }
        }
    }

    pub fn has_dual_dials(self, dial_count: usize) -> bool {
        self.dial_indices(dial_count).len() >= 2
    }

    /// Proportional `[x_min, y_min, x_max, y_max]` for `strip_width x strip_height`.
    /// 800x100 -> SecA 0..200, SecB 200..600, SecC 600..800.
    /// 1200x100 -> SecA 0..300, SecB 300..900, SecC 900..1200.
    pub fn bounds(self, strip_w: u32, strip_h: u32) -> Rect {
        let x1 = strip_w / 4;
        let x2 = strip_w - x1;
        match self {
            Self::SecA => Rect::new(0, 0, x1, strip_h),
            Self::SecB => Rect::new(x1, 0, x2, strip_h),
            Self::SecC => Rect::new(x2, 0, strip_w, strip_h),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubSlot {
    Full,
    Top,
    Bot,
}

impl SubSlot {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Top => "top",
            Self::Bot => "bot",
        }
    }

    pub fn is_full(self) -> bool {
        matches!(self, Self::Full)
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Full),
            1 => Some(Self::Top),
            2 => Some(Self::Bot),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlotKey {
    pub section: SectionId,
    pub sub: SubSlot,
}

impl SlotKey {
    pub const fn new(section: SectionId, sub: SubSlot) -> Self {
        Self { section, sub }
    }

    pub fn key_str(self) -> String {
        format!("{}_{}", self.section.prefix(), self.sub.suffix())
    }

    pub fn bounds(self, strip_w: u32, strip_h: u32) -> Rect {
        let sec = self.section.bounds(strip_w, strip_h);
        let mid_y = strip_h / 2;
        match self.sub {
            SubSlot::Full => sec,
            SubSlot::Top => Rect::new(sec.x_min, 0, sec.x_max, mid_y),
            SubSlot::Bot => Rect::new(sec.x_min, mid_y, sec.x_max, strip_h),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x_min: u32,
    pub y_min: u32,
    pub x_max: u32,
    pub y_max: u32,
}

impl Rect {
    pub const fn new(x_min: u32, y_min: u32, x_max: u32, y_max: u32) -> Self {
        Self {
            x_min,
            y_min,
            x_max,
            y_max,
        }
    }

    pub const fn width(self) -> u32 {
        self.x_max.saturating_sub(self.x_min)
    }

    pub const fn height(self) -> u32 {
        self.y_max.saturating_sub(self.y_min)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSettings {
    #[serde(default = "default_fps")]
    pub animation_fps: u32,
}

fn default_fps() -> u32 {
    18
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self { animation_fps: 18 }
    }
}

impl GlobalSettings {
    pub fn load(data_dir: &Path) -> Self {
        let p = data_dir.join("settings.json");
        fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<GlobalSettings>(&s).ok())
            .map(|mut g| {
                if g.animation_fps != 18 && g.animation_fps != 30 {
                    g.animation_fps = 18;
                }
                g
            })
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) {
        let _ = fs::create_dir_all(data_dir);
        let p = data_dir.join("settings.json");
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(p, s);
        }
    }

    pub fn frame_interval_ms(&self) -> u64 {
        if self.animation_fps >= 30 { 33 } else { 55 }
    }

    pub fn to_config_rows(&self) -> Vec<BridgeConfigRow> {
        let mut fps_row = BridgeConfigRow::new(0, "ComboRow", "Animation Refresh Rate");
        fps_row.subtitle =
            "18 FPS prevents USB HID buffer overrun and LCD artifacts on Stream Deck +".to_string();
        fps_row.options = vec![
            "18 FPS (Recommended — Smooth & Low USB Load)".to_string(),
            "30 FPS (High Refresh Rate)".to_string(),
        ];
        fps_row.selected = if self.animation_fps >= 30 { 1 } else { 0 };

        let mut note = BridgeConfigRow::new(1, "ActionRow", "Transparent Overlay Mode");
        note.subtitle =
            "TouchPulse renders onto a pure transparent canvas so Ballista Touch Strip wallpapers shine cleanly underneath."
                .to_string();

        vec![fps_row, note]
    }
}

#[derive(Debug, Clone)]
pub struct GeoResult {
    pub name: String,
    pub display_label: String,
    pub lat: String,
    pub lon: String,
}

/// First-run default dashboard layout (neutral defaults, zero custom wallpaper paths).
pub fn default_preset() -> HashMap<String, Value> {
    let mut m = HashMap::new();
    // Section A (Left): Split — Digital Clock (Top) + Live Weather (Bottom)
    m.insert("sec_a_mode".into(), json!(1));
    m.insert("sec_a_top_widget".into(), json!(7)); // Time (split idx 7)
    m.insert("sec_a_top_show_seconds".into(), json!(true));
    m.insert("sec_a_top_time_font_str".into(), json!("DejaVu Sans Bold 25"));
    m.insert("sec_a_bottom_widget".into(), json!(8)); // Weather (split idx 8)
    m.insert("sec_a_bot_weather_location_name".into(), json!("Miami"));
    m.insert("sec_a_bot_weather_lat".into(), json!("25.7617"));
    m.insert("sec_a_bot_weather_lon".into(), json!("-80.1918"));

    // Section B (Center): Full — Media Player (Automatic)
    m.insert("sec_b_mode".into(), json!(0));
    m.insert("sec_b_full_widget".into(), json!(4)); // Media Player
    m.insert("sec_b_full_media_player_id".into(), json!("auto"));
    m.insert("sec_b_full_media_vol_target".into(), json!(0));
    m.insert("sec_b_full_media_song_font_str".into(), json!("DejaVu Sans Bold 20"));
    m.insert("sec_b_full_media_dial_single".into(), json!(0));
    m.insert("sec_b_full_media_dial_left".into(), json!(0));
    m.insert("sec_b_full_media_dial_right".into(), json!(1));

    // Section C (Right): Split — Standalone Date (Top) + Network Live Graph (Bottom)
    m.insert("sec_c_mode".into(), json!(1));
    m.insert("sec_c_top_widget".into(), json!(2)); // Date
    m.insert("sec_c_top_date_font_color".into(), json!("#FFFFFFFF"));
    m.insert("sec_c_top_date_app_cmd".into(), json!("flatpak run org.gnome.Calendar"));
    m.insert("sec_c_bottom_widget".into(), json!(5)); // Network
    m.insert("sec_c_bot_net_mode_idx".into(), json!(1)); // Live Bandwidth Graph
    m.insert("sec_c_bot_net_unit_idx".into(), json!(0)); // Bytes/s

    // General
    m.insert("general_show_section_separators".into(), json!(true));
    m
}

#[derive(Debug, Clone)]
pub struct DashboardConfig {
    pub raw: HashMap<String, Value>,
}

impl DashboardConfig {
    pub fn from_raw(mut raw: HashMap<String, Value>) -> (Self, bool) {
        // Ignore legacy custom wallpaper setting — Ballista manages Touch Strip wallpapers natively
        raw.remove("custom_bg_path");
        let has_dashboard_keys = raw
            .keys()
            .any(|k| k.starts_with("sec_") || k.starts_with("general_"));
        if !has_dashboard_keys {
            (Self { raw: default_preset() }, true)
        } else {
            (Self { raw }, false)
        }
    }

    pub fn get_value(&self, prefix: &str, sub_key: &str) -> Option<&Value> {
        let full = format!("{prefix}_{sub_key}");
        self.raw.get(&full).or_else(|| self.raw.get(sub_key))
    }

    pub fn get_usize(&self, prefix: &str, sub_key: &str, default: usize) -> usize {
        self.get_value(prefix, sub_key)
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n as usize)
                    .or_else(|| v.as_i64().map(|n| n.max(0) as usize))
                    .or_else(|| v.as_f64().map(|n| n.max(0.0).round() as usize))
                    .or_else(|| v.as_str().and_then(|s| s.parse::<usize>().ok()))
            })
            .unwrap_or(default)
    }

    pub fn get_bool(&self, prefix: &str, sub_key: &str, default: bool) -> bool {
        self.get_value(prefix, sub_key)
            .and_then(|v| {
                v.as_bool().or_else(|| match v.as_str() {
                    Some("true" | "1" | "True") => Some(true),
                    Some("false" | "0" | "False") => Some(false),
                    _ => v.as_i64().map(|n| n != 0),
                })
            })
            .unwrap_or(default)
    }

    pub fn get_str(&self, prefix: &str, sub_key: &str, default: &str) -> String {
        self.get_value(prefix, sub_key)
            .and_then(|v| {
                v.as_str()
                    .map(|s| s.to_string())
                    .or_else(|| v.as_f64().map(|n| n.to_string()))
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .unwrap_or_else(|| default.to_string())
    }

    pub fn set(&mut self, prefix: &str, sub_key: &str, val: Value) {
        self.raw.insert(format!("{prefix}_{sub_key}"), val);
    }

    pub fn show_section_separators(&self) -> bool {
        self.get_bool("general", "show_section_separators", true)
    }

    pub fn section_is_split(&self, sec: SectionId) -> bool {
        self.get_usize(sec.prefix(), "mode", 0) == 1
    }

    pub fn slot_widget_idx(&self, slot: SlotKey) -> usize {
        let p = slot.section.prefix();
        match slot.sub {
            SubSlot::Full => self.get_usize(p, "full_widget", 0),
            SubSlot::Top => self.get_usize(p, "top_widget", 0),
            SubSlot::Bot => self.get_usize(p, "bottom_widget", 0),
        }
    }

    pub fn slot_widget(&self, slot: SlotKey) -> WidgetKind {
        WidgetKind::from_index(self.slot_widget_idx(slot), slot.sub.is_full())
    }

    pub fn active_slots(&self) -> Vec<(SlotKey, WidgetKind)> {
        let mut out = Vec::with_capacity(6);
        for sec in SectionId::ALL {
            if self.section_is_split(sec) {
                let top = SlotKey::new(sec, SubSlot::Top);
                let bot = SlotKey::new(sec, SubSlot::Bot);
                out.push((top, self.slot_widget(top)));
                out.push((bot, self.slot_widget(bot)));
            } else {
                let full = SlotKey::new(sec, SubSlot::Full);
                out.push((full, self.slot_widget(full)));
            }
        }
        out
    }

    /// World clock view mode with fallback to legacy Python typo `worldclock_view_idx`.
    pub fn worldclock_view(&self, sk: &str) -> usize {
        if self.get_value(sk, "worldclock_view").is_some() {
            self.get_usize(sk, "worldclock_view", 0)
        } else {
            self.get_usize(sk, "worldclock_view_idx", 0)
        }
    }

    /// World clock custom label with fallback to legacy Python key `worldclock_label`.
    pub fn worldclock_custom_label(&self, sk: &str) -> String {
        let v = self.get_str(sk, "worldclock_custom_label", "");
        if !v.is_empty() {
            v
        } else {
            self.get_str(sk, "worldclock_label", "")
        }
    }

    /// World clock custom timezone with fallback to legacy Python key `worldclock_tz`.
    pub fn worldclock_custom_tz(&self, sk: &str) -> String {
        let v = self.get_str(sk, "worldclock_custom_tz", "");
        if !v.is_empty() {
            v
        } else {
            self.get_str(sk, "worldclock_tz", "America/New_York")
        }
    }

    pub fn weather_targets(&self) -> Vec<(String, String, String, usize, u64)> {
        let mut out = Vec::new();
        for (sk_obj, kind) in self.active_slots() {
            if kind == WidgetKind::Weather {
                let sk = sk_obj.key_str();
                let lat = self.get_str(&sk, "weather_lat", "25.7617");
                let lon = self.get_str(&sk, "weather_lon", "-80.1918");
                let name = self.get_str(&sk, "weather_location_name", "Miami");
                let unit_idx = self.get_usize(&sk, "weather_unit_idx", 0).min(1);
                let ref_idx = self
                    .get_usize(&sk, "weather_refresh_idx", 2)
                    .min(WEATHER_INTERVALS.len() - 1);
                let interval_sec = WEATHER_INTERVALS[ref_idx].1;
                out.push((lat, lon, name, unit_idx, interval_sec));
            }
        }
        out
    }

    pub fn media_player_ids_in_use(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (sk_obj, kind) in self.active_slots() {
            if kind == WidgetKind::Media {
                let sk = sk_obj.key_str();
                let pid = self.get_str(&sk, "media_player_id", "auto");
                if seen.insert(pid.clone()) {
                    out.push(pid);
                }
            }
        }
        out
    }

    pub fn has_widget(&self, target: WidgetKind) -> bool {
        self.active_slots().iter().any(|(_, k)| *k == target)
    }

    pub fn any_seconds_displayed(&self) -> bool {
        for (sk_obj, kind) in self.active_slots() {
            let sk = sk_obj.key_str();
            match kind {
                WidgetKind::Time | WidgetKind::StackedDateTime => {
                    if self.get_bool(&sk, "show_seconds", false) {
                        return true;
                    }
                }
                WidgetKind::WorldClock => {
                    if self.get_bool(&sk, "worldclock_show_seconds", false) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }
}

/// Per-slot UI expansion state and transient geocoding search results.
#[derive(Debug, Default, Clone)]
pub struct InspectorUiState {
    pub expanded_sections: HashSet<SectionId>,
    pub expanded_subslots: HashSet<SlotKey>,
    pub expanded_subgroups: HashSet<(SlotKey, u8)>,
    pub weather_search_query: HashMap<SlotKey, String>,
    pub weather_search_results: HashMap<SlotKey, Vec<GeoResult>>,
}

// Sub-expander IDs inside a slot
const SUBEXP_STACKED_DATE: u8 = 1;
const SUBEXP_STACKED_TIME: u8 = 2;
const SUBEXP_WEATHER_FONT: u8 = 3;
const SUBEXP_MEDIA_DIALS: u8 = 4;
const SUBEXP_MEDIA_ARTIST: u8 = 5;
const SUBEXP_MEDIA_SONG: u8 = 6;

// Structured deterministic row indices:
//   0      -> Transparent info callout (static)
//   1      -> Show Section Separators
//   (sec+1)*1000 + offset:
//     +0   -> Section ExpanderRow
//     +1   -> Section Layout ComboRow
//     +2   -> Full Widget ComboRow
//     +3   -> Top Sub-ExpanderRow
//     +4   -> Top Widget ComboRow
//     +5   -> Bottom Sub-ExpanderRow
//     +6   -> Bottom Widget ComboRow
//   (sec+1)*1000 + (sub+1)*200 + local_id:
//     Date:  10..17 (+18 stacked_date expander)
//     Time:  20..27 (+28 stacked_time expander)
//     Weath: 30..40 (+35 weather_font expander)
//     CPU:   50
//     Net:   55..56
//     RAM:   60
//     Disk:  65..67 (65=mount combo, 66=inline refresh btn, 67=mode combo)
//     WClk:  70..81
//     Media: 90..124

pub const ROW_GENERAL_SEPARATORS: usize = 1;

const fn sec_row(sec: SectionId, off: usize) -> usize {
    let s = match sec {
        SectionId::SecA => 1,
        SectionId::SecB => 2,
        SectionId::SecC => 3,
    };
    s * 1000 + off
}

const fn slot_row(slot: SlotKey, local: usize) -> usize {
    let s = match slot.section {
        SectionId::SecA => 1,
        SectionId::SecB => 2,
        SectionId::SecC => 3,
    };
    let sub = match slot.sub {
        SubSlot::Full => 1,
        SubSlot::Top => 2,
        SubSlot::Bot => 3,
    };
    s * 1000 + sub * 200 + local
}

// Local field offsets inside a slot band (0..199)
const F_DATE_EXP: usize = 10;
const F_DATE_FMT: usize = 11;
const F_DATE_FONT: usize = 12;
const F_DATE_FILL_SW: usize = 13;
const F_DATE_FILL_COL: usize = 14;
const F_DATE_OUT_SW: usize = 15;
const F_DATE_OUT_COL: usize = 16;
const F_DATE_OUT_SZ: usize = 17;
const F_DATE_CAL_CMD: usize = 18;

const F_TIME_EXP: usize = 20;
const F_TIME_24H: usize = 21;
const F_TIME_SEC: usize = 22;
const F_TIME_FONT: usize = 23;
const F_TIME_FILL_SW: usize = 24;
const F_TIME_FILL_COL: usize = 25;
const F_TIME_OUT_SW: usize = 26;
const F_TIME_OUT_COL: usize = 27;
const F_TIME_OUT_SZ: usize = 28;

const F_WEATHER_QUERY: usize = 30;
const F_WEATHER_SEARCH_BTN: usize = 31;
const F_WEATHER_RESULTS: usize = 32;
const F_WEATHER_UNIT: usize = 33;
const F_WEATHER_REFRESH: usize = 34;
const F_WEATHER_FONT_EXP: usize = 35;
const F_WEATHER_FONT: usize = 36;
const F_WEATHER_FILL_SW: usize = 37;
const F_WEATHER_FILL_COL: usize = 38;
const F_WEATHER_OUT_SW: usize = 39;
const F_WEATHER_OUT_COL: usize = 40;
const F_WEATHER_OUT_SZ: usize = 41;

const F_CPU_MODE: usize = 50;
const F_NET_MODE: usize = 55;
const F_NET_UNIT: usize = 56;
const F_RAM_MODE: usize = 60;
const F_DISK_MOUNT: usize = 65;
const F_DISK_REFRESH_BTN: usize = 66;
const F_DISK_MODE: usize = 67;

const F_WC_CITY: usize = 70;
const F_WC_VIEW: usize = 71;
const F_WC_LABEL: usize = 72;
const F_WC_TZ: usize = 73;
const F_WC_SEC: usize = 74;
const F_WC_OFFSET: usize = 75;
const F_WC_FONT: usize = 76;
const F_WC_FILL_SW: usize = 77;
const F_WC_FILL_COL: usize = 78;
const F_WC_OUT_SW: usize = 79;
const F_WC_OUT_COL: usize = 80;
const F_WC_OUT_SZ: usize = 81;

const F_MEDIA_PLAYER: usize = 90;
const F_MEDIA_VIS: usize = 91;
const F_MEDIA_COLOR_MODE: usize = 92;
const F_MEDIA_SOLID_COL: usize = 93;
const F_MEDIA_GRAD_START: usize = 94;
const F_MEDIA_GRAD_MID: usize = 95;
const F_MEDIA_GRAD_END: usize = 96;
const F_MEDIA_DIALS_EXP: usize = 100;
const F_MEDIA_DIAL_LEFT: usize = 101;
const F_MEDIA_DIAL_RIGHT: usize = 102;
const F_MEDIA_DIAL_SINGLE: usize = 103;
const F_MEDIA_VOL_STEP: usize = 104;
const F_MEDIA_VOL_TARGET: usize = 105;
const F_MEDIA_ARTIST_EXP: usize = 110;
const F_MEDIA_ARTIST_FONT: usize = 111;
const F_MEDIA_ARTIST_FILL_SW: usize = 112;
const F_MEDIA_ARTIST_FILL_COL: usize = 113;
const F_MEDIA_ARTIST_OUT_SW: usize = 114;
const F_MEDIA_ARTIST_OUT_COL: usize = 115;
const F_MEDIA_ARTIST_OUT_SZ: usize = 116;
const F_MEDIA_SONG_EXP: usize = 120;
const F_MEDIA_SONG_FONT: usize = 121;
const F_MEDIA_SONG_FILL_SW: usize = 122;
const F_MEDIA_SONG_FILL_COL: usize = 123;
const F_MEDIA_SONG_OUT_SW: usize = 124;
const F_MEDIA_SONG_OUT_COL: usize = 125;
const F_MEDIA_SONG_OUT_SZ: usize = 126;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSideEffect {
    None,
    PersistAndRedraw,
    PersistRedrawAndRefreshWeather,
    SearchWeather { slot_key: SlotKey, query: String },
    RefreshDisks,
    PollMprisNow,
    UpdateHighlightsOnly,
}

impl InspectorUiState {
    /// Returns the currently highlighted slot rect on the Touch Strip (for live preview glow)
    /// and the physical dial indices to ring on Ballista's Studio Canvas.
    pub fn active_highlight(
        &self,
        cfg: &DashboardConfig,
        strip_w: u32,
        strip_h: u32,
        dial_count: usize,
    ) -> (Option<Rect>, Vec<usize>) {
        let mut rect = None;
        let mut dials = Vec::new();
        for sec in SectionId::ALL {
            if self.expanded_sections.contains(&sec) {
                dials = sec.dial_indices(dial_count);
                let sec_rect = sec.bounds(strip_w, strip_h);
                let pad_x = 2u32;
                let pad_y = 2u32;
                if !cfg.section_is_split(sec) {
                    rect = Some(Rect::new(
                        sec_rect.x_min + pad_x,
                        pad_y,
                        sec_rect.x_max.saturating_sub(pad_x),
                        strip_h.saturating_sub(pad_y),
                    ));
                } else {
                    let top_k = SlotKey::new(sec, SubSlot::Top);
                    let bot_k = SlotKey::new(sec, SubSlot::Bot);
                    let mid_y = strip_h / 2;
                    if self.expanded_subslots.contains(&top_k) {
                        rect = Some(Rect::new(
                            sec_rect.x_min + pad_x,
                            pad_y,
                            sec_rect.x_max.saturating_sub(pad_x),
                            mid_y.saturating_sub(pad_y),
                        ));
                    } else if self.expanded_subslots.contains(&bot_k) {
                        rect = Some(Rect::new(
                            sec_rect.x_min + pad_x,
                            mid_y + pad_y,
                            sec_rect.x_max.saturating_sub(pad_x),
                            strip_h.saturating_sub(pad_y),
                        ));
                    } else {
                        rect = Some(Rect::new(
                            sec_rect.x_min + pad_x,
                            pad_y,
                            sec_rect.x_max.saturating_sub(pad_x),
                            strip_h.saturating_sub(pad_y),
                        ));
                    }
                }
            }
        }
        (rect, dials)
    }
}

fn hex_for_color_row(hex: &str, fallback: &str) -> String {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 && clean.chars().take(6).all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", &clean[..6])
    } else {
        fallback.to_string()
    }
}

fn push_switch(rows: &mut Vec<BridgeConfigRow>, idx: usize, title: &str, sub: &str, active: bool, depth: u32) {
    let mut r = BridgeConfigRow::new(idx, "SwitchRow", title);
    r.subtitle = sub.to_string();
    r.active = active;
    r.depth = depth;
    rows.push(r);
}

fn push_combo(
    rows: &mut Vec<BridgeConfigRow>,
    idx: usize,
    title: &str,
    sub: &str,
    options: Vec<String>,
    selected: usize,
    depth: u32,
) {
    let mut r = BridgeConfigRow::new(idx, "ComboRow", title);
    r.subtitle = sub.to_string();
    r.selected = selected.min(options.len().saturating_sub(1));
    r.options = options;
    r.depth = depth;
    rows.push(r);
}

fn push_font(rows: &mut Vec<BridgeConfigRow>, idx: usize, title: &str, sub: &str, font: &str, depth: u32) {
    let mut r = BridgeConfigRow::new(idx, "FontRow", title);
    r.subtitle = sub.to_string();
    r.text = font.to_string();
    r.depth = depth;
    rows.push(r);
}

fn push_color(
    rows: &mut Vec<BridgeConfigRow>,
    idx: usize,
    title: &str,
    sub: &str,
    color: &str,
    sensitive: bool,
    depth: u32,
) {
    let mut r = BridgeConfigRow::new(idx, "ColorRow", title);
    r.subtitle = sub.to_string();
    r.color = hex_for_color_row(color, "#ffffff");
    r.sensitive = sensitive;
    r.depth = depth;
    rows.push(r);
}

fn push_spin(
    rows: &mut Vec<BridgeConfigRow>,
    idx: usize,
    title: &str,
    sub: &str,
    val: f64,
    min: f64,
    max: f64,
    sensitive: bool,
    depth: u32,
) {
    let mut r = BridgeConfigRow::new(idx, "SpinRow", title);
    r.subtitle = sub.to_string();
    r.value = val.clamp(min, max);
    r.min = min;
    r.max = max;
    r.step = 1.0;
    r.digits = 0;
    r.sensitive = sensitive;
    r.depth = depth;
    rows.push(r);
}

fn push_entry(rows: &mut Vec<BridgeConfigRow>, idx: usize, title: &str, sub: &str, text: &str, depth: u32) {
    let mut r = BridgeConfigRow::new(idx, "EntryRow", title);
    r.subtitle = sub.to_string();
    r.text = text.to_string();
    r.depth = depth;
    rows.push(r);
}

fn push_expander(
    rows: &mut Vec<BridgeConfigRow>,
    idx: usize,
    title: &str,
    sub: &str,
    expanded: bool,
    depth: u32,
) {
    let mut r = BridgeConfigRow::new(idx, "ExpanderRow", title);
    r.subtitle = sub.to_string();
    r.expanded = expanded;
    r.depth = depth;
    rows.push(r);
}

#[allow(clippy::too_many_arguments)]
fn append_widget_rows(
    rows: &mut Vec<BridgeConfigRow>,
    cfg: &DashboardConfig,
    ui: &InspectorUiState,
    slot: SlotKey,
    widget: WidgetKind,
    base_depth: u32,
    dial_count: usize,
    disk_mounts: &[(String, String)],
    media_players: &[(String, String)],
) {
    let sk = slot.key_str();
    let is_full = slot.sub.is_full();

    match widget {
        WidgetKind::Blank => {}
        WidgetKind::Cpu => {
            push_combo(
                rows,
                slot_row(slot, F_CPU_MODE),
                "CPU Display Mode",
                "Percentage, process count, or live graph",
                CPU_MODES.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "cpu_mode_idx", 0),
                base_depth,
            );
        }
        WidgetKind::Ram => {
            push_combo(
                rows,
                slot_row(slot, F_RAM_MODE),
                "RAM Display Mode",
                "Percentage, GB used/total, or live graph",
                RAM_MODES.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "ram_mode_idx", 0),
                base_depth,
            );
        }
        WidgetKind::Network => {
            push_combo(
                rows,
                slot_row(slot, F_NET_MODE),
                "Network Display Mode",
                "Download/upload rates or live bandwidth graph",
                NET_MODES.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "net_mode_idx", 0),
                base_depth,
            );
            push_combo(
                rows,
                slot_row(slot, F_NET_UNIT),
                "Network Speed Unit",
                "Bytes/s or Bits/s",
                NET_UNITS.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "net_unit_idx", 0),
                base_depth,
            );
        }
        WidgetKind::Disk => {
            let cur_path = cfg.get_str(&sk, "disk_mount_path", "/");
            let opts: Vec<String> = if disk_mounts.is_empty() {
                vec!["System Root (/)".to_string()]
            } else {
                disk_mounts
                    .iter()
                    .map(|(p, name)| format!("{name} ({p})"))
                    .collect()
            };
            let sel = disk_mounts
                .iter()
                .position(|(p, _)| p == &cur_path)
                .unwrap_or(0);
            push_combo(
                rows,
                slot_row(slot, F_DISK_MOUNT),
                "System Disk",
                "Storage partition to monitor",
                opts,
                sel,
                base_depth,
            );
            let mut ref_btn = BridgeConfigRow::new(slot_row(slot, F_DISK_REFRESH_BTN), "ButtonRow", "");
            ref_btn.button_label = "Refresh".to_string();
            ref_btn.subtitle = "Rescan mounted disks".to_string();
            ref_btn.depth = base_depth;
            ref_btn.inline = true;
            rows.push(ref_btn);

            push_combo(
                rows,
                slot_row(slot, F_DISK_MODE),
                "Disk Display Mode",
                "Percentage, GB used/total, or mini bar graph",
                DISK_MODES.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "disk_mode_idx", 0),
                base_depth,
            );
        }
        WidgetKind::Date => {
            append_date_fields(rows, cfg, slot, &sk, is_full, base_depth);
        }
        WidgetKind::Time => {
            append_time_fields(rows, cfg, slot, &sk, is_full, base_depth);
        }
        WidgetKind::StackedDateTime => {
            let date_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_STACKED_DATE));
            push_expander(
                rows,
                slot_row(slot, F_DATE_EXP),
                "Date Settings",
                "Format and typography for top date line",
                date_open,
                base_depth,
            );
            if date_open {
                append_date_fields(rows, cfg, slot, &sk, true, base_depth + 1);
            }

            let time_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_STACKED_TIME));
            push_expander(
                rows,
                slot_row(slot, F_TIME_EXP),
                "Time Settings",
                "Clock format and typography for bottom time line",
                time_open,
                base_depth,
            );
            if time_open {
                append_time_fields(rows, cfg, slot, &sk, true, base_depth + 1);
            }
        }
        WidgetKind::Weather => {
            let query = ui
                .weather_search_query
                .get(&slot)
                .cloned()
                .unwrap_or_else(|| cfg.get_str(&sk, "weather_location_name", "Miami"));
            push_entry(
                rows,
                slot_row(slot, F_WEATHER_QUERY),
                "City / Location",
                "Type a city name and click Search",
                &query,
                base_depth,
            );
            let mut search_btn =
                BridgeConfigRow::new(slot_row(slot, F_WEATHER_SEARCH_BTN), "ButtonRow", "");
            search_btn.button_label = "Search".to_string();
            search_btn.suggested = true;
            search_btn.depth = base_depth;
            search_btn.inline = true;
            rows.push(search_btn);

            if let Some(results) = ui.weather_search_results.get(&slot) {
                if !results.is_empty() {
                    let cur_lat = cfg.get_str(&sk, "weather_lat", "");
                    let cur_lon = cfg.get_str(&sk, "weather_lon", "");
                    let sel = results
                        .iter()
                        .position(|r| r.lat == cur_lat && r.lon == cur_lon)
                        .unwrap_or(0);
                    push_combo(
                        rows,
                        slot_row(slot, F_WEATHER_RESULTS),
                        "Matching Location",
                        "Select city from Open-Meteo results",
                        results.iter().map(|r| r.display_label.clone()).collect(),
                        sel,
                        base_depth,
                    );
                }
            }

            push_combo(
                rows,
                slot_row(slot, F_WEATHER_UNIT),
                "Temperature Unit",
                "Fahrenheit or Celsius",
                WEATHER_UNITS.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "weather_unit_idx", 0),
                base_depth,
            );
            push_combo(
                rows,
                slot_row(slot, F_WEATHER_REFRESH),
                "Refresh Interval",
                "Automatic weather update frequency",
                WEATHER_INTERVALS.iter().map(|(l, _)| (*l).to_string()).collect(),
                cfg.get_usize(&sk, "weather_refresh_idx", 2),
                base_depth,
            );

            let font_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_WEATHER_FONT));
            push_expander(
                rows,
                slot_row(slot, F_WEATHER_FONT_EXP),
                "Font Settings",
                "Typography, fill color, and stroke styling",
                font_open,
                base_depth,
            );
            if font_open {
                let d = base_depth + 1;
                push_font(
                    rows,
                    slot_row(slot, F_WEATHER_FONT),
                    "Font & Size",
                    "Font family, style, and size",
                    &cfg.get_str(&sk, "weather_font_str", "DejaVu Sans Bold 22"),
                    d,
                );
                let fill_en = cfg.get_bool(&sk, "weather_fill_enabled", true);
                push_switch(rows, slot_row(slot, F_WEATHER_FILL_SW), "Enable Font Fill", "", fill_en, d);
                push_color(
                    rows,
                    slot_row(slot, F_WEATHER_FILL_COL),
                    "Font Fill Color",
                    "",
                    &cfg.get_str(&sk, "weather_font_color", "#FFFFFFFF"),
                    fill_en,
                    d,
                );
                let out_en = cfg.get_bool(&sk, "weather_outline_enabled", false);
                push_switch(rows, slot_row(slot, F_WEATHER_OUT_SW), "Enable Text Outline", "", out_en, d);
                push_color(
                    rows,
                    slot_row(slot, F_WEATHER_OUT_COL),
                    "Outline Color",
                    "",
                    &cfg.get_str(&sk, "weather_outline_color", "#000000FF"),
                    out_en,
                    d,
                );
                push_spin(
                    rows,
                    slot_row(slot, F_WEATHER_OUT_SZ),
                    "Outline Thickness",
                    "Stroke thickness in pixels (1-10px)",
                    cfg.get_usize(&sk, "weather_outline_size", 2) as f64,
                    1.0,
                    10.0,
                    out_en,
                    d,
                );
            }
        }
        WidgetKind::WorldClock => {
            let city_idx = cfg
                .get_usize(&sk, "worldclock_city_idx", 0)
                .min(WORLDCLOCK_CITIES.len() - 1);
            push_combo(
                rows,
                slot_row(slot, F_WC_CITY),
                "Target City",
                "Select a world city or custom IANA timezone",
                WORLDCLOCK_CITIES.iter().map(|(l, _, _)| (*l).to_string()).collect(),
                city_idx,
                base_depth,
            );
            push_combo(
                rows,
                slot_row(slot, F_WC_VIEW),
                "Clock View Mode",
                "Digital text or Analog round clock face",
                WORLDCLOCK_VIEWS.iter().map(|s| (*s).to_string()).collect(),
                cfg.worldclock_view(&sk),
                base_depth,
            );
            if city_idx == WORLDCLOCK_CITIES.len() - 1 {
                push_entry(
                    rows,
                    slot_row(slot, F_WC_LABEL),
                    "Custom City Label",
                    "Optional display label (e.g. NYC, London HQ)",
                    &cfg.worldclock_custom_label(&sk),
                    base_depth,
                );
                push_entry(
                    rows,
                    slot_row(slot, F_WC_TZ),
                    "Custom IANA Timezone",
                    "e.g. Europe/Paris, Asia/Tokyo",
                    &cfg.worldclock_custom_tz(&sk),
                    base_depth,
                );
            }
            push_switch(
                rows,
                slot_row(slot, F_WC_SEC),
                "Show Seconds",
                "Include seconds in world clock display",
                cfg.get_bool(&sk, "worldclock_show_seconds", false),
                base_depth,
            );
            push_switch(
                rows,
                slot_row(slot, F_WC_OFFSET),
                "Show Time Offset & Day",
                "Display difference relative to local time",
                cfg.get_bool(&sk, "worldclock_show_offset", true),
                base_depth,
            );
            push_font(
                rows,
                slot_row(slot, F_WC_FONT),
                "Font & Size",
                "Typography for world clock",
                &cfg.get_str(&sk, "worldclock_font_str", "DejaVu Sans Bold 22"),
                base_depth,
            );
            let fill_en = cfg.get_bool(&sk, "worldclock_fill_enabled", true);
            push_switch(rows, slot_row(slot, F_WC_FILL_SW), "Enable Font Fill", "", fill_en, base_depth);
            push_color(
                rows,
                slot_row(slot, F_WC_FILL_COL),
                "Font Fill Color",
                "",
                &cfg.get_str(&sk, "worldclock_font_color", "#FFFFFFFF"),
                fill_en,
                base_depth,
            );
            let out_en = cfg.get_bool(&sk, "worldclock_outline_enabled", false);
            push_switch(rows, slot_row(slot, F_WC_OUT_SW), "Enable Text Outline", "", out_en, base_depth);
            push_color(
                rows,
                slot_row(slot, F_WC_OUT_COL),
                "Outline Color",
                "",
                &cfg.get_str(&sk, "worldclock_outline_color", "#000000FF"),
                out_en,
                base_depth,
            );
            push_spin(
                rows,
                slot_row(slot, F_WC_OUT_SZ),
                "Outline Thickness",
                "Stroke thickness in pixels (1-10px)",
                cfg.get_usize(&sk, "worldclock_outline_size", 2) as f64,
                1.0,
                10.0,
                out_en,
                base_depth,
            );
        }
        WidgetKind::Media => {
            let cur_pid = cfg.get_str(&sk, "media_player_id", "auto");
            let mut p_opts: Vec<String> = media_players.iter().map(|(_, lbl)| lbl.clone()).collect();
            let mut p_ids: Vec<String> = media_players.iter().map(|(id, _)| id.clone()).collect();
            if p_opts.is_empty() {
                p_opts.push("Active Player (Automatic)".to_string());
                p_ids.push("auto".to_string());
            }
            if !p_ids.iter().any(|id| id == &cur_pid) {
                p_ids.push(cur_pid.clone());
                p_opts.push(cur_pid.clone());
            }
            let p_sel = p_ids.iter().position(|id| id == &cur_pid).unwrap_or(0);
            push_combo(
                rows,
                slot_row(slot, F_MEDIA_PLAYER),
                "Media Player Source",
                "Auto-detect active MPRIS player or lock to one",
                p_opts,
                p_sel,
                base_depth,
            );
            push_combo(
                rows,
                slot_row(slot, F_MEDIA_VIS),
                "Visualizer Style",
                "Stepped Equalizer Bars or Flowing Wave Curves",
                MEDIA_VIS_STYLES.iter().map(|s| (*s).to_string()).collect(),
                cfg.get_usize(&sk, "media_vis_style_idx", 0),
                base_depth,
            );
            let col_mode = cfg.get_usize(&sk, "media_color_mode_idx", 0).min(2);
            push_combo(
                rows,
                slot_row(slot, F_MEDIA_COLOR_MODE),
                "Visualizer Color Mode",
                "Ballista accent, custom solid, or 3-color gradient",
                MEDIA_COLOR_MODES.iter().map(|s| (*s).to_string()).collect(),
                col_mode,
                base_depth,
            );
            if col_mode == 1 {
                push_color(
                    rows,
                    slot_row(slot, F_MEDIA_SOLID_COL),
                    "Solid Color",
                    "Color for visualizer bars or waves",
                    &cfg.get_str(&sk, "media_solid_color", "#FFFFFFFF"),
                    true,
                    base_depth,
                );
            } else if col_mode == 2 {
                push_color(
                    rows,
                    slot_row(slot, F_MEDIA_GRAD_START),
                    "Gradient Start Color",
                    "Bottom for Stepped Bars / Left for Wave Curves",
                    &cfg.get_str(&sk, "media_grad_start", "#00D2FFFF"),
                    true,
                    base_depth,
                );
                push_color(
                    rows,
                    slot_row(slot, F_MEDIA_GRAD_MID),
                    "Gradient Middle Color",
                    "Middle color of the 3-color gradient",
                    &cfg.get_str(&sk, "media_grad_mid", "#7B2CBFFF"),
                    true,
                    base_depth,
                );
                push_color(
                    rows,
                    slot_row(slot, F_MEDIA_GRAD_END),
                    "Gradient End Color",
                    "Top for Stepped Bars / Right for Wave Curves",
                    &cfg.get_str(&sk, "media_grad_end", "#FF2A6DFF"),
                    true,
                    base_depth,
                );
            }

            if is_full {
                let dials_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_MEDIA_DIALS));
                push_expander(
                    rows,
                    slot_row(slot, F_MEDIA_DIALS_EXP),
                    "Hardware Dial Controls",
                    "Configure rotary dials mapped to this section",
                    dials_open,
                    base_depth,
                );
                if dials_open {
                    let d = base_depth + 1;
                    let dial_opts: Vec<String> =
                        MEDIA_DIAL_OPTIONS.iter().map(|s| (*s).to_string()).collect();
                    if slot.section.has_dual_dials(dial_count) {
                        push_combo(
                            rows,
                            slot_row(slot, F_MEDIA_DIAL_LEFT),
                            "Left Dial Action",
                            "Left rotary dial below this section",
                            dial_opts.clone(),
                            cfg.get_usize(&sk, "media_dial_left", 0),
                            d,
                        );
                        push_combo(
                            rows,
                            slot_row(slot, F_MEDIA_DIAL_RIGHT),
                            "Right Dial Action",
                            "Right rotary dial below this section",
                            dial_opts,
                            cfg.get_usize(&sk, "media_dial_right", 1),
                            d,
                        );
                    } else {
                        push_combo(
                            rows,
                            slot_row(slot, F_MEDIA_DIAL_SINGLE),
                            "Dial Action",
                            "Rotary dial directly below this section",
                            dial_opts,
                            cfg.get_usize(&sk, "media_dial_single", 0),
                            d,
                        );
                    }
                    push_spin(
                        rows,
                        slot_row(slot, F_MEDIA_VOL_STEP),
                        "Volume Step Size",
                        "Percentage volume change per dial detent",
                        cfg.get_usize(&sk, "media_vol_step", 5) as f64,
                        1.0,
                        20.0,
                        true,
                        d,
                    );
                    push_combo(
                        rows,
                        slot_row(slot, F_MEDIA_VOL_TARGET),
                        "Volume Control Target",
                        "System audio sink or MPRIS player volume",
                        MEDIA_VOL_TARGETS.iter().map(|s| (*s).to_string()).collect(),
                        cfg.get_usize(&sk, "media_vol_target", 0),
                        d,
                    );
                }

                let artist_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_MEDIA_ARTIST));
                push_expander(
                    rows,
                    slot_row(slot, F_MEDIA_ARTIST_EXP),
                    "Artist Name Settings",
                    "Font, fill color, and outline for artist text",
                    artist_open,
                    base_depth,
                );
                if artist_open {
                    let d = base_depth + 1;
                    push_font(
                        rows,
                        slot_row(slot, F_MEDIA_ARTIST_FONT),
                        "Artist Font & Size",
                        "",
                        &cfg.get_str(&sk, "media_artist_font_str", "DejaVu Sans Bold 16"),
                        d,
                    );
                    let f_en = cfg.get_bool(&sk, "media_artist_fill_enabled", true);
                    push_switch(rows, slot_row(slot, F_MEDIA_ARTIST_FILL_SW), "Enable Artist Fill", "", f_en, d);
                    push_color(
                        rows,
                        slot_row(slot, F_MEDIA_ARTIST_FILL_COL),
                        "Artist Fill Color",
                        "",
                        &cfg.get_str(&sk, "media_artist_font_color", "#FFFFFFFF"),
                        f_en,
                        d,
                    );
                    let o_en = cfg.get_bool(&sk, "media_artist_outline_enabled", false);
                    push_switch(rows, slot_row(slot, F_MEDIA_ARTIST_OUT_SW), "Enable Artist Outline", "", o_en, d);
                    push_color(
                        rows,
                        slot_row(slot, F_MEDIA_ARTIST_OUT_COL),
                        "Artist Outline Color",
                        "",
                        &cfg.get_str(&sk, "media_artist_outline_color", "#000000FF"),
                        o_en,
                        d,
                    );
                    push_spin(
                        rows,
                        slot_row(slot, F_MEDIA_ARTIST_OUT_SZ),
                        "Artist Outline Thickness",
                        "1-10px",
                        cfg.get_usize(&sk, "media_artist_outline_size", 2) as f64,
                        1.0,
                        10.0,
                        o_en,
                        d,
                    );
                }

                let song_open = ui.expanded_subgroups.contains(&(slot, SUBEXP_MEDIA_SONG));
                push_expander(
                    rows,
                    slot_row(slot, F_MEDIA_SONG_EXP),
                    "Song Title Settings",
                    "Font, fill color, and outline for song title",
                    song_open,
                    base_depth,
                );
                if song_open {
                    let d = base_depth + 1;
                    push_font(
                        rows,
                        slot_row(slot, F_MEDIA_SONG_FONT),
                        "Song Title Font & Size",
                        "",
                        &cfg.get_str(&sk, "media_song_font_str", "DejaVu Sans Bold 18"),
                        d,
                    );
                    let f_en = cfg.get_bool(&sk, "media_song_fill_enabled", true);
                    push_switch(rows, slot_row(slot, F_MEDIA_SONG_FILL_SW), "Enable Song Title Fill", "", f_en, d);
                    push_color(
                        rows,
                        slot_row(slot, F_MEDIA_SONG_FILL_COL),
                        "Song Title Fill Color",
                        "",
                        &cfg.get_str(&sk, "media_song_font_color", "#FFFFFFFF"),
                        f_en,
                        d,
                    );
                    let o_en = cfg.get_bool(&sk, "media_song_outline_enabled", false);
                    push_switch(rows, slot_row(slot, F_MEDIA_SONG_OUT_SW), "Enable Song Title Outline", "", o_en, d);
                    push_color(
                        rows,
                        slot_row(slot, F_MEDIA_SONG_OUT_COL),
                        "Song Title Outline Color",
                        "",
                        &cfg.get_str(&sk, "media_song_outline_color", "#000000FF"),
                        o_en,
                        d,
                    );
                    push_spin(
                        rows,
                        slot_row(slot, F_MEDIA_SONG_OUT_SZ),
                        "Song Title Outline Thickness",
                        "1-10px",
                        cfg.get_usize(&sk, "media_song_outline_size", 2) as f64,
                        1.0,
                        10.0,
                        o_en,
                        d,
                    );
                }
            }
        }
    }
}

fn append_date_fields(
    rows: &mut Vec<BridgeConfigRow>,
    cfg: &DashboardConfig,
    slot: SlotKey,
    sk: &str,
    is_full: bool,
    depth: u32,
) {
    push_combo(
        rows,
        slot_row(slot, F_DATE_FMT),
        "Date Format",
        "Format style for date display",
        DATE_FORMAT_OPTIONS.iter().map(|(_, l)| (*l).to_string()).collect(),
        cfg.get_usize(sk, "date_format_idx", 0),
        depth,
    );
    let def_font = if is_full {
        "DejaVu Sans Bold 25"
    } else {
        "DejaVu Sans Bold 23"
    };
    push_font(
        rows,
        slot_row(slot, F_DATE_FONT),
        "Font & Size",
        "",
        &cfg.get_str(sk, "date_font_str", def_font),
        depth,
    );
    let fill_en = cfg.get_bool(sk, "date_fill_enabled", true);
    push_switch(rows, slot_row(slot, F_DATE_FILL_SW), "Enable Font Fill", "", fill_en, depth);
    push_color(
        rows,
        slot_row(slot, F_DATE_FILL_COL),
        "Font Fill Color",
        "",
        &cfg.get_str(sk, "date_font_color", "#FFFFFFFF"),
        fill_en,
        depth,
    );
    let out_en = cfg.get_bool(sk, "date_outline_enabled", false);
    push_switch(rows, slot_row(slot, F_DATE_OUT_SW), "Enable Text Outline", "", out_en, depth);
    push_color(
        rows,
        slot_row(slot, F_DATE_OUT_COL),
        "Outline Color",
        "",
        &cfg.get_str(sk, "date_outline_color", "#000000FF"),
        out_en,
        depth,
    );
    push_spin(
        rows,
        slot_row(slot, F_DATE_OUT_SZ),
        "Outline Thickness",
        "1-10px",
        cfg.get_usize(sk, "date_outline_size", 2) as f64,
        1.0,
        10.0,
        out_en,
        depth,
    );
    push_entry(
        rows,
        slot_row(slot, F_DATE_CAL_CMD),
        "Calendar App Command",
        "Launched on tap or dial click",
        &cfg.get_str(sk, "date_app_cmd", "flatpak run org.gnome.Calendar"),
        depth,
    );
}

fn append_time_fields(
    rows: &mut Vec<BridgeConfigRow>,
    cfg: &DashboardConfig,
    slot: SlotKey,
    sk: &str,
    is_full: bool,
    depth: u32,
) {
    push_switch(
        rows,
        slot_row(slot, F_TIME_24H),
        "Use 24-Hour Clock",
        "Switch between 12-hour (AM/PM) and 24-hour format",
        cfg.get_bool(sk, "use_24h", false),
        depth,
    );
    let show_sec = cfg.get_bool(sk, "show_seconds", false);
    push_switch(
        rows,
        slot_row(slot, F_TIME_SEC),
        "Show Seconds",
        "Include seconds in displayed time",
        show_sec,
        depth,
    );
    let def_font = if is_full {
        "DejaVu Sans Bold 45"
    } else if show_sec {
        "DejaVu Sans Bold 27"
    } else {
        "DejaVu Sans Bold 36"
    };
    push_font(
        rows,
        slot_row(slot, F_TIME_FONT),
        "Font & Size",
        "",
        &cfg.get_str(sk, "time_font_str", def_font),
        depth,
    );
    let fill_en = cfg.get_bool(sk, "time_fill_enabled", true);
    push_switch(rows, slot_row(slot, F_TIME_FILL_SW), "Enable Font Fill", "", fill_en, depth);
    push_color(
        rows,
        slot_row(slot, F_TIME_FILL_COL),
        "Font Fill Color",
        "",
        &cfg.get_str(sk, "time_font_color", "#FFFFFFFF"),
        fill_en,
        depth,
    );
    let out_en = cfg.get_bool(sk, "time_outline_enabled", false);
    push_switch(rows, slot_row(slot, F_TIME_OUT_SW), "Enable Text Outline", "", out_en, depth);
    push_color(
        rows,
        slot_row(slot, F_TIME_OUT_COL),
        "Outline Color",
        "",
        &cfg.get_str(sk, "time_outline_color", "#000000FF"),
        out_en,
        depth,
    );
    push_spin(
        rows,
        slot_row(slot, F_TIME_OUT_SZ),
        "Outline Thickness",
        "1-10px",
        cfg.get_usize(sk, "time_outline_size", 2) as f64,
        1.0,
        10.0,
        out_en,
        depth,
    );
}

pub fn build_action_config_rows(
    cfg: &DashboardConfig,
    ui: &InspectorUiState,
    dial_count: usize,
    disk_mounts: &[(String, String)],
    media_players: &[(String, String)],
) -> Vec<BridgeConfigRow> {
    let mut rows = Vec::with_capacity(48);

    // General: Section Separators (NO custom wallpaper row — Ballista owns Touch Strip wallpapers)
    push_switch(
        &mut rows,
        ROW_GENERAL_SEPARATORS,
        "Show Section Separators",
        "Floating luminescent accent lines between sections (transparent backdrop)",
        cfg.show_section_separators(),
        0,
    );

    let full_opts: Vec<String> = FULL_WIDGET_LABELS.iter().map(|s| (*s).to_string()).collect();
    let split_opts: Vec<String> = SPLIT_WIDGET_LABELS.iter().map(|s| (*s).to_string()).collect();
    let mode_opts: Vec<String> = SECTION_MODE_LABELS.iter().map(|s| (*s).to_string()).collect();

    for sec in SectionId::ALL {
        let sec_open = ui.expanded_sections.contains(&sec);
        let dial_hint = {
            let ds = sec.dial_indices(dial_count);
            if ds.len() == 1 {
                format!("{} • Dial {}", sec.subtitle(), ds[0] + 1)
            } else {
                format!(
                    "{} • Dials {} & {}",
                    sec.subtitle(),
                    ds[0] + 1,
                    ds[1] + 1
                )
            }
        };
        push_expander(
            &mut rows,
            sec_row(sec, 0),
            sec.title(),
            &dial_hint,
            sec_open,
            0,
        );
        if !sec_open {
            continue;
        }

        let is_split = cfg.section_is_split(sec);
        push_combo(
            &mut rows,
            sec_row(sec, 1),
            "Section Layout",
            "Single full widget or stacked split widgets",
            mode_opts.clone(),
            if is_split { 1 } else { 0 },
            1,
        );

        if !is_split {
            let slot = SlotKey::new(sec, SubSlot::Full);
            let w_idx = cfg.slot_widget_idx(slot).min(FULL_WIDGET_LABELS.len() - 1);
            push_combo(
                &mut rows,
                sec_row(sec, 2),
                "Select Widget",
                "Widget assigned to full 100px section",
                full_opts.clone(),
                w_idx,
                1,
            );
            append_widget_rows(
                &mut rows,
                cfg,
                ui,
                slot,
                WidgetKind::from_index(w_idx, true),
                1,
                dial_count,
                disk_mounts,
                media_players,
            );
        } else {
            let top_slot = SlotKey::new(sec, SubSlot::Top);
            let top_open = ui.expanded_subslots.contains(&top_slot);
            push_expander(
                &mut rows,
                sec_row(sec, 3),
                "Top",
                "Top 50px sub-slot widget",
                top_open,
                1,
            );
            if top_open {
                let w_idx = cfg.slot_widget_idx(top_slot).min(SPLIT_WIDGET_LABELS.len() - 1);
                push_combo(
                    &mut rows,
                    sec_row(sec, 4),
                    "Select Widget",
                    "",
                    split_opts.clone(),
                    w_idx,
                    2,
                );
                append_widget_rows(
                    &mut rows,
                    cfg,
                    ui,
                    top_slot,
                    WidgetKind::from_index(w_idx, false),
                    2,
                    dial_count,
                    disk_mounts,
                    media_players,
                );
            }

            let bot_slot = SlotKey::new(sec, SubSlot::Bot);
            let bot_open = ui.expanded_subslots.contains(&bot_slot);
            push_expander(
                &mut rows,
                sec_row(sec, 5),
                "Bottom",
                "Bottom 50px sub-slot widget",
                bot_open,
                1,
            );
            if bot_open {
                let w_idx = cfg.slot_widget_idx(bot_slot).min(SPLIT_WIDGET_LABELS.len() - 1);
                push_combo(
                    &mut rows,
                    sec_row(sec, 6),
                    "Select Widget",
                    "",
                    split_opts.clone(),
                    w_idx,
                    2,
                );
                append_widget_rows(
                    &mut rows,
                    cfg,
                    ui,
                    bot_slot,
                    WidgetKind::from_index(w_idx, false),
                    2,
                    dial_count,
                    disk_mounts,
                    media_players,
                );
            }
        }
    }

    rows
}

#[allow(clippy::too_many_arguments)]
pub fn apply_action_config_row(
    cfg: &mut DashboardConfig,
    ui: &mut InspectorUiState,
    index: usize,
    selected: Option<usize>,
    active: Option<bool>,
    text: Option<String>,
    color: Option<String>,
    value: Option<f64>,
    disk_mounts: &[(String, String)],
    media_players: &[(String, String)],
) -> ConfigSideEffect {
    if index == ROW_GENERAL_SEPARATORS {
        if let Some(a) = active {
            cfg.set("general", "show_section_separators", json!(a));
            return ConfigSideEffect::PersistAndRedraw;
        }
        return ConfigSideEffect::None;
    }

    if index < 1000 || index >= 4000 {
        return ConfigSideEffect::None;
    }

    let sec_num = (index / 1000) - 1;
    let Some(sec) = SectionId::from_index(sec_num) else {
        return ConfigSideEffect::None;
    };
    let rem = index % 1000;

    // Section-level rows (rem < 200)
    if rem < 200 {
        match rem {
            0 => {
                // Section expander toggle (accordion: opening one collapses others so highlight is unambiguous)
                let want = active.unwrap_or(!ui.expanded_sections.contains(&sec));
                ui.expanded_sections.clear();
                if want {
                    ui.expanded_sections.insert(sec);
                }
                return ConfigSideEffect::UpdateHighlightsOnly;
            }
            1 => {
                if let Some(sel) = selected {
                    cfg.set(sec.prefix(), "mode", json!(sel.min(1)));
                    return ConfigSideEffect::PersistRedrawAndRefreshWeather;
                }
            }
            2 => {
                if let Some(sel) = selected {
                    cfg.set(sec.prefix(), "full_widget", json!(sel));
                    return ConfigSideEffect::PersistRedrawAndRefreshWeather;
                }
            }
            3 => {
                let top_k = SlotKey::new(sec, SubSlot::Top);
                let bot_k = SlotKey::new(sec, SubSlot::Bot);
                let want = active.unwrap_or(!ui.expanded_subslots.contains(&top_k));
                if want {
                    ui.expanded_subslots.insert(top_k);
                    ui.expanded_subslots.remove(&bot_k);
                } else {
                    ui.expanded_subslots.remove(&top_k);
                }
                return ConfigSideEffect::UpdateHighlightsOnly;
            }
            4 => {
                if let Some(sel) = selected {
                    cfg.set(sec.prefix(), "top_widget", json!(sel));
                    return ConfigSideEffect::PersistRedrawAndRefreshWeather;
                }
            }
            5 => {
                let top_k = SlotKey::new(sec, SubSlot::Top);
                let bot_k = SlotKey::new(sec, SubSlot::Bot);
                let want = active.unwrap_or(!ui.expanded_subslots.contains(&bot_k));
                if want {
                    ui.expanded_subslots.insert(bot_k);
                    ui.expanded_subslots.remove(&top_k);
                } else {
                    ui.expanded_subslots.remove(&bot_k);
                }
                return ConfigSideEffect::UpdateHighlightsOnly;
            }
            6 => {
                if let Some(sel) = selected {
                    cfg.set(sec.prefix(), "bottom_widget", json!(sel));
                    return ConfigSideEffect::PersistRedrawAndRefreshWeather;
                }
            }
            _ => {}
        }
        return ConfigSideEffect::None;
    }

    let sub_band = (rem / 200).saturating_sub(1);
    let Some(sub) = SubSlot::from_index(sub_band) else {
        return ConfigSideEffect::None;
    };
    let field = rem % 200;
    let slot = SlotKey::new(sec, sub);
    let sk = slot.key_str();

    let toggle_subexp = |ui: &mut InspectorUiState, id: u8| {
        let key = (slot, id);
        let want = active.unwrap_or(!ui.expanded_subgroups.contains(&key));
        if want {
            ui.expanded_subgroups.insert(key);
        } else {
            ui.expanded_subgroups.remove(&key);
        }
        ConfigSideEffect::UpdateHighlightsOnly
    };

    let norm_hex = |c: String| -> String {
        let clean = c.trim().trim_start_matches('#');
        if clean.len() == 6 {
            format!("#{}FF", clean.to_ascii_uppercase())
        } else {
            format!("#{}", clean.to_ascii_uppercase())
        }
    };

    match field {
        // Date
        F_DATE_EXP => toggle_subexp(ui, SUBEXP_STACKED_DATE),
        F_DATE_FMT => {
            if let Some(sel) = selected {
                cfg.set(&sk, "date_format_idx", json!(sel));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "date_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "date_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "date_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "date_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "date_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "date_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DATE_CAL_CMD => {
            if let Some(t) = text {
                cfg.set(&sk, "date_app_cmd", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }

        // Time
        F_TIME_EXP => toggle_subexp(ui, SUBEXP_STACKED_TIME),
        F_TIME_24H => {
            if let Some(a) = active {
                cfg.set(&sk, "use_24h", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_SEC => {
            if let Some(a) = active {
                cfg.set(&sk, "show_seconds", json!(a));
                if !slot.sub.is_full() {
                    let cur = cfg.get_str(&sk, "time_font_str", "");
                    if cur.is_empty()
                        || cur == "DejaVu Sans Bold 36"
                        || cur == "DejaVu Sans Bold 27"
                    {
                        let next_f = if a {
                            "DejaVu Sans Bold 27"
                        } else {
                            "DejaVu Sans Bold 36"
                        };
                        cfg.set(&sk, "time_font_str", json!(next_f));
                    }
                }
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "time_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "time_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "time_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "time_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "time_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_TIME_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "time_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }

        // Weather
        F_WEATHER_QUERY => {
            if let Some(t) = text {
                ui.weather_search_query.insert(slot, t);
            }
            ConfigSideEffect::None
        }
        F_WEATHER_RESULTS => {
            if let Some(sel) = selected {
                if let Some(res) = ui
                    .weather_search_results
                    .get(&slot)
                    .and_then(|v| v.get(sel))
                    .cloned()
                {
                    cfg.set(&sk, "weather_location_name", json!(res.name));
                    cfg.set(&sk, "weather_lat", json!(res.lat));
                    cfg.set(&sk, "weather_lon", json!(res.lon));
                    ui.weather_search_query.insert(slot, res.name);
                    return ConfigSideEffect::PersistRedrawAndRefreshWeather;
                }
            }
            ConfigSideEffect::None
        }
        F_WEATHER_UNIT => {
            if let Some(sel) = selected {
                cfg.set(&sk, "weather_unit_idx", json!(sel.min(1)));
                return ConfigSideEffect::PersistRedrawAndRefreshWeather;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_REFRESH => {
            if let Some(sel) = selected {
                cfg.set(&sk, "weather_refresh_idx", json!(sel.min(WEATHER_INTERVALS.len() - 1)));
                return ConfigSideEffect::PersistRedrawAndRefreshWeather;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_FONT_EXP => toggle_subexp(ui, SUBEXP_WEATHER_FONT),
        F_WEATHER_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "weather_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "weather_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "weather_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "weather_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "weather_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WEATHER_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "weather_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }

        // System Monitors
        F_CPU_MODE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "cpu_mode_idx", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_NET_MODE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "net_mode_idx", json!(sel.min(1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_NET_UNIT => {
            if let Some(sel) = selected {
                cfg.set(&sk, "net_unit_idx", json!(sel.min(1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_RAM_MODE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "ram_mode_idx", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_DISK_MOUNT => {
            if let Some(sel) = selected {
                if let Some((path, _)) = disk_mounts.get(sel) {
                    cfg.set(&sk, "disk_mount_idx", json!(sel));
                    cfg.set(&sk, "disk_mount_path", json!(path));
                    return ConfigSideEffect::PersistAndRedraw;
                }
            }
            ConfigSideEffect::None
        }
        F_DISK_MODE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "disk_mode_idx", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }

        // World Clock
        F_WC_CITY => {
            if let Some(sel) = selected {
                cfg.set(&sk, "worldclock_city_idx", json!(sel.min(WORLDCLOCK_CITIES.len() - 1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_VIEW => {
            if let Some(sel) = selected {
                cfg.set(&sk, "worldclock_view", json!(sel.min(1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_LABEL => {
            if let Some(t) = text {
                cfg.set(&sk, "worldclock_custom_label", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_TZ => {
            if let Some(t) = text {
                cfg.set(&sk, "worldclock_custom_tz", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_SEC => {
            if let Some(a) = active {
                cfg.set(&sk, "worldclock_show_seconds", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_OFFSET => {
            if let Some(a) = active {
                cfg.set(&sk, "worldclock_show_offset", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "worldclock_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "worldclock_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "worldclock_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "worldclock_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "worldclock_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_WC_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "worldclock_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }

        // Media Player
        F_MEDIA_PLAYER => {
            if let Some(sel) = selected {
                let mut ids: Vec<String> = media_players.iter().map(|(id, _)| id.clone()).collect();
                if ids.is_empty() {
                    ids.push("auto".to_string());
                }
                let cur_pid = cfg.get_str(&sk, "media_player_id", "auto");
                if !ids.iter().any(|id| id == &cur_pid) {
                    ids.push(cur_pid);
                }
                let pid = ids.get(sel).cloned().unwrap_or_else(|| "auto".to_string());
                cfg.set(&sk, "media_player_id", json!(pid));
                return ConfigSideEffect::PollMprisNow;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_VIS => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_vis_style_idx", json!(sel.min(1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_COLOR_MODE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_color_mode_idx", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SOLID_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "media_solid_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_GRAD_START => {
            if let Some(c) = color {
                cfg.set(&sk, "media_grad_start", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_GRAD_MID => {
            if let Some(c) = color {
                cfg.set(&sk, "media_grad_mid", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_GRAD_END => {
            if let Some(c) = color {
                cfg.set(&sk, "media_grad_end", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_DIALS_EXP => toggle_subexp(ui, SUBEXP_MEDIA_DIALS),
        F_MEDIA_DIAL_LEFT => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_dial_left", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_DIAL_RIGHT => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_dial_right", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_DIAL_SINGLE => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_dial_single", json!(sel.min(2)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_VOL_STEP => {
            if let Some(v) = value {
                cfg.set(&sk, "media_vol_step", json!(v.round().clamp(1.0, 20.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_VOL_TARGET => {
            if let Some(sel) = selected {
                cfg.set(&sk, "media_vol_target", json!(sel.min(1)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_EXP => toggle_subexp(ui, SUBEXP_MEDIA_ARTIST),
        F_MEDIA_ARTIST_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "media_artist_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "media_artist_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "media_artist_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "media_artist_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "media_artist_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_ARTIST_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "media_artist_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_EXP => toggle_subexp(ui, SUBEXP_MEDIA_SONG),
        F_MEDIA_SONG_FONT => {
            if let Some(t) = text {
                cfg.set(&sk, "media_song_font_str", json!(t));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_FILL_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "media_song_fill_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_FILL_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "media_song_font_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_OUT_SW => {
            if let Some(a) = active {
                cfg.set(&sk, "media_song_outline_enabled", json!(a));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_OUT_COL => {
            if let Some(c) = color {
                cfg.set(&sk, "media_song_outline_color", json!(norm_hex(c)));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        F_MEDIA_SONG_OUT_SZ => {
            if let Some(v) = value {
                cfg.set(&sk, "media_song_outline_size", json!(v.round().clamp(1.0, 10.0) as u32));
                return ConfigSideEffect::PersistAndRedraw;
            }
            ConfigSideEffect::None
        }
        _ => ConfigSideEffect::None,
    }
}

pub fn trigger_action_config_button(
    cfg: &DashboardConfig,
    ui: &InspectorUiState,
    index: usize,
) -> ConfigSideEffect {
    if index < 1000 || index >= 4000 {
        return ConfigSideEffect::None;
    }
    let sec_num = (index / 1000) - 1;
    let Some(sec) = SectionId::from_index(sec_num) else {
        return ConfigSideEffect::None;
    };
    let rem = index % 1000;
    if rem < 200 {
        return ConfigSideEffect::None;
    }
    let sub_band = (rem / 200).saturating_sub(1);
    let Some(sub) = SubSlot::from_index(sub_band) else {
        return ConfigSideEffect::None;
    };
    let field = rem % 200;
    let slot = SlotKey::new(sec, sub);
    let sk = slot.key_str();

    match field {
        F_WEATHER_SEARCH_BTN => {
            let query = ui
                .weather_search_query
                .get(&slot)
                .cloned()
                .unwrap_or_else(|| cfg.get_str(&sk, "weather_location_name", ""))
                .trim()
                .to_string();
            if query.is_empty() {
                ConfigSideEffect::None
            } else {
                ConfigSideEffect::SearchWeather {
                    slot_key: slot,
                    query,
                }
            }
        }
        F_DISK_REFRESH_BTN => ConfigSideEffect::RefreshDisks,
        _ => ConfigSideEffect::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proportional_section_bounds_sd_plus_and_xl() {
        assert_eq!(SectionId::SecA.bounds(800, 100), Rect::new(0, 0, 200, 100));
        assert_eq!(SectionId::SecB.bounds(800, 100), Rect::new(200, 0, 600, 100));
        assert_eq!(SectionId::SecC.bounds(800, 100), Rect::new(600, 0, 800, 100));

        assert_eq!(SectionId::SecA.bounds(1200, 100), Rect::new(0, 0, 300, 100));
        assert_eq!(SectionId::SecB.bounds(1200, 100), Rect::new(300, 0, 900, 100));
        assert_eq!(SectionId::SecC.bounds(1200, 100), Rect::new(900, 0, 1200, 100));
    }

    #[test]
    fn dial_mapping_4_and_6_dials() {
        assert_eq!(SectionId::SecA.dial_indices(4), vec![0]);
        assert_eq!(SectionId::SecB.dial_indices(4), vec![1, 2]);
        assert_eq!(SectionId::SecC.dial_indices(4), vec![3]);

        assert_eq!(SectionId::SecA.dial_indices(6), vec![0, 1]);
        assert_eq!(SectionId::SecB.dial_indices(6), vec![2, 3]);
        assert_eq!(SectionId::SecC.dial_indices(6), vec![4, 5]);
    }

    #[test]
    fn default_preset_applies_when_only_host_metadata_keys_present() {
        let mut raw = HashMap::new();
        raw.insert("icon_name".into(), json!("view-dual-symbolic"));
        let (cfg, applied) = DashboardConfig::from_raw(raw);
        assert!(applied);
        assert!(cfg.has_widget(WidgetKind::Media));
        assert!(cfg.show_section_separators());
    }

    #[test]
    fn default_preset_has_no_wallpaper_and_valid_widgets() {
        let (cfg, applied) = DashboardConfig::from_raw(HashMap::new());
        assert!(applied);
        assert!(!cfg.raw.contains_key("custom_bg_path"));
        assert!(cfg.show_section_separators());
        assert_eq!(cfg.slot_widget(SlotKey::new(SectionId::SecA, SubSlot::Top)), WidgetKind::Time);
        assert_eq!(cfg.slot_widget(SlotKey::new(SectionId::SecA, SubSlot::Bot)), WidgetKind::Weather);
        assert_eq!(cfg.slot_widget(SlotKey::new(SectionId::SecB, SubSlot::Full)), WidgetKind::Media);
        assert_eq!(cfg.slot_widget(SlotKey::new(SectionId::SecC, SubSlot::Top)), WidgetKind::Date);
        assert_eq!(cfg.slot_widget(SlotKey::new(SectionId::SecC, SubSlot::Bot)), WidgetKind::Network);
    }

    #[test]
    fn legacy_custom_bg_path_stripped_and_worldclock_fallbacks_work() {
        let mut raw = HashMap::new();
        raw.insert("custom_bg_path".into(), json!("/mnt/Stuff/Streamdeck Icons/bitmap2.png"));
        raw.insert("sec_a_full_worldclock_view_idx".into(), json!(1));
        raw.insert("sec_a_full_worldclock_label".into(), json!("Tokyo HQ"));
        raw.insert("sec_a_full_worldclock_tz".into(), json!("Asia/Tokyo"));
        let (cfg, applied) = DashboardConfig::from_raw(raw);
        assert!(!applied);
        assert!(!cfg.raw.contains_key("custom_bg_path"));
        assert_eq!(cfg.worldclock_view("sec_a_full"), 1);
        assert_eq!(cfg.worldclock_custom_label("sec_a_full"), "Tokyo HQ");
        assert_eq!(cfg.worldclock_custom_tz("sec_a_full"), "Asia/Tokyo");
    }

    #[test]
    fn inspector_rows_contain_no_wallpaper_and_expand_cleanly() {
        let (mut cfg, _) = DashboardConfig::from_raw(HashMap::new());
        let mut ui = InspectorUiState::default();
        let rows = build_action_config_rows(&cfg, &ui, 4, &[("/".into(), "System Root".into())], &[]);
        assert!(!rows.iter().any(|r| r.title.to_lowercase().contains("wallpaper")));

        let eff = apply_action_config_row(
            &mut cfg,
            &mut ui,
            sec_row(SectionId::SecB, 0),
            None,
            Some(true),
            None,
            None,
            None,
            &[],
            &[],
        );
        assert_eq!(eff, ConfigSideEffect::UpdateHighlightsOnly);
        let (rect, dials) = ui.active_highlight(&cfg, 800, 100, 4);
        assert_eq!(rect, Some(Rect::new(202, 2, 598, 98)));
        assert_eq!(dials, vec![1, 2]);
    }
}
