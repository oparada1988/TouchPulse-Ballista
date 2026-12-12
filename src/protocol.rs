use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct BridgeConfigRow {
    pub index: usize,
    #[serde(rename = "type")]
    pub row_type: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_true")]
    pub sensitive: bool,
    #[serde(default = "default_true")]
    pub editable: bool,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub selected: usize,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub value: f64,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub digits: u32,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub button_icon: String,
    #[serde(default)]
    pub button_label: String,
    #[serde(default)]
    pub suggested: bool,
    #[serde(default)]
    pub expanded: bool,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub inline: bool,
}

impl BridgeConfigRow {
    pub fn new(index: usize, row_type: &str, title: &str) -> Self {
        Self {
            index,
            row_type: row_type.to_string(),
            title: title.to_string(),
            subtitle: String::new(),
            visible: true,
            sensitive: true,
            editable: true,
            options: Vec::new(),
            selected: 0,
            active: false,
            text: String::new(),
            value: 0.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            digits: 0,
            color: "#ffffff".to_string(),
            button_icon: String::new(),
            button_label: String::new(),
            suggested: false,
            expanded: false,
            depth: 0,
            inline: false,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct BridgeActionStateMeta {
    pub label: String,
    #[serde(default)]
    pub default_icon: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct BridgeActionMeta {
    pub action_id: String,
    pub action_name: String,
    #[serde(default)]
    pub icon_path: String,
    #[serde(default)]
    pub icon_name: String,
    #[serde(default = "default_true")]
    pub supports_key: bool,
    #[serde(default = "default_true")]
    pub supports_dial: bool,
    #[serde(default = "default_true")]
    pub supports_touchscreen: bool,
    #[serde(default)]
    pub supports_touch_strip: bool,
    #[serde(default)]
    pub states: Vec<BridgeActionStateMeta>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize, Default)]
pub struct BridgeCommand {
    pub cmd: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub plugin_path: Option<String>,
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub action_id: Option<String>,
    #[serde(default)]
    pub settings: Option<HashMap<String, Value>>,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub delta: Option<i32>,
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub selected: Option<usize>,
    #[serde(default)]
    pub active: Option<bool>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub trigger_button: Option<bool>,
    #[serde(default)]
    pub norm_x: Option<f64>,
    #[serde(default)]
    pub norm_y: Option<f64>,
    #[serde(default)]
    pub dial_index: Option<usize>,
    #[serde(default)]
    pub x: Option<u16>,
    #[serde(default)]
    pub y: Option<u16>,
    #[serde(default)]
    pub is_long: Option<bool>,
    #[serde(default)]
    pub rows: Option<usize>,
    #[serde(default)]
    pub cols: Option<usize>,
    #[serde(default)]
    pub key_width: Option<u32>,
    #[serde(default)]
    pub key_height: Option<u32>,
    #[serde(default)]
    pub strip_width: Option<u32>,
    #[serde(default)]
    pub strip_height: Option<u32>,
    #[serde(default)]
    pub dial_count: Option<usize>,
    #[serde(default)]
    pub sleeping: Option<bool>,
    #[serde(default)]
    pub file_path: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Serialize, Clone)]
#[serde(tag = "event")]
pub enum BridgeEvent {
    #[serde(rename = "plugin_initialized")]
    PluginInitialized {
        plugin_id: String,
        plugin_name: String,
        has_settings: bool,
        selector_icon_path: String,
        selector_icon_name: String,
        actions: Vec<BridgeActionMeta>,
    },
    #[serde(rename = "plugin_init_error")]
    PluginInitError {
        plugin_id: String,
        error: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        traceback: String,
    },
    #[serde(rename = "set_frame")]
    SetFrame {
        slot: String,
        data: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        format: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        x: Option<u16>,
        #[serde(skip_serializing_if = "Option::is_none")]
        y: Option<u16>,
    },
    #[serde(rename = "set_settings")]
    SetSettings {
        slot: String,
        settings: HashMap<String, Value>,
    },
    #[serde(rename = "action_config_rows")]
    ActionConfigRows {
        slot: String,
        rows: Vec<BridgeConfigRow>,
    },
    #[serde(rename = "plugin_settings_rows")]
    PluginSettingsRows {
        plugin_id: String,
        rows: Vec<BridgeConfigRow>,
    },
    #[serde(rename = "set_brightness")]
    SetBrightness {
        #[serde(skip_serializing_if = "Option::is_none")]
        slot: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        brightness: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        delta: Option<i16>,
    },
    #[serde(rename = "highlight_dials")]
    HighlightDials {
        #[serde(skip_serializing_if = "Option::is_none")]
        slot: Option<String>,
        dials: Vec<usize>,
    },
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[derive(Clone)]
pub struct HostEmitter {
    lock: Arc<Mutex<()>>,
}

#[allow(dead_code)]
impl HostEmitter {
    pub fn new() -> Self {
        Self {
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn emit(&self, ev: &BridgeEvent) {
        if let Ok(line) = serde_json::to_string(ev) {
            let _guard = self.lock.lock().unwrap();
            let mut out = io::stdout().lock();
            let _ = out.write_all(line.as_bytes());
            let _ = out.write_all(b"\n");
            let _ = out.flush();
        }
    }

    pub fn set_frame_rgba(&self, slot: &str, width: u32, height: u32, rgba: &[u8]) {
        self.emit(&BridgeEvent::SetFrame {
            slot: slot.to_string(),
            data: encode_base64(rgba),
            format: Some("rgba".to_string()),
            width: Some(width),
            height: Some(height),
            x: None,
            y: None,
        });
    }

    pub fn set_frame_region_rgba(
        &self,
        slot: &str,
        x: u16,
        y: u16,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        self.emit(&BridgeEvent::SetFrame {
            slot: slot.to_string(),
            data: encode_base64(rgba),
            format: Some("rgba".to_string()),
            width: Some(width),
            height: Some(height),
            x: Some(x),
            y: Some(y),
        });
    }

    pub fn set_settings(&self, slot: &str, settings: HashMap<String, Value>) {
        self.emit(&BridgeEvent::SetSettings {
            slot: slot.to_string(),
            settings,
        });
    }

    pub fn action_config_rows(&self, slot: &str, rows: Vec<BridgeConfigRow>) {
        self.emit(&BridgeEvent::ActionConfigRows {
            slot: slot.to_string(),
            rows,
        });
    }

    pub fn plugin_settings_rows(&self, plugin_id: &str, rows: Vec<BridgeConfigRow>) {
        self.emit(&BridgeEvent::PluginSettingsRows {
            plugin_id: plugin_id.to_string(),
            rows,
        });
    }

    pub fn highlight_dials(&self, slot: &str, dials: Vec<usize>) {
        self.emit(&BridgeEvent::HighlightDials {
            slot: Some(slot.to_string()),
            dials,
        });
    }

    pub fn set_brightness_delta(&self, slot: &str, delta: i16) {
        self.emit(&BridgeEvent::SetBrightness {
            slot: Some(slot.to_string()),
            brightness: None,
            delta: Some(delta),
        });
    }
}
