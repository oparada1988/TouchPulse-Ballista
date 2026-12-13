use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use zbus::zvariant::{OwnedValue, Value};
use zbus::Connection;

const NUM_VIS_BARS: usize = 32;

#[derive(Debug, Clone)]
pub struct MediaTrackState {
    pub title: String,
    pub artist: String,
    #[allow(dead_code)]
    pub album: String,
    pub art_url: String,
    pub status: String, // "Playing", "Paused", "Stopped"
    pub identity: String,
    pub bus_name: Option<String>,
    pub position_sec: f64,
    pub length_sec: f64,
    pub polled_at: Instant,
}

impl Default for MediaTrackState {
    fn default() -> Self {
        Self {
            title: "No Media Playing".to_string(),
            artist: "TouchPulse".to_string(),
            album: String::new(),
            art_url: String::new(),
            status: "Stopped".to_string(),
            identity: String::new(),
            bus_name: None,
            position_sec: 0.0,
            length_sec: 0.0,
            polled_at: Instant::now(),
        }
    }
}

impl MediaTrackState {
    pub fn estimated_position_sec(&self) -> f64 {
        let mut pos = self.position_sec.max(0.0);
        if self.status == "Playing" {
            pos += self.polled_at.elapsed().as_secs_f64();
        }
        if self.length_sec > 0.0 {
            pos.clamp(0.0, self.length_sec)
        } else {
            pos
        }
    }

