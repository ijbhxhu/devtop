use crate::ui::{AppState, Tab};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table, Wrap,
};
use ratatui::Frame;

const ACCENT: Color = Color::Cyan;
const OK_COLOR: Color = Color::Green;
const WARN_COLOR: Color = Color::Yellow;
const CRIT_COLOR: Color = Color::Red;
const MUTED: Color = Color::DarkGray;

pub fn draw(f: &mut Frame, app: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header + tabs
            Constraint::Min(10),   // Main content
            Constraint::Length(1), // Footer keybindings
        ])
        .split(f.area());

    draw_header(f, chunks[0], app);

    match app.tab {
        Tab::Overview => draw_overview(f, chunks[1], app),
        Tab::Processes => draw_processes_tab(f, chunks[1], app),
        Tab::StorageThermal => draw_storage_thermal_tab(f, chunks[1], app),
        Tab::AiLlm => draw_ai_llm_tab(f, chunks[1], app),
    }

    draw_footer(f, chunks[2], app);
}

fn draw_header(f: &mut Frame, area: Rect, app: &AppState) {
    let snap = &app.snapshot;
    let tab_span = |num: &str, label: &str, active: bool| {
        if active {
            Span::styled(
                format!(" [{num}] {label} "),
                Style::default()
                    .fg(Color::Black)
                    .bg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" [{num}] {label} "), Style::default().fg(Color::Gray))
        }
    };

    let status_badge = if app.paused {
        Span::styled(
            " PAUSED ",
            Style::default()
                .fg(Color::Black)
                .bg(WARN_COLOR)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            " LIVE ",
            Style::default()
                .fg(Color::Black)
                .bg(OK_COLOR)
                .add_modifier(Modifier::BOLD),
        )
    };

    let line = Line::from(vec![
        Span::styled(
            " devtop ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        status_badge,
        Span::raw(format!("  {} | {}  ", snap.host.hostname, snap.host.platform)),
        tab_span("1", "Overview", app.tab == Tab::Overview),
        tab_span("2", "Procs", app.tab == Tab::Processes),
        tab_span("3", "Disk/Thermal", app.tab == Tab::StorageThermal),
        tab_span("4", "AI/LLM", app.tab == Tab::AiLlm),
    ]);

    let header = Paragraph::new(line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(format!(" {} | up {} ", snap.timestamp, fmt_uptime(snap.host.uptime_secs))),
    );
    f.render_widget(header, area);
}

fn draw_overview(f: &mut Frame, area: Rect, app: &AppState) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5), // Top KPI bar (CPU, MEM, PWR/THERM)
            Constraint::Length(11), // Middle 2-col (GPU+Storage | Ollama+AI Usage)
            Constraint::Min(7),    // Bottom Dev Processes
        ])
        .split(area);

    // 1. Top KPI strip
    let kpi_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(34),
            Constraint::Percentage(34),
            Constraint::Percentage(32),
        ])
        .split(rows[0]);

    draw_cpu_kpi(f, kpi_cols[0], app);
    draw_mem_kpi(f, kpi_cols[1], app);
    draw_power_thermal_kpi(f, kpi_cols[2], app);

    // 2. Middle 2-column grid
    let mid_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let left_stack = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(5)])
        .split(mid_cols[0]);
    draw_gpu_card(f, left_stack[0], app);
    draw_disk_card(f, left_stack[1], app);

    let right_stack = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(5)])
        .split(mid_cols[1]);
    draw_ollama_card(f, right_stack[0], app);
    draw_ai_usage_card(f, right_stack[1], app);

    // 3. Bottom process summary
    draw_process_table(f, rows[2], app, false);
}

fn draw_cpu_kpi(f: &mut Frame, area: Rect, app: &AppState) {
    let cpu = &app.snapshot.cpu;
    let data: Vec<u64> = app.cpu_history.iter().copied().collect();
    let color = level_color(cpu.total_pct, 70.0, 90.0);
    let title = format!(
        " CPU {:.1}% ({}c) | Load {:.2} {:.2} ",
        cpu.total_pct, cpu.core_count, cpu.load_avg[0], cpu.load_avg[1]
    );
    let spark = Sparkline::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(color))
                .title(title),
        )
        .data(&data)
        .max(100)
        .style(Style::default().fg(color));
    f.render_widget(spark, area);
}

