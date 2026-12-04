use crate::model::AiProviderUsage;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

#[derive(Clone)]
struct CachedEvent {
    ts: DateTime<Utc>,
    tokens: u64,
    cost_usd: f64,
}

#[derive(Clone)]
struct CachedFileEntry {
    mtime_secs: u64,
    len: u64,
    events: Vec<CachedEvent>,
}

pub struct AiUsageCollector {
    home_dir: PathBuf,
    agent: ureq::Agent,
    file_cache: HashMap<PathBuf, CachedFileEntry>,
}

impl AiUsageCollector {
    pub fn new() -> Self {
        let home_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/root"));
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(1500))
            .timeout_read(Duration::from_millis(2500))
            .build();
        Self {
            home_dir,
            agent,
            file_cache: HashMap::new(),
        }
    }

    pub fn collect(&mut self) -> Vec<AiProviderUsage> {
        let now = Utc::now();
        vec![
            self.collect_claude(now),
            self.collect_codex(now),
            self.collect_grok(now),
        ]
    }

    fn collect_claude(&mut self, now: DateTime<Utc>) -> AiProviderUsage {
        let roots = [
            self.home_dir.join(".claude/projects"),
            self.home_dir.join(".config/claude/projects"),
        ];
        let mut files = Vec::new();
        for r in &roots {
            collect_jsonl_files(r, &mut files, 5);
        }

        if files.is_empty() {
            return AiProviderUsage {
                provider: "Claude Code".to_string(),
                source: "not-detected".to_string(),
                available: false,
                note: "No ~/.claude/projects/*.jsonl found".to_string(),
                ..Default::default()
            };
        }

        let cutoff_5h = now - ChronoDuration::hours(5);
        let cutoff_24h = now - ChronoDuration::hours(24);
        let cutoff_30d = now - ChronoDuration::days(30);

        let mut tokens_5h = 0u64;
        let mut tokens_24h = 0u64;
        let mut tokens_30d = 0u64;
        let mut cost_24h = 0.0f64;
        let mut cost_30d = 0.0f64;
        let mut sessions_24h = 0usize;
        let mut last_ts: Option<DateTime<Utc>> = None;

        for path in &files {
            if !file_modified_within(path, ChronoDuration::days(35)) {
                continue;
            }
            let events = self.get_or_parse(path, |p| {
                let mut seen_msg_ids: HashMap<String, CachedEvent> = HashMap::new();
                let mut anon_events: Vec<CachedEvent> = Vec::new();
                if let Ok(file) = File::open(p) {
                    for line in BufReader::new(file).lines().map_while(Result::ok) {
                        if !line.contains("\"usage\"") {
                            continue;
                        }
                        if let Some(parsed) = parse_claude_line(&line) {
                            let ev = CachedEvent {
                                ts: parsed.ts,
                                tokens: parsed.inp + parsed.out + parsed.cache_w + parsed.cache_r,
                                cost_usd: estimate_claude_cost(
                                    &parsed.model,
                                    parsed.inp,
                                    parsed.out,
                                    parsed.cache_w,
                                    parsed.cache_r,
                                ),
                            };
                            if let Some(id) = parsed.msg_id {
                                seen_msg_ids.insert(id, ev);
                            } else {
                                anon_events.push(ev);
                            }
                        }
                    }
                }
                seen_msg_ids.into_values().chain(anon_events).collect()
            });

            let mut file_has_24h = false;
            for ev in events {
                if ev.ts < cutoff_30d {
                    continue;
                }
                tokens_30d = tokens_30d.saturating_add(ev.tokens);
                cost_30d += ev.cost_usd;
                if ev.ts >= cutoff_24h {
                    tokens_24h = tokens_24h.saturating_add(ev.tokens);
                    cost_24h += ev.cost_usd;
                    file_has_24h = true;
                }
                if ev.ts >= cutoff_5h {
                    tokens_5h = tokens_5h.saturating_add(ev.tokens);
                }
                if last_ts.map(|l| ev.ts > l).unwrap_or(true) {
                    last_ts = Some(ev.ts);
                }
            }
            if file_has_24h {
                sessions_24h += 1;
            }
        }

        AiProviderUsage {
            provider: "Claude Code".to_string(),
            source: "local-logs".to_string(),
            available: true,
            tokens_5h,
            tokens_24h,
            tokens_30d,
            est_cost_24h_usd: cost_24h,
            est_cost_30d_usd: cost_30d,
            balance_usd: None,
            sessions_24h,
            last_activity: last_ts.map(|t| t.format("%m-%d %H:%M UTC").to_string()),
            note: format!("{} session files scanned", files.len()),
        }
    }

    fn collect_codex(&mut self, now: DateTime<Utc>) -> AiProviderUsage {
        let root = self.home_dir.join(".codex/sessions");
        let mut files = Vec::new();
        collect_jsonl_files(&root, &mut files, 6);

        if files.is_empty() {
            return AiProviderUsage {
                provider: "Codex / ChatGPT".to_string(),
                source: "not-detected".to_string(),
                available: false,
                note: "No ~/.codex/sessions/*.jsonl found".to_string(),
                ..Default::default()
            };
        }

        let cutoff_5h = now - ChronoDuration::hours(5);
        let cutoff_24h = now - ChronoDuration::hours(24);
        let cutoff_30d = now - ChronoDuration::days(30);

        let mut tokens_5h = 0u64;
        let mut tokens_24h = 0u64;
        let mut tokens_30d = 0u64;
        let mut cost_24h = 0.0f64;
        let mut cost_30d = 0.0f64;
        let mut sessions_24h = 0usize;
        let mut last_ts: Option<DateTime<Utc>> = None;

        for path in &files {
            if !file_modified_within(path, ChronoDuration::days(35)) {
                continue;
            }
            let events = self.get_or_parse(path, |p| {
                let mut out_events = Vec::new();
                let mut prev_total = 0u64;
                let mut prev_in = 0u64;
                let mut prev_cached = 0u64;
                let mut prev_out = 0u64;

                if let Ok(file) = File::open(p) {
                    for line in BufReader::new(file).lines().map_while(Result::ok) {
                        if !line.contains("token_count") {
                            continue;
                        }
                        if let Some((ts, tot_in, tot_cached, tot_out, tot_all)) =
                            parse_codex_line(&line)
                        {
                            if tot_all <= prev_total {
                                continue;
                            }
                            let d_in = tot_in.saturating_sub(prev_in);
                            let d_cached = tot_cached.saturating_sub(prev_cached);
                            let d_out = tot_out.saturating_sub(prev_out);
                            let d_all = tot_all.saturating_sub(prev_total);
                            prev_total = tot_all;
                            prev_in = tot_in;
                            prev_cached = tot_cached;
                            prev_out = tot_out;

                            out_events.push(CachedEvent {
                                ts,
                                tokens: d_all,
                                cost_usd: estimate_openai_cost(d_in, d_cached, d_out),
                            });
                        }
                    }
                }
                out_events
            });

            let mut file_has_24h = false;
            for ev in events {
                if ev.ts < cutoff_30d {
                    continue;
                }
                tokens_30d = tokens_30d.saturating_add(ev.tokens);
                cost_30d += ev.cost_usd;
                if ev.ts >= cutoff_24h {
                    tokens_24h = tokens_24h.saturating_add(ev.tokens);
                    cost_24h += ev.cost_usd;
                    file_has_24h = true;
                }
                if ev.ts >= cutoff_5h {
                    tokens_5h = tokens_5h.saturating_add(ev.tokens);
                }
                if last_ts.map(|l| ev.ts > l).unwrap_or(true) {
                    last_ts = Some(ev.ts);
                }
            }
            if file_has_24h {
                sessions_24h += 1;
            }
        }

        AiProviderUsage {
            provider: "Codex / ChatGPT".to_string(),
            source: "local-logs".to_string(),
            available: true,
            tokens_5h,
            tokens_24h,
            tokens_30d,
            est_cost_24h_usd: cost_24h,
            est_cost_30d_usd: cost_30d,
            balance_usd: None,
            sessions_24h,
            last_activity: last_ts.map(|t| t.format("%m-%d %H:%M UTC").to_string()),
            note: format!("{} session files scanned", files.len()),
        }
    }

    fn get_or_parse<F>(&mut self, path: &Path, parser: F) -> Vec<CachedEvent>
    where
        F: FnOnce(&Path) -> Vec<CachedEvent>,
    {
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };
        let len = meta.len();
        let mtime_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        if let Some(cached) = self.file_cache.get(path) {
            if cached.mtime_secs == mtime_secs && cached.len == len {
                return cached.events.clone();
            }
        }

        let events = parser(path);
        self.file_cache.insert(
            path.to_path_buf(),
            CachedFileEntry {
                mtime_secs,
                len,
                events: events.clone(),
            },
        );
        events
    }

    fn collect_grok(&self, now: DateTime<Utc>) -> AiProviderUsage {
        // 1. Optional official xAI Management API balance check (opt-in via env vars)
        let balance_usd = self.query_xai_balance();

        // 2. Optional local Grok CLI logs (~/.grok/logs/unified.jsonl)
        let log_path = self.home_dir.join(".grok/logs/unified.jsonl");
        let mut tokens_5h = 0u64;
        let mut tokens_24h = 0u64;
        let mut tokens_30d = 0u64;
        let mut cost_24h = 0.0f64;
        let mut cost_30d = 0.0f64;
        let mut last_ts: Option<DateTime<Utc>> = None;
        let mut has_logs = false;

        if log_path.exists() {
            has_logs = true;
            let cutoff_5h = now - ChronoDuration::hours(5);
            let cutoff_24h = now - ChronoDuration::hours(24);
            let cutoff_30d = now - ChronoDuration::days(30);

            if let Ok(file) = File::open(&log_path) {
                for line in BufReader::new(file).lines().map_while(Result::ok) {
                    if !line.contains("prompt_tokens") {
                        continue;
                    }
                    if let Some((ts, inp, cached, out)) = parse_grok_line(&line) {
                        if ts < cutoff_30d {
                            continue;
                        }
                        let total = inp + out;
                        let cost = estimate_grok_cost(inp, cached, out);
                        tokens_30d = tokens_30d.saturating_add(total);
                        cost_30d += cost;
                        if ts >= cutoff_24h {
                            tokens_24h = tokens_24h.saturating_add(total);
                            cost_24h += cost;
                        }
                        if ts >= cutoff_5h {
                            tokens_5h = tokens_5h.saturating_add(total);
                        }
                        if last_ts.map(|l| ts > l).unwrap_or(true) {
                            last_ts = Some(ts);
                        }
                    }
                }
            }
        }

        let available = has_logs || balance_usd.is_some();
        let source = match (has_logs, balance_usd.is_some()) {
            (true, true) => "local+api",
            (true, false) => "local-logs",
            (false, true) => "billing-api",
            (false, false) => "not-detected",
        }
        .to_string();

        let note = if available {
            if balance_usd.is_some() {
                "xAI Management API balance active".to_string()
            } else {
                "Local ~/.grok/logs/unified.jsonl".to_string()
            }
        } else {
            "Set XAI_MANAGEMENT_KEY + XAI_TEAM_ID or install Grok CLI".to_string()
        };

        AiProviderUsage {
            provider: "Grok (xAI)".to_string(),
            source,
            available,
            tokens_5h,
            tokens_24h,
            tokens_30d,
            est_cost_24h_usd: cost_24h,
            est_cost_30d_usd: cost_30d,
            balance_usd,
            sessions_24h: usize::from(tokens_24h > 0),
            last_activity: last_ts.map(|t| t.format("%m-%d %H:%M UTC").to_string()),
            note,
        }
    }

    fn query_xai_balance(&self) -> Option<f64> {
        let key = std::env::var("XAI_MANAGEMENT_KEY").ok()?;
        let team_id = std::env::var("XAI_TEAM_ID").ok()?;
        if key.trim().is_empty() || team_id.trim().is_empty() {
            return None;
        }
        let url = format!(
            "https://management-api.x.ai/v1/billing/teams/{}/prepaid/balance",
            team_id.trim()
        );
        let resp: Value = self
            .agent
            .get(&url)
            .set("Authorization", &format!("Bearer {}", key.trim()))
            .call()
            .ok()?
            .into_json()
            .ok()?;

        // xAI returns prepaid balance in USD cents (negative or positive depending on schema field)
        let cents = resp
            .pointer("/total/val")
            .or_else(|| resp.pointer("/balance/val"))
            .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse::<f64>().ok()))?;
        Some(cents.abs() / 100.0)
    }
}

