pub mod render;

use crate::collectors::TelemetryEngine;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Processes,
    StorageThermal,
    AiLlm,
}

impl Tab {
    pub fn next(self) -> Self {
        match self {
            Tab::Overview => Tab::Processes,
            Tab::Processes => Tab::StorageThermal,
            Tab::StorageThermal => Tab::AiLlm,
            Tab::AiLlm => Tab::Overview,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Tab::Overview => Tab::AiLlm,
            Tab::Processes => Tab::Overview,
            Tab::StorageThermal => Tab::Processes,
            Tab::AiLlm => Tab::StorageThermal,
        }
    }
}

pub struct AppState {
    pub tab: Tab,
    pub grouped_procs: bool,
    pub paused: bool,
    pub scroll: usize,
    pub cpu_history: VecDeque<u64>,
    pub gpu_history: VecDeque<u64>,
    pub snapshot: Snapshot,
}

impl AppState {
    pub fn new(initial: Snapshot) -> Self {
        let mut cpu_history = VecDeque::with_capacity(60);
        let mut gpu_history = VecDeque::with_capacity(60);
        cpu_history.push_back(initial.cpu.total_pct.round() as u64);
        gpu_history.push_back(initial.gpu.utilization_pct.round() as u64);
        Self {
            tab: Tab::Overview,
            grouped_procs: true,
            paused: false,
            scroll: 0,
            cpu_history,
            gpu_history,
            snapshot: initial,
        }
    }

    pub fn push_snapshot(&mut self, snap: Snapshot) {
        if self.cpu_history.len() >= 60 {
            self.cpu_history.pop_front();
        }
        if self.gpu_history.len() >= 60 {
            self.gpu_history.pop_front();
        }
        self.cpu_history.push_back(snap.cpu.total_pct.round() as u64);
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

    let initial = engine.sample();
    let mut app = AppState::new(initial);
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
                if ctrl_c || matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                    break Ok(());
                }
                match key.code {
                    KeyCode::Char('1') => {
                        app.tab = Tab::Overview;
                        app.scroll = 0;
                    }
                    KeyCode::Char('2') => {
                        app.tab = Tab::Processes;
                        app.scroll = 0;
                    }
                    KeyCode::Char('3') => {
                        app.tab = Tab::StorageThermal;
                        app.scroll = 0;
                    }
                    KeyCode::Char('4') => {
                        app.tab = Tab::AiLlm;
                        app.scroll = 0;
                    }
                    KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                        app.tab = app.tab.next();
                        app.scroll = 0;
                    }
                    KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                        app.tab = app.tab.prev();
                        app.scroll = 0;
                    }
                    KeyCode::Char('g') => {
                        app.grouped_procs = !app.grouped_procs;
                        app.scroll = 0;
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
                        app.scroll = app.scroll.saturating_add(1);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.scroll = app.scroll.saturating_sub(1);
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