fn draw_mem_kpi(f: &mut Frame, area: Rect, app: &AppState) {
    let mem = &app.snapshot.memory;
    let pct = if mem.total_bytes > 0 {
        (mem.used_bytes as f64) / (mem.total_bytes as f64) * 100.0
    } else {
        0.0
    };
    let color = level_color(pct, 75.0, 90.0);
    let ollama_vram = app.snapshot.ollama.total_vram_bytes;
    let label = if ollama_vram > 0 && app.snapshot.gpu.unified_memory {
        format!(
            "{} / {} ({:.1}%) | Ollama {}",
            fmt_bytes(mem.used_bytes),
            fmt_bytes(mem.total_bytes),
            pct,
            fmt_bytes(ollama_vram)
        )
    } else {
        format!(
            "{} / {} ({:.1}%) | Swp {}",
            fmt_bytes(mem.used_bytes),
            fmt_bytes(mem.total_bytes),
            pct,
            fmt_bytes(mem.swap_used_bytes)
        )
    };
    let title = if app.snapshot.gpu.unified_memory {
        " Unified Memory (RAM+VRAM) "
    } else {
        " Memory "
    };
    let gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(color))
                .title(title),
        )
        .gauge_style(Style::default().fg(color))
        .ratio((pct / 100.0).clamp(0.0, 1.0))
        .label(label);
    f.render_widget(gauge, area);
}

fn draw_power_thermal_kpi(f: &mut Frame, area: Rect, app: &AppState) {
    let snap = &app.snapshot;
    let peak_t = snap
        .thermals
        .iter()
        .max_by(|a, b| a.temp_c.partial_cmp(&b.temp_c).unwrap_or(std::cmp::Ordering::Equal));
    let (peak_name, peak_val) = peak_t
        .map(|t| (t.name.as_str(), t.temp_c))
        .unwrap_or(("n/a", 0.0));
    let color = level_color(peak_val, 70.0, 85.0);

    let fan_str = if snap.fan.available {
        let pwm = snap
            .fan
            .pwm_pct
            .map(|p| format!("{p:.0}%"))
            .unwrap_or_else(|| "-".into());
        let rpm = snap
            .fan
            .rpm
            .map(|r| format!("{r} RPM"))
            .unwrap_or_else(|| "-".into());
        format!("Fan: {pwm} ({rpm})")
    } else {
        "Fan: N/A".to_string()
    };

    let pwr_str = if !snap.power.rails.is_empty() {
        format!("Power: {:.1} W ({} rails)", snap.power.total_w, snap.power.rails.len())
    } else {
        "Power: N/A".to_string()
    };

    let lines = vec![
        Line::from(vec![
            Span::styled("Peak Temp: ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{peak_val:.1}°C ({peak_name})"),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(format!("{pwr_str}  |  {fan_str}")),
    ];

    let widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(color))
            .title(" Thermal / Power / Fan "),
    );
    f.render_widget(widget, area);
}

fn draw_gpu_card(f: &mut Frame, area: Rect, app: &AppState) {
    let gpu = &app.snapshot.gpu;
    let color = if !gpu.available {
        MUTED
    } else {
        level_color(gpu.utilization_pct, 75.0, 92.0)
    };

    let freq_str = match (gpu.cur_freq_mhz, gpu.max_freq_mhz) {
        (Some(c), Some(m)) => format!("{c}/{m} MHz"),
        (Some(c), None) => format!("{c} MHz"),
        _ => "-".to_string(),
    };
    let temp_str = gpu
        .temp_c
        .map(|t| format!("{t:.1}°C"))
        .unwrap_or_else(|| "-".to_string());

    let label = if gpu.available {
        format!(
            "{:.1}%  @ {}  |  Temp {}",
            gpu.utilization_pct, freq_str, temp_str
        )
    } else {
        "No GPU detected".to_string()
    };

    let gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(color))
                .title(format!(" GPU: {} [{}] ", gpu.name, gpu.backend)),
        )
        .gauge_style(Style::default().fg(color))
        .ratio((gpu.utilization_pct / 100.0).clamp(0.0, 1.0))
        .label(label);
    f.render_widget(gauge, area);
}