fn collect_jsonl_files(dir: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    let mut visited = HashSet::new();
    collect_jsonl_recursive(dir, out, max_depth, &mut visited);
}

fn collect_jsonl_recursive(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    depth_left: usize,
    visited: &mut HashSet<PathBuf>,
) {
    if depth_left == 0 {
        return;
    }
    let Ok(canon) = fs::canonicalize(dir) else {
        return;
    };
    if !visited.insert(canon) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl_recursive(&path, out, depth_left - 1, visited);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(path);
        }
    }
}

fn file_modified_within(path: &Path, window: ChronoDuration) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(mtime) = meta.modified() else {
        return true;
    };
    let dt: DateTime<Utc> = mtime.into();
    dt >= Utc::now() - window
}

struct ParsedClaudeLine {
    msg_id: Option<String>,
    ts: DateTime<Utc>,
    model: String,
    inp: u64,
    out: u64,
    cache_w: u64,
    cache_r: u64,
}

fn parse_claude_line(line: &str) -> Option<ParsedClaudeLine> {
    let v: Value = serde_json::from_str(line).ok()?;
    let ts_str = v.get("timestamp")?.as_str()?;
    let ts = DateTime::parse_from_rfc3339(ts_str)
        .ok()?
        .with_timezone(&Utc);
    let msg = v.get("message")?;
    let usage = msg.get("usage")?;
    let model = msg
        .get("model")
        .and_then(|m| m.as_str())
        .unwrap_or("claude-sonnet")
        .to_string();
    let msg_id = msg
        .get("id")
        .and_then(|i| i.as_str())
        .map(|s| s.to_string());
    let inp = usage
        .get("input_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let out = usage
        .get("output_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let cache_w = usage
        .get("cache_creation_input_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let cache_r = usage
        .get("cache_read_input_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    Some(ParsedClaudeLine {
        msg_id,
        ts,
        model,
        inp,
        out,
        cache_w,
        cache_r,
    })
}

fn parse_codex_line(line: &str) -> Option<(DateTime<Utc>, u64, u64, u64, u64)> {
    let v: Value = serde_json::from_str(line).ok()?;
    let payload = v.get("payload")?;
    if payload.get("type")?.as_str()? != "token_count" {
        return None;
    }
    let ts_str = v.get("timestamp")?.as_str()?;
    let ts = DateTime::parse_from_rfc3339(ts_str)
        .ok()?
        .with_timezone(&Utc);
    let tot = payload.pointer("/info/total_token_usage")?;
    let inp = tot
        .get("input_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let cached = tot
        .get("cached_input_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let out = tot
        .get("output_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let all = tot
        .get("total_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(inp + out);
    Some((ts, inp, cached, out, all))
}

fn parse_grok_line(line: &str) -> Option<(DateTime<Utc>, u64, u64, u64)> {
    let v: Value = serde_json::from_str(line).ok()?;
    let ts_str = v.get("timestamp").or_else(|| v.get("ts"))?.as_str()?;
    let ts = DateTime::parse_from_rfc3339(ts_str)
        .ok()?
        .with_timezone(&Utc);
    let inp = v.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
    let cached = v
        .get("cached_prompt_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let out = v
        .get("completion_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    Some((ts, inp, cached, out))
}

fn estimate_claude_cost(model: &str, inp: u64, out: u64, cache_w: u64, cache_r: u64) -> f64 {
    let m = model.to_lowercase();
    let (in_rate, out_rate, cw_rate, cr_rate) = if m.contains("opus") {
        (15.0, 75.0, 18.75, 1.5)
    } else if m.contains("haiku") {
        (0.8, 4.0, 1.0, 0.08)
    } else {
        // Sonnet default
        (3.0, 15.0, 3.75, 0.3)
    };
    ((inp as f64) * in_rate
        + (out as f64) * out_rate
        + (cache_w as f64) * cw_rate
        + (cache_r as f64) * cr_rate)
        / 1_000_000.0
}

fn estimate_openai_cost(inp: u64, cached: u64, out: u64) -> f64 {
    let uncached = inp.saturating_sub(cached);
    ((uncached as f64) * 2.5 + (cached as f64) * 0.25 + (out as f64) * 10.0) / 1_000_000.0
}

fn estimate_grok_cost(inp: u64, cached: u64, out: u64) -> f64 {
    let uncached = inp.saturating_sub(cached);
    ((uncached as f64) * 3.0 + (cached as f64) * 0.75 + (out as f64) * 15.0) / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_usage_jsonl() {
        let line = r#"{"type":"assistant","timestamp":"2026-12-03T00:00:00Z","message":{"id":"msg_1","model":"claude-sonnet-5-5","usage":{"input_tokens":100,"cache_creation_input_tokens":500,"cache_read_input_tokens":200,"output_tokens":50}}}"#;
        let parsed = parse_claude_line(line).unwrap();
        assert_eq!(parsed.msg_id.as_deref(), Some("msg_1"));
        assert_eq!(parsed.model, "claude-sonnet-5-5");
        assert_eq!(
            (parsed.inp, parsed.out, parsed.cache_w, parsed.cache_r),
            (100, 50, 500, 200)
        );
    }

    #[test]
    fn parses_codex_token_count_jsonl() {
        let line = r#"{"timestamp":"2026-12-02T04:00:18.410Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":15585,"cached_input_tokens":500,"output_tokens":559,"total_tokens":16144}}}}"#;
        let (_ts, inp, cached, out, all) = parse_codex_line(line).unwrap();
        assert_eq!((inp, cached, out, all), (15585, 500, 559, 16144));
    }
}
