//! Lightweight system telemetry for the status bar and fetch banner.

use std::{ffi::CString, fs};

pub struct CpuSampler {
    prev_idle: u64,
    prev_total: u64,
    pub percent: f64,
}

impl CpuSampler {
    pub fn new() -> Self {
        let mut s = Self { prev_idle: 0, prev_total: 0, percent: 0.0 };
        s.sample();
        s
    }

    pub fn sample(&mut self) -> f64 {
        let Some(text) = fs::read_to_string("/proc/stat").ok() else {
            return self.percent;
        };
        let Some(line) = text.lines().find(|l| l.starts_with("cpu ")) else {
            return self.percent;
        };
        let nums: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return self.percent;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();
        if self.prev_total > 0 && total > self.prev_total {
            let dt = total - self.prev_total;
            let di = idle.saturating_sub(self.prev_idle);
            let busy = dt.saturating_sub(di);
            self.percent = (busy as f64 / dt as f64) * 100.0;
        } else if total > 0 {
            // First sample: average busy time since boot.
            self.percent = (total.saturating_sub(idle) as f64 / total as f64) * 100.0;
        }
        self.prev_idle = idle;
        self.prev_total = total;
        self.percent
    }
}

pub fn mem_info() -> (f64, f64, f64) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    if let Ok(text) = fs::read_to_string("/proc/meminfo") {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("MemTotal:") {
                total_kb = first_num(v);
            } else if let Some(v) = line.strip_prefix("MemAvailable:") {
                avail_kb = first_num(v);
            }
        }
    }
    let total_gb = total_kb as f64 / 1024.0 / 1024.0;
    let used_gb = total_kb.saturating_sub(avail_kb) as f64 / 1024.0 / 1024.0;
    let pct = if total_kb > 0 {
        used_gb / total_gb * 100.0
    } else {
        0.0
    };
    (used_gb, total_gb, pct)
}

pub fn disk_info() -> (f64, f64, f64) {
    let path = CString::new("/").unwrap();
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(path.as_ptr(), &mut stat) };
    if rc != 0 || stat.f_blocks == 0 {
        return (0.0, 0.0, 0.0);
    }
    let total = stat.f_blocks as f64 * stat.f_frsize as f64;
    let free = stat.f_bavail as f64 * stat.f_frsize as f64;
    let used = (total - free).max(0.0);
    (used / 1e9, total / 1e9, used / total * 100.0)
}

pub fn load_avg() -> (f64, f64, f64) {
    if let Ok(text) = fs::read_to_string("/proc/loadavg") {
        let parts: Vec<&str> = text.split_whitespace().collect();
        if parts.len() >= 3 {
            return (
                parts[0].parse().unwrap_or(0.0),
                parts[1].parse().unwrap_or(0.0),
                parts[2].parse().unwrap_or(0.0),
            );
        }
    }
    (0.0, 0.0, 0.0)
}

pub fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| "finnos".into())
}

pub fn kernel() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| "Linux".into())
}

pub fn os_pretty_name() -> String {
    if let Ok(text) = fs::read_to_string("/etc/os-release") {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_owned();
            }
        }
    }
    "FinnOS".into()
}

pub fn uptime() -> String {
    let mut up: f64 = 0.0;
    if let Ok(text) = fs::read_to_string("/proc/uptime") {
        up = text.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    }
    let secs = up as u64;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

pub fn gpu_name() -> String {
    for entry in ["/sys/class/drm/card0/device/uevent", "/sys/class/drm/card1/device/uevent"] {
        if let Ok(text) = fs::read_to_string(entry) {
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("DRIVER=") {
                    return v.trim().to_owned();
                }
            }
        }
    }
    "—".into()
}

pub fn local_time() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

pub fn cpu_model() -> String {
    if let Ok(text) = fs::read_to_string("/proc/cpuinfo") {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("model name") {
                if let Some((_, val)) = v.split_once(':') {
                    return val.trim().to_owned();
                }
            }
        }
    }
    "CPU".into()
}

pub fn shell_name() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|s| s.rsplit('/').next().map(str::to_owned))
        .unwrap_or_else(|| "sh".into())
}

pub fn session_type() -> String {
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        return "wayland".into();
    }
    std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "wayland".into())
}

pub fn display_resolution() -> String {
    if let Ok(dir) = fs::read_dir("/sys/class/drm") {
        for entry in dir.flatten() {
            let p = entry.path().join("modes");
            if let Ok(text) = fs::read_to_string(p) {
                if let Some(line) = text.lines().next() {
                    if let Some((w, h)) = line.split_once('x') {
                        return format!("{w}×{h}");
                    }
                }
            }
        }
    }
    "1920×1080".into()
}

pub fn boot_time() -> String {
    let mut up: f64 = 0.0;
    if let Ok(text) = fs::read_to_string("/proc/uptime") {
        up = text.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    }
    let now = unsafe { libc::time(std::ptr::null_mut()) } as f64;
    let boot = (now - up).max(0.0) as libc::time_t;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&boot, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

pub fn home_display() -> String {
    match std::env::var("PWD").ok() {
        Some(p) => {
            let home = std::env::var("HOME").unwrap_or_default();
            if !home.is_empty() && p == home {
                "~".into()
            } else if !home.is_empty() && p.starts_with(&format!("{home}/")) {
                format!("~{}", &p[home.len()..])
            } else {
                p
            }
        }
        None => "~".into(),
    }
}

pub fn gpu_usage() -> Option<f64> {
    for card in ["/sys/class/drm/card0/device/gpu_busy_percent", "/sys/class/drm/card1/device/gpu_busy_percent"] {
        if let Ok(t) = fs::read_to_string(card) {
            if let Ok(v) = t.trim().parse::<f64>() { return Some(v); }
        }
    }
    None
}

pub fn shell_version() -> String {
    let sh = shell_name();
    if let Ok(out) = std::process::Command::new(&sh).arg("--version").output() {
        let line = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").to_owned();
        for token in line.split_whitespace() {
            if token.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                return format!("{sh} {token}");
            }
        }
    }
    sh
}

pub fn username() -> String {
    std::env::var("USER").unwrap_or_else(|_| "finn".into())
}

fn first_num(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}
