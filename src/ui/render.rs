use crate::ui::theme::Palette;
use crate::ui::{AppState, SortBy, Tab};
use chrono::{DateTime, Utc};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Sparkline, Table, Wrap,
};
use ratatui::Frame;

pub fn draw(f: &mut Frame, app: &AppState) {
    let pal = app.theme.palette();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Sleek Cockpit Header
            Constraint::Min(10),   // Main Content
            Constraint::Length(1), // Footer Status / Keybindings
        ])
        .split(f.area());

    draw_header(f, chunks[0], app, &pal);

    match app.tab {
        Tab::Overview => draw_overview(f, chunks[1], app, &pal),
        Tab::Processes => draw_processes_tab(f, chunks[1], app, &pal),
        Tab::StorageThermal => draw_storage_thermal_tab(f, chunks[1], app, &pal),
        Tab::AiLlm => draw_ai_llm_tab(f, chunks[1], app, &pal),
        Tab::PortsBloat => draw_ports_bloat_tab(f, chunks[1], app, &pal),
    }

    draw_footer(f, chunks[2], app, &pal);

    if app.show_help {
        draw_help_modal(f, f.area(), &pal);
    } else if app.show_detail {
        draw_detail_modal(f, f.area(), app, &pal);
    }
}

fn card<'a>(title: String, border_color: ratatui::style::Color) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .title(Span::styled(
            title,
            Style::default()
                .fg(border_color)
                .add_modifier(Modifier::BOLD),
        ))
}

fn draw_header(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let snap = &app.snapshot;
    let tab_pill = |num: &str, label: &str, active: bool| {
        if active {
            Span::styled(
                format!(" {num} {label} "),
                Style::default()
                    .fg(pal.badge_fg)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" {num} {label} "), Style::default().fg(pal.muted))
        }
    };

    let status_badge = if app.paused {
        Span::styled(
            " ⏸ PAUSED ",
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.warn)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            " ● LIVE ",
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.ok)
                .add_modifier(Modifier::BOLD),
        )
    };

    let mut header_spans = vec![
        Span::styled(
            " ◈ DEVTOP ",
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.accent_alt)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        status_badge,
        Span::styled(
            format!("  {} · {}  ", snap.host.hostname, snap.host.platform),
            Style::default().fg(pal.text),
        ),
        tab_pill("1", "Cockpit", app.tab == Tab::Overview),
        Span::raw(" "),
        tab_pill("2", "Procs", app.tab == Tab::Processes),
        Span::raw(" "),
        tab_pill("3", "Disk/Net", app.tab == Tab::StorageThermal),
        Span::raw(" "),
        tab_pill("4", "AI/LLM", app.tab == Tab::AiLlm),
        Span::raw(" "),
        tab_pill("5", "Ports/Bloat", app.tab == Tab::PortsBloat),
    ];

    // Alert badges in header when thresholds are exceeded
    let mem_pct = if snap.memory.total_bytes > 0 {
        (snap.memory.used_bytes as f64) / (snap.memory.total_bytes as f64) * 100.0
    } else {
        0.0
    };
    let max_disk = snap
        .disks
        .iter()
        .map(|d| d.used_pct)
        .fold(0.0_f64, f64::max);
    let max_temp = snap
        .thermals
        .iter()
        .map(|t| t.temp_c)
        .fold(0.0_f64, f64::max);
    if mem_pct >= 88.0 {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ MEM {mem_pct:.0}% "),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.crit)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if max_disk >= 85.0 {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ DISK {max_disk:.0}% "),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.warn)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if max_temp >= 80.0 {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ {max_temp:.0}°C "),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.crit)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if snap.oom_kills > 0 {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ OOM:{} ", snap.oom_kills),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.warn)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if snap.psi.io.some_avg10 >= 20.0 {
        let bg = if snap.psi.io.some_avg10 >= 40.0 {
            pal.crit
        } else {
            pal.warn
        };
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ IO-PSI {:.0}% ", snap.psi.io.some_avg10),
            Style::default()
                .fg(pal.badge_fg)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if snap.d_state_count >= 5 {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ D-STATE:{} ", snap.d_state_count),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.crit)
                .add_modifier(Modifier::BOLD),
        ));
    }
    const SIXTEEN_GIB: u64 = 16 * 1024 * 1024 * 1024;
    const FOUR_GIB: u64 = 4 * 1024 * 1024 * 1024;
    if snap.memory.total_bytes >= SIXTEEN_GIB && snap.memory.cached_bytes < FOUR_GIB {
        header_spans.push(Span::raw(" "));
        header_spans.push(Span::styled(
            format!(" ⚠ CACHE {} ", fmt_bytes(snap.memory.cached_bytes)),
            Style::default()
                .fg(pal.badge_fg)
                .bg(pal.warn)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let line = Line::from(header_spans);

    let title = format!(
        " {} │ up {} │ Theme: {} [t] ",
        snap.timestamp,
        fmt_uptime(snap.host.uptime_secs),
        app.theme.name()
    );
    let header = Paragraph::new(line).block(card(title, pal.accent));
    f.render_widget(header, area);
}

fn draw_overview(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    // Responsive layout: narrow terminals (<100 cols) stack cleanly
    if area.width < 100 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(6),  // Memory
                Constraint::Length(10), // GPU
                Constraint::Length(7),  // Ollama
                Constraint::Length(8),  // Storage & Net
                Constraint::Min(6),     // Processes
            ])
            .split(area);
        draw_mem_card(f, rows[0], app, pal);
        draw_gpu_card(f, rows[1], app, pal);
        draw_ollama_card(f, rows[2], app, pal);
        draw_disk_card(f, rows[3], app, pal);
        draw_process_table(f, rows[4], app, pal, false);
        return;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),  // Smart Auto-Diagnosis bar
            Constraint::Length(6),  // Top KPI strip: CPU+Cores | Dual-Layer Mem | Power/Thermal/Fan
            Constraint::Length(19), // Mid 2-col: Large GPU + Storage | Ollama + AI Usage
            Constraint::Min(6),     // Bottom Dev Processes
        ])
        .split(area);

    draw_diagnosis_bar(f, rows[0], app, pal);

    let kpi_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(35),
            Constraint::Percentage(35),
            Constraint::Percentage(30),
        ])
        .split(rows[1]);

    draw_cpu_card(f, kpi_cols[0], app, pal);
    draw_mem_card(f, kpi_cols[1], app, pal);
    draw_power_thermal_card(f, kpi_cols[2], app, pal);

    let mid_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(rows[2]);

    let left_stack = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(11), Constraint::Min(6)])
        .split(mid_cols[0]);
    draw_gpu_card(f, left_stack[0], app, pal);
    draw_disk_card(f, left_stack[1], app, pal);

    let right_stack = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(9), Constraint::Min(7)])
        .split(mid_cols[1]);
    draw_ollama_card(f, right_stack[0], app, pal);
    draw_ai_usage_card(f, right_stack[1], app, pal);

    draw_process_table(f, rows[3], app, pal, false);
}

