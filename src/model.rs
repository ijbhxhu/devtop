use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub timestamp: String,
    pub host: HostInfo,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpu: GpuInfo,
    pub thermals: Vec<ThermalSensor>,
    pub power: PowerInfo,
    pub fan: FanInfo,
    pub disks: Vec<DiskMount>,
    pub disk_io: Vec<DiskIoRate>,
    pub network: Vec<NetIoRate>,
    pub listening_ports: Vec<ListeningPort>,
    pub bloat_entries: Vec<BloatEntry>,
    pub bloat_scanning: bool,
    pub oom_kills: u64,
    pub d_state_count: usize,
    pub d_state_names: Vec<String>,
    pub inotify_max_watches: u64,
    pub inotify_max_instances: u64,
    pub psi: PsiInfo,
    pub docker_containers: Vec<DockerContainer>,
    pub processes: Vec<ProcessInfo>,
    pub process_groups: Vec<ProcessGroup>,
    pub ollama: OllamaInfo,
    pub local_ai_servers: Vec<LocalAiServer>,
    pub ai_usage: Vec<AiProviderUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HostInfo {
    pub hostname: String,
    pub platform: String,
    pub kernel: String,
    pub uptime_secs: u64,
    pub is_jetson: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CpuInfo {
    pub total_pct: f64,
    pub per_core_pct: Vec<f64>,
    pub core_count: usize,
    pub load_avg: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub cached_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GpuInfo {
    pub available: bool,
    pub name: String,
    pub backend: String, // "tegra-sysfs", "nvidia-smi", "none"
    pub utilization_pct: f64,
    pub cur_freq_mhz: Option<u64>,
    pub min_freq_mhz: Option<u64>,
    pub max_freq_mhz: Option<u64>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
    pub temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub governor: Option<String>,
    pub power_mode: Option<String>,
    pub unified_memory: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThermalSensor {
    pub name: String,
    pub temp_c: f64,
    pub critical_c: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PowerRail {
    pub name: String,
    pub voltage_mv: f64,
    pub current_ma: f64,
    pub power_mw: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PowerInfo {
    pub rails: Vec<PowerRail>,
    pub total_w: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FanInfo {
    pub available: bool,
    pub pwm_pct: Option<f64>,
    pub rpm: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiskMount {
    pub device: String,
    pub mount_point: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub used_pct: f64,
    pub inode_used_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiskIoRate {
    pub device: String,
    pub read_mb_s: f64,
    pub write_mb_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetIoRate {
    pub interface: String,
    pub rx_mb_s: f64,
    pub tx_mb_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListeningPort {
    pub proto: String,
    pub port: u16,
    pub bind: String,
    pub pid: Option<i32>,
    pub process_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BloatEntry {
    pub label: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PsiMetric {
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub full_avg10: f64,
    pub full_avg60: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PsiInfo {
    pub cpu: PsiMetric,
    pub memory: PsiMetric,
    pub io: PsiMetric,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DockerContainer {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub cpu_pct: String,
    pub mem_usage: String,
    pub ports: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProcessInfo {
    pub pid: i32,
    pub name: String,
    pub group: String,
    pub cpu_pct: f64,
    pub mem_bytes: u64,
    pub state: String,
    pub cmdline: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProcessGroup {
    pub name: String,
    pub count: usize,
    pub cpu_pct: f64,
    pub mem_bytes: u64,
    pub sample_cmd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OllamaModelRunning {
    pub name: String,
    pub size_bytes: u64,
    pub size_vram_bytes: u64,
    pub context_length: Option<u64>,
    pub quantization: String,
    pub parameter_size: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OllamaInfo {
    pub online: bool,
    pub endpoint: String,
    pub running: Vec<OllamaModelRunning>,
    pub installed_count: usize,
    pub installed_total_bytes: u64,
    pub total_vram_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalAiServer {
    pub pid: i32,
    pub runtime: String,
    pub name: String,
    pub port: Option<u16>,
    pub cpu_pct: f64,
    pub mem_bytes: u64,
    pub state: String,
    pub model_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiProviderUsage {
    pub provider: String, // "Claude Code", "Codex / ChatGPT", "Grok (xAI)"
    pub source: String,   // "local-logs", "billing-api", "not-detected"
    pub available: bool,
    pub tokens_5h: u64,
    pub tokens_24h: u64,
    pub tokens_30d: u64,
    pub est_cost_24h_usd: f64,
    pub est_cost_30d_usd: f64,
    pub balance_usd: Option<f64>,
    pub sessions_24h: usize,
    pub last_activity: Option<String>,
    pub note: String,
}
