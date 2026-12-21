# devtop

[![Release](https://img.shields.io/github/v/release/ijbhxhu/devtop)](https://github.com/ijbhxhu/devtop/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/ijbhxhu/devtop/ci.yml?branch=main&label=CI)](https://github.com/ijbhxhu/devtop/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/ijbhxhu/devtop)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ijbhxhu/devtop?style=social)](https://github.com/ijbhxhu/devtop)

[English](README.md) | [繁體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | **한국어**

**devtop**은 Linux 및 NVIDIA Jetson 소프트웨어 엔지니어를 위해 Rust로 작성된, 데몬이 필요 없는(Zero-Daemon) 고내결함성 AI 네이티브 시스템 콕핏입니다.

짧은 수명의 프로세스 때문에 자주 충돌하는 `jtop`의 현대적이고 안정적인 대안으로 설계되었으며, 하드웨어 상태, 스토리지 및 네트워크, 로컬 LLM 런타임(Ollama), AI 코딩 어시스턴트 사용량(Claude Code, Codex/ChatGPT, Grok)을 단일 경량 바이너리로 통합합니다.

## 주요 기능

- **충돌 방지 아키텍처**: Linux `/sys` 및 `/proc`을 직접 읽고 엄격한 장애 격리를 적용하여, CI / Docker / Node의 단명 PID(`ENOENT`/`ESRCH`)나 절전 상태의 온도 센서에서도 절대 종료되지 않습니다.
- **NVIDIA Jetson + 일반 GPU 지원**: `sudo` 없이 Jetson AGX Orin(`tegra-sysfs` GPU 사용률/클럭, 통합 메모리, 온도 센서, INA3221 전력 레일, 팬 PWM/RPM, `nvpmodel`)을 기본 지원하며, 일반 Linux GPU 환경에서는 자동으로 `nvidia-smi`로 전환됩니다.
- **엔지니어 중심 스토리지·네트워크·포트·블로트 분석**: 마운트 사용량 및 inode 사용률, 실시간 블록 I/O(MB/s), 네트워크 RX/TX(MB/s), Linux PSI(`/proc/pressure/{cpu,memory,io}`) 및 `D` 상태 프로세스 모니터링, 높은 I/O 지연·낮은 Page Cache·OOM Kill 상단 경고, TCP 리스닝 포트-PID 매핑, 비동기 디스크 블로트 스캔(`[d]`), 개발 워크로드별 프로세스 그룹화 제공.
- **로컬 AI 가시성(Ollama)**: 백그라운드에서 `/api/ps`와 `/api/tags`를 폴링하여 로드된 모델, VRAM 점유율, 컨텍스트 길이, TTL 카운트다운을 표시합니다.
- **AI 코딩 사용량 추적**:
  - **Claude Code**: 별도 인증 없이 `~/.claude/projects/**/*.jsonl`을 증분 스캔(`mtime + size` 캐시)하여 5시간 / 24시간 / 30일 토큰 및 예상 비용 계산.
  - **Codex / ChatGPT CLI**: 인증 없이 `~/.codex/sessions/**/*.jsonl` 스캔(심볼릭 링크 지원).
  - **Grok (xAI)**: `~/.grok/logs/unified.jsonl` 자동 감지 및 `XAI_MANAGEMENT_KEY`, `XAI_TEAM_ID` 설정 시 선불 잔액 조회 지원.
- **다양한 출력 모드**: 인터랙티브 TUI(기본), `--web [addr]` 내장 실시간 웹 대시보드(기본 `127.0.0.1:9090`), `--json` 스냅샷, `--statusline`(`tmux` / `zsh` 연동).
- **Docker 컨테이너 모니터링**: `docker` 접근이 가능한 경우 실행 중인 컨테이너의 CPU%, 메모리, 포트를 자동 표시합니다.
- **저오버헤드 수집 구조**: 정적 호스트 정보, 온도 구역 `trip_point`, 프로세스별 `cmdline`/그룹 분류(`starttime`으로 PID 재사용 검증)를 캐시하고 `/proc` 파싱의 불필요한 `Vec` 할당을 제거했으며, 백그라운드 폴링 주기(포트 `8s`, Docker `15s` 및 컨테이너 없을 시 `docker stats` 생략, worker 대기 `500ms`)를 최적화했습니다.

## 설치 및 실행

### 사전 빌드 바이너리（Linux x86_64 / ARM64 Jetson）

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

### 소스에서 빌드

```bash
cargo build --release
./target/release/devtop
```

### CLI 옵션

```bash
devtop                 # 인터랙티브 TUI 실행
devtop --web           # 내장 웹 대시보드 실행 (http://127.0.0.1:9090)
devtop --web 0.0.0.0:9090  # 모든 인터페이스에 바인딩
devtop --json          # 전체 텔레메트리 스냅샷을 JSON으로 출력
devtop --statusline    # tmux/zsh용 한 줄 요약 출력
devtop --interval 500  # 갱신 주기 설정 (ms)
devtop --no-ai         # AI 코딩 사용량 스캔 비활성화
```

### 단축키

- `1`–`5` 또는 `Tab` / `h` / `l`: 탭 전환 (`Cockpit`, `Procs`, `Disk/Net`, `AI/LLM`, `Ports/Bloat`)
- `j` / `k` 또는 `↑` / `↓`: 프로세스 목록 이동
- `Enter`: 선택한 워크로드 그룹 또는 PID 상세 명령어 확인
- `/`: 프로세스 및 그룹 실시간 필터링
- `g`: 워크로드 그룹 보기 / 전체 PID 보기 전환
- `s`: 정렬 기준 전환 (`CPU%` vs `Memory`)
- `d`: 비동기 디스크 블로트 레이더 스캔 실행
- `u`: `AI/LLM` 탭에서 선택한 실행 중인 Ollama 모델 언로드(`keep_alive=0`)
- `x`: `Ports/Bloat` 탭에서 선택한 리스닝 포트 PID에 `SIGTERM` 전송
- `t`: 테마 전환 (`TokyoNight` / `NVIDIA` / `Catppuccin` / `Nord`, `~/.config/devtop/config.json`에 자동 저장)
- `p` 또는 `Space`: 업데이트 일시정지 / 재개
- `r`: Ollama 및 AI 사용량 강제 새로고침
- `?`: 도움말 창 열기
- `q` / `Esc` / `Ctrl+C`: 종료

## 라이선스

Apache-2.0 — 자세한 내용은 [LICENSE](LICENSE)를 참조하세요.