fn draw_diagnosis_bar(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let snap = &app.snapshot;
    let mem_pct = if snap.memory.total_bytes > 0 {
        (snap.memory.used_bytes as f64) / (snap.memory.total_bytes as f64) * 100.0
    } else {
        0.0
    };
    const SIXTEEN_GIB: u64 = 16 * 1024 * 1024 * 1024;
    const FOUR_GIB: u64 = 4 * 1024 * 1024 * 1024;
    let low_cache = snap.memory.total_bytes >= SIXTEEN_GIB && snap.memory.cached_bytes < FOUR_GIB;
    let full_disk = snap.disks.iter().find(|d| d.used_pct >= 85.0);
    let max_temp = snap
        .thermals
        .iter()
        .map(|t| t.temp_c)
        .fold(0.0_f64, f64::max);

    let (badge, bg, msg) = if snap.psi.io.some_avg10 >= 20.0 || snap.d_state_count >= 3 {
        let who = if snap.d_state_names.is_empty() {
            String::new()
        } else {
            format!(" ({})", snap.d_state_names.join(", "))
        };
        let hint = if low_cache && !snap.ollama.running.is_empty() {
            " · low Page Cache -> press [4]->[u] to unload Ollama"
        } else {
            " · check disk saturation"
        };
        let sev_bg = if snap.psi.io.some_avg10 >= 40.0 || snap.d_state_count >= 5 {
            pal.crit
        } else {
            pal.warn
        };
        (
            " DIAG ",
            sev_bg,
            format!(
                "I/O stall: IO-PSI {:.0}%, D:{}{who}{hint}",
                snap.psi.io.some_avg10, snap.d_state_count
            ),
        )
    } else if snap.psi.memory.some_avg10 >= 10.0 || mem_pct >= 88.0 {
        let top = snap
            .processes
            .iter()
            .max_by_key(|p| p.mem_bytes)
            .map(|p| format!(" · top RAM: {} ({})", p.name, fmt_bytes(p.mem_bytes)))
            .unwrap_or_default();
        (
            " DIAG ",
            pal.crit,
            format!(
                "Memory pressure: used {mem_pct:.0}%, MEM-PSI {:.0}%{top}",
                snap.psi.memory.some_avg10
            ),
        )
    } else if low_cache && !snap.ollama.running.is_empty() {
        (
            " HINT ",
            pal.warn,
            format!(
                "Page Cache low ({}) with {} Ollama model(s) loaded ({}) · press [4]->[u] to free RAM",
                fmt_bytes(snap.memory.cached_bytes),
                snap.ollama.running.len(),
                fmt_bytes(snap.ollama.total_vram_bytes)
            ),
        )
    } else if let Some(d) = full_disk {
        (
            " HINT ",
            pal.warn,
            format!(
                "Disk {} is {:.0}% full ({} free) · press [5]->[d] to scan bloat",
                d.mount_point,
                d.used_pct,
                fmt_bytes(d.available_bytes)
            ),
        )
    } else if max_temp >= 80.0 {
        (
            " WARN ",
            pal.crit,
            format!("High thermal {max_temp:.0}°C · check fan speed / active workload"),
        )
    } else if snap.inotify_max_watches > 0 && snap.inotify_max_watches <= 65_536 {
        (
            " HINT ",
            pal.warn,
            format!(
                "inotify max_user_watches={} (default low limit; IDE watchers may warn)",
                snap.inotify_max_watches
            ),
        )
    } else {
        (
            " OK ",
            pal.ok,
            format!(
                "Healthy · IO-PSI {:.0}% · D:{} · Cache {} · Avail {}",
                snap.psi.io.some_avg10,
                snap.d_state_count,
                fmt_bytes(snap.memory.cached_bytes),
                fmt_bytes(snap.memory.available_bytes)
            ),
        )
    };

    let line = Line::from(vec![
        Span::styled(
            badge,
            Style::default()
                .fg(pal.badge_fg)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(msg, Style::default().fg(pal.text)),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn draw_cpu_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let cpu = &app.snapshot.cpu;
    let color = pal.level(cpu.total_pct, 70.0, 90.0);
    let block = card(
        format!(
            " CPU {:.1}% ({}c) · Load {:.2} ",
            cpu.total_pct, cpu.core_count, cpu.load_avg[0]
        ),
        color,
    );
    let inner = block.inner(area);
    f.render_widget(block, area);

    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(2)])
        .split(inner);

    // Per-core mini heatmap bars
    let mut core_spans = vec![Span::styled("Cores ", Style::default().fg(pal.muted))];
    for (i, pct) in cpu.per_core_pct.iter().enumerate() {
        let ch = level_glyph(*pct);
        let c = pal.level(*pct, 65.0, 88.0);
        core_spans.push(Span::styled(ch.to_string(), Style::default().fg(c)));
        if (i + 1) % 4 == 0 && i + 1 < cpu.per_core_pct.len() {
            core_spans.push(Span::raw(" "));
        }
    }
    f.render_widget(Paragraph::new(Line::from(core_spans)), split[0]);

    let data: Vec<u64> = app.cpu_history.iter().copied().collect();
    let spark = Sparkline::default()
        .data(&data)
        .max(100)
        .style(Style::default().fg(color));
    f.render_widget(spark, split[1]);
}

fn draw_mem_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let mem = &app.snapshot.memory;
    let total = mem.total_bytes.max(1) as f64;
    let used_pct = (mem.used_bytes as f64) / total * 100.0;
    let ollama_vram = app.snapshot.ollama.total_vram_bytes.min(mem.used_bytes);
    let vram_pct = if app.snapshot.gpu.unified_memory {
        (ollama_vram as f64) / total * 100.0
    } else {
        0.0
    };
    let sys_pct = (used_pct - vram_pct).max(0.0);
    let color = pal.level(used_pct, 75.0, 90.0);

    let title = if app.snapshot.gpu.unified_memory {
        format!(" Unified Memory {:.1}% ", used_pct)
    } else {
        format!(" Memory {:.1}% ", used_pct)
    };
    let block = card(title, color);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let bar_w = inner.width.saturating_sub(2) as usize;
    let vram_cells = ((vram_pct / 100.0) * bar_w as f64).round() as usize;
    let sys_cells = ((sys_pct / 100.0) * bar_w as f64).round() as usize;
    let used_cells = (vram_cells + sys_cells).min(bar_w);
    let free_cells = bar_w.saturating_sub(used_cells);

    let bar_line = Line::from(vec![
        Span::raw(" "),
        Span::styled(
            "█".repeat(vram_cells.min(bar_w)),
            Style::default().fg(pal.vram),
        ),
        Span::styled(
            "▓".repeat(used_cells.saturating_sub(vram_cells.min(bar_w))),
            Style::default().fg(color),
        ),
        Span::styled("░".repeat(free_cells), Style::default().fg(pal.border)),
    ]);

    let detail = Line::from(vec![
        Span::styled(" ", Style::default()),
        Span::styled("■ ", Style::default().fg(pal.vram)),
        Span::styled(
            format!("LLM {}", fmt_bytes(ollama_vram)),
            Style::default().fg(pal.text),
        ),
        Span::raw("  "),
        Span::styled("■ ", Style::default().fg(color)),
        Span::styled(
            format!(
                "Used {}/{}",
                fmt_bytes(mem.used_bytes),
                fmt_bytes(mem.total_bytes)
            ),
            Style::default().fg(pal.text),
        ),
    ]);

    let swap_line = Line::from(Span::styled(
        format!(
            " Avail {} │ Cache {} │ Swap {}/{}",
            fmt_bytes(mem.available_bytes),
            fmt_bytes(mem.cached_bytes),
            fmt_bytes(mem.swap_used_bytes),
            fmt_bytes(mem.swap_total_bytes)
        ),
        Style::default().fg(pal.muted),
    ));

    f.render_widget(Paragraph::new(vec![bar_line, detail, swap_line]), inner);
}