    pub fn progress_ratio(&self) -> f64 {
        if self.length_sec > 0.0 {
            (self.estimated_position_sec() / self.length_sec).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn pos_len_strings(&self) -> (String, String) {
        let pos = self.estimated_position_sec().max(0.0) as u64;
        let pos_s = format!("{}:{:02}", pos / 60, pos % 60);
        let len_s = if self.length_sec > 0.0 {
            let l = self.length_sec as u64;
            format!("{}:{:02}", l / 60, l % 60)
        } else {
            "--:--".to_string()
        };
        (pos_s, len_s)
    }
}

#[derive(Debug, Clone)]
pub struct VisualizerEngine {
    pub heights: Vec<f32>,
    speeds: Vec<f32>,
    phases: Vec<f32>,
    pub tick: u64,
}

impl Default for VisualizerEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerEngine {
    pub fn new() -> Self {
        // Deterministic pseudo-random harmonic offsets per bar (organic, smooth, no rand crate needed)
        let mut speeds = Vec::with_capacity(NUM_VIS_BARS);
        let mut phases = Vec::with_capacity(NUM_VIS_BARS);
        for i in 0..NUM_VIS_BARS {
            let h1 = ((i as u32).wrapping_mul(2654435761) >> 16) as f32 / 65535.0;
            let h2 = ((i as u32 + 17).wrapping_mul(2246822519) >> 16) as f32 / 65535.0;
            speeds.push(0.75 + h1 * 0.60);
            phases.push(h2 * std::f32::consts::TAU);
        }
        Self {
            heights: vec![0.04; NUM_VIS_BARS],
            speeds,
            phases,
            tick: 0,
        }
    }

    /// Advances visualizer physics; returns `true` if bars are still moving/decaying.
    pub fn step(&mut self, is_playing: bool) -> bool {
        let num_bars = self.heights.len();
        if is_playing {
            self.tick = self.tick.wrapping_add(1);
            let t = self.tick as f32 * 0.12;
            let beat_main = (t * 1.8).sin().powi(6) * 0.55;
            let beat_sub = (t * 0.9 + 1.2).sin().powi(4) * 0.35;
            let beat_off = (t * 3.6 + 0.4).sin().powi(8) * 0.25;
            let total_beat = beat_main + beat_sub + beat_off;

            for i in 0..num_bars {
                let norm_idx = i as f32 / (num_bars.saturating_sub(1).max(1) as f32);
                let speed = self.speeds[i];
                let phase = self.phases[i];

                let h_bass = total_beat * (1.2 - norm_idx * 0.9)
                    + (t * 1.4 * speed + phase).sin() * 0.22
                    + (t * 0.7 - norm_idx * 3.0).cos() * 0.15;
                let h_mid = 0.28
                    + (t * 2.1 * speed + phase).sin() * 0.25
                    + (t * 1.1 + norm_idx * 5.0).cos() * 0.18
                    + total_beat * 0.22;
                let h_high = 0.18
                    + (t * 3.4 * speed + phase).sin() * 0.22
                    + (t * 5.2 - norm_idx * 8.0).sin() * 0.14
                    + beat_off * 0.35;

                let raw_energy = if norm_idx < 0.35 {
                    let b = norm_idx / 0.35;
                    h_bass * (1.0 - b) + h_mid * b
                } else if norm_idx < 0.70 {
                    let b = (norm_idx - 0.35) / 0.35;
                    h_mid * (1.0 - b) + h_high * b
                } else {
                    h_high
                };

                let ripple = (t * 2.0 - norm_idx * std::f32::consts::PI * 3.0).sin() * 0.08;
                let target = (raw_energy + ripple).clamp(0.06, 0.96);

                if target > self.heights[i] {
                    self.heights[i] = self.heights[i] * 0.35 + target * 0.65;
                } else {
                    self.heights[i] = (self.heights[i] * 0.86 + target * 0.14).max(0.05);
                }
            }
            true
        } else {
            self.tick = 0;
            let mut still_moving = false;
            for h in &mut self.heights {
                if *h > 0.045 {
                    *h = (*h * 0.80).max(0.04);
                    still_moving = true;
                } else {
                    *h = 0.04;
                }
            }
            still_moving
        }
    }
}

#[derive(Debug, Clone)]
pub struct BusPlayerInfo {
    pub bus_name: String,
    pub short_id: String,
    pub identity: String,
    pub state: MediaTrackState,
}

#[derive(Default)]
pub struct MprisStore {
    pub bus_players: Vec<BusPlayerInfo>,
    pub available_players: Vec<(String, String)>,
    pub last_active_bus: Option<String>,
    pub unresponsive_until: HashMap<String, Instant>,
    pub art_raw_cache: HashMap<String, image::RgbaImage>,
    pub art_in_flight: HashSet<String>,
    pub art_failed_at: HashMap<String, Instant>,
    pub mpris_saved_vol: f64,
}

impl MprisStore {
    pub fn new() -> Self {
        let mut s = Self {
            mpris_saved_vol: 0.5,
            ..Default::default()
        };
        s.rebuild_player_options();
        s
    }

    pub fn update_bus_players(&mut self, players: Vec<BusPlayerInfo>) {
        // Any bus that responded cleanly is no longer backed off
        for p in &players {
            self.unresponsive_until.remove(&p.bus_name);
        }
        self.bus_players = players;
        if let Some(p) = self
            .bus_players
            .iter()
            .find(|p| p.state.status == "Playing")
        {
            self.last_active_bus = Some(p.bus_name.clone());
        }
        self.rebuild_player_options();
    }

    /// Returns bus names currently in temporary cooldown after timing out,
    /// pruning any expired cooldowns so recovered players are re-probed.
    pub fn active_backoff_buses(&mut self) -> HashSet<String> {
        let now = Instant::now();
        self.unresponsive_until.retain(|_, until| *until > now);
        self.unresponsive_until.keys().cloned().collect()
    }

    /// Places unresponsive MPRIS bus names (e.g. idle Flatpak services that drop
    /// `Properties.Get` calls) in a 20-second cooldown so they cannot stall polling.
    pub fn record_timed_out_buses(&mut self, timed_out: &[String]) {
        if timed_out.is_empty() {
            return;
        }
        let until = Instant::now() + Duration::from_secs(20);
        for bus in timed_out {
            self.unresponsive_until.insert(bus.clone(), until);
        }
    }

    pub fn resolve_for_player_id(&self, player_id: &str) -> MediaTrackState {
        let pid = player_id.trim().to_ascii_lowercase();
        if !pid.is_empty() && pid != "auto" {
            if let Some(found) = self.bus_players.iter().find(|p| {
                p.bus_name.to_ascii_lowercase().contains(&pid)
                    || p.short_id.to_ascii_lowercase().contains(&pid)
                    || p.identity.to_ascii_lowercase().contains(&pid)
            }) {
                return found.state.clone();
            }
            let mut empty = MediaTrackState::default();
            let mut chars = pid.chars();
            if let Some(f) = chars.next() {
                empty.identity = format!("{}{}", f.to_uppercase(), chars.as_str());
            }
            return empty;
        }

        // Auto-detect: Playing > remembered last_active > Paused > first available
        if let Some(p) = self
            .bus_players
            .iter()
            .find(|p| p.state.status == "Playing")
        {
            return p.state.clone();
        }
        if let Some(ref last) = self.last_active_bus {
            if let Some(p) = self.bus_players.iter().find(|p| &p.bus_name == last) {
                return p.state.clone();
            }
        }
        if let Some(p) = self
            .bus_players
            .iter()
            .find(|p| p.state.status == "Paused")
        {
            return p.state.clone();
        }
        self.bus_players
            .first()
            .map(|p| p.state.clone())
            .unwrap_or_default()
    }

    pub fn resolve_bus_name(&self, player_id: &str) -> Option<String> {
        self.resolve_for_player_id(player_id).bus_name
    }

    fn rebuild_player_options(&mut self) {
        let mut detected = vec![("auto".to_string(), "Active Player (Automatic)".to_string())];
        let mut seen = HashSet::new();
        seen.insert("auto".to_string());

        let desktop_files = scan_desktop_filenames();
        let known: &[(&str, &str, &[&str])] = &[
            ("spotify", "Spotify", &["spotify"]),
            ("chrome", "Chrome / Chromium", &["google-chrome", "chromium", "brave"]),
            ("firefox", "Firefox", &["firefox", "zen"]),
            ("vlc", "VLC Media Player", &["vlc"]),
            ("rhythmbox", "Rhythmbox", &["rhythmbox"]),
            ("cider", "Cider", &["cider"]),
            ("amberol", "Amberol", &["amberol"]),
            ("celluloid", "Celluloid", &["celluloid"]),
        ];

        for &(key, label, pats) in known {
            let found = desktop_files
                .iter()
                .any(|f| pats.iter().any(|p| f.contains(p)));
            if found && seen.insert(key.to_string()) {
                detected.push((key.to_string(), label.to_string()));
            }
        }

        for bp in &self.bus_players {
            let bkey = bp.short_id.to_ascii_lowercase();
            let already = seen.iter().any(|sk| sk.contains(&bkey) || bkey.contains(sk));
            if !already {
                seen.insert(bkey.clone());
                detected.push((bkey, bp.identity.clone()));
            }
        }

        self.available_players = detected;
    }

    pub fn lookup_art(&self, raw_url: &str) -> Option<&image::RgbaImage> {
        let norm = normalize_art_url(raw_url);
        if norm.is_empty() {
            return None;
        }
        self.art_raw_cache.get(&norm)
    }

    pub fn should_fetch_art(&self, raw_url: &str) -> Option<String> {
        let norm = normalize_art_url(raw_url);
        if norm.is_empty() || self.art_raw_cache.contains_key(&norm) || self.art_in_flight.contains(&norm)
        {
            return None;
        }
        if let Some(failed_at) = self.art_failed_at.get(&norm) {
            if failed_at.elapsed() < Duration::from_secs(30) {
                return None;
            }
        }
        Some(norm)
    }
}

pub fn normalize_art_url(art_url: &str) -> String {
    let trimmed = art_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(id) = trimmed.strip_prefix("spotify:image:") {
        return format!("https://i.scdn.co/image/{id}");
    }
    if trimmed.contains("open.spotify.com/image/") {
        if let Some(id) = trimmed.rsplit('/').next() {
            return format!("https://i.scdn.co/image/{id}");
        }
    }
    trimmed.to_string()
}

fn scan_desktop_filenames() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        "/usr/share/applications".to_string(),
        "/usr/local/share/applications".to_string(),
        "/var/lib/flatpak/exports/share/applications".to_string(),
        format!("{home}/.local/share/applications"),
        format!("{home}/.local/share/flatpak/exports/share/applications"),
    ];
    let mut out = Vec::new();
    for d in dirs {
        if let Ok(entries) = fs::read_dir(&d) {
            for e in entries.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if name.ends_with(".desktop") {
                        out.push(name.to_ascii_lowercase());
                    }
                }
            }
        }
    }
    out
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Ok(s_hex),) = (std::str::from_utf8(&bytes[i + 1..i + 3]),) {
                if let Ok(v) = u8::from_str_radix(s_hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn decode_base64_simple(input: &str) -> Option<Vec<u8>> {
    const TABLE: [i8; 256] = {
        let mut t = [-1i8; 256];
        let mut i = 0u8;
        while i < 26 {
            t[(b'A' + i) as usize] = i as i8;
            t[(b'a' + i) as usize] = (i + 26) as i8;
            i += 1;
        }
        let mut d = 0u8;
        while d < 10 {
            t[(b'0' + d) as usize] = (d + 52) as i8;
            d += 1;
        }
        t[b'+' as usize] = 62;
        t[b'/' as usize] = 63;
        t
    };
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for &b in input.as_bytes() {
        if b == b'=' || b.is_ascii_whitespace() {
            continue;
        }
        let v = TABLE[b as usize];
        if v < 0 {
            return None;
        }
        buf = (buf << 6) | (v as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

pub async fn fetch_media_art(
    client: &reqwest::Client,
    cache_dir: &Path,
    art_url: &str,
) -> Option<image::RgbaImage> {
    let url = normalize_art_url(art_url);
    if url.is_empty() {
        return None;
    }

    if let Some(rest) = url.strip_prefix("file://") {
        let path = percent_decode(rest);
        let bytes = fs::read(&path).ok()?;
        return image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8());
    }

    if Path::new(&url).is_absolute() && Path::new(&url).is_file() {
        let bytes = fs::read(&url).ok()?;
        return image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8());
    }

    if url.starts_with("data:image") {
        let (_, b64) = url.split_once(',')?;
        let bytes = decode_base64_simple(b64)?;
        return image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8());
    }

    if url.starts_with("http://") || url.starts_with("https://") {
        let art_dir = cache_dir.join("media_art");
        let _ = fs::create_dir_all(&art_dir);
        let cached: PathBuf = art_dir.join(format!("{}.img", fnv1a_hex(&url)));
        if cached.is_file() {
            if let Ok(bytes) = fs::read(&cached) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    return Some(img.to_rgba8());
                }
            }
        }
        let resp = client
            .get(&url)
            .header("User-Agent", "Mozilla/5.0")
            .timeout(Duration::from_secs(6))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = resp.bytes().await.ok()?;
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let _ = fs::write(&cached, &bytes);
        return Some(img);
    }

    None
}

