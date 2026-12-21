use crate::model::{
    BloatEntry, DockerContainer, ListeningPort, LocalAiServer, ProcessInfo, PsiInfo, PsiMetric,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Collects TCP/TCP6 listening sockets from /proc/net/tcp{,6} and maps them to PIDs via /proc/<pid>/fd.
pub fn collect_listening_ports() -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut inode_to_port: HashMap<u64, (&'static str, String, u16)> = HashMap::new();

    for (proto, path) in [("tcp", "/proc/net/tcp"), ("tcp6", "/proc/net/tcp6")] {
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        for line in content.lines().skip(1) {
            let mut cols = line.split_whitespace();
            let Some(_sl) = cols.next() else { continue };
            let Some(local_addr) = cols.next() else {
                continue;
            };
            let Some(_rem_addr) = cols.next() else {
                continue;
            };
            let Some(st) = cols.next() else { continue };
            // st == "0A" means TCP_LISTEN
            if st != "0A" {
                continue;
            }
            let Some(inode_str) = cols.nth(5) else {
                continue;
            };
            let Some((bind, port)) = parse_hex_addr_port(local_addr, proto == "tcp6") else {
                continue;
            };
            let Ok(inode) = inode_str.parse::<u64>() else {
                continue;
            };
            if inode > 0 {
                inode_to_port.insert(inode, (proto, bind, port));
            }
        }
    }

    if inode_to_port.is_empty() {
        return ports;
    }

    let mut matched: HashMap<(String, u16, String), (Option<i32>, String)> = HashMap::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<i32>().ok())
            else {
                continue;
            };
            let fd_dir = entry.path().join("fd");
            let Ok(fds) = fs::read_dir(&fd_dir) else {
                continue;
            };
            let mut proc_name: Option<String> = None;
            for fd in fds.flatten() {
                let Ok(target) = fs::read_link(fd.path()) else {
                    continue;
                };
                let Some(t_str) = target.to_str() else {
                    continue;
                };
                if let Some(rest) = t_str.strip_prefix("socket:[") {
                    if let Some(inode_str) = rest.strip_suffix(']') {
                        if let Ok(inode) = inode_str.parse::<u64>() {
                            if let Some((proto, bind, port)) = inode_to_port.get(&inode) {
                                let name = proc_name.get_or_insert_with(|| {
                                    fs::read_to_string(entry.path().join("comm"))
                                        .map(|s| s.trim().to_string())
                                        .unwrap_or_else(|_| format!("pid:{pid}"))
                                });
                                matched.insert(
                                    (proto.to_string(), *port, bind.clone()),
                                    (Some(pid), name.clone()),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    for ((proto, port, bind), (pid, process_name)) in matched {
        ports.push(ListeningPort {
            proto,
            port,
            bind,
            pid,
            process_name,
        });
    }
    // Include unmatched listening sockets (e.g. root-owned without fd read permission)
    for (proto, bind, port) in inode_to_port.into_values() {
        let key = (proto.to_string(), port, bind.clone());
        if !ports
            .iter()
            .any(|p| p.proto == key.0 && p.port == key.1 && p.bind == key.2)
        {
            ports.push(ListeningPort {
                proto: key.0,
                port: key.1,
                bind: key.2,
                pid: None,
                process_name: "-".to_string(),
            });
        }
    }

    ports.sort_by_key(|p| (p.port, p.proto.clone()));
    ports
}

fn parse_hex_addr_port(hex: &str, is_v6: bool) -> Option<(String, u16)> {
    let (addr_hex, port_hex) = hex.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let bind = if is_v6 {
        if addr_hex == "00000000000000000000000000000000" {
            "::".to_string()
        } else if addr_hex == "00000000000000000000000001000000" {
            "::1".to_string()
        } else {
            "ipv6".to_string()
        }
    } else if addr_hex == "00000000" {
        "0.0.0.0".to_string()
    } else if addr_hex == "0100007F" {
        "127.0.0.1".to_string()
    } else {
        "ipv4".to_string()
    };
    Some((bind, port))
}

/// Reads Linux Pressure Stall Information (PSI) from /proc/pressure/{cpu,memory,io}.
pub fn collect_psi() -> PsiInfo {
    PsiInfo {
        cpu: read_psi_file("/proc/pressure/cpu"),
        memory: read_psi_file("/proc/pressure/memory"),
        io: read_psi_file("/proc/pressure/io"),
    }
}

fn read_psi_file(path: &str) -> PsiMetric {
    fs::read_to_string(path)
        .map(|s| parse_psi_content(&s))
        .unwrap_or_default()
}

fn parse_psi_content(content: &str) -> PsiMetric {
    let mut m = PsiMetric::default();
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(kind) = parts.next() else {
            continue;
        };
        let (mut avg10, mut avg60) = (0.0, 0.0);
        for kv in parts {
            if let Some(v) = kv.strip_prefix("avg10=") {
                avg10 = v.parse::<f64>().unwrap_or(0.0);
            } else if let Some(v) = kv.strip_prefix("avg60=") {
                avg60 = v.parse::<f64>().unwrap_or(0.0);
            }
        }
        match kind {
            "some" => {
                m.some_avg10 = avg10;
                m.some_avg60 = avg60;
            }
            "full" => {
                m.full_avg10 = avg10;
                m.full_avg60 = avg60;
            }
            _ => {}
        }
    }
    m
}

/// Detects standalone local AI inference servers (llama.cpp, whisper.cpp, vLLM, SGLang, TGI)
/// from already-collected processes and listening ports without extra /proc scans.
pub fn detect_local_ai_servers(
    processes: &[ProcessInfo],
    ports: &[ListeningPort],
) -> Vec<LocalAiServer> {
    let mut pid_to_port: HashMap<i32, u16> = HashMap::new();
    for lp in ports {
        if let Some(pid) = lp.pid {
            pid_to_port.entry(pid).or_insert(lp.port);
        }
    }

    let mut servers = Vec::new();
    for p in processes {
        let name_l = p.name.to_lowercase();
        let cmd_l = p.cmdline.to_lowercase();

        let runtime = if name_l.contains("whisper-server") || cmd_l.contains("whisper-server") {
            "whisper.cpp"
        } else if name_l.contains("llama-server") || cmd_l.contains("llama-server") {
            if cmd_l.contains("/ollama/") {
                continue; // Already surfaced under Ollama /api/ps
            }
            "llama.cpp"
        } else if cmd_l.contains("vllm.entrypoints") || cmd_l.contains("vllm serve") {
            "vLLM"
        } else if cmd_l.contains("sglang.launch_server") {
            "SGLang"
        } else if name_l.contains("text-generation") || cmd_l.contains("text-generation-launcher") {
            "TGI"
        } else {
            continue;
        };

        let model_hint = extract_model_arg(&p.cmdline);
        let port = pid_to_port
            .get(&p.pid)
            .copied()
            .or_else(|| extract_port_arg(&p.cmdline));

        servers.push(LocalAiServer {
            pid: p.pid,
            runtime: runtime.to_string(),
            name: p.name.clone(),
            port,
            cpu_pct: p.cpu_pct,
            mem_bytes: p.mem_bytes,
            state: p.state.clone(),
            model_hint,
        });
    }

    servers.sort_by_key(|s| std::cmp::Reverse(s.mem_bytes));
    servers
}

fn extract_arg_value<'a>(cmdline: &'a str, flags: &[&str]) -> Option<&'a str> {
    let mut parts = cmdline.split_whitespace();
    while let Some(tok) = parts.next() {
        for flag in flags {
            if tok == *flag {
                return parts.next();
            }
            if let Some(rest) = tok.strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
                return Some(rest);
            }
        }
    }
    None
}

fn extract_model_arg(cmdline: &str) -> Option<String> {
    let raw = extract_arg_value(cmdline, &["--model-path", "--model", "-m"])?;
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(raw);
    Some(base.to_string())
}

fn extract_port_arg(cmdline: &str) -> Option<u16> {
    extract_arg_value(cmdline, &["--port"])?.parse::<u16>().ok()
}

/// Reads Linux inotify user watch and instance limits from /proc/sys/fs/inotify/.
pub fn read_inotify_limits() -> (u64, u64) {
    let watches = fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let instances = fs::read_to_string("/proc/sys/fs/inotify/max_user_instances")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    (watches, instances)
}

/// Reads total OOM kill count from /proc/vmstat.
pub fn collect_oom_kills() -> u64 {
    let Ok(content) = fs::read_to_string("/proc/vmstat") else {
        return 0;
    };
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("oom_kill ") {
            if let Ok(v) = rest.trim().parse::<u64>() {
                return v;
            }
        }
    }
    0
}

/// Scans common developer cache/model bloat directories asynchronously in background.
pub fn scan_disk_bloat() -> Vec<BloatEntry> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"));

    let mut candidates: Vec<(String, PathBuf)> = vec![
        (
            "Ollama Models (~/.ollama)".into(),
            home.join(".ollama/models"),
        ),
        (
            "Ollama System Models".into(),
            PathBuf::from("/usr/share/ollama/.ollama/models"),
        ),
        (
            "Docker Data (/var/lib/docker)".into(),
            PathBuf::from("/var/lib/docker"),
        ),
        ("HuggingFace Cache".into(), home.join(".cache/huggingface")),
        ("Cargo Cache (~/.cargo)".into(), home.join(".cargo")),
        ("Pip Cache".into(), home.join(".cache/pip")),
        ("npm Cache".into(), home.join(".npm")),
        ("pnpm Store".into(), home.join(".local/share/pnpm/store")),
        (
            "Playwright Browsers".into(),
            home.join(".cache/ms-playwright"),
        ),
    ];

    if let Ok(ollama_dir) = std::env::var("OLLAMA_MODELS") {
        if !ollama_dir.trim().is_empty() {
            candidates.insert(
                0,
                (
                    "Ollama Models ($OLLAMA_MODELS)".into(),
                    PathBuf::from(ollama_dir),
                ),
            );
        }
    }
    if let Ok(hf_home) = std::env::var("HF_HOME") {
        if !hf_home.trim().is_empty() {
            candidates.push(("HuggingFace ($HF_HOME)".into(), PathBuf::from(hf_home)));
        }
    }

    let mut entries = Vec::new();
    let mut seen_canon = std::collections::HashSet::new();

    for (label, path) in candidates {
        if !path.exists() {
            continue;
        }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_canon.insert(canon) {
            continue;
        }
        let size_bytes = dir_size(&path, 6);
        if size_bytes > 0 {
            entries.push(BloatEntry {
                label,
                path: path.display().to_string(),
                size_bytes,
            });
        }
    }

    entries.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    entries
}

