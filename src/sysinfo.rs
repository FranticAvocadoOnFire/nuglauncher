//! Tiny /proc-based system info, so we don't need a heavyweight dependency.

use std::{fs, process::Command};

pub struct CpuMeter {
    prev_total: u64,
    prev_idle: u64,
}

impl CpuMeter {
    pub fn new() -> Self {
        let (total, idle) = read_cpu_times().unwrap_or((0, 0));
        Self { prev_total: total, prev_idle: idle }
    }

    /// CPU usage in `0.0..=1.0` since the previous call.
    pub fn usage(&mut self) -> f64 {
        let Some((total, idle)) = read_cpu_times() else { return 0.0 };
        let dt = total.saturating_sub(self.prev_total);
        let di = idle.saturating_sub(self.prev_idle);
        self.prev_total = total;
        self.prev_idle = idle;
        if dt == 0 {
            0.0
        } else {
            (dt.saturating_sub(di)) as f64 / dt as f64
        }
    }
}

fn read_cpu_times() -> Option<(u64, u64)> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    let line = stat.lines().next()?;
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|x| x.parse().ok())
        .collect();
    if v.len() < 5 {
        return None;
    }
    // user nice system idle iowait irq softirq steal
    Some((v.iter().sum(), v[3] + v[4]))
}

/// (used, total) memory in GiB.
pub fn memory() -> (f64, f64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |key: &str| -> f64 {
        text.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|n| n.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let total = get("MemTotal:");
    let avail = get("MemAvailable:");
    let gib = 1024.0 * 1024.0;
    (((total - avail).max(0.0)) / gib, total / gib)
}

pub fn cpu_model() -> String {
    let text = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let raw = text
        .lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split(':').nth(1))
        .unwrap_or("Unknown CPU")
        .trim();
    let mut s = raw.to_string();
    for junk in ["(R)", "(TM)", "(tm)", "CPU ", " Processor", " with Radeon Graphics"] {
        s = s.replace(junk, "");
    }
    if let Some(i) = s.find(" @ ") {
        s.truncate(i);
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn os_name() -> String {
    let text = fs::read_to_string("/etc/os-release").unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".into())
}

pub fn kernel() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// GPU name via `lspci`. Blocking, so call it from a worker thread.
pub fn gpu_name() -> String {
    let Ok(out) = Command::new("lspci").arg("-mm").output() else {
        return "Unknown".into();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut gpus: Vec<String> = Vec::new();
    for line in text.lines() {
        // 00:02.0 "VGA compatible controller" "Intel Corporation" "Alder Lake [Iris Xe]" ...
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() < 6 {
            continue;
        }
        let class = parts[1];
        if !(class.contains("VGA") || class.contains("3D") || class.contains("Display")) {
            continue;
        }
        let vendor = short_vendor(parts[3]);
        let device = parts[5];
        let device = match (device.find('['), device.rfind(']')) {
            (Some(a), Some(b)) if b > a => &device[a + 1..b],
            _ => device,
        };
        gpus.push(format!("{vendor} {device}").trim().to_string());
    }
    // Prefer a discrete GPU over the integrated one when both are present.
    gpus.iter()
        .find(|g| g.starts_with("NVIDIA") || g.starts_with("AMD"))
        .or_else(|| gpus.first())
        .cloned()
        .unwrap_or_else(|| "Unknown".into())
}

fn short_vendor(v: &str) -> &str {
    if v.contains("NVIDIA") {
        "NVIDIA"
    } else if v.contains("AMD") || v.contains("ATI") {
        "AMD"
    } else if v.contains("Intel") {
        "Intel"
    } else {
        v
    }
}