fn draw_power_thermal_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let snap = &app.snapshot;
    let peak_t = snap.thermals.iter().max_by(|a, b| {
        a.temp_c
            .partial_cmp(&b.temp_c)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let (peak_name, peak_val) = peak_t
        .map(|t| (t.name.as_str(), t.temp_c))
        .unwrap_or(("n/a", 0.0));
    let t_color = pal.level(peak_val, 70.0, 85.0);

    let cpu_t = snap
        .thermals
        .iter()
        .find(|t| t.name.contains("cpu"))
        .map(|t| format!("{:.1}°C", t.temp_c))
        .unwrap_or_else(|| "-".into());
    let gpu_t = snap
        .thermals
        .iter()
        .find(|t| t.name.contains("gpu"))
        .map(|t| format!("{:.1}°C", t.temp_c))
        .unwrap_or_else(|| "-".into());

    let fan_str = if snap.fan.available {
        let pwm = snap
            .fan
            .pwm_pct
            .map(|p| format!("{p:.0}%"))
            .unwrap_or_else(|| "-".into());
        let rpm = snap
            .fan
            .rpm
            .map(|r| format!("{r}RPM"))
            .unwrap_or_else(|| "-".into());
        format!("{pwm} ({rpm})")
    } else {
        "N/A".into()
    };

    let lines = vec![
        Line::from(vec![
            Span::styled(" 🌡 Peak ", Style::default().fg(pal.muted)),
            Span::styled(
                format!("{peak_val:.1}°C"),
                Style::default().fg(t_color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" ({peak_name})"), Style::default().fg(pal.muted)),
        ]),
        Line::from(vec![
            Span::styled("    CPU ", Style::default().fg(pal.muted)),
            Span::styled(cpu_t, Style::default().fg(pal.text)),
            Span::styled(" │ GPU ", Style::default().fg(pal.muted)),
            Span::styled(gpu_t, Style::default().fg(pal.text)),
        ]),
        Line::from(vec![
            Span::styled(" ⚡ ", Style::default().fg(pal.warn)),
            Span::styled(
                format!("{:.1}W", snap.power.total_w),
                Style::default().fg(pal.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  🌀 ", Style::default().fg(pal.accent)),
            Span::styled(fan_str, Style::default().fg(pal.text)),
        ]),
    ];

    let widget = Paragraph::new(lines).block(card(" Thermal · Power · Fan ".into(), t_color));
    f.render_widget(widget, area);
}

fn draw_gpu_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let gpu = &app.snapshot.gpu;
    let color = if !gpu.available {
        pal.muted
    } else {
        pal.level(gpu.utilization_pct, 75.0, 92.0)
    };

    let freq_str = match (gpu.cur_freq_mhz, gpu.max_freq_mhz) {
        (Some(c), Some(m)) => format!("{c}/{m} MHz"),
        (Some(c), None) => format!("{c} MHz"),
        _ => "-".into(),
    };
    let temp_str = gpu
        .temp_c
        .map(|t| format!("{t:.1}°C"))
        .unwrap_or_else(|| "-".into());
    let pwr_str = gpu
        .power_w
        .map(|w| format!("{w:.1}W"))
        .unwrap_or_else(|| "-".into());
    let mode_str = gpu.power_mode.as_deref().unwrap_or("-");
    let gov_str = gpu.governor.as_deref().unwrap_or(&gpu.backend);

    let block = card(
        format!(" GPU · {} [{}] ", gpu.name, mode_str),
        if gpu.available {
            pal.accent
        } else {
            pal.border
        },
    );
    let inner = block.inner(area);
    f.render_widget(block, area);

    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(4)])
        .split(inner);

    let vram_used = gpu.vram_used_bytes.unwrap_or(0);
    let vram_total = gpu.vram_total_bytes.unwrap_or(0);
    let vram_pct = if vram_total > 0 {
        (vram_used as f64) / (vram_total as f64) * 100.0
    } else {
        0.0
    };

    let lines = vec![
        Line::from(vec![
            Span::styled(" Load  ", Style::default().fg(pal.muted)),
            Span::styled(
                mini_bar(gpu.utilization_pct, 18),
                Style::default().fg(color),
            ),
            Span::styled(
                format!(" {:>5.1}% ", gpu.utilization_pct),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::styled("│ ", Style::default().fg(pal.border)),
            Span::styled(freq_str, Style::default().fg(pal.accent)),
        ]),
        Line::from(vec![
            Span::styled(" VRAM  ", Style::default().fg(pal.muted)),
            Span::styled(mini_bar(vram_pct, 18), Style::default().fg(pal.vram)),
            Span::styled(
                format!(" {:>5.1}% ", vram_pct),
                Style::default().fg(pal.vram).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("({}/{})", fmt_bytes(vram_used), fmt_bytes(vram_total)),
                Style::default().fg(pal.muted),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Temp  ", Style::default().fg(pal.muted)),
            Span::styled(temp_str, Style::default().fg(pal.text)),
            Span::styled("  │  Power ", Style::default().fg(pal.muted)),
            Span::styled(
                pwr_str,
                Style::default().fg(pal.warn).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  │  Gov ", Style::default().fg(pal.muted)),
            Span::styled(gov_str, Style::default().fg(pal.muted)),
        ]),
        Line::from(Span::styled(
            " ── GPU Utilization History ──────────────────────",
            Style::default().fg(pal.border),
        )),
    ];
    f.render_widget(Paragraph::new(lines), split[0]);

    let data: Vec<u64> = app.gpu_history.iter().copied().collect();
    let spark = Sparkline::default()
        .data(&data)
        .max(100)
        .style(Style::default().fg(color));
    f.render_widget(spark, split[1]);
}

fn draw_disk_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let mut lines = Vec::new();
    for d in app.snapshot.disks.iter().take(3) {
        let color = pal.level(d.used_pct, 75.0, 90.0);
        let bar = mini_bar(d.used_pct, 10);
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<10} ", truncate(&d.mount_point, 10)),
                Style::default().fg(pal.accent),
            ),
            Span::styled(bar, Style::default().fg(color)),
            Span::styled(
                format!(" {:>5.1}%", d.used_pct),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    " ({}/{})",
                    fmt_bytes(d.used_bytes),
                    fmt_bytes(d.total_bytes)
                ),
                Style::default().fg(pal.muted),
            ),
        ]));
    }
    if let Some(io) = app.snapshot.disk_io.first() {
        lines.push(Line::from(vec![
            Span::styled(
                format!(" Disk {:<10} ", truncate(&io.device, 10)),
                Style::default().fg(pal.muted),
            ),
            Span::styled(
                format!("R {:>5.1}", io.read_mb_s),
                Style::default().fg(pal.ok),
            ),
            Span::styled("  ", Style::default()),
            Span::styled(
                format!("W {:>5.1} MB/s", io.write_mb_s),
                Style::default().fg(pal.warn),
            ),
        ]));
    }
    if let Some(net) = app.snapshot.network.first() {
        lines.push(Line::from(vec![
            Span::styled(
                format!(" Net  {:<10} ", truncate(&net.interface, 10)),
                Style::default().fg(pal.muted),
            ),
            Span::styled(
                format!("RX {:>4.2}", net.rx_mb_s),
                Style::default().fg(pal.vram),
            ),
            Span::styled("  ", Style::default()),
            Span::styled(
                format!("TX {:>4.2} MB/s", net.tx_mb_s),
                Style::default().fg(pal.accent_alt),
            ),
        ]));
    }

    let psi = &app.snapshot.psi;
    let psi_color = pal.level(psi.io.some_avg10, 15.0, 35.0);
    let d_color = if app.snapshot.d_state_count >= 5 {
        pal.crit
    } else if app.snapshot.d_state_count >= 2 {
        pal.warn
    } else {
        pal.ok
    };
    lines.push(Line::from(vec![
        Span::styled(" PSI  ", Style::default().fg(pal.muted)),
        Span::styled(
            format!("io {:.0}%", psi.io.some_avg10),
            Style::default().fg(psi_color),
        ),
        Span::styled(
            format!(
                " mem {:.0}% cpu {:.0}% │ ",
                psi.memory.some_avg10, psi.cpu.some_avg10
            ),
            Style::default().fg(pal.muted),
        ),
        Span::styled(
            format!("D:{}", app.snapshot.d_state_count),
            Style::default().fg(d_color).add_modifier(Modifier::BOLD),
        ),
    ]));

    let widget = Paragraph::new(lines).block(card(" Storage & Net I/O ".into(), pal.border));
    f.render_widget(widget, area);
}

