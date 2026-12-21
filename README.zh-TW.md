# devtop

[![Release](https://img.shields.io/github/v/release/ijbhxhu/devtop)](https://github.com/ijbhxhu/devtop/releases/latest)
[![CI](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml/badge.svg)](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/ijbhxhu/devtop)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ijbhxhu/devtop?style=social)](https://github.com/ijbhxhu/devtop)

[English](README.md) | **繁體中文** | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

**devtop** 是一款專為 Linux 與 NVIDIA Jetson 軟體工程師打造、以 Rust 編寫的免背景常駐程式（Zero-Daemon）、高容錯 AI 原生系統監控儀表板。

針對 `jtop` 在實務開發中容易因短生命週期行程而崩潰的痛點設計，`devtop` 以單一輕量執行檔整合硬體健康、磁碟與網路狀態、地端 LLM 執行環境（Ollama），以及 AI 開發工具用量（Claude Code、Codex/ChatGPT、Grok）。

## 核心特色

- **防崩潰架構**：直接讀取 Linux `/sys` 與 `/proc` 並做嚴格錯誤隔離，遇到 CI / Docker / Node 等瞬間結束的短命 PID（`ENOENT`/`ESRCH`）或休眠中的溫感測器，只會安全跳過或降級，絕不閃退。
- **NVIDIA Jetson + 通用 GPU 支援**：原生支援 Jetson AGX Orin（免 `sudo` 讀取 `tegra-sysfs` GPU 負載與時脈、統一記憶體、溫區、INA3221 功耗軌、風扇 PWM/RPM、`nvpmodel`），並在一般 Linux 獨顯機器上自動 fallback 至 `nvidia-smi`。
- **工程師專屬：空間、網路、Port 與空間黑洞**：提供掛載點容量與 Inode 使用率、即時磁碟讀寫 I/O（MB/s）、網路 RX/TX 吞吐量、Linux PSI（`/proc/pressure/{cpu,memory,io}`）與 `D` 狀態阻塞程序監控、高 I/O 阻塞 / 低 Page Cache / OOM Kill 頂部警示、TCP Listening Port 對應 PID 查詢、非同步磁碟空間黑洞掃描（`[d]`），以及開發者語意行程分組。
- **地端 AI（Ollama）可視化**：背景輪詢 `/api/ps` 與 `/api/tags`，即時顯示載入中的模型、VRAM 佔用、Context 長度與 TTL 倒數，並與統一記憶體聯動呈現。
- **AI Coding 用量追蹤**：
  - **Claude Code**：免金鑰自動掃描 `~/.claude/projects/**/*.jsonl`（採 `mtime + size` 快取），統計 5 小時 / 24 小時 / 30 天 Token 與預估花費。
  - **Codex / ChatGPT CLI**：免金鑰自動掃描 `~/.codex/sessions/**/*.jsonl`（支援穿透 symlink）。
  - **Grok (xAI)**：自動偵測 `~/.grok/logs/unified.jsonl`，並支援選填 `XAI_MANAGEMENT_KEY` 與 `XAI_TEAM_ID` 查詢預付餘額。
- **多種輸出模式**：互動式 TUI（預設）、`--web [addr]` 內建即時網頁儀表板（預設 `127.0.0.1:9090`）、`--json` 完整遙測快照，以及 `--statusline`（適合整合進 `tmux` / `zsh`）。
- **Docker 容器即時監控**：若本機可存取 `docker`，自動顯示運行中容器的 CPU%、記憶體與 Port 映射。
- **低開銷採集架構**：快取靜態主機資訊、溫區 `trip_point` 門檻與行程 `cmdline`/分組結果（以 `starttime` 驗證避免 PID 重用誤判）；`/proc` 解析避免多餘 `Vec` 配置，並調優背景輪詢間隔（Listening Port `8s`、Docker `15s` 且無運行中容器時跳過 `docker stats`、worker 休眠 `500ms`），大幅降低常駐 CPU 與系統呼叫負荷。

## 安裝與執行

### 下載預編譯執行檔（Linux x86_64 / ARM64 Jetson）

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

### 從原始碼編譯

```bash
cargo build --release
./target/release/devtop
```

### CLI 參數

```bash
devtop                 # 啟動互動式 TUI 儀表板
devtop --web           # 啟動內嵌 Web Dashboard (http://127.0.0.1:9090)
devtop --web 0.0.0.0:9090  # 開放區域網路瀏覽器存取
devtop --json          # 輸出單次完整 JSON 遙測快照
devtop --statusline    # 輸出精簡單行狀態（適合 tmux/zsh）
devtop --interval 500  # 自訂畫面更新間隔（毫秒）
devtop --no-ai         # 停用 AI Coding 用量掃描
```

### 快捷鍵說明

- `1`–`5` 或 `Tab` / `h` / `l`：切換分頁（`Cockpit`、`Procs`、`Disk/Net`、`AI/LLM`、`Ports/Bloat`）
- `j` / `k` 或 `↑` / `↓`：上下選取行程或群組
- `Enter`：展開檢視選取群組內的子行程或完整指令
- `/`：即時過濾行程與群組
- `g`：切換「工作負載分組」或「原始 PID 列表」
- `s`：切換排序依據（`CPU%` / `Memory`）
- `d`：觸發非同步磁碟空間黑洞掃描（Disk Bloat Radar）
- `u`：在 `AI/LLM` 分頁卸載選取的運行中 Ollama 模型（`keep_alive=0`）
- `x`：在 `Ports/Bloat` 分頁對選取的 Listening Port 行程送出 `SIGTERM` 釋放 Port
- `t`：切換主題（`TokyoNight` / `NVIDIA` / `Catppuccin` / `Nord`，自動記憶於 `~/.config/devtop/config.json`）
- `p` 或 `空白鍵`：暫停 / 恢復畫面更新
- `r`：強制背景重新整理 Ollama 與 AI 用量
- `?`：開啟快捷鍵說明視窗
- `q` / `Esc` / `Ctrl+C`：離開

## 授權條款

Apache-2.0 — 詳見 [LICENSE](LICENSE)。
