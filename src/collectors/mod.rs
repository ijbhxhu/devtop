pub mod ai_usage;
pub mod cpu_mem;
pub mod disk;
pub mod jetson;
pub mod net;
pub mod ollama;
pub mod process;

use crate::model::{AiProviderUsage, OllamaInfo, Snapshot};
use chrono::Local;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

struct SlowState {
    ollama: OllamaInfo,
    ai_usage: Vec<AiProviderUsage>,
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
    refresh_tx: Option<mpsc::Sender<()>>,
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
            })),
            refresh_tx: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    /// Starts the non-blocking background worker for Ollama & AI usage polling (used in TUI mode).
    pub fn start_background_worker(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel::<()>();
        let state = Arc::clone(&self.slow_state);
        let stop = Arc::clone(&self.stop_flag);
        let ollama_url = self.ollama_url.clone();
        let enable_ai = self.enable_ai;

        let handle = thread::spawn(move || {
            let ollama = ollama::OllamaCollector::new(ollama_url);
            let mut ai_usage = ai_usage::AiUsageCollector::new();
            let mut last_ollama: Option<Instant> = None;
            let mut last_ai: Option<Instant> = None;

            while !stop.load(Ordering::Relaxed) {
                let now = Instant::now();
                let mut forced = false;
                while rx.try_recv().is_ok() {
                    forced = true;
                }

                if forced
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

                if enable_ai
                    && (forced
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

                // Wait up to 250ms for a manual refresh signal before next check
                let _ = rx.recv_timeout(Duration::from_millis(250));
            }
        });

        self.refresh_tx = Some(tx);
        self.worker = Some(handle);
    }

    pub fn force_refresh_slow(&mut self) {
        if let Some(tx) = &self.refresh_tx {
            let _ = tx.send(());
        }
    }

    /// Synchronous full sample for one-shot CLI modes (--json / --statusline).
    pub fn sample_sync(&mut self) -> Snapshot {
        let ollama = ollama::OllamaCollector::new(self.ollama_url.clone()).collect();
        let ai_usage = if self.enable_ai {
            ai_usage::AiUsageCollector::new().collect()
        } else {
            Vec::new()
        };
        if let Ok(mut guard) = self.slow_state.lock() {
            guard.ollama = ollama;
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
        let (processes, process_groups) = self.process.collect();

        let (ollama, ai_usage) = self
            .slow_state
            .lock()
            .map(|g| (g.ollama.clone(), g.ai_usage.clone()))
            .unwrap_or_default();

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
            processes,
            process_groups,
            ollama,
            ai_usage,
        }
    }
}

impl Drop for TelemetryEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(tx) = self.refresh_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}