fn draw_ollama_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let ol = &app.snapshot.ollama;
    let border = if ol.online { pal.vram } else { pal.border };
    let title = if ol.online {
        format!(
            " Local AI (Ollama) · {} active / {} installed ({}) ",
            ol.running.len(),
            ol.installed_count,
            fmt_bytes(ol.installed_total_bytes)
        )
    } else {
        " Local AI (Ollama) · OFFLINE ".into()
    };

    let mut lines = Vec::new();
    if !ol.online {
        lines.push(Line::from(Span::styled(
            format!(" Endpoint {} unreachable", ol.endpoint),
            Style::default().fg(pal.muted),
        )));
    } else if ol.running.is_empty() {
        lines.push(Line::from(Span::styled(
            " No models currently loaded in VRAM",
            Style::default().fg(pal.muted),
        )));
    } else {
        for m in ol.running.iter().take(4) {
            let ctx = m
                .context_length
                .map(|c| format!("{}k", c / 1024))
                .unwrap_or_else(|| "-".into());
            let ttl = fmt_ttl(&m.expires_at);
            lines.push(Line::from(vec![
                Span::styled(" ● ", Style::default().fg(pal.ok)),
                Span::styled(
                    format!("{:<22} ", truncate(&m.name, 22)),
                    Style::default().fg(pal.text).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{:>5} ", fmt_bytes(m.size_vram_bytes)),
                    Style::default().fg(pal.vram),
                ),
                Span::styled(format!("{ctx} "), Style::default().fg(pal.muted)),
                Span::styled(ttl, Style::default().fg(pal.accent)),
            ]));
        }
    }

    let widget = Paragraph::new(lines).block(card(title, border));
    f.render_widget(widget, area);
}

fn draw_ai_usage_card(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let mut lines = Vec::new();
    for ai in &app.snapshot.ai_usage {
        if ai.available {
            let summary = if let Some(bal) = ai.balance_usd {
                format!("Bal ${bal:.2} │ 24h {}", fmt_tokens(ai.tokens_24h))
            } else {
                format!(
                    "5h {:>6} │ 24h {:>6} (~${:.2}) │ 30d {}",
                    fmt_tokens(ai.tokens_5h),
                    fmt_tokens(ai.tokens_24h),
                    ai.est_cost_24h_usd,
                    fmt_tokens(ai.tokens_30d)
                )
            };
            lines.push(Line::from(vec![
                Span::styled(" ● ", Style::default().fg(pal.ok)),
                Span::styled(
                    format!("{:<15} ", ai.provider),
                    Style::default().fg(pal.text).add_modifier(Modifier::BOLD),
                ),
                Span::styled(summary, Style::default().fg(pal.accent)),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(" ○ ", Style::default().fg(pal.muted)),
                Span::styled(
                    format!("{:<15} ", ai.provider),
                    Style::default().fg(pal.muted),
                ),
                Span::styled(truncate(&ai.note, 36), Style::default().fg(pal.muted)),
            ]));
        }
    }

    let widget = Paragraph::new(lines).block(card(
        " AI Coding Usage · Claude / Codex / Grok ".into(),
        pal.accent_alt,
    ));
    f.render_widget(widget, area);
}

