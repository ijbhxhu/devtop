use crate::model::{FanInfo, GpuInfo, PowerInfo, PowerRail, ThermalSensor};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct CachedThermalZone {
    temp_path: PathBuf,
    name: String,
    critical_c: Option<f64>,
}

pub struct HardwareCollector {
    tegra_gpu_load: Option<PathBuf>,
    tegra_devfreq_dir: Option<PathBuf>,
    ina3221_dirs: Vec<PathBuf>,
    pwmfan_dir: Option<PathBuf>,
    pwm_tach_dir: Option<PathBuf>,
    thermal_zones: Vec<CachedThermalZone>,
    power_mode: Option<String>,
    has_nvidia_smi: bool,
}

impl HardwareCollector {
    pub fn new() -> Self {
        let tegra_gpu_load = find_tegra_gpu_load();
        let tegra_devfreq_dir = find_tegra_devfreq();
        let (ina3221_dirs, pwmfan_dir, pwm_tach_dir) = scan_hwmon_devices();
        let thermal_zones = scan_thermal_zones();
        let power_mode = if tegra_gpu_load.is_some() {
            query_nvpmodel()
        } else {
            None
        };
        let has_nvidia_smi = tegra_gpu_load.is_none()
            && Command::new("nvidia-smi")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);

        Self {
            tegra_gpu_load,
            tegra_devfreq_dir,
            ina3221_dirs,
            pwmfan_dir,
            pwm_tach_dir,
            thermal_zones,
            power_mode,
            has_nvidia_smi,
        }
    }

    pub fn collect_gpu(
        &self,
        thermals: &[ThermalSensor],
        power: &PowerInfo,
        mem_total_bytes: u64,
    ) -> GpuInfo {
        if let Some(load_path) = &self.tegra_gpu_load {
            let util = read_u64(load_path)
                .map(|v| (v as f64) / 10.0)
                .unwrap_or(0.0)
                .clamp(0.0, 100.0);

            let (cur_freq_mhz, min_freq_mhz, max_freq_mhz, governor) = self
                .tegra_devfreq_dir
                .as_ref()
                .map(|dir| {
                    let cur = read_u64(&dir.join("cur_freq")).map(|hz| hz / 1_000_000);
                    let min = read_u64(&dir.join("min_freq")).map(|hz| hz / 1_000_000);
                    let max = read_u64(&dir.join("max_freq")).map(|hz| hz / 1_000_000);
                    let gov = fs::read_to_string(dir.join("governor"))
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    (cur, min, max, gov)
                })
                .unwrap_or((None, None, None, None));

            let gpu_temp = thermals
                .iter()
                .find(|t| t.name.to_lowercase().contains("gpu"))
                .map(|t| t.temp_c);

            let gpu_power_w = power
                .rails
                .iter()
                .find(|r| r.name.to_uppercase().contains("GPU"))
                .map(|r| r.power_mw / 1000.0);

            return GpuInfo {
                available: true,
                name: "Jetson Orin iGPU".to_string(),
                backend: "tegra-sysfs".to_string(),
                utilization_pct: util,
                cur_freq_mhz,
                min_freq_mhz,
                max_freq_mhz,
                vram_used_bytes: None,
                vram_total_bytes: Some(mem_total_bytes),
                temp_c: gpu_temp,
                power_w: gpu_power_w,
                governor,
                power_mode: self.power_mode.clone(),
                unified_memory: true,
            };
        }

        if self.has_nvidia_smi {
            if let Some(info) = query_nvidia_smi() {
                return info;
            }
        }

        GpuInfo {
            available: false,
            name: "No GPU detected".to_string(),
            backend: "none".to_string(),
            ..Default::default()
        }
    }

    pub fn collect_thermals(&self) -> Vec<ThermalSensor> {
        let mut sensors = Vec::with_capacity(self.thermal_zones.len());

        for zone in &self.thermal_zones {
            // Some Jetson zones (e.g. cv0/1/2) return EAGAIN or empty when power-gated; skip cleanly.
            let Ok(temp_raw) = fs::read_to_string(&zone.temp_path) else {
                continue;
            };
            let Ok(millic) = temp_raw.trim().parse::<i64>() else {
                continue;
            };
            if millic <= -100_000 || millic > 200_000 {
                continue;
            }
            sensors.push(ThermalSensor {
                name: zone.name.clone(),
                temp_c: (millic as f64) / 1000.0,
                critical_c: zone.critical_c,
            });
        }

        sensors
    }

    pub fn collect_power(&self) -> PowerInfo {
        let mut rails = Vec::new();
        let mut total_mw = 0.0;

        for dir in &self.ina3221_dirs {
            for ch in 1..=3 {
                let label_path = dir.join(format!("in{ch}_label"));
                let Ok(label_raw) = fs::read_to_string(&label_path) else {
                    continue;
                };
                let label = label_raw.trim().to_string();
                if label.is_empty() || label.to_lowercase().contains("sum") {
                    continue;
                }
                let Some(mv) = read_f64(&dir.join(format!("in{ch}_input"))) else {
                    continue;
                };
                let Some(ma) = read_f64(&dir.join(format!("curr{ch}_input"))) else {
                    continue;
                };
                let mw = (mv * ma) / 1000.0;
                total_mw += mw;
                rails.push(PowerRail {
                    name: label,
                    voltage_mv: mv,
                    current_ma: ma,
                    power_mw: mw,
                });
            }
        }

        PowerInfo {
            rails,
            total_w: total_mw / 1000.0,
        }
    }

    pub fn collect_fan(&self) -> FanInfo {
        let pwm_pct = self
            .pwmfan_dir
            .as_ref()
            .and_then(|d| read_f64(&d.join("pwm1")))
            .map(|v| (v / 255.0 * 100.0).clamp(0.0, 100.0));

        let rpm = self
            .pwm_tach_dir
            .as_ref()
            .and_then(|d| read_u64(&d.join("rpm")).or_else(|| read_u64(&d.join("fan1_input"))));

        FanInfo {
            available: pwm_pct.is_some() || rpm.is_some(),
            pwm_pct,
            rpm,
        }
    }
}