fn owned_val_to_str(val: &OwnedValue) -> Option<String> {
    match &**val {
        Value::Str(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn owned_val_to_i64(val: &OwnedValue) -> Option<i64> {
    match &**val {
        Value::I64(n) => Some(*n),
        Value::U64(n) => Some(*n as i64),
        Value::I32(n) => Some(*n as i64),
        Value::U32(n) => Some(*n as i64),
        _ => None,
    }
}

fn owned_val_to_str_list(val: &OwnedValue) -> String {
    match &**val {
        Value::Str(s) => s.as_str().to_string(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| match v {
                Value::Str(s) if !s.is_empty() => Some(s.as_str().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// Opens a session D-Bus connection with an explicit per-call timeout so an
/// unresponsive MPRIS service can never stall polling or exhaust dbus-daemon reply slots.
pub async fn connect_mpris_session() -> Option<Connection> {
    zbus::connection::Builder::session()
        .ok()?
        .method_timeout(Duration::from_millis(500))
        .build()
        .await
        .ok()
}

/// Polls all active MPRIS2 players on the D-Bus session bus concurrently using pure-Rust
/// async `zbus` with strict per-player timeouts. Returns `(healthy_players, timed_out_buses)`.
pub async fn poll_all_mpris_players(
    conn: &Connection,
    skip_buses: &HashSet<String>,
) -> (Vec<BusPlayerInfo>, Vec<String>) {
    let names_msg = match tokio::time::timeout(
        Duration::from_millis(600),
        conn.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        ),
    )
    .await
    {
        Ok(Ok(m)) => m,
        _ => return (Vec::new(), Vec::new()),
    };
    let names: Vec<String> = names_msg.body().deserialize().unwrap_or_default();
    let mpris_names: Vec<String> = names
        .into_iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && !skip_buses.contains(n))
        .collect();

    if mpris_names.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut join_set = tokio::task::JoinSet::new();
    for (idx, bus_name) in mpris_names.into_iter().enumerate() {
        let conn_clone = conn.clone();
        join_set.spawn(async move {
            match tokio::time::timeout(
                Duration::from_millis(900),
                poll_single_mpris_player(&conn_clone, &bus_name),
            )
            .await
            {
                Ok(Ok(info)) => Ok((idx, info)),
                Ok(Err(timed_out)) => Err((bus_name, timed_out)),
                Err(_) => Err((bus_name, true)),
            }
        });
    }

    let mut indexed_out: Vec<(usize, BusPlayerInfo)> = Vec::new();
    let mut timed_out_buses: Vec<String> = Vec::new();

    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(pair)) => indexed_out.push(pair),
            Ok(Err((bus, true))) => timed_out_buses.push(bus),
            Ok(Err((_, false))) | Err(_) => {}
        }
    }

    indexed_out.sort_by_key(|(idx, _)| *idx);
    let players = indexed_out.into_iter().map(|(_, info)| info).collect();
    (players, timed_out_buses)
}

async fn poll_single_mpris_player(
    conn: &Connection,
    bus_name: &str,
) -> Result<BusPlayerInfo, bool> {
    let short_id = bus_name
        .trim_start_matches("org.mpris.MediaPlayer2.")
        .to_string();

    // Fast probe: read Identity with a short timeout; if the player times out here,
    // abort immediately instead of stalling on additional property calls.
    let identity = match tokio::time::timeout(
        Duration::from_millis(400),
        conn.call_method(
            Some(bus_name),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.mpris.MediaPlayer2", "Identity"),
        ),
    )
    .await
    {
        Ok(Ok(msg)) => msg
            .body()
            .deserialize::<OwnedValue>()
            .ok()
            .and_then(|v| owned_val_to_str(&v))
            .filter(|s| !s.is_empty()),
        Ok(Err(e)) => {
            let msg_s = e.to_string().to_ascii_lowercase();
            if msg_s.contains("timeout") || msg_s.contains("noreply") || msg_s.contains("timed out") {
                return Err(true);
            }
            None
        }
        Err(_) => return Err(true),
    }
    .unwrap_or_else(|| {
        let first = short_id.split('.').next().unwrap_or(&short_id);
        let mut c = first.chars();
        match c.next() {
            Some(ch) => format!("{}{}", ch.to_uppercase(), c.as_str()),
            None => short_id.clone(),
        }
    });

    // Fetch PlaybackStatus, Metadata, and Position in a single Properties.GetAll round-trip
    let mut status = "Stopped".to_string();
    let mut title = String::new();
    let mut artist = String::new();
    let mut album = String::new();
    let mut art_url = String::new();
    let mut length_us: i64 = 0;
    let mut position_us: i64 = 0;
    let mut got_all = false;

    if let Ok(Ok(props_msg)) = tokio::time::timeout(
        Duration::from_millis(450),
        conn.call_method(
            Some(bus_name),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &("org.mpris.MediaPlayer2.Player",),
        ),
    )
    .await
    {
        if let Ok(props) = props_msg
            .body()
            .deserialize::<HashMap<String, OwnedValue>>()
        {
            got_all = true;
            if let Some(v) = props.get("PlaybackStatus") {
                if let Some(s) = owned_val_to_str(v) {
                    status = s;
                }
            }
            if let Some(v) = props.get("Position") {
                if let Some(p) = owned_val_to_i64(v) {
                    position_us = p;
                }
            }
            if let Some(meta_val) = props.get("Metadata") {
                if let Ok(meta) = HashMap::<String, OwnedValue>::try_from(meta_val.clone()) {
                    extract_metadata_fields(
                        &meta,
                        &mut title,
                        &mut artist,
                        &mut album,
                        &mut art_url,
                        &mut length_us,
                    );
                }
            }
        }
    }

    if !got_all {
        status = get_dbus_prop_string(
            conn,
            bus_name,
            "org.mpris.MediaPlayer2.Player",
            "PlaybackStatus",
        )
        .await
        .unwrap_or_else(|| "Stopped".to_string());

        if let Some(meta) = get_dbus_prop_metadata(conn, bus_name).await {
            extract_metadata_fields(
                &meta,
                &mut title,
                &mut artist,
                &mut album,
                &mut art_url,
                &mut length_us,
            );
        }
    }

    // Per MPRIS2 spec, players like Spotify & Chromium often omit or freeze Position in GetAll;
    // explicitly query Position with a tight timeout when active.
    if status == "Playing" || position_us <= 0 {
        if let Some(p) = get_dbus_prop_i64(
            conn,
            bus_name,
            "org.mpris.MediaPlayer2.Player",
            "Position",
        )
        .await
        {
            position_us = p;
        }
    }

    let clean_status = if title.is_empty() && artist.is_empty() {
        title = "No Media Playing".to_string();
        artist = "TouchPulse".to_string();
        "Stopped".to_string()
    } else {
        status
    };

    let clean_ident = short_id
        .split('.')
        .next()
        .map(|s| {
            let mut c = s.chars();
            match c.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
                None => identity.clone(),
            }
        })
        .unwrap_or_else(|| identity.clone());

    Ok(BusPlayerInfo {
        bus_name: bus_name.to_string(),
        short_id,
        identity,
        state: MediaTrackState {
            title,
            artist,
            album,
            art_url,
            status: clean_status,
            identity: clean_ident,
            bus_name: Some(bus_name.to_string()),
            position_sec: (position_us.max(0) as f64) / 1_000_000.0,
            length_sec: (length_us.max(0) as f64) / 1_000_000.0,
            polled_at: Instant::now(),
        },
    })
}

fn extract_metadata_fields(
    meta: &HashMap<String, OwnedValue>,
    title: &mut String,
    artist: &mut String,
    album: &mut String,
    art_url: &mut String,
    length_us: &mut i64,
) {
    if let Some(v) = meta.get("xesam:title") {
        *title = owned_val_to_str(v).unwrap_or_default();
    }
    if let Some(v) = meta.get("xesam:artist") {
        *artist = owned_val_to_str_list(v);
    }
    if let Some(v) = meta.get("xesam:album") {
        *album = owned_val_to_str(v).unwrap_or_default();
    }
    if let Some(v) = meta.get("mpris:artUrl") {
        *art_url = normalize_art_url(&owned_val_to_str(v).unwrap_or_default());
    }
    if let Some(v) = meta.get("mpris:length") {
        *length_us = owned_val_to_i64(v).unwrap_or(0);
    }
}

async fn get_dbus_prop_string(
    conn: &Connection,
    dest: &str,
    iface: &str,
    prop: &str,
) -> Option<String> {
    let msg = tokio::time::timeout(
        Duration::from_millis(400),
        conn.call_method(
            Some(dest),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        ),
    )
    .await
    .ok()?
    .ok()?;
    let val: OwnedValue = msg.body().deserialize().ok()?;
    owned_val_to_str(&val)
}

async fn get_dbus_prop_i64(
    conn: &Connection,
    dest: &str,
    iface: &str,
    prop: &str,
) -> Option<i64> {
    let msg = tokio::time::timeout(
        Duration::from_millis(350),
        conn.call_method(
            Some(dest),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        ),
    )
    .await
    .ok()?
    .ok()?;
    let val: OwnedValue = msg.body().deserialize().ok()?;
    owned_val_to_i64(&val)
}

async fn get_dbus_prop_f64(
    conn: &Connection,
    dest: &str,
    iface: &str,
    prop: &str,
) -> Option<f64> {
    let msg = tokio::time::timeout(
        Duration::from_millis(400),
        conn.call_method(
            Some(dest),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        ),
    )
    .await
    .ok()?
    .ok()?;
    let val: OwnedValue = msg.body().deserialize().ok()?;
    match &*val {
        Value::F64(f) => Some(*f),
        _ => None,
    }
}

async fn get_dbus_prop_metadata(
    conn: &Connection,
    dest: &str,
) -> Option<HashMap<String, OwnedValue>> {
    let msg = tokio::time::timeout(
        Duration::from_millis(450),
        conn.call_method(
            Some(dest),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.mpris.MediaPlayer2.Player", "Metadata"),
        ),
    )
    .await
    .ok()?
    .ok()?;
    let val: OwnedValue = msg.body().deserialize().ok()?;
    HashMap::<String, OwnedValue>::try_from(val).ok()
}

pub async fn send_mpris_transport(conn: &Connection, bus_name: &str, cmd: &str) {
    let method = match cmd {
        "next" => "Next",
        "previous" => "Previous",
        "play_pause" => "PlayPause",
        "play" => "Play",
        "pause" => "Pause",
        "stop" => "Stop",
        _ => return,
    };
    let res = conn
        .call_method(
            Some(bus_name),
            "/org/mpris/MediaPlayer2",
            Some("org.mpris.MediaPlayer2.Player"),
            method,
            &(),
        )
        .await;
    if res.is_err() && cmd == "play_pause" {
        let _ = conn
            .call_method(
                Some(bus_name),
                "/org/mpris/MediaPlayer2",
                Some("org.mpris.MediaPlayer2.Player"),
                "Play",
                &(),
            )
            .await;
    }
}

pub async fn adjust_mpris_volume(conn: &Connection, bus_name: &str, delta_pct: i32) -> Option<u32> {
    let cur = get_dbus_prop_f64(conn, bus_name, "org.mpris.MediaPlayer2.Player", "Volume")
        .await
        .unwrap_or(0.5);
    let next = (cur + (delta_pct as f64 / 100.0)).clamp(0.0, 1.0);
    let _ = conn
        .call_method(
            Some(bus_name),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &("org.mpris.MediaPlayer2.Player", "Volume", Value::F64(next)),
        )
        .await;
    Some((next * 100.0).round().clamp(0.0, 100.0) as u32)
}

pub async fn toggle_mpris_mute(
    conn: &Connection,
    bus_name: &str,
    saved_vol: f64,
) -> Option<(u32, bool, f64)> {
    let cur = get_dbus_prop_f64(conn, bus_name, "org.mpris.MediaPlayer2.Player", "Volume")
        .await
        .unwrap_or(0.5);
    let (next, muted, next_saved) = if cur > 0.01 {
        (0.0, true, cur)
    } else {
        (saved_vol.clamp(0.1, 1.0), false, saved_vol)
    };
    let _ = conn
        .call_method(
            Some(bus_name),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &("org.mpris.MediaPlayer2.Player", "Volume", Value::F64(next)),
        )
        .await;
    Some(((next * 100.0).round().clamp(0.0, 100.0) as u32, muted, next_saved))
}

/// Queries system default sink volume via `wpctl` (PipeWire) with `pactl` fallback.
pub fn query_system_volume() -> Option<(u32, bool)> {
    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout);
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(v) = parts[1].parse::<f64>() {
                    let pct = (v * 100.0).round().clamp(0.0, 100.0) as u32;
                    let muted = line.contains("[MUTED]");
                    return Some((pct, muted));
                }
            }
        }
    }
    if let Ok(out) = Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for tok in text.split_whitespace() {
                if let Some(num) = tok.strip_suffix('%') {
                    if let Ok(pct) = num.parse::<u32>() {
                        return Some((pct.min(100), false));
                    }
                }
            }
        }
    }
    None
}