fn draw_process_table(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette, full: bool) {
    let mode = if app.grouped_procs {
        "Grouped [g]"
    } else {
        "Raw PIDs [g]"
    };
    let filter_tag = if app.filter_mode {
        format!(" │ Filter: {}▌", app.filter_text)
    } else if !app.filter_text.is_empty() {
        format!(" │ Filter: '{}' [/]", app.filter_text)
    } else {
        String::new()
    };
    let title = format!(
        " Dev & CI Workloads · {mode} · Sort: {} [s]{filter_tag} ",
        app.sort_by.label()
    );
    let q = app.filter_text.to_lowercase();

    if app.grouped_procs {
        let header = Row::new(vec![
            " ",
            "Workload Group",
            "Count",
            "CPU %",
            "Memory",
            "Sample",
        ])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));

        let mut filtered: Vec<_> = app
            .snapshot
            .process_groups
            .iter()
            .filter(|g| {
                q.is_empty()
                    || g.name.to_lowercase().contains(&q)
                    || g.sample_cmd.to_lowercase().contains(&q)
            })
            .collect();
        if app.sort_by == SortBy::Mem {
            filtered.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        }

        let sel = app.selected.min(filtered.len().saturating_sub(1));
        let rows: Vec<Row> = filtered
            .iter()
            .enumerate()
            .map(|(idx, g)| {
                let is_sel = idx == sel;
                let style = if is_sel {
                    Style::default()
                        .bg(pal.highlight_bg)
                        .fg(pal.text)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(pal.text)
                };
                Row::new(vec![
                    Cell::from(if is_sel { "▸" } else { " " })
                        .style(Style::default().fg(pal.accent)),
                    Cell::from(g.name.clone()),
                    Cell::from(g.count.to_string()),
                    Cell::from(format!("{:.1}%", g.cpu_pct))
                        .style(Style::default().fg(pal.level(g.cpu_pct, 50.0, 120.0))),
                    Cell::from(fmt_bytes(g.mem_bytes)),
                    Cell::from(g.sample_cmd.clone()).style(Style::default().fg(pal.muted)),
                ])
                .style(style)
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(2),
                Constraint::Length(22),
                Constraint::Length(7),
                Constraint::Length(9),
                Constraint::Length(10),
                Constraint::Min(15),
            ],
        )
        .header(header)
        .block(card(title, pal.border));
        f.render_widget(table, area);
    } else {
        let header = Row::new(vec![" ", "PID", "Group", "CPU %", "Memory", "Command"])
            .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));

        let mut filtered: Vec<_> = app
            .snapshot
            .processes
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.group.to_lowercase().contains(&q)
                    || p.cmdline.to_lowercase().contains(&q)
            })
            .collect();
        if app.sort_by == SortBy::Mem {
            filtered.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        }

        let sel = app.selected.min(filtered.len().saturating_sub(1));
        let limit = if full { 40 } else { 10 };
        let start = sel.saturating_sub(limit / 2);

        let rows: Vec<Row> = filtered
            .iter()
            .enumerate()
            .skip(start)
            .take(limit)
            .map(|(idx, p)| {
                let is_sel = idx == sel;
                let style = if is_sel {
                    Style::default()
                        .bg(pal.highlight_bg)
                        .fg(pal.text)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(pal.text)
                };
                Row::new(vec![
                    Cell::from(if is_sel { "▸" } else { " " })
                        .style(Style::default().fg(pal.accent)),
                    Cell::from(p.pid.to_string()),
                    Cell::from(p.group.clone()),
                    Cell::from(format!("{:.1}%", p.cpu_pct))
                        .style(Style::default().fg(pal.level(p.cpu_pct, 50.0, 120.0))),
                    Cell::from(fmt_bytes(p.mem_bytes)),
                    Cell::from(truncate(&p.cmdline, 70)).style(Style::default().fg(pal.muted)),
                ])
                .style(style)
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(2),
                Constraint::Length(8),
                Constraint::Length(19),
                Constraint::Length(8),
                Constraint::Length(10),
                Constraint::Min(20),
            ],
        )
        .header(header)
        .block(card(title, pal.border));
        f.render_widget(table, area);
    }
}

fn draw_processes_tab(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    draw_process_table(f, area, app, pal, true);
}