fn draw_disk_card(f: &mut Frame, area: Rect, app: &AppState) {
    let mut lines = Vec::new();
    for d in app.snapshot.disks.iter().take(3) {
        let color = level_color(d.used_pct, 75.0, 90.0);
        let warn = if d.used_pct >= 90.0 {
            " CRIT"
        } else if d.used_pct >= 75.0 {
            " WARN"
        } else {
            ""
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{:<12} ", truncate(&d.mount_point, 12)), Style::default().fg(ACCENT)),
            Span::styled(
                format!("{:>5.1}%", d.used_pct),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " ({}/{}) I:{:.0}%{}",
                fmt_bytes(d.used_bytes),
                fmt_bytes(d.total_bytes),
                d.inode_used_pct,
                warn
            )),
        ]));
    }
    if let Some(io) = app.snapshot.disk_io.first() {
        lines.push(Line::from(Span::styled(
            format!(
                "I/O {}: R {:.1} MB/s | W {:.1} MB/s",
                io.device, io.read_mb_s, io.write_mb_s
            ),
            Style::default().fg(MUTED),
        )));
    }

    let widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Storage & I/O "),
    );
    f.render_widget(widget, area);
}

fn draw_ollama_card(f: &mut Frame, area: Rect, app: &AppState) {
    let ol = &app.snapshot.ollama;
    let status_color = if ol.online { OK_COLOR } else { MUTED };
    let title = if ol.online {
        format!(
            " Local AI (Ollama) [{} active | {} installed {}] ",
            ol.running.len(),
            ol.installed_count,
            fmt_bytes(ol.installed_total_bytes)
        )
    } else {
        " Local AI (Ollama) [OFFLINE] ".to_string()
    };

    let mut lines = Vec::new();
    if !ol.online {
        lines.push(Line::from(Span::styled(
            format!("Endpoint {} not reachable", ol.endpoint),
            Style::default().fg(MUTED),
        )));
    } else if ol.running.is_empty() {
        lines.push(Line::from(Span::styled(
            "No models currently loaded in VRAM",
            Style::default().fg(MUTED),
        )));
    } else {
        for m in ol.running.iter().take(3) {
            let ctx = m
                .context_length
                .map(|c| format!("{}k", c / 1024))
                .unwrap_or_else(|| "-".into());
            lines.push(Line::from(vec![
                Span::styled("● ", Style::default().fg(OK_COLOR)),
                Span::styled(
                    format!("{:<26} ", truncate(&m.name, 26)),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{:>6} ", fmt_bytes(m.size_vram_bytes)), Style::default().fg(ACCENT)),
                Span::styled(format!("ctx:{ctx}"), Style::default().fg(MUTED)),
            ]));
        }
    }

    let widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(status_color))
            .title(title),
    );
    f.render_widget(widget, area);
}

fn draw_ai_usage_card(f: &mut Frame, area: Rect, app: &AppState) {
    let mut lines = Vec::new();
    for ai in &app.snapshot.ai_usage {
        if ai.available {
            let extra = if let Some(bal) = ai.balance_usd {
                format!("Bal: ${bal:.2}")
            } else {
                format!(
                    "5h:{} | 24h:{} (~${:.2}) | 30d:{}",
                    fmt_tokens(ai.tokens_5h),
                    fmt_tokens(ai.tokens_24h),
                    ai.est_cost_24h_usd,
                    fmt_tokens(ai.tokens_30d)
                )
            };
            lines.push(Line::from(vec![
                Span::styled("● ", Style::default().fg(OK_COLOR)),
                Span::styled(
                    format!("{:<16} ", ai.provider),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw(extra),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled("○ ", Style::default().fg(MUTED)),
                Span::styled(format!("{:<16} ", ai.provider), Style::default().fg(MUTED)),
                Span::styled(truncate(&ai.note, 38), Style::default().fg(MUTED)),
            ]));
        }
    }

    let widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" AI Coding Usage (Claude / Codex / Grok) "),
    );
    f.render_widget(widget, area);
}

