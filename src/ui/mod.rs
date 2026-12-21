pub mod render;
pub mod theme;

use crate::collectors::TelemetryEngine;
use crate::config::UserConfig;
use crate::model::Snapshot;
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};
use theme::ThemeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Processes,
    StorageThermal,
    AiLlm,
    PortsBloat,
}

impl Tab {
    pub fn next(self) -> Self {
        match self {
            Tab::Overview => Tab::Processes,
            Tab::Processes => Tab::StorageThermal,
            Tab::StorageThermal => Tab::AiLlm,
            Tab::AiLlm => Tab::PortsBloat,
            Tab::PortsBloat => Tab::Overview,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Tab::Overview => Tab::PortsBloat,
            Tab::Processes => Tab::Overview,
            Tab::StorageThermal => Tab::Processes,
            Tab::AiLlm => Tab::StorageThermal,
            Tab::PortsBloat => Tab::AiLlm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Cpu,
    Mem,
}

impl SortBy {
    pub fn toggle(self) -> Self {
        match self {
            SortBy::Cpu => SortBy::Mem,
            SortBy::Mem => SortBy::Cpu,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SortBy::Cpu => "cpu",
            SortBy::Mem => "mem",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Cpu => "CPU▼",
            SortBy::Mem => "MEM▼",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "mem" | "memory" => SortBy::Mem,
            _ => SortBy::Cpu,
        }
    }
}

pub struct AppState {
    pub tab: Tab,
    pub theme: ThemeKind,
    pub grouped_procs: bool,
    pub sort_by: SortBy,
    pub paused: bool,
    pub show_help: bool,
    pub show_detail: bool,
    pub filter_mode: bool,
    pub filter_text: String,
    pub selected: usize,
    pub status_msg: Option<(String, Instant)>,
    pub cpu_history: VecDeque<u64>,
    pub gpu_history: VecDeque<u64>,
    pub snapshot: Snapshot,
}

impl AppState {
    pub fn new(initial: Snapshot, cfg: &UserConfig) -> Self {
        let mut cpu_history = VecDeque::with_capacity(80);
        let mut gpu_history = VecDeque::with_capacity(80);
        cpu_history.push_back(initial.cpu.total_pct.round() as u64);
        gpu_history.push_back(initial.gpu.utilization_pct.round() as u64);
        Self {
            tab: Tab::Overview,
            theme: ThemeKind::from_name(&cfg.theme),
            grouped_procs: cfg.grouped_procs,
            sort_by: SortBy::from_str(&cfg.sort_by),
            paused: false,
            show_help: false,
            show_detail: false,
            filter_mode: false,
            filter_text: String::new(),
            selected: 0,
            status_msg: None,
            cpu_history,
            gpu_history,
            snapshot: initial,
        }
    }

    pub fn to_config(&self) -> UserConfig {
        UserConfig {
            theme: self.theme.name().to_string(),
            grouped_procs: self.grouped_procs,
            sort_by: self.sort_by.as_str().to_string(),
        }
    }

    pub fn push_snapshot(&mut self, snap: Snapshot) {
        if self.cpu_history.len() >= 80 {
            self.cpu_history.pop_front();
        }
        if self.gpu_history.len() >= 80 {
            self.gpu_history.pop_front();
        }
        self.cpu_history
            .push_back(snap.cpu.total_pct.round() as u64);
        self.gpu_history
            .push_back(snap.gpu.utilization_pct.round() as u64);
        self.snapshot = snap;
    }
}

pub fn run_tui(mut engine: TelemetryEngine, interval_ms: u64) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Ensure terminal state is restored even if a panic occurs
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        prev_hook(info);
    }));

    let cfg = UserConfig::load();
    engine.start_background_worker();
    let initial = engine.sample();
    let mut app = AppState::new(initial, &cfg);
    let tick_rate = Duration::from_millis(interval_ms.max(250));
    let mut last_tick = Instant::now();

    let res = loop {
        terminal.draw(|f| render::draw(f, &app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or(Duration::from_millis(50));

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                let ctrl_c =
                    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
                if ctrl_c {
                    break Ok(());
                }

                if app.filter_mode {
                    match key.code {
                        KeyCode::Esc | KeyCode::Enter => {
                            app.filter_mode = false;
                        }
                        KeyCode::Backspace => {
                            app.filter_text.pop();
                            app.selected = 0;
                        }
                        KeyCode::Char(c) => {
                            app.filter_text.push(c);
                            app.selected = 0;
                        }
                        _ => {}
                    }
                    continue;
                }

                if app.show_help {
                    if matches!(
                        key.code,
                        KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('q')
                    ) {
                        app.show_help = false;
                    }
                    continue;
                }

                if app.show_detail {
                    if matches!(key.code, KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q')) {
                        app.show_detail = false;
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break Ok(()),
                    KeyCode::Char('?') => app.show_help = true,
                    KeyCode::Enter => app.show_detail = true,
                    KeyCode::Char('t') => {
                        app.theme = app.theme.next();
                        app.to_config().save();
                    }
                    KeyCode::Char('s') => {
                        app.sort_by = app.sort_by.toggle();
                        app.selected = 0;
                        app.to_config().save();
                    }
                    KeyCode::Char('/') => {
                        app.filter_mode = true;
                        app.selected = 0;
                    }
                    KeyCode::Char('1') => {
                        app.tab = Tab::Overview;
                        app.selected = 0;
                    }
                    KeyCode::Char('2') => {
                        app.tab = Tab::Processes;
                        app.selected = 0;
                    }
                    KeyCode::Char('3') => {
                        app.tab = Tab::StorageThermal;
                        app.selected = 0;
                    }
                    KeyCode::Char('4') => {
                        app.tab = Tab::AiLlm;
                        app.selected = 0;
                    }
                    KeyCode::Char('5') => {
                        app.tab = Tab::PortsBloat;
                        app.selected = 0;
                    }
                    KeyCode::Char('d') => {
                        engine.trigger_bloat_scan();
                    }
                    KeyCode::Char('u') if app.tab == Tab::AiLlm => {
                        let running = &app.snapshot.ollama.running;
                        if !running.is_empty() {
                            let idx = app.selected.min(running.len() - 1);
                            let name = running[idx].name.clone();
                            engine.unload_ollama_model(name.clone());
                            app.status_msg = Some((
                                format!("Unloading Ollama model: {name}..."),
                                Instant::now(),
                            ));
                        }
                    }
                    KeyCode::Char('x') if app.tab == Tab::PortsBloat => {
                        let ports = &app.snapshot.listening_ports;
                        if !ports.is_empty() {
                            let idx = app.selected.min(ports.len() - 1);
                            let lp = &ports[idx];
                            match lp.pid {
                                Some(pid) if pid > 1 && pid as u32 != std::process::id() => {
                                    let rc = unsafe { libc::kill(pid, libc::SIGTERM) };
                                    if rc == 0 {
                                        app.status_msg = Some((
                                            format!(
                                                "Sent SIGTERM to PID {pid} ({}, :{})",
                                                lp.process_name, lp.port
                                            ),
                                            Instant::now(),
                                        ));
                                        engine.force_refresh_slow();
                                    } else {
                                        app.status_msg = Some((
                                            format!(
                                                "Cannot signal PID {pid} (:{}) - check permissions",
                                                lp.port
                                            ),
                                            Instant::now(),
                                        ));
                                    }
                                }
                                Some(pid) => {
                                    app.status_msg = Some((
                                        format!("Refusing to kill protected PID {pid}"),
                                        Instant::now(),
                                    ));
                                }
                                None => {
                                    app.status_msg = Some((
                                        format!("Port :{} has no readable PID (try sudo)", lp.port),
                                        Instant::now(),
                                    ));
                                }
                            }
                        }
                    }
                    KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                        app.tab = app.tab.next();
                        app.selected = 0;
                    }
                    KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                        app.tab = app.tab.prev();
                        app.selected = 0;
                    }
                    KeyCode::Char('g') => {
                        app.grouped_procs = !app.grouped_procs;
                        app.selected = 0;
                        app.to_config().save();
                    }
                    KeyCode::Char('p') | KeyCode::Char(' ') => {
                        app.paused = !app.paused;
                    }
                    KeyCode::Char('r') => {
                        engine.force_refresh_slow();
                        let snap = engine.sample();
                        app.push_snapshot(snap);
                        last_tick = Instant::now();
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.selected = app.selected.saturating_add(1);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.selected = app.selected.saturating_sub(1);
                    }
                    _ => {}
                }
            }
        }

        if !app.paused && last_tick.elapsed() >= tick_rate {
            let snap = engine.sample();
            app.push_snapshot(snap);
            last_tick = Instant::now();
        }
    };

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}