fn draw_storage_thermal_tab(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(cols[0]);

    let d_header = Row::new(vec!["Mount", "FS", "Usage", "Used", "Total", "Inode%"])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let d_rows: Vec<Row> = app
        .snapshot
        .disks
        .iter()
        .map(|d| {
            let c = pal.level(d.used_pct, 75.0, 90.0);
            Row::new(vec![
                Cell::from(d.mount_point.clone()),
                Cell::from(d.fs_type.clone()).style(Style::default().fg(pal.muted)),
                Cell::from(format!("{} {:>4.1}%", mini_bar(d.used_pct, 8), d.used_pct))
                    .style(Style::default().fg(c)),
                Cell::from(fmt_bytes(d.used_bytes)),
                Cell::from(fmt_bytes(d.total_bytes)),
                Cell::from(format!("{:.1}%", d.inode_used_pct)),
            ])
        })
        .collect();
    let d_table = Table::new(
        d_rows,
        [
            Constraint::Min(12),
            Constraint::Length(5),
            Constraint::Length(15),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(7),
        ],
    )
    .header(d_header)
    .block(card(" Mounted Filesystems ".into(), pal.accent));
    f.render_widget(d_table, left_rows[0]);

    let io_header = Row::new(vec!["Type / Dev", "Read / RX", "Write / TX"])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let mut io_rows: Vec<Row> = app
        .snapshot
        .disk_io
        .iter()
        .map(|io| {
            Row::new(vec![
                Cell::from(format!("disk:{}", io.device)),
                Cell::from(format!("{:.2} MB/s", io.read_mb_s)).style(Style::default().fg(pal.ok)),
                Cell::from(format!("{:.2} MB/s", io.write_mb_s))
                    .style(Style::default().fg(pal.warn)),
            ])
        })
        .collect();
    for n in &app.snapshot.network {
        io_rows.push(Row::new(vec![
            Cell::from(format!("net:{}", n.interface)),
            Cell::from(format!("{:.2} MB/s", n.rx_mb_s)).style(Style::default().fg(pal.vram)),
            Cell::from(format!("{:.2} MB/s", n.tx_mb_s)).style(Style::default().fg(pal.accent_alt)),
        ]));
    }
    let io_table = Table::new(
        io_rows,
        [
            Constraint::Min(14),
            Constraint::Length(12),
            Constraint::Length(12),
        ],
    )
    .header(io_header)
    .block(card(" Block Disk & Network I/O ".into(), pal.border));
    f.render_widget(io_table, left_rows[1]);

    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(cols[1]);

    let t_header = Row::new(vec!["Thermal Zone", "Temp", "Critical"])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let t_rows: Vec<Row> = app
        .snapshot
        .thermals
        .iter()
        .map(|t| {
            Row::new(vec![
                Cell::from(t.name.clone()),
                Cell::from(format!("{:.1}°C", t.temp_c))
                    .style(Style::default().fg(pal.level(t.temp_c, 70.0, 85.0))),
                Cell::from(
                    t.critical_c
                        .map(|c| format!("{c:.0}°C"))
                        .unwrap_or_else(|| "-".into()),
                )
                .style(Style::default().fg(pal.muted)),
            ])
        })
        .collect();
    let t_table = Table::new(
        t_rows,
        [
            Constraint::Min(18),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(t_header)
    .block(card(" Thermal Sensors ".into(), pal.warn));
    f.render_widget(t_table, right_rows[0]);

    let p_header = Row::new(vec!["Power Rail", "Volt (mV)", "Curr (mA)", "Power (W)"])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let p_rows: Vec<Row> = app
        .snapshot
        .power
        .rails
        .iter()
        .map(|r| {
            Row::new(vec![
                Cell::from(r.name.clone()),
                Cell::from(format!("{:.0}", r.voltage_mv)),
                Cell::from(format!("{:.0}", r.current_ma)),
                Cell::from(format!("{:.2} W", r.power_mw / 1000.0))
                    .style(Style::default().fg(pal.accent)),
            ])
        })
        .collect();
    let p_table = Table::new(
        p_rows,
        [
            Constraint::Min(18),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(p_header)
    .block(card(
        format!(" Power Rails · Total {:.2} W ", app.snapshot.power.total_w),
        pal.ok,
    ));
    f.render_widget(p_table, right_rows[1]);
}

fn draw_ai_llm_tab(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(38),
            Constraint::Percentage(24),
            Constraint::Percentage(38),
        ])
        .split(area);

    let ol = &app.snapshot.ollama;
    let sel = app.selected.min(ol.running.len().saturating_sub(1));
    let o_header = Row::new(vec![
        " ", "Model", "Params", "Quant", "VRAM", "Context", "TTL",
    ])
    .style(Style::default().fg(pal.vram).add_modifier(Modifier::BOLD));
    let o_rows: Vec<Row> = ol
        .running
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let is_sel = idx == sel;
            let style = if is_sel {
                Style::default()
                    .bg(pal.highlight_bg)
                    .fg(pal.text)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(pal.text)
            };
            Row::new(vec![
                Cell::from(if is_sel { "▸" } else { " " }).style(Style::default().fg(pal.vram)),
                Cell::from(m.name.clone()).style(Style::default().fg(pal.text)),
                Cell::from(m.parameter_size.clone()),
                Cell::from(m.quantization.clone()),
                Cell::from(fmt_bytes(m.size_vram_bytes)).style(Style::default().fg(pal.vram)),
                Cell::from(
                    m.context_length
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "-".into()),
                ),
                Cell::from(fmt_ttl(&m.expires_at)).style(Style::default().fg(pal.accent)),
            ])
            .style(style)
        })
        .collect();
    let unload_hint = if ol.running.is_empty() {
        ""
    } else {
        " │ [u] Unload"
    };
    let o_table = Table::new(
        o_rows,
        [
            Constraint::Length(2),
            Constraint::Min(26),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(o_header)
    .block(card(
        format!(
            " Local Ollama ({}) · {} running / {} installed ({}){unload_hint} ",
            ol.endpoint,
            ol.running.len(),
            ol.installed_count,
            fmt_bytes(ol.installed_total_bytes)
        ),
        pal.vram,
    ));
    f.render_widget(o_table, rows[0]);

    let s_header = Row::new(vec![
        "Runtime",
        "PID",
        "Port",
        "CPU %",
        "Memory",
        "Model / Binary",
    ])
    .style(Style::default().fg(pal.ok).add_modifier(Modifier::BOLD));
    let s_rows: Vec<Row> = if app.snapshot.local_ai_servers.is_empty() {
        vec![Row::new(vec![
            Cell::from("-").style(Style::default().fg(pal.muted)),
            Cell::from("-").style(Style::default().fg(pal.muted)),
            Cell::from("-").style(Style::default().fg(pal.muted)),
            Cell::from("-").style(Style::default().fg(pal.muted)),
            Cell::from("-").style(Style::default().fg(pal.muted)),
            Cell::from("No standalone llama.cpp / whisper.cpp / vLLM / SGLang / TGI detected")
                .style(Style::default().fg(pal.muted)),
        ])]
    } else {
        app.snapshot
            .local_ai_servers
            .iter()
            .map(|s| {
                let model = s.model_hint.clone().unwrap_or_else(|| s.name.clone());
                Row::new(vec![
                    Cell::from(s.runtime.clone()).style(Style::default().fg(pal.ok)),
                    Cell::from(s.pid.to_string()),
                    Cell::from(
                        s.port
                            .map(|p| format!(":{p}"))
                            .unwrap_or_else(|| "-".into()),
                    )
                    .style(Style::default().fg(pal.accent)),
                    Cell::from(format!("{:.1}%", s.cpu_pct)),
                    Cell::from(fmt_bytes(s.mem_bytes)).style(Style::default().fg(pal.vram)),
                    Cell::from(model).style(Style::default().fg(pal.text)),
                ])
            })
            .collect()
    };
    let s_table = Table::new(
        s_rows,
        [
            Constraint::Length(13),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(9),
            Constraint::Min(22),
        ],
    )
    .header(s_header)
    .block(card(
        format!(
            " Local AI Runtimes ({}) · whisper / llama.cpp / vLLM / SGLang / TGI ",
            app.snapshot.local_ai_servers.len()
        ),
        pal.ok,
    ));
    f.render_widget(s_table, rows[1]);

    let a_header = Row::new(vec![
        "Provider",
        "Source",
        "5h Tokens",
        "24h Tokens",
        "30d Tokens",
        "Est 24h / 30d",
        "Last Active / Note",
    ])
    .style(
        Style::default()
            .fg(pal.accent_alt)
            .add_modifier(Modifier::BOLD),
    );

    let a_rows: Vec<Row> = app
        .snapshot
        .ai_usage
        .iter()
        .map(|a| {
            let cost_col = if let Some(bal) = a.balance_usd {
                format!("Bal ${bal:.2}")
            } else if a.available {
                format!("${:.2} / ${:.2}", a.est_cost_24h_usd, a.est_cost_30d_usd)
            } else {
                "-".into()
            };
            let note = a
                .last_activity
                .as_ref()
                .map(|t| format!("{t} ({})", a.note))
                .unwrap_or_else(|| a.note.clone());
            Row::new(vec![
                Cell::from(a.provider.clone()).style(Style::default().fg(pal.text)),
                Cell::from(a.source.clone()).style(Style::default().fg(pal.muted)),
                Cell::from(fmt_tokens(a.tokens_5h)),
                Cell::from(fmt_tokens(a.tokens_24h)).style(Style::default().fg(pal.accent)),
                Cell::from(fmt_tokens(a.tokens_30d)),
                Cell::from(cost_col).style(Style::default().fg(pal.ok)),
                Cell::from(note).style(Style::default().fg(pal.muted)),
            ])
        })
        .collect();

    let a_table = Table::new(
        a_rows,
        [
            Constraint::Length(16),
            Constraint::Length(12),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(15),
            Constraint::Min(24),
        ],
    )
    .header(a_header)
    .block(card(
        " AI Coding Usage · Claude Code / Codex / Grok ".into(),
        pal.accent_alt,
    ));
    f.render_widget(a_table, rows[2]);
}

fn draw_footer(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let key_style = Style::default().fg(pal.accent).add_modifier(Modifier::BOLD);
    let txt_style = Style::default().fg(pal.muted);
    let active_msg = app
        .status_msg
        .as_ref()
        .filter(|(_, t)| t.elapsed().as_secs() < 5)
        .map(|(m, _)| m.as_str());
    let line = if let Some(msg) = active_msg {
        Line::from(vec![
            Span::styled(
                " INFO ",
                Style::default()
                    .fg(pal.badge_fg)
                    .bg(pal.vram)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("  {msg}")),
        ])
    } else if app.filter_mode {
        Line::from(vec![
            Span::styled(
                " FILTER MODE ",
                Style::default().fg(pal.badge_fg).bg(pal.accent),
            ),
            Span::raw(format!("  Query: {}▌  ", app.filter_text)),
            Span::styled("[Enter/Esc]", key_style),
            Span::styled(" Done", txt_style),
        ])
    } else {
        Line::from(vec![
            Span::styled("[1-5]", key_style),
            Span::styled(" View ", txt_style),
            Span::styled("[/]", key_style),
            Span::styled(" Filter ", txt_style),
            Span::styled("[g]", key_style),
            Span::styled(" Group ", txt_style),
            Span::styled("[s]", key_style),
            Span::styled(" Sort ", txt_style),
            Span::styled("[d]", key_style),
            Span::styled(" Bloat ", txt_style),
            Span::styled("[Enter]", key_style),
            Span::styled(" Inspect ", txt_style),
            Span::styled("[t]", key_style),
            Span::styled(" Theme ", txt_style),
            Span::styled("[?]", key_style),
            Span::styled(" Help ", txt_style),
            Span::styled("[q]", key_style),
            Span::styled(" Quit", txt_style),
        ])
    };
    f.render_widget(Paragraph::new(line).wrap(Wrap { trim: true }), area);
}

fn draw_ports_bloat_tab(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    // Left: Listening Ports
    let ports = &app.snapshot.listening_ports;
    let sel = app.selected.min(ports.len().saturating_sub(1));
    let p_header = Row::new(vec![" ", "Port", "Proto", "Bind", "PID", "Process"])
        .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let p_rows: Vec<Row> = ports
        .iter()
        .enumerate()
        .map(|(idx, lp)| {
            let is_sel = idx == sel;
            let style = if is_sel {
                Style::default()
                    .bg(pal.highlight_bg)
                    .fg(pal.text)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(pal.text)
            };
            Row::new(vec![
                Cell::from(if is_sel { "▸" } else { " " }).style(Style::default().fg(pal.accent)),
                Cell::from(lp.port.to_string())
                    .style(Style::default().fg(pal.ok).add_modifier(Modifier::BOLD)),
                Cell::from(lp.proto.clone()).style(Style::default().fg(pal.muted)),
                Cell::from(lp.bind.clone()),
                Cell::from(lp.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())),
                Cell::from(lp.process_name.clone()).style(Style::default().fg(pal.text)),
            ])
            .style(style)
        })
        .collect();
    let p_table = Table::new(
        p_rows,
        [
            Constraint::Length(2),
            Constraint::Length(7),
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(8),
            Constraint::Min(14),
        ],
    )
    .header(p_header)
    .block(card(
        format!(" Listening Ports ({}) │ [x] Kill PID ", ports.len()),
        pal.accent,
    ));
    f.render_widget(p_table, cols[0]);

    // Right: Bloat Radar
    let b_header = Row::new(vec!["Category", "Size", "Path"])
        .style(Style::default().fg(pal.warn).add_modifier(Modifier::BOLD));
    let b_rows: Vec<Row> = app
        .snapshot
        .bloat_entries
        .iter()
        .map(|b| {
            let color = if b.size_bytes >= 10 * 1024 * 1024 * 1024 {
                pal.crit
            } else if b.size_bytes >= 1024 * 1024 * 1024 {
                pal.warn
            } else {
                pal.text
            };
            Row::new(vec![
                Cell::from(b.label.clone()).style(Style::default().fg(pal.text)),
                Cell::from(fmt_bytes(b.size_bytes))
                    .style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
                Cell::from(truncate(&b.path, 34)).style(Style::default().fg(pal.muted)),
            ])
        })
        .collect();
    let scan_badge = if app.snapshot.bloat_scanning {
        "Scanning..."
    } else {
        "Press [d] to rescan"
    };
    let b_table = Table::new(
        b_rows,
        [
            Constraint::Length(24),
            Constraint::Length(8),
            Constraint::Min(18),
        ],
    )
    .header(b_header)
    .block(card(format!(" Disk Bloat Radar · {scan_badge} "), pal.warn));
    f.render_widget(b_table, cols[1]);
}