pub fn adjust_system_volume(delta_pct: i32) {
    let amt = delta_pct.unsigned_abs();
    let wp_arg = if delta_pct >= 0 {
        format!("{amt}%+")
    } else {
        format!("{amt}%-")
    };
    if Command::new("wpctl")
        .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &wp_arg])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return;
    }
    let pa_arg = if delta_pct >= 0 {
        format!("+{amt}%")
    } else {
        format!("-{amt}%")
    };
    let _ = Command::new("pactl")
        .args(["set-sink-volume", "@DEFAULT_SINK@", &pa_arg])
        .status();
}

pub fn toggle_system_mute() {
    if Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return;
    }
    let _ = Command::new("pactl")
        .args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_player(bus: &str, short_id: &str, identity: &str, status: &str, title: &str) -> BusPlayerInfo {
        BusPlayerInfo {
            bus_name: bus.to_string(),
            short_id: short_id.to_string(),
            identity: identity.to_string(),
            state: MediaTrackState {
                title: title.to_string(),
                artist: "Artist".to_string(),
                album: "Album".to_string(),
                art_url: String::new(),
                status: status.to_string(),
                identity: identity.to_string(),
                bus_name: Some(bus.to_string()),
                position_sec: 12.0,
                length_sec: 180.0,
                polled_at: Instant::now(),
            },
        }
    }

    #[test]
    fn backoff_skips_unresponsive_bus_and_clears_when_recovered() {
        let mut store = MprisStore::new();
        let bad_bus = "org.mpris.MediaPlayer2.org.gnome.Showtime".to_string();
        store.record_timed_out_buses(std::slice::from_ref(&bad_bus));
        assert!(store.active_backoff_buses().contains(&bad_bus));

        // Once the bus responds again, backoff clears immediately
        store.update_bus_players(vec![sample_player(
            &bad_bus,
            "org.gnome.Showtime",
            "Showtime",
            "Paused",
            "Clip",
        )]);
        assert!(!store.active_backoff_buses().contains(&bad_bus));
    }

    #[test]
    fn resolve_spotify_prefers_matching_player_and_auto_prefers_playing() {
        let mut store = MprisStore::new();
        store.update_bus_players(vec![
            sample_player(
                "org.mpris.MediaPlayer2.chromium.instance1",
                "chromium.instance1",
                "Chromium",
                "Paused",
                "Radio",
            ),
            sample_player(
                "org.mpris.MediaPlayer2.spotify",
                "spotify",
                "Spotify",
                "Playing",
                "Spiral",
            ),
        ]);

        let sp = store.resolve_for_player_id("spotify");
        assert_eq!(sp.title, "Spiral");
        assert_eq!(sp.status, "Playing");

        let auto = store.resolve_for_player_id("auto");
        assert_eq!(auto.title, "Spiral");
        assert_eq!(auto.bus_name.as_deref(), Some("org.mpris.MediaPlayer2.spotify"));
    }
}
