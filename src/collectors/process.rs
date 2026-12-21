use crate::model::{ProcessGroup, ProcessInfo};
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

struct CachedProcMeta {
    starttime: u64,
    cmdline: String,
    group: &'static str,
}

pub struct ProcessCollector {
    prev_ticks: HashMap<i32, u64>,
    meta_cache: HashMap<i32, CachedProcMeta>,
    prev_time: Instant,
    clk_tck: f64,
    page_size: u64,
}

impl ProcessCollector {
    pub fn new() -> Self {
        let clk_tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let clk_tck = if clk_tck > 0 { clk_tck as f64 } else { 100.0 };
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_size = if page_size > 0 {
            page_size as u64
        } else {
            4096
        };

        let mut s = Self {
            prev_ticks: HashMap::new(),
            meta_cache: HashMap::new(),
            prev_time: Instant::now(),
            clk_tck,
            page_size,
        };
        let _ = s.collect();
        s
    }

    /// Fault-tolerant /proc scanner: ENOENT / ESRCH / EACCES on short-lived PIDs are silently skipped.
    pub fn collect(&mut self) -> (Vec<ProcessInfo>, Vec<ProcessGroup>) {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.1);
        self.prev_time = now;

        let Ok(entries) = fs::read_dir("/proc") else {
            return (Vec::new(), Vec::new());
        };

        let mut curr_ticks = HashMap::with_capacity(self.prev_ticks.len());
        let mut curr_meta = HashMap::with_capacity(self.meta_cache.len());
        let mut procs = Vec::with_capacity(self.prev_ticks.len());

        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Some(pid_str) = fname.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<i32>() else {
                continue;
            };

            let pdir = entry.path();
            // Any read error (process exited mid-scan) simply skips this PID.
            let Ok(stat_raw) = fs::read_to_string(pdir.join("stat")) else {
                continue;
            };
            let Some((comm, state, utime, stime, starttime, rss_pages)) =
                parse_proc_stat(&stat_raw)
            else {
                continue;
            };

            let total_ticks = utime.saturating_add(stime);
            let cpu_pct = self
                .prev_ticks
                .get(&pid)
                .map(|prev| {
                    let delta = total_ticks.saturating_sub(*prev) as f64;
                    (delta / self.clk_tck) / dt * 100.0
                })
                .unwrap_or(0.0);
            curr_ticks.insert(pid, total_ticks);

            let meta = match self.meta_cache.remove(&pid) {
                Some(cached) if cached.starttime == starttime => cached,
                _ => {
                    let cmdline = fs::read(pdir.join("cmdline"))
                        .ok()
                        .map(|bytes| {
                            bytes
                                .split(|&b| b == 0)
                                .filter(|s| !s.is_empty())
                                .map(|s| String::from_utf8_lossy(s).to_string())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| comm.clone());
                    let group = classify_dev_group(&comm, &cmdline);
                    CachedProcMeta {
                        starttime,
                        cmdline,
                        group,
                    }
                }
            };

            let mem_bytes = rss_pages.saturating_mul(self.page_size);

            procs.push(ProcessInfo {
                pid,
                name: comm,
                group: meta.group.to_string(),
                cpu_pct,
                mem_bytes,
                state,
                cmdline: meta.cmdline.clone(),
            });
            curr_meta.insert(pid, meta);
        }

        self.prev_ticks = curr_ticks;
        self.meta_cache = curr_meta;

        // Build semantic developer workload groups
        let mut group_map: HashMap<String, ProcessGroup> = HashMap::new();
        for p in &procs {
            let entry = group_map
                .entry(p.group.clone())
                .or_insert_with(|| ProcessGroup {
                    name: p.group.clone(),
                    count: 0,
                    cpu_pct: 0.0,
                    mem_bytes: 0,
                    sample_cmd: p.name.clone(),
                });
            entry.count += 1;
            entry.cpu_pct += p.cpu_pct;
            entry.mem_bytes = entry.mem_bytes.saturating_add(p.mem_bytes);
        }

        let mut groups: Vec<ProcessGroup> = group_map.into_values().collect();
        groups.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        procs.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        (procs, groups)
    }
}

fn parse_proc_stat(raw: &str) -> Option<(String, String, u64, u64, u64, u64)> {
    let open = raw.find('(')?;
    let close = raw.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = raw[open + 1..close].to_string();
    let mut state = None;
    let mut utime = None;
    let mut stime = None;
    let mut starttime = None;
    let mut rss = None;
    // Index 0 = state, 11 = utime, 12 = stime, 19 = starttime, 21 = rss
    for (i, tok) in raw[close + 2..].split_whitespace().enumerate() {
        match i {
            0 => state = Some(tok.to_string()),
            11 => utime = tok.parse::<u64>().ok(),
            12 => stime = tok.parse::<u64>().ok(),
            19 => starttime = tok.parse::<u64>().ok(),
            21 => {
                rss = tok.parse::<u64>().ok();
                break;
            }
            _ => {}
        }
    }
    Some((comm, state?, utime?, stime?, starttime?, rss?))
}

pub fn classify_dev_group(name: &str, cmdline: &str) -> &'static str {
    let n = name.to_lowercase();
    let c = cmdline.to_lowercase();

    if n.contains("ollama")
        || n.contains("llama-server")
        || c.contains("ollama")
        || c.contains("vllm")
    {
        "Ollama / Local LLM"
    } else if n.contains("docker") || n.contains("containerd") || n.contains("runc") {
        "Docker / Containers"
    } else if c.contains("agent.listener")
        || c.contains("agent.worker")
        || c.contains("actions.runner")
    {
        "CI / Build Agent"
    } else if n.contains("postgres")
        || n.contains("redis")
        || n.contains("mysql")
        || n.contains("mongod")
    {
        "Databases / Cache"
    } else if n == "node"
        || n.contains("npm")
        || n.contains("pnpm")
        || n.contains("vite")
        || n.contains("claude")
        || n.contains("codex")
    {
        "Node / AI CLI"
    } else if n.starts_with("python") || n.contains("uvicorn") || n.contains("pytest") {
        "Python / ML"
    } else if n.contains("rustc")
        || n.contains("cargo")
        || n.contains("gcc")
        || n.contains("clang")
        || n.contains("dotnet")
    {
        "Build / Compilers"
    } else {
        "System / Other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_with_spaces_in_comm() {
        let sample =
            "1234 (my proc (1)) S 1 2 3 4 5 6 7 8 9 10 150 50 0 0 20 0 1 0 999 10000 512 0";
        let (comm, state, utime, stime, starttime, rss) = parse_proc_stat(sample).unwrap();
        assert_eq!(comm, "my proc (1)");
        assert_eq!(state, "S");
        assert_eq!(utime, 150);
        assert_eq!(stime, 50);
        assert_eq!(starttime, 999);
        assert_eq!(rss, 512);
    }

    #[test]
    fn classifies_dev_workloads() {
        assert_eq!(
            classify_dev_group("llama-server", "/usr/local/lib/ollama/llama-server"),
            "Ollama / Local LLM"
        );
        assert_eq!(
            classify_dev_group("node", "node Tools/DocGen/run.mjs"),
            "Node / AI CLI"
        );
        assert_eq!(
            classify_dev_group("postgres", "postgres: writer"),
            "Databases / Cache"
        );
    }
}
