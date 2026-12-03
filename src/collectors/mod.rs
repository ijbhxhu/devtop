pub mod ai_usage;
pub mod cpu_mem;
pub mod disk;
pub mod jetson;
pub mod ollama;
pub mod process;

use crate::model::{AiProviderUsage, OllamaInfo, Snapshot};
use chrono::Local;
use std::time::{Duration, Instant};

pub struct TelemetryEngine {
    cpu_mem: cpu_mem::CpuMemCollector,
    hw: jetson::HardwareCollector,
    disk: disk::DiskCollector,
    process: process::ProcessCollector,
    ollama: ollama::OllamaCollector,
    ai_usage: ai_usage::AiUsageCollector,
    enable_ai: bool,
    last_ollama_poll: Option<Instant>,
    cached_ollama: OllamaInfo,
    last_ai_poll: Option<Instant>,
    cached_ai: Vec<AiProviderUsage>,
}

impl TelemetryEngine {
    pub fn new(ollama_url: String, enable_ai: bool) -> Self {
        Self {
            cpu_mem: cpu_mem::CpuMemCollector::new(),
            hw: jetson::HardwareCollector::new(),
            disk: disk::DiskCollector::new(),
            process: process::ProcessCollector::new(),
            ollama: ollama::OllamaCollector::new(ollama_url),
            ai_usage: ai_usage::AiUsageCollector::new(),
            enable_ai,
            last_ollama_poll: None,
            cached_ollama: OllamaInfo::default(),
            last_ai_poll: None,
            cached_ai: Vec::new(),
        }
    }

    pub fn force_refresh_slow(&mut self) {
        self.last_ollama_poll = None;
        self.last_ai_poll = None;
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let host = self.cpu_mem.collect_host();
        let cpu = self.cpu_mem.collect_cpu();
        let memory = self.cpu_mem.collect_memory();
        let thermals = self.hw.collect_thermals();
        let gpu = self.hw.collect_gpu(&thermals, memory.total_bytes);
        let power = self.hw.collect_power();
        let fan = self.hw.collect_fan();
        let disks = self.disk.collect_mounts();
        let disk_io = self.disk.collect_io();
        let (processes, process_groups) = self.process.collect();

        if self
            .last_ollama_poll
            .map(|t| now.duration_since(t) >= Duration::from_secs(3))
            .unwrap_or(true)
        {
            self.cached_ollama = self.ollama.collect();
            self.last_ollama_poll = Some(now);
        }

        if self.enable_ai
            && self
                .last_ai_poll
                .map(|t| now.duration_since(t) >= Duration::from_secs(30))
                .unwrap_or(true)
        {
            self.cached_ai = self.ai_usage.collect();
            self.last_ai_poll = Some(now);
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
            processes,
            process_groups,
            ollama: self.cached_ollama.clone(),
            ai_usage: self.cached_ai.clone(),
        }
    }
}
