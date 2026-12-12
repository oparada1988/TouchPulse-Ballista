use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const HISTORY_LEN: usize = 20;

const IGNORED_PREFIXES: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run/user",
    "/var/lib/flatpak",
    "/app",
    "/var/cache",
    "/var/tmp",
    "/tmp",
    "/boot/efi",
    "/.flatpak-info",
    "/run/flatpak",
    "/run/host/fonts",
    "/snap",
];

const IGNORED_FSTYPES: &[&str] = &[
    "tmpfs",
    "devtmpfs",
    "squashfs",
    "overlay",
    "proc",
    "sysfs",
    "securityfs",
    "cgroup",
    "cgroup2",
    "pstore",
    "bpf",
    "autofs",
    "ramfs",
    "hugetlbfs",
    "mqueue",
    "debugfs",
    "tracefs",
    "fuse.portal",
    "fuse.gvfsd-fuse",
    "efivarfs",
    "nsfs",
    "rpc_pipefs",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct DiskStats {
    pub pct: f64,
    pub used_gb: f64,
    pub free_gb: f64,
}

#[derive(Debug, Clone)]
pub struct SystemTelemetry {
    pub cpu_history: Vec<f32>,
    pub ram_history: Vec<f32>,
    pub net_history: Vec<f32>, // total KB/s
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub process_count: usize,
    pub disk_mounts: Vec<(String, String)>,

    prev_cpu: Option<(u64, u64)>,
    prev_net: Option<(Instant, u64, u64)>,
    disk_cache: HashMap<String, (Instant, DiskStats)>,
}

impl Default for SystemTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTelemetry {
    pub fn new() -> Self {
        let mut s = Self {
            cpu_history: vec![0.0; HISTORY_LEN],
            ram_history: vec![0.0; HISTORY_LEN],
            net_history: vec![0.0; HISTORY_LEN],
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            net_rx_bps: 0.0,
            net_tx_bps: 0.0,
            process_count: 0,
            disk_mounts: discover_disk_mounts(),
            prev_cpu: read_proc_stat_cpu(),
            prev_net: read_proc_net_totals().map(|(rx, tx)| (Instant::now(), rx, tx)),
            disk_cache: HashMap::new(),
        };
        s.poll();
        s
    }

    pub fn refresh_disk_mounts(&mut self) {
        self.disk_mounts = discover_disk_mounts();
        self.disk_cache.clear();
    }

    pub fn poll(&mut self) {
        // CPU %
        if let Some((total, idle)) = read_proc_stat_cpu() {
            let pct = if let Some((prev_total, prev_idle)) = self.prev_cpu {
                let dt = total.saturating_sub(prev_total);
                let di = idle.saturating_sub(prev_idle);
                if dt > 0 {
                    (((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) as f32
                } else {
                    *self.cpu_history.last().unwrap_or(&0.0)
                }
            } else {
                0.0
            };
            self.prev_cpu = Some((total, idle));
            push_ring(&mut self.cpu_history, pct);
        }

        // Process count
        self.process_count = count_proc_pids();

        // RAM
        if let Some((used_gb, total_gb, pct)) = read_proc_meminfo() {
            self.ram_used_gb = used_gb;
            self.ram_total_gb = total_gb;
            push_ring(&mut self.ram_history, pct as f32);
        }

        // Network RX/TX
        if let Some((rx, tx)) = read_proc_net_totals() {
            let now = Instant::now();
            if let Some((prev_t, prev_rx, prev_tx)) = self.prev_net {
                let dt = now.duration_since(prev_t).as_secs_f64().max(0.1);
                self.net_rx_bps = rx.saturating_sub(prev_rx) as f64 / dt;
                self.net_tx_bps = tx.saturating_sub(prev_tx) as f64 / dt;
                let total_kb = ((self.net_rx_bps + self.net_tx_bps) / 1024.0) as f32;
                push_ring(&mut self.net_history, total_kb);
            }
            self.prev_net = Some((now, rx, tx));
        }
    }

    pub fn latest_cpu(&self) -> f32 {
        self.cpu_history.last().copied().unwrap_or(0.0)
    }

    pub fn latest_ram(&self) -> f32 {
        self.ram_history.last().copied().unwrap_or(0.0)
    }

    pub fn disk_usage(&mut self, mount_path: &str) -> DiskStats {
        let path = if mount_path.is_empty() { "/" } else { mount_path };
        if let Some((ts, cached)) = self.disk_cache.get(path) {
            if ts.elapsed() < Duration::from_secs(5) {
                return *cached;
            }
        }
        let stats = query_statvfs(path).unwrap_or_default();
        self.disk_cache.insert(path.to_string(), (Instant::now(), stats));
        stats
    }

    pub fn disk_display_name(&self, mount_path: &str) -> String {
        let path = if mount_path.is_empty() { "/" } else { mount_path };
        if let Some((_, name)) = self.disk_mounts.iter().find(|(p, _)| p == path) {
            return name.clone();
        }
        friendly_mount_name(path, None)
    }
}

fn push_ring(buf: &mut Vec<f32>, val: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.remove(0);
    }
    buf.push(val);
}

fn read_proc_stat_cpu() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    let first = text.lines().next()?;
    let mut parts = first.split_whitespace();
    if parts.next()? != "cpu" {
        return None;
    }
    let vals: Vec<u64> = parts.filter_map(|p| p.parse::<u64>().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(*vals.get(4).unwrap_or(&0)); // idle + iowait
    let total: u64 = vals.iter().copied().sum();
    Some((total, idle))
}

fn count_proc_pids() -> usize {
    let Ok(entries) = fs::read_dir("/proc") else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_str()
                .map(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .unwrap_or(false)
        })
        .count()
}

fn read_proc_meminfo() -> Option<(f64, f64, f64)> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    let mut free_kb: Option<u64> = None;

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemFree:") {
            free_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
        if total_kb.is_some() && avail_kb.is_some() {
            break;
        }
    }

    let total = total_kb? as f64;
    if total <= 0.0 {
        return None;
    }
    let avail = avail_kb.or(free_kb).unwrap_or(0) as f64;
    let used = (total - avail).max(0.0);
    let pct = (used / total * 100.0).clamp(0.0, 100.0);
    let kib_to_gib = 1024.0 * 1024.0;
    Some((used / kib_to_gib, total / kib_to_gib, pct))
}