fn draw_help_modal(f: &mut Frame, area: Rect, pal: &Palette) {
    let popup = centered_rect(56, 15, area);
    f.render_widget(Clear, popup);
    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  1 - 5 / Tab / h l   ", Style::default().fg(pal.accent)),
            Span::styled(
                "Switch Cockpit, Procs, Disk/Net, AI/LLM, Ports/Bloat",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  u (in AI/LLM tab)   ", Style::default().fg(pal.accent)),
            Span::styled(
                "Unload selected running Ollama model (keep_alive=0)",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  x (in Ports/Bloat)  ", Style::default().fg(pal.accent)),
            Span::styled(
                "Send SIGTERM to selected listening port PID",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  j / k / ↑ ↓         ", Style::default().fg(pal.accent)),
            Span::styled(
                "Move selection in process list",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  /                   ", Style::default().fg(pal.accent)),
            Span::styled(
                "Live filter processes & workload groups",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  g / s               ", Style::default().fg(pal.accent)),
            Span::styled(
                "Toggle Grouped Workloads / Sort (CPU vs Memory)",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Enter               ", Style::default().fg(pal.accent)),
            Span::styled(
                "Inspect selected workload group or PID command",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  t                   ", Style::default().fg(pal.accent)),
            Span::styled(
                "Cycle theme (TokyoNight / NVIDIA / Catppuccin / Nord)",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  p / Space           ", Style::default().fg(pal.accent)),
            Span::styled(
                "Pause / resume live telemetry updates",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  r                   ", Style::default().fg(pal.accent)),
            Span::styled(
                "Force background refresh of Ollama & AI usage",
                Style::default().fg(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("  ? / Esc / q         ", Style::default().fg(pal.accent)),
            Span::styled(
                "Close this help dialog (or quit)",
                Style::default().fg(pal.text),
            ),
        ]),
    ];
    let modal = Paragraph::new(lines).block(card(" ◈ devtop Keybindings ".into(), pal.accent_alt));
    f.render_widget(modal, popup);
}

fn draw_detail_modal(f: &mut Frame, area: Rect, app: &AppState, pal: &Palette) {
    let popup = centered_rect(82, 18, area);
    f.render_widget(Clear, popup);
    let q = app.filter_text.to_lowercase();
    let mut lines = vec![Line::from("")];
    let title;

    if app.grouped_procs {
        let mut filtered: Vec<_> = app
            .snapshot
            .process_groups
            .iter()
            .filter(|g| {
                q.is_empty()
                    || g.name.to_lowercase().contains(&q)
                    || g.sample_cmd.to_lowercase().contains(&q)
            })
            .collect();
        if app.sort_by == SortBy::Mem {
            filtered.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        }
        let sel = app.selected.min(filtered.len().saturating_sub(1));
        if let Some(g) = filtered.get(sel) {
            title = format!(" ◈ Group: {} ({} procs) ", g.name, g.count);
            lines.push(Line::from(vec![
                Span::styled("  Total CPU: ", Style::default().fg(pal.muted)),
                Span::styled(
                    format!("{:.1}%", g.cpu_pct),
                    Style::default().fg(pal.accent),
                ),
                Span::styled("   Total Memory: ", Style::default().fg(pal.muted)),
                Span::styled(fmt_bytes(g.mem_bytes), Style::default().fg(pal.vram)),
            ]));
            lines.push(Line::from(""));
            let mut members: Vec<_> = app
                .snapshot
                .processes
                .iter()
                .filter(|p| p.group == g.name)
                .collect();
            if app.sort_by == SortBy::Mem {
                members.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
            }
            for p in members.into_iter().take(10) {
                lines.push(Line::from(vec![
                    Span::styled(format!("  {:>6} ", p.pid), Style::default().fg(pal.accent)),
                    Span::styled(format!("{:>5.1}% ", p.cpu_pct), Style::default().fg(pal.ok)),
                    Span::styled(
                        format!("{:>6} ", fmt_bytes(p.mem_bytes)),
                        Style::default().fg(pal.vram),
                    ),
                    Span::styled(truncate(&p.cmdline, 54), Style::default().fg(pal.text)),
                ]));
            }
        } else {
            title = " ◈ Process Detail ".into();
            lines.push(Line::from("  No group selected"));
        }
    } else {
        let mut filtered: Vec<_> = app
            .snapshot
            .processes
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.group.to_lowercase().contains(&q)
                    || p.cmdline.to_lowercase().contains(&q)
            })
            .collect();
        if app.sort_by == SortBy::Mem {
            filtered.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        }
        let sel = app.selected.min(filtered.len().saturating_sub(1));
        if let Some(p) = filtered.get(sel) {
            title = format!(" ◈ PID {} · {} ", p.pid, p.name);
            lines.push(Line::from(vec![
                Span::styled("  Group: ", Style::default().fg(pal.muted)),
                Span::styled(&p.group, Style::default().fg(pal.accent)),
                Span::styled("   State: ", Style::default().fg(pal.muted)),
                Span::styled(&p.state, Style::default().fg(pal.text)),
                Span::styled("   CPU: ", Style::default().fg(pal.muted)),
                Span::styled(format!("{:.1}%", p.cpu_pct), Style::default().fg(pal.ok)),
                Span::styled("   MEM: ", Style::default().fg(pal.muted)),
                Span::styled(fmt_bytes(p.mem_bytes), Style::default().fg(pal.vram)),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "  Command:",
                Style::default().fg(pal.muted),
            )));
            lines.push(Line::from(Span::styled(
                format!("  {}", p.cmdline),
                Style::default().fg(pal.text),
            )));
        } else {
            title = " ◈ Process Detail ".into();
            lines.push(Line::from("  No process selected"));
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Press [Enter] or [Esc] to close",
        Style::default().fg(pal.muted),
    )));
    let modal = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(card(title, pal.accent));
    f.render_widget(modal, popup);
}

fn fmt_ttl(expires_at: &str) -> String {
    if expires_at.is_empty() {
        return "-".into();
    }
    let Ok(exp) = DateTime::parse_from_rfc3339(expires_at) else {
        return "-".into();
    };
    let diff = exp.with_timezone(&Utc) - Utc::now();
    let secs = diff.num_seconds();
    if secs <= 0 {
        "expired".into()
    } else if secs > 86_400 * 365 {
        "Forever".into()
    } else if secs >= 3600 {
        format!("{}h{}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m{}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}

fn centered_rect(width: u16, height: u16, r: Rect) -> Rect {
    let w = width.min(r.width.saturating_sub(4));
    let h = height.min(r.height.saturating_sub(2));
    let x = r.x + (r.width.saturating_sub(w)) / 2;
    let y = r.y + (r.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

fn level_glyph(pct: f64) -> char {
    const GLYPHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let idx = ((pct.clamp(0.0, 100.0) / 100.0) * 7.0).round() as usize;
    GLYPHS[idx.min(7)]
}

fn mini_bar(pct: f64, width: usize) -> String {
    let filled = ((pct.clamp(0.0, 100.0) / 100.0) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "━".repeat(filled), "─".repeat(empty))
}

pub fn fmt_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1}G", b / GIB)
    } else if b >= MIB {
        format!("{:.0}M", b / MIB)
    } else if b >= KIB {
        format!("{:.0}K", b / KIB)
    } else {
        format!("{bytes}B")
    }
}

pub fn fmt_tokens(tok: u64) -> String {
    if tok >= 1_000_000 {
        format!("{:.2}M", (tok as f64) / 1_000_000.0)
    } else if tok >= 1_000 {
        format!("{:.1}k", (tok as f64) / 1_000.0)
    } else {
        tok.to_string()
    }
}

fn fmt_uptime(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else {
        format!("{h}h {m}m")
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
