pub mod ai_usage;
pub mod cpu_mem;
pub mod dev;
pub mod disk;
pub mod jetson;
pub mod net;
pub mod ollama;
pub mod process;

use crate::model::{
    AiProviderUsage, BloatEntry, DockerContainer, ListeningPort, OllamaInfo, Snapshot,
};
use chrono::Local;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

enum WorkerCmd {
    RefreshSlow,
    ScanBloat,
    UnloadOllama(String),
}

struct SlowState {
    ollama: OllamaInfo,
    ai_usage: Vec<AiProviderUsage>,
    listening_ports: Vec<ListeningPort>,
    bloat_entries: Vec<BloatEntry>,
    bloat_scanning: bool,
    docker_containers: Vec<DockerContainer>,
}

pub struct TelemetryEngine {
    cpu_mem: cpu_mem::CpuMemCollector,
    hw: jetson::HardwareCollector,
    disk: disk::DiskCollector,
    net: net::NetCollector,
    process: process::ProcessCollector,
    ollama_url: String,
    enable_ai: bool,
    slow_state: Arc<Mutex<SlowState>>,
    cmd_tx: Option<mpsc::Sender<WorkerCmd>>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl TelemetryEngine {
    pub fn new(ollama_url: String, enable_ai: bool) -> Self {
        Self {
            cpu_mem: cpu_mem::CpuMemCollector::new(),
            hw: jetson::HardwareCollector::new(),
            disk: disk::DiskCollector::new(),
            net: net::NetCollector::new(),
            process: process::ProcessCollector::new(),
            ollama_url,
            enable_ai,
            slow_state: Arc::new(Mutex::new(SlowState {
                ollama: OllamaInfo::default(),
                ai_usage: Vec::new(),
                listening_ports: Vec::new(),
                bloat_entries: Vec::new(),
                bloat_scanning: false,
                docker_containers: Vec::new(),
            })),
            cmd_tx: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    /// Starts the non-blocking background worker for Ollama, AI usage, listening ports & bloat scans.
    pub fn start_background_worker(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel::<WorkerCmd>();
        let state = Arc::clone(&self.slow_state);
        let stop = Arc::clone(&self.stop_flag);
        let ollama_url = self.ollama_url.clone();
        let enable_ai = self.enable_ai;

        let handle = thread::spawn(move || {
            let ollama = ollama::OllamaCollector::new(ollama_url);
            let mut ai_usage = ai_usage::AiUsageCollector::new();
            let mut last_ollama: Option<Instant> = None;
            let mut last_ports: Option<Instant> = None;
            let mut last_docker: Option<Instant> = None;
            let mut last_ai: Option<Instant> = None;
            let mut initial_bloat_done = false;

            while !stop.load(Ordering::Relaxed) {
                let now = Instant::now();
                let mut forced_slow = false;
                let mut scan_bloat = !initial_bloat_done;

                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        WorkerCmd::RefreshSlow => forced_slow = true,
                        WorkerCmd::ScanBloat => scan_bloat = true,
                        WorkerCmd::UnloadOllama(model) => {
                            let _ = ollama.unload_model(&model);
                            forced_slow = true;
                        }
                    }
                }

                if forced_slow
                    || last_ollama
                        .map(|t| now.duration_since(t) >= Duration::from_secs(3))
                        .unwrap_or(true)
                {
                    let res = ollama.collect();
                    if let Ok(mut guard) = state.lock() {
                        guard.ollama = res;
                    }
                    last_ollama = Some(Instant::now());
                }

                if forced_slow
                    || last_ports
                        .map(|t| now.duration_since(t) >= Duration::from_secs(8))
                        .unwrap_or(true)
                {
                    let ports = dev::collect_listening_ports();
                    if let Ok(mut guard) = state.lock() {
                        guard.listening_ports = ports;
                    }
                    last_ports = Some(Instant::now());
                }

                if forced_slow
                    || last_docker
                        .map(|t| now.duration_since(t) >= Duration::from_secs(15))
                        .unwrap_or(true)
                {
                    let ctrs = dev::collect_docker_containers();
                    if let Ok(mut guard) = state.lock() {
                        guard.docker_containers = ctrs;
                    }
                    last_docker = Some(Instant::now());
                }

                if enable_ai
                    && (forced_slow
                        || last_ai
                            .map(|t| now.duration_since(t) >= Duration::from_secs(30))
                            .unwrap_or(true))
                {
                    let res = ai_usage.collect();
                    if let Ok(mut guard) = state.lock() {
                        guard.ai_usage = res;
                    }
                    last_ai = Some(Instant::now());
                }

                if scan_bloat {
                    initial_bloat_done = true;
                    if let Ok(mut guard) = state.lock() {
                        guard.bloat_scanning = true;
                    }
                    let entries = dev::scan_disk_bloat();
                    if let Ok(mut guard) = state.lock() {
                        guard.bloat_entries = entries;
                        guard.bloat_scanning = false;
                    }
                }

                let _ = rx.recv_timeout(Duration::from_millis(500));
            }
        });

        self.cmd_tx = Some(tx);
        self.worker = Some(handle);
    }

    pub fn force_refresh_slow(&mut self) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(WorkerCmd::RefreshSlow);
        }
    }

    pub fn trigger_bloat_scan(&mut self) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(WorkerCmd::ScanBloat);
        }
    }

    pub fn unload_ollama_model(&mut self, model: String) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(WorkerCmd::UnloadOllama(model));
        }
    }

    /// Synchronous full sample for one-shot CLI modes (--json / --statusline).
    pub fn sample_sync(&mut self) -> Snapshot {
        let ollama = ollama::OllamaCollector::new(self.ollama_url.clone()).collect();
        let listening_ports = dev::collect_listening_ports();
        let docker_containers = dev::collect_docker_containers();
        let ai_usage = if self.enable_ai {
            ai_usage::AiUsageCollector::new().collect()
        } else {
            Vec::new()
        };
        if let Ok(mut guard) = self.slow_state.lock() {
            guard.ollama = ollama;
            guard.listening_ports = listening_ports;
            guard.docker_containers = docker_containers;
            guard.ai_usage = ai_usage;
        }
        self.sample()
    }

    /// Fast non-blocking sample for the TUI render loop.
    pub fn sample(&mut self) -> Snapshot {
        let host = self.cpu_mem.collect_host();
        let cpu = self.cpu_mem.collect_cpu();
        let memory = self.cpu_mem.collect_memory();
        let thermals = self.hw.collect_thermals();
        let power = self.hw.collect_power();
        let mut gpu = self.hw.collect_gpu(&thermals, &power, memory.total_bytes);
        let fan = self.hw.collect_fan();
        let disks = self.disk.collect_mounts();
        let disk_io = self.disk.collect_io();
        let network = self.net.collect();
        let oom_kills = dev::collect_oom_kills();
        let (inotify_max_watches, inotify_max_instances) = dev::read_inotify_limits();
        let psi = dev::collect_psi();
        let (processes, process_groups) = self.process.collect();
        let d_state_count = processes.iter().filter(|p| p.state == "D").count();
        let d_state_names: Vec<String> = processes
            .iter()
            .filter(|p| p.state == "D")
            .take(3)
            .map(|p| p.name.clone())
            .collect();

        let (ollama, ai_usage, listening_ports, bloat_entries, bloat_scanning, docker_containers) =
            self.slow_state
                .lock()
                .map(|g| {
                    (
                        g.ollama.clone(),
                        g.ai_usage.clone(),
                        g.listening_ports.clone(),
                        g.bloat_entries.clone(),
                        g.bloat_scanning,
                        g.docker_containers.clone(),
                    )
                })
                .unwrap_or_default();

        let local_ai_servers = dev::detect_local_ai_servers(&processes, &listening_ports);

        if gpu.unified_memory && gpu.vram_used_bytes.is_none() && ollama.total_vram_bytes > 0 {
            gpu.vram_used_bytes = Some(ollama.total_vram_bytes);
        }

        Snapshot {
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            host,
            cpu,
            memory,
            gpu,
            thermals,
            power,
            fan,
            disks,
            disk_io,
            network,
            listening_ports,
            bloat_entries,
            bloat_scanning,
            oom_kills,
            d_state_count,
            d_state_names,
            inotify_max_watches,
            inotify_max_instances,
            psi,
            docker_containers,
            processes,
            process_groups,
            ollama,
            local_ai_servers,
            ai_usage,
        }
    }
}

impl Drop for TelemetryEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(WorkerCmd::RefreshSlow);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}