fn read_proc_net_totals() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/net/dev").ok()?;
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;

    for line in text.lines().skip(2) {
        let Some((iface_raw, stats_raw)) = line.split_once(':') else {
            continue;
        };
        let iface = iface_raw.trim();
        if iface == "lo" || iface.is_empty() {
            continue;
        }
        let nums: Vec<u64> = stats_raw
            .split_whitespace()
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if nums.len() >= 9 {
            total_rx = total_rx.saturating_add(nums[0]);
            total_tx = total_tx.saturating_add(nums[8]);
        }
    }
    Some((total_rx, total_tx))
}

fn query_statvfs(path: &str) -> Option<DiskStats> {
    let cpath = CString::new(path).ok()?;
    let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut vfs) };
    if rc != 0 {
        return None;
    }
    let frsize = (vfs.f_frsize as f64).max(vfs.f_bsize as f64).max(1.0);
    let total_bytes = vfs.f_blocks as f64 * frsize;
    let free_bytes = vfs.f_bfree as f64 * frsize;
    let avail_bytes = vfs.f_bavail as f64 * frsize;
    let used_bytes = (total_bytes - free_bytes).max(0.0);
    let denom = used_bytes + avail_bytes;
    let pct = if denom > 0.0 {
        (used_bytes / denom * 100.0).clamp(0.0, 100.0)
    } else if total_bytes > 0.0 {
        (used_bytes / total_bytes * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let gb = 1024.0 * 1024.0 * 1024.0;
    Some(DiskStats {
        pct,
        used_gb: used_bytes / gb,
        free_gb: avail_bytes / gb,
    })
}

fn unescape_mount_path(raw: &str) -> String {
    raw.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\134", "\\")
}

fn friendly_mount_name(cleaned: &str, label: Option<&str>) -> String {
    if let Some(lbl) = label.filter(|s| !s.trim().is_empty()) {
        return lbl.trim().to_string();
    }
    if cleaned == "/" {
        "System Root".to_string()
    } else if cleaned == "/home" {
        "Home".to_string()
    } else if let Some(rest) = cleaned.strip_prefix("/home/") {
        let user = rest.split('/').next().unwrap_or("Home");
        if user.is_empty() {
            "Home".to_string()
        } else {
            format!("Home ({user})")
        }
    } else {
        let base = Path::new(cleaned)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(cleaned);
        let mut chars = base.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => cleaned.to_string(),
        }
    }
}

pub fn discover_disk_mounts() -> Vec<(String, String)> {
    let mut disks = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(text) = fs::read_to_string("/proc/mounts") {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                continue;
            }
            let dev = parts[0];
            let mount = unescape_mount_path(parts[1]);
            let fstype = parts[2];

            if !dev.starts_with("/dev/") || IGNORED_FSTYPES.contains(&fstype) {
                continue;
            }
            let cleaned = if mount == "/" {
                "/".to_string()
            } else {
                mount.trim_end_matches('/').to_string()
            };
            if cleaned != "/"
                && (IGNORED_PREFIXES.iter().any(|p| cleaned.starts_with(p))
                    || cleaned.contains(".flatpak"))
            {
                continue;
            }
            if seen.insert(cleaned.clone()) {
                let name = friendly_mount_name(&cleaned, None);
                disks.push((cleaned, name));
            }
        }
    }

    if !seen.contains("/") {
        disks.insert(0, ("/".to_string(), "System Root".to_string()));
    }
    disks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_polls_real_linux_proc_cleanly() {
        let mut t = SystemTelemetry::new();
        t.poll();
        assert!(t.ram_total_gb > 0.1);
        assert!(t.process_count > 0);
        assert!(!t.disk_mounts.is_empty());
        let root = t.disk_usage("/");
        assert!(root.used_gb + root.free_gb > 0.1);
    }
}
