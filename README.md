# devtop

[![Release](https://img.shields.io/github/v/release/ijbhxhu/devtop)](https://github.com/ijbhxhu/devtop/releases/latest)
[![CI](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml/badge.svg)](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/ijbhxhu/devtop)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ijbhxhu/devtop?style=social)](https://github.com/ijbhxhu/devtop)

**English** | [繁體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

**devtop** is a fault-tolerant, zero-daemon, AI-native system cockpit written in Rust for Linux and NVIDIA Jetson software engineers.

Built as a modern, crash-proof alternative to `jtop`, `devtop` brings together hardware health, storage space, local LLM runtimes (Ollama), and AI coding assistant usage (Claude Code, Codex/ChatGPT, Grok) in a single lightweight binary.

## Key Features

- **Crash-Proof by Design**: Reads Linux `/sys` and `/proc` directly with strict fault isolation—short-lived CI/Docker/Node PIDs (`ENOENT`/`ESRCH`) and power-gated thermal zones never crash the monitor.
- **NVIDIA Jetson + General GPU Support**: First-class support for Jetson AGX Orin (`tegra-sysfs` GPU load/freq, unified memory, `thermal_zone*`, INA3221 power rails, `pwmfan`/`pwm_tach`, `nvpmodel`) without requiring `sudo`, plus automatic `nvidia-smi` fallback for discrete GPUs.
- **Engineer-Focused Storage, Network, Ports & Bloat**: Mounted filesystem usage, inode usage, live block I/O (MB/s), network RX/TX throughput (MB/s), Linux PSI (`/proc/pressure/{cpu,memory,io}`) & `D`-state stall tracking, header alerts for high I/O stall / low Page Cache / OOM kills, TCP listening port-to-PID mapping, async disk bloat radar (`[d]`), and semantic developer workload grouping.
- **Local AI Visibility (Ollama)**: Live `/api/ps` and `/api/tags` polling showing loaded models, VRAM footprint, context length, and TTL countdown alongside unified memory.
- **AI Coding Usage Tracking**:
  - **Claude Code**: Zero-auth local incremental scan of `~/.claude/projects/**/*.jsonl` (5h / 24h / 30d tokens & estimated cost).
  - **Codex / ChatGPT CLI**: Zero-auth local scan of `~/.codex/sessions/**/*.jsonl` (follows symlinks).
  - **Grok (xAI)**: Auto-detects `~/.grok/logs/unified.jsonl` and optionally queries xAI Management API prepaid balance when `XAI_MANAGEMENT_KEY` and `XAI_TEAM_ID` are set.
- **Multiple Output Modes**: Interactive TUI (default), `--web [addr]` built-in live web dashboard (`127.0.0.1:9090`), `--json` snapshot, and `--statusline` (for `tmux` / `zsh`).
- **Docker Container Visibility**: Automatically detects running Docker containers with CPU/memory stats and ports when `docker` is accessible.
- **Low-Overhead Telemetry**: Caches static host metadata, thermal zone trip points, and per-PID `cmdline`/group classifications (keyed by process `starttime` to stay safe across PID reuse), uses allocation-free `/proc` parsing, and polls heavy background sources at tuned intervals (ports `8s`, Docker `15s`, skipping `docker stats` when idle, worker wake `500ms`).

## Install & Run

### Prebuilt Binary (Linux x86_64 / ARM64 Jetson)

```bash
ARCH=$(uname -m)
case "$ARCH" in
  x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
  aarch64) TARGET="aarch64-unknown-linux-gnu" ;;
esac
VER=$(curl -fsSL https://api.github.com/repos/ijbhxhu/devtop/releases/latest | grep -oE '"tag_name":\s*"[^"]+"' | head -n1 | cut -d'"' -f4)
curl -fsSL "https://github.com/ijbhxhu/devtop/releases/download/${VER}/devtop-${VER}-${TARGET}.tar.gz" | tar -xz -C /usr/local/bin
devtop
```

### Build from Source

```bash
cargo build --release
./target/release/devtop
```

### CLI Options

```bash
devtop                 # Launch interactive TUI
devtop --web           # Launch built-in web dashboard on http://127.0.0.1:9090
devtop --web 0.0.0.0:9090  # Bind web dashboard on all interfaces
devtop --json          # Print full telemetry snapshot as JSON
devtop --statusline    # Print compact one-line status for tmux/zsh
devtop --interval 500  # Custom refresh interval (ms)
devtop --no-ai         # Skip AI coding usage scanning
```

### Keybindings

- `1`–`5` or `Tab` / `h` / `l`: Switch tabs (`Cockpit`, `Procs`, `Disk/Net`, `AI/LLM`, `Ports/Bloat`)
- `j` / `k` or `↑` / `↓`: Move selection in process list
- `Enter`: Inspect selected workload group or PID command
- `/`: Live filter processes & groups
- `g`: Toggle Grouped Workloads vs Raw PIDs
- `s`: Toggle sort order (`CPU%` vs `Memory`)
- `d`: Trigger async Disk Bloat Radar scan
- `u`: Unload selected running Ollama model in the `AI/LLM` tab (`keep_alive=0`)
- `x`: Send `SIGTERM` to the selected listening port PID in the `Ports/Bloat` tab
- `t`: Cycle theme (`TokyoNight` / `NVIDIA` / `Catppuccin` / `Nord`, persisted to `~/.config/devtop/config.json`)
- `p` or `Space`: Pause / Resume updates
- `r`: Force refresh Ollama & AI usage
- `?`: Help dialog
- `q` / `Esc` / `Ctrl+C`: Quit

## License

Apache-2.0 — see [LICENSE](LICENSE).
