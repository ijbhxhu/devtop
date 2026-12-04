mod collectors;
mod config;
mod model;
mod ui;
mod web;

use clap::Parser;
use collectors::TelemetryEngine;
use std::thread;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "devtop",
    version,
    about = "Fault-tolerant AI-native system cockpit for Linux & NVIDIA Jetson engineers"
)]
struct Cli {
    /// Refresh interval in milliseconds for TUI mode
    #[arg(short, long, default_value_t = 1000)]
    interval: u64,

    /// Local Ollama base URL
    #[arg(long, default_value = "http://127.0.0.1:11434")]
    ollama_url: String,

    /// Output a single telemetry snapshot as JSON and exit
    #[arg(long)]
    json: bool,

    /// Output a single-line summary for tmux / zsh statusline and exit
    #[arg(long)]
    statusline: bool,

    /// Disable AI coding usage log/API scanning
    #[arg(long)]
    no_ai: bool,

    /// Start built-in web dashboard server (e.g. --web or --web 0.0.0.0:9090)
    #[arg(long, num_args = 0..=1, default_missing_value = "127.0.0.1:9090")]
    web: Option<String>,
}

fn main() {
    let cli = Cli::parse();
    let mut engine = TelemetryEngine::new(cli.ollama_url, !cli.no_ai);

    if cli.json || cli.statusline {
        // Brief pause so CPU and disk I/O deltas have a real interval
        thread::sleep(Duration::from_millis(250));
        let snap = engine.sample_sync();
        if cli.json {
            match serde_json::to_string_pretty(&snap) {
                Ok(s) => println!("{s}"),
                Err(e) => {
                    eprintln!("Failed to serialize snapshot: {e}");
                    std::process::exit(1);
                }
            }
        } else {
            let peak_t = snap
                .thermals
                .iter()
                .map(|t| t.temp_c)
                .fold(0.0_f64, f64::max);
            let mem_pct = if snap.memory.total_bytes > 0 {
                (snap.memory.used_bytes as f64) / (snap.memory.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            println!(
                "CPU:{:.0}% GPU:{:.0}% MEM:{:.0}% Tj:{:.0}°C PWR:{:.1}W Ollama:{}m",
                snap.cpu.total_pct,
                snap.gpu.utilization_pct,
                mem_pct,
                peak_t,
                snap.power.total_w,
                snap.ollama.running.len()
            );
        }
        return;
    }

    if let Some(bind_addr) = cli.web {
        if let Err(e) = web::run_web(engine, &bind_addr) {
            eprintln!("devtop web error: {e}");
            std::process::exit(1);
        }
        return;
    }

    if let Err(e) = ui::run_tui(engine, cli.interval) {
        eprintln!("devtop TUI error: {e}");
        std::process::exit(1);
    }
}