fn find_tegra_gpu_load() -> Option<PathBuf> {
    let candidates = [
        "/sys/devices/platform/bus@0/17000000.gpu/load",
        "/sys/devices/gpu.0/load",
        "/sys/devices/17000000.ga10b/load",
        "/sys/devices/17000000.gv11b/load",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn find_tegra_devfreq() -> Option<PathBuf> {
    let candidates = [
        "/sys/class/devfreq/17000000.gpu",
        "/sys/class/devfreq/17000000.ga10b",
        "/sys/class/devfreq/17000000.gv11b",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn scan_hwmon_devices() -> (Vec<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let mut ina3221 = Vec::new();
    let mut pwmfan = None;
    let mut pwm_tach = None;

    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(name) = fs::read_to_string(path.join("name")) else {
                continue;
            };
            match name.trim() {
                "ina3221" => ina3221.push(path),
                "pwmfan" => pwmfan = Some(path),
                "pwm_tach" | "tachometer" => pwm_tach = Some(path),
                _ => {}
            }
        }
    }
    ina3221.sort();
    (ina3221, pwmfan, pwm_tach)
}

fn scan_thermal_zones() -> Vec<CachedThermalZone> {
    let mut zones = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/thermal") else {
        return zones;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let fname = entry.file_name();
        let Some(fname_str) = fname.to_str() else {
            continue;
        };
        if !fname_str.starts_with("thermal_zone") {
            continue;
        }
        let Ok(name_raw) = fs::read_to_string(path.join("type")) else {
            continue;
        };
        let temp_path = path.join("temp");
        let critical_c = read_critical_trip(&path);
        zones.push(CachedThermalZone {
            temp_path,
            name: name_raw.trim().to_string(),
            critical_c,
        });
    }

    zones.sort_by(|a, b| a.name.cmp(&b.name));
    zones
}

fn read_critical_trip(zone_dir: &Path) -> Option<f64> {
    for i in 0..8 {
        let t_path = zone_dir.join(format!("trip_point_{i}_type"));
        let Ok(kind) = fs::read_to_string(t_path) else {
            continue;
        };
        if kind.trim() == "critical" {
            let v_path = zone_dir.join(format!("trip_point_{i}_temp"));
            if let Some(mc) = read_u64(&v_path) {
                return Some((mc as f64) / 1000.0);
            }
        }
    }
    None
}

fn query_nvidia_smi() -> Option<GpuInfo> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,clocks.current.graphics,clocks.max.graphics",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 5 {
        return None;
    }
    let util = parts[1].parse::<f64>().ok()?;
    let mem_used = parts[2].parse::<u64>().ok().map(|m| m * 1024 * 1024);
    let mem_total = parts[3].parse::<u64>().ok().map(|m| m * 1024 * 1024);
    let temp = parts[4].parse::<f64>().ok();
    let cur_mhz = parts.get(5).and_then(|s| s.parse::<u64>().ok());
    let max_mhz = parts.get(6).and_then(|s| s.parse::<u64>().ok());

    Some(GpuInfo {
        available: true,
        name: parts[0].to_string(),
        backend: "nvidia-smi".to_string(),
        utilization_pct: util.clamp(0.0, 100.0),
        cur_freq_mhz: cur_mhz,
        min_freq_mhz: None,
        max_freq_mhz: max_mhz,
        vram_used_bytes: mem_used,
        vram_total_bytes: mem_total,
        temp_c: temp,
        power_w: None,
        governor: None,
        power_mode: None,
        unified_memory: false,
    })
}

fn query_nvpmodel() -> Option<String> {
    let out = Command::new("nvpmodel").arg("-q").output().ok()?;
    if !out.status.success() {
        return None;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(rest) = line.strip_prefix("NV Power Mode:") {
            let mode = rest.trim();
            if !mode.is_empty() {
                return Some(mode.to_string());
            }
        }
    }
    None
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

fn read_f64(path: &Path) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse::<f64>().ok()
}