fn draw_process_table(f: &mut Frame, area: Rect, app: &AppState, full: bool) {
    let mode = if app.grouped_procs {
        "Grouped [g]"
    } else {
        "Raw PIDs [g]"
    };
    let title = format!(" Dev & CI Processes ({mode}) ");

    if app.grouped_procs {
        let header = Row::new(vec!["Workload Group", "Count", "CPU %", "Memory", "Sample"])
            .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));

        let rows: Vec<Row> = app
            .snapshot
            .process_groups
            .iter()
            .skip(if full { app.scroll } else { 0 })
            .map(|g| {
                Row::new(vec![
                    Cell::from(g.name.clone()),
                    Cell::from(g.count.to_string()),
                    Cell::from(format!("{:.1}%", g.cpu_pct)),
                    Cell::from(fmt_bytes(g.mem_bytes)),
                    Cell::from(g.sample_cmd.clone()),
                ])
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(22),
                Constraint::Length(7),
                Constraint::Length(9),
                Constraint::Length(11),
                Constraint::Min(15),
            ],
        )
        .header(header)
        .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(table, area);
    } else {
        let header = Row::new(vec!["PID", "Group", "CPU %", "Memory", "Command"])
            .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));

        let rows: Vec<Row> = app
            .snapshot
            .processes
            .iter()
            .skip(app.scroll)
            .take(if full { 50 } else { 10 })
            .map(|p| {
                Row::new(vec![
                    Cell::from(p.pid.to_string()),
                    Cell::from(p.group.clone()),
                    Cell::from(format!("{:.1}%", p.cpu_pct)),
                    Cell::from(fmt_bytes(p.mem_bytes)),
                    Cell::from(truncate(&p.cmdline, 70)),
                ])
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(8),
                Constraint::Length(19),
                Constraint::Length(8),
                Constraint::Length(10),
                Constraint::Min(20),
            ],
        )
        .header(header)
        .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(table, area);
    }
}

fn draw_processes_tab(f: &mut Frame, area: Rect, app: &AppState) {
    draw_process_table(f, area, app, true);
}

