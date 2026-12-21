# devtop

[![Release](https://img.shields.io/github/v/release/ijbhxhu/devtop)](https://github.com/ijbhxhu/devtop/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/ijbhxhu/devtop/ci.yml?branch=main&label=CI)](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/ijbhxhu/devtop)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ijbhxhu/devtop?style=social)](https://github.com/ijbhxhu/devtop)

[English](README.md) | [繁體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | **日本語** | [한국어](README.ko.md)

**devtop** は、Linux および NVIDIA Jetson ソフトウェアエンジニア向けに Rust で書かれた、ゼロデーモン・高耐障害性・AI ネイティブのシステムコックピットです。

短命プロセスによってクラッシュしやすい `jtop` のモダンな代替として設計され、ハードウェア状態、ストレージ・ネットワーク、ローカル LLM（Ollama）、AI コーディングアシスタントの使用量（Claude Code、Codex/ChatGPT、Grok）を単一の軽量バイナリに統合します。

## 主な機能

- **クラッシュしない設計**：Linux の `/sys` と `/proc` を直接読み取り、厳格な障害分離を実装。CI / Docker / Node などの短命 PID（`ENOENT`/`ESRCH`）や省電力状態の温度センサーでもクラッシュせず安全にスキップします。
- **NVIDIA Jetson + 汎用 GPU 対応**：Jetson AGX Orin にネイティブ対応（`sudo` 不要で `tegra-sysfs` の GPU 負荷・周波数、ユニファイドメモリ、温度センサー、INA3221 電力レール、ファン PWM/RPM、`nvpmodel` を取得）。通常の Linux GPU マシンでは自動的に `nvidia-smi` にフォールバックします。
- **エンジニア向けストレージ・ネットワーク・ポート監視**：マウント済みファイルシステム容量・inode 使用率、ブロック I/O（MB/s）、ネットワーク RX/TX（MB/s）、Linux PSI（`/proc/pressure/{cpu,memory,io}`）と `D` 状態プロセス監視、高 I/O 停滞・低 Page Cache・OOM Kill アラート、TCP リッスンポートと PID のマッピング、非同期ディスク肥大化スキャン（`[d]`）、開発ワークロード別のプロセスグループ化。
- **ローカル AI 可視化（Ollama）**：`/api/ps` と `/api/tags` をバックグラウンドでポーリングし、ロード中のモデル、VRAM 使用量、コンテキスト長、TTL カウントダウンを表示します。
- **AI コーディング使用量の追跡**：
  - **Claude Code**：認証不要で `~/.claude/projects/**/*.jsonl` を増分スキャン（`mtime + size` キャッシュ対応）、5時間 / 24時間 / 30日間のトークン数と推定コストを集計。
  - **Codex / ChatGPT CLI**：認証不要で `~/.codex/sessions/**/*.jsonl` をスキャン（シンボリックリンク対応）。
  - **Grok (xAI)**：`~/.grok/logs/unified.jsonl` を自動検出し、`XAI_MANAGEMENT_KEY` と `XAI_TEAM_ID` 設定時はプリペイド残高も照会します。
- **多彩な出力モード**：インタラクティブ TUI（デフォルト）、`--web [addr]` 組み込み Web ダッシュボード（既定 `127.0.0.1:9090`）、`--json` スナップショット、`--statusline`（`tmux` / `zsh` 向け）。
- **Docker コンテナ監視**：`docker` が利用可能な場合、稼働中コンテナの CPU%・メモリ・ポートを自動表示します。
- **低オーバーヘッド収集設計**：静的ホスト情報・温度ゾーンの `trip_point`・プロセスごとの `cmdline`/グループ分類（`starttime` で PID 再利用を検証）をキャッシュし、`/proc` 解析の不要な `Vec` 割り当てを削減。バックグラウンド取得間隔も最適化済み（ポート `8s`、Docker `15s`、稼働コンテナなし時は `docker stats` をスキップ、worker 待機 `500ms`）。

## インストールと実行

### ビルド済みバイナリ（Linux x86_64 / ARM64 Jetson）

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

### ソースからビルド

```bash
cargo build --release
./target/release/devtop
```

### CLI オプション

```bash
devtop                 # インタラクティブ TUI を起動
devtop --web           # 組み込み Web ダッシュボードを起動 (http://127.0.0.1:9090)
devtop --web 0.0.0.0:9090  # すべてのインターフェースにバインド
devtop --json          # テレメトリのスナップショットを JSON で出力
devtop --statusline    # tmux / zsh 向けの 1 行サマリーを出力
devtop --interval 500  # 更新間隔（ミリ秒）を指定
devtop --no-ai         # AI コーディング使用量スキャンを無効化
```

### キーバインド

- `1`–`5` または `Tab` / `h` / `l`：タブ切り替え（`Cockpit`、`Procs`、`Disk/Net`、`AI/LLM`、`Ports/Bloat`）
- `j` / `k` または `↑` / `↓`：プロセス一覧の移動
- `Enter`：選択中のグループ内プロセスやコマンド詳細を表示
- `/`：プロセス・グループのリアルタイムフィルタ
- `g`：ワークロードグループ表示 / 生 PID 表示の切り替え
- `s`：ソート順の切り替え（`CPU%` / `Memory`）
- `d`：非同期ディスク肥大化スキャン（Disk Bloat Radar）を実行
- `u`：`AI/LLM` タブで選択中の Ollama モデルをアンロード（`keep_alive=0`）
- `x`：`Ports/Bloat` タブで選択中のリッスンポート PID に `SIGTERM` を送信
- `t`：テーマ切り替え（`TokyoNight` / `NVIDIA` / `Catppuccin` / `Nord`、`~/.config/devtop/config.json` に自動保存）
- `p` または `Space`：更新の一時停止 / 再開
- `r`：Ollama と AI 使用量を強制再取得
- `?`：ヘルプダイアログを表示
- `q` / `Esc` / `Ctrl+C`：終了

## ライセンス

Apache-2.0 — 詳細は [LICENSE](LICENSE) をご覧ください。
