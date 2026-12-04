# devtop

[English](README.md) | [繁體中文](README.zh-TW.md) | **简体中文** | [日本語](README.ja.md) | [한국어](README.ko.md)

**devtop** 是一款专为 Linux 与 NVIDIA Jetson 软件工程师打造、使用 Rust 编写的免后台常驻进程（Zero-Daemon）、高容错 AI 原生系统监控仪表板。

针对 `jtop` 在日常开发中容易因短生命周期进程而崩溃的痛点设计，`devtop` 以单一轻量可执行文件整合硬件健康、磁盘与网络状态、本地 LLM 运行环境（Ollama），以及 AI 编程工具用量（Claude Code、Codex/ChatGPT、Grok）。

## 核心特性

- **防崩溃架构**：直接读取 Linux `/sys` 与 `/proc` 并做严格错误隔离，遇到 CI / Docker / Node 等瞬间退出的短命 PID（`ENOENT`/`ESRCH`）或休眠中的温度传感器时安全跳过或降级，绝不闪退。
- **NVIDIA Jetson + 通用 GPU 支持**：原生支持 Jetson AGX Orin（免 `sudo` 读取 `tegra-sysfs` GPU 负载与频率、统一内存、温区、INA3221 功耗轨、风扇 PWM/RPM、`nvpmodel`），并在普通 Linux 独显机器上自动 fallback 至 `nvidia-smi`。
- **工程师专属：空间、网络、端口与空间黑洞**：提供挂载点容量与 Inode 使用率、实时磁盘读写 I/O（MB/s）、网络 RX/TX 吞吐量、TCP 监听端口到 PID 映射、异步磁盘空间黑洞扫描（`[d]`）、OOM Kill 告警，以及开发者语义进程分组。
- **本地 AI（Ollama）可视化**：后台轮询 `/api/ps` 与 `/api/tags`，实时展示加载中的模型、VRAM 占用、Context 长度与 TTL 倒计时，并与统一内存联动显示。
- **AI Coding 用量追踪**：
  - **Claude Code**：免密钥自动扫描 `~/.claude/projects/**/*.jsonl`（带 `mtime + size` 缓存），统计 5 小时 / 24 小时 / 30 天 Token 与估算花费。
  - **Codex / ChatGPT CLI**：免密钥自动扫描 `~/.codex/sessions/**/*.jsonl`（支持跟随 symlink）。
  - **Grok (xAI)**：自动检测 `~/.grok/logs/unified.jsonl`，并支持选填 `XAI_MANAGEMENT_KEY` 与 `XAI_TEAM_ID` 查询预付余额。
- **多种输出模式**：交互式 TUI（默认）、`--json` 完整遥测快照，以及 `--statusline`（适用于 `tmux` / `zsh`）。

## 编译与运行

```bash
cargo build --release
./target/release/devtop
```

### CLI 参数

```bash
devtop                 # 启动交互式 TUI 仪表板
devtop --json          # 输出单次完整 JSON 遥测快照
devtop --statusline    # 输出精简单行状态（适用于 tmux/zsh）
devtop --interval 500  # 自定义刷新间隔（毫秒）
devtop --no-ai         # 禁用 AI Coding 用量扫描
```

### 快捷键

- `1`–`5` 或 `Tab` / `h` / `l`：切换标签页（`Cockpit`、`Procs`、`Disk/Net`、`AI/LLM`、`Ports/Bloat`）
- `j` / `k` 或 `↑` / `↓`：上下选择进程或分组
- `Enter`：展开查看选中分组内的子进程或完整命令
- `/`：实时过滤进程与分组
- `g`：切换“工作负载分组”或“原始 PID 列表”
- `s`：切换排序方式（`CPU%` / `Memory`）
- `d`：触发异步磁盘空间黑洞扫描（Disk Bloat Radar）
- `t`：切换主题（`TokyoNight` / `NVIDIA` / `Catppuccin` / `Nord`，自动保存至 `~/.config/devtop/config.json`）
- `p` 或 `空格`：暂停 / 恢复刷新
- `r`：强制后台刷新 Ollama 与 AI 用量
- `?`：打开快捷键帮助弹窗
- `q` / `Esc` / `Ctrl+C`：退出

## 开源协议

Apache-2.0 — 详见 [LICENSE](LICENSE)。
