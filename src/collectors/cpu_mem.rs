use crate::model::{CpuInfo, HostInfo, MemoryInfo};
use std::fs;

#[derive(Default, Clone, Copy)]
struct CpuTimes {
    idle: u64,
    total: u64,
}

pub struct CpuMemCollector {
    prev_total: Option<CpuTimes>,
    prev_cores: Vec<CpuTimes>,
    cached_host: HostInfo,
}

impl CpuMemCollector {
    pub fn new() -> Self {
        let mut s = Self {
            prev_total: None,
            prev_cores: Vec::new(),
            cached_host: read_static_host_info(),
        };
        let _ = s.collect_cpu();
        s
    }

    pub fn collect_host(&self) -> HostInfo {
        let uptime_secs = fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
            .map(|v| v as u64)
            .unwrap_or(0);

        let mut host = self.cached_host.clone();
        host.uptime_secs = uptime_secs;
        host
    }

    pub fn collect_cpu(&mut self) -> CpuInfo {
        let content = fs::read_to_string("/proc/stat").unwrap_or_default();
        let mut curr_total = None;
        let mut curr_cores = Vec::new();

        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("cpu ") {
                curr_total = parse_cpu_times(rest);
            } else if line.starts_with("cpu") {
                if let Some(idx) = line.find(' ') {
                    if line[3..idx].chars().all(|c| c.is_ascii_digit()) {
                        if let Some(t) = parse_cpu_times(&line[idx + 1..]) {
                            curr_cores.push(t);
                        }
                    }
                }
            }
        }

        let total_pct = match (self.prev_total, curr_total) {
            (Some(prev), Some(curr)) => calc_pct(prev, curr),
            _ => 0.0,
        };
        self.prev_total = curr_total;

        let mut per_core_pct = Vec::with_capacity(curr_cores.len());
        for (i, curr) in curr_cores.iter().enumerate() {
            let pct = self
                .prev_cores
                .get(i)
                .map(|prev| calc_pct(*prev, *curr))
                .unwrap_or(0.0);
            per_core_pct.push(pct);
        }
        let core_count = curr_cores.len();
        self.prev_cores = curr_cores;

        let load_avg = read_load_avg();

        CpuInfo {
            total_pct,
            per_core_pct,
            core_count,
            load_avg,
        }
    }

    pub fn collect_memory(&self) -> MemoryInfo {
        let content = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let mut mem_total_kb = 0u64;
        let mut mem_avail_kb = 0u64;
        let mut mem_free_kb = 0u64;
        let mut cached_kb = 0u64;
        let mut swap_total_kb = 0u64;
        let mut swap_free_kb = 0u64;

        for line in content.lines() {
            let mut parts = line.split_whitespace();
            let Some(key) = parts.next() else { continue };
            let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            match key {
                "MemTotal:" => mem_total_kb = val,
                "MemAvailable:" => mem_avail_kb = val,
                "MemFree:" => mem_free_kb = val,
                "Cached:" => cached_kb = val,
                "SwapTotal:" => swap_total_kb = val,
                "SwapFree:" => swap_free_kb = val,
                _ => {}
            }
        }

        let effective_avail_kb = if mem_avail_kb > 0 {
            mem_avail_kb
        } else {
            mem_free_kb
        };
        let used_kb = mem_total_kb.saturating_sub(effective_avail_kb);
        let swap_used_kb = swap_total_kb.saturating_sub(swap_free_kb);

        MemoryInfo {
            total_bytes: mem_total_kb * 1024,
            used_bytes: used_kb * 1024,
            available_bytes: effective_avail_kb * 1024,
            cached_bytes: cached_kb * 1024,
            swap_total_bytes: swap_total_kb * 1024,
            swap_used_bytes: swap_used_kb * 1024,
        }
    }
}

fn read_static_host_info() -> HostInfo {
    let hostname = fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "linux".to_string());

    let dt_model = fs::read_to_string("/proc/device-tree/model")
        .map(|s| s.trim_matches('\0').trim().to_string())
        .ok();

    let is_jetson = dt_model
        .as_deref()
        .map(|m| m.to_lowercase().contains("jetson") || m.to_lowercase().contains("orin"))
        .unwrap_or(false)
        || fs::metadata("/etc/nv_tegra_release").is_ok();

    let platform = if let Some(model) = dt_model {
        if let Some(l4t) = read_l4t_version() {
            format!("{model} ({l4t})")
        } else {
            model
        }
    } else {
        format!("Linux {}", std::env::consts::ARCH)
    };

    HostInfo {
        hostname,
        platform,
        kernel,
        uptime_secs: 0,
        is_jetson,
    }
}

fn parse_cpu_times(rest: &str) -> Option<CpuTimes> {
    let mut idle = 0u64;
    let mut total = 0u64;
    let mut count = 0usize;
    for tok in rest.split_whitespace() {
        let Ok(v) = tok.parse::<u64>() else {
            continue;
        };
        if count == 3 || count == 4 {
            idle = idle.saturating_add(v);
        }
        total = total.saturating_add(v);
        count += 1;
    }
    if count < 4 {
        return None;
    }
    Some(CpuTimes { idle, total })
}

fn calc_pct(prev: CpuTimes, curr: CpuTimes) -> f64 {
    let d_total = curr.total.saturating_sub(prev.total);
    if d_total == 0 {
        return 0.0;
    }
    let d_idle = curr.idle.saturating_sub(prev.idle);
    let busy = d_total.saturating_sub(d_idle);
    ((busy as f64) / (d_total as f64) * 100.0).clamp(0.0, 100.0)
}

fn read_load_avg() -> [f64; 3] {
    let content = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut vals = content
        .split_whitespace()
        .take(3)
        .filter_map(|v| v.parse::<f64>().ok());
    [
        vals.next().unwrap_or(0.0),
        vals.next().unwrap_or(0.0),
        vals.next().unwrap_or(0.0),
    ]
}

fn read_l4t_version() -> Option<String> {
    let raw = fs::read_to_string("/etc/nv_tegra_release").ok()?;
    let first = raw.lines().next()?;
    // Example: "# R36 (release), REVISION: 4.0, ..."
    let mut rev_major = None;
    let mut rev_minor = None;
    for token in first.split(|c: char| c == ',' || c.is_whitespace()) {
        if token.starts_with('R')
            && token[1..].chars().all(|c| c.is_ascii_digit())
            && token.len() > 1
        {
            rev_major = Some(token.to_string());
        } else if rev_major.is_some()
            && token.contains('.')
            && token.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            rev_minor = Some(token.to_string());
            break;
        }
    }
    match (rev_major, rev_minor) {
        (Some(maj), Some(min)) => Some(format!("L4T {maj}.{min}")),
        (Some(maj), None) => Some(format!("L4T {maj}")),
        _ => None,
    }
}