fn draw_storage_thermal_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    // Left: All Disks + Disk I/O
    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(cols[0]);

    let d_header = Row::new(vec!["Mount", "FS", "Used", "Total", "Use%", "Inode%"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    let d_rows: Vec<Row> = app
        .snapshot
        .disks
        .iter()
        .map(|d| {
            Row::new(vec![
                Cell::from(d.mount_point.clone()),
                Cell::from(d.fs_type.clone()),
                Cell::from(fmt_bytes(d.used_bytes)),
                Cell::from(fmt_bytes(d.total_bytes)),
                Cell::from(format!("{:.1}%", d.used_pct))
                    .style(Style::default().fg(level_color(d.used_pct, 75.0, 90.0))),
                Cell::from(format!("{:.1}%", d.inode_used_pct)),
            ])
        })
        .collect();
    let d_table = Table::new(
        d_rows,
        [
            Constraint::Min(14),
            Constraint::Length(6),
            Constraint::Length(9),
            Constraint::Length(9),
            Constraint::Length(7),
            Constraint::Length(7),
        ],
    )
    .header(d_header)
    .block(Block::default().borders(Borders::ALL).title(" Mounted Filesystems "));
    f.render_widget(d_table, left_rows[0]);

    let io_header = Row::new(vec!["Device", "Read MB/s", "Write MB/s"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    let io_rows: Vec<Row> = app
        .snapshot
        .disk_io
        .iter()
        .map(|io| {
            Row::new(vec![
                Cell::from(io.device.clone()),
                Cell::from(format!("{:.2}", io.read_mb_s)),
                Cell::from(format!("{:.2}", io.write_mb_s)),
            ])
        })
        .collect();
    let io_table = Table::new(
        io_rows,
        [Constraint::Min(12), Constraint::Length(12), Constraint::Length(12)],
    )
    .header(io_header)
    .block(Block::default().borders(Borders::ALL).title(" Block Device I/O "));
    f.render_widget(io_table, left_rows[1]);

    // Right: All Thermals + Power Rails
    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(cols[1]);

    let t_header = Row::new(vec!["Thermal Zone", "Temp", "Critical"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    let t_rows: Vec<Row> = app
        .snapshot
        .thermals
        .iter()
        .map(|t| {
            Row::new(vec![
                Cell::from(t.name.clone()),
                Cell::from(format!("{:.1}°C", t.temp_c))
                    .style(Style::default().fg(level_color(t.temp_c, 70.0, 85.0))),
                Cell::from(
                    t.critical_c
                        .map(|c| format!("{c:.0}°C"))
                        .unwrap_or_else(|| "-".into()),
                ),
            ])
        })
        .collect();
    let t_table = Table::new(
        t_rows,
        [Constraint::Min(18), Constraint::Length(10), Constraint::Length(10)],
    )
    .header(t_header)
    .block(Block::default().borders(Borders::ALL).title(" Thermal Sensors "));
    f.render_widget(t_table, right_rows[0]);

    let p_header = Row::new(vec!["Power Rail", "Volt (mV)", "Curr (mA)", "Power (W)"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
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
                Cell::from(format!("{:.2} W", r.power_mw / 1000.0)),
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
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" Power Rails (Total {:.2} W) ", app.snapshot.power.total_w)),
    );
    f.render_widget(p_table, right_rows[1]);
}

fn draw_ai_llm_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);

    // Top: Ollama detailed table
    let ol = &app.snapshot.ollama;
    let o_header = Row::new(vec!["Model", "Params", "Quant", "VRAM", "Context"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    let o_rows: Vec<Row> = ol
        .running
        .iter()
        .map(|m| {
            Row::new(vec![
                Cell::from(m.name.clone()),
                Cell::from(m.parameter_size.clone()),
                Cell::from(m.quantization.clone()),
                Cell::from(fmt_bytes(m.size_vram_bytes)),
                Cell::from(
                    m.context_length
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "-".into()),
                ),
            ])
        })
        .collect();
    let o_table = Table::new(
        o_rows,
        [
            Constraint::Min(28),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(o_header)
    .block(Block::default().borders(Borders::ALL).title(format!(
        " Local Ollama ({}) | {} running | {} installed ({}) ",
        ol.endpoint,
        ol.running.len(),
        ol.installed_count,
        fmt_bytes(ol.installed_total_bytes)
    )));
    f.render_widget(o_table, rows[0]);

    // Bottom: Cloud AI Coding Usage
    let a_header = Row::new(vec![
        "Provider",
        "Source",
        "5h Tokens",
        "24h Tokens",
        "30d Tokens",
        "Est 24h / 30d",
        "Last Active / Note",
    ])
    .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));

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
                Cell::from(a.provider.clone()),
                Cell::from(a.source.clone()),
                Cell::from(fmt_tokens(a.tokens_5h)),
                Cell::from(fmt_tokens(a.tokens_24h)),
                Cell::from(fmt_tokens(a.tokens_30d)),
                Cell::from(cost_col),
                Cell::from(note),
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
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" AI Coding Usage (Claude Code / Codex / Grok) "),
    );
    f.render_widget(a_table, rows[1]);
}

fn draw_footer(f: &mut Frame, area: Rect, _app: &AppState) {
    let footer = Paragraph::new(Line::from(vec![
        Span::styled(" [1-4/Tab] ", Style::default().fg(ACCENT)),
        Span::raw("Switch View  "),
        Span::styled("[j/k] ", Style::default().fg(ACCENT)),
        Span::raw("Scroll  "),
        Span::styled("[g] ", Style::default().fg(ACCENT)),
        Span::raw("Group Procs  "),
        Span::styled("[p] ", Style::default().fg(ACCENT)),
        Span::raw("Pause  "),
        Span::styled("[r] ", Style::default().fg(ACCENT)),
        Span::raw("Refresh AI/Ollama  "),
        Span::styled("[q] ", Style::default().fg(ACCENT)),
        Span::raw("Quit"),
    ]))
    .wrap(Wrap { trim: true });
    f.render_widget(footer, area);
}

fn level_color(val: f64, warn: f64, crit: f64) -> Color {
    if val >= crit {
        CRIT_COLOR
    } else if val >= warn {
        WARN_COLOR
    } else {
        OK_COLOR
    }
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