fn dir_size(path: &Path, max_depth: usize) -> u64 {
    if max_depth == 0 {
        return 0;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        total = total.saturating_add(dir_size(&entry.path(), max_depth - 1));
    }
    total
}

#[derive(Deserialize, Default)]
struct DockerStatsRow {
    #[serde(rename = "ID", default)]
    id: String,
    #[serde(rename = "CPUPerc", default)]
    cpu_perc: String,
    #[serde(rename = "MemUsage", default)]
    mem_usage: String,
}

#[derive(Deserialize, Default)]
struct DockerPsRow {
    #[serde(rename = "ID", default)]
    id: String,
    #[serde(rename = "Names", default)]
    names: String,
    #[serde(rename = "Image", default)]
    image: String,
    #[serde(rename = "Status", default)]
    status: String,
    #[serde(rename = "Ports", default)]
    ports: String,
}

/// Collects running Docker containers if the `docker` CLI is accessible; fails gracefully otherwise.
pub fn collect_docker_containers() -> Vec<DockerContainer> {
    let Ok(ps_out) = Command::new("docker")
        .args(["ps", "--format", "{{json .}}"])
        .output()
    else {
        return Vec::new();
    };
    if !ps_out.status.success() {
        return Vec::new();
    }

    let ps_stdout = String::from_utf8_lossy(&ps_out.stdout);
    let ps_rows: Vec<DockerPsRow> = ps_stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<DockerPsRow>(line).ok())
        .collect();
    if ps_rows.is_empty() {
        return Vec::new();
    }

    let mut stats_map: HashMap<String, DockerStatsRow> = HashMap::new();
    if let Ok(st_out) = Command::new("docker")
        .args(["stats", "--no-stream", "--format", "{{json .}}"])
        .output()
    {
        if st_out.status.success() {
            for line in String::from_utf8_lossy(&st_out.stdout).lines() {
                if let Ok(row) = serde_json::from_str::<DockerStatsRow>(line) {
                    stats_map.insert(row.id.clone(), row);
                }
            }
        }
    }

    let mut containers = Vec::with_capacity(ps_rows.len());
    for ps in ps_rows {
        let st = stats_map.get(&ps.id);
        containers.push(DockerContainer {
            id: ps.id.clone(),
            name: ps.names,
            image: ps.image,
            status: ps.status,
            cpu_pct: st
                .map(|s| s.cpu_perc.clone())
                .unwrap_or_else(|| "-".to_string()),
            mem_usage: st
                .map(|s| s.mem_usage.clone())
                .unwrap_or_else(|| "-".to_string()),
            ports: ps.ports,
        });
    }
    containers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_net_hex_addr_port() {
        assert_eq!(
            parse_hex_addr_port("0100007F:2CB2", false),
            Some(("127.0.0.1".to_string(), 11442))
        );
        assert_eq!(
            parse_hex_addr_port("00000000:1927", false),
            Some(("0.0.0.0".to_string(), 6439))
        );
        assert_eq!(
            parse_hex_addr_port("00000000000000000000000000000000:2CB2", true),
            Some(("::".to_string(), 11442))
        );
    }

    #[test]
    fn parses_proc_pressure_lines() {
        let sample = "some avg10=12.34 avg60=5.67 avg300=1.23 total=999\nfull avg10=4.56 avg60=2.10 avg300=0.50 total=420\n";
        let m = parse_psi_content(sample);
        assert!((m.some_avg10 - 12.34).abs() < 1e-6);
        assert!((m.some_avg60 - 5.67).abs() < 1e-6);
        assert!((m.full_avg10 - 4.56).abs() < 1e-6);
        assert!((m.full_avg60 - 2.10).abs() < 1e-6);
    }

    #[test]
    fn detects_local_ai_runtimes_and_model_hints() {
        let procs = vec![
            ProcessInfo {
                pid: 1669,
                name: "whisper-server".into(),
                group: "System / Other".into(),
                cpu_pct: 0.1,
                mem_bytes: 128 * 1024 * 1024,
                state: "S".into(),
                cmdline:
                    "/opt/whisper/whisper-server -m /mnt/ssd/models/ggml-small.bin --port 8080"
                        .into(),
            },
            ProcessInfo {
                pid: 9999,
                name: "llama-server".into(),
                group: "Ollama / Local LLM".into(),
                cpu_pct: 0.0,
                mem_bytes: 1024,
                state: "S".into(),
                cmdline: "/usr/local/lib/ollama/llama-server --model /mnt/ssd/blobs/sha256-abc"
                    .into(),
            },
        ];
        let detected = detect_local_ai_servers(&procs, &[]);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].runtime, "whisper.cpp");
        assert_eq!(detected[0].port, Some(8080));
        assert_eq!(detected[0].model_hint.as_deref(), Some("ggml-small.bin"));
    }
}
