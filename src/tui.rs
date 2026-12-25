//! Interactive ratatui task manager with live sparklines and rewind.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;

use crate::collector::{kill_many, Collector};
use crate::filter::sorted_filtered_for_display;
use crate::format::{
    format_bytes, format_datetime_utc, format_duration, format_percent, sanitize_terminal,
    tail_chars, EARLIEST_PLAUSIBLE_START_TIME,
};
use crate::history::{HistorySample, DEFAULT_HISTORY_CAPACITY, SPARKLINE_SAMPLES};
use crate::model::{ProcessInfo, Snapshot};
use crate::ring::RingBuffer;
use crate::safety::guard_target;
use crate::sort::SortKey;
use crate::sparkline::sparkline_scaled;
use crate::store::{history_path, HistoryStore};
use crate::tree::{FlatNode, ProcessTree};

const WARMUP: Duration = Duration::from_millis(200);
const STATUS_TTL: Duration = Duration::from_secs(6);

/// TUI options derived from the `tui` command-line arguments.
#[derive(Debug, Clone)]
pub struct TuiConfig {
    pub sort: SortKey,
    pub filter: String,
    pub interval: Duration,
    pub keep: usize,
    pub no_record: bool,
}

impl Default for TuiConfig {
    fn default() -> Self {
        Self {
            sort: SortKey::Cpu,
            filter: String::new(),
            interval: Duration::from_secs(1),
            keep: DEFAULT_HISTORY_CAPACITY,
            no_record: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    Normal,
    Search,
    ConfirmKill { pid: u32, name: String },
}

#[derive(Debug, Clone)]
struct Status {
    text: String,
    error: bool,
    at: Instant,
}

#[derive(Debug, Clone)]
struct ProcessSeries {
    cpu: RingBuffer<f64>,
    mem: RingBuffer<f64>,
}

impl ProcessSeries {
    fn new() -> Self {
        Self {
            cpu: RingBuffer::new(SPARKLINE_SAMPLES),
            mem: RingBuffer::new(SPARKLINE_SAMPLES),
        }
    }
}

struct TuiState {
    sort: SortKey,
    tree_mode: bool,
    filter: String,
    filter_before_search: String,
    mode: Mode,
    selected: usize,
    selected_pid: Option<u32>,
    snapshot: Snapshot,
    tree: ProcessTree,
    rows: Vec<FlatNode>,
    cpu_history: RingBuffer<f64>,
    mem_history: RingBuffer<f64>,
    series: HashMap<u32, ProcessSeries>,
    store: Option<HistoryStore>,
    no_record: bool,
    interval: Duration,
    status: Option<Status>,
    should_quit: bool,
    refresh_requested: bool,
}

#[inline]
fn clean_cpu(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn fmt_interval(interval: Duration) -> String {
    format!("{}s", interval.as_secs_f64())
}

impl TuiState {
    fn new(config: TuiConfig, store: Option<HistoryStore>, warning: Option<String>) -> Self {
        let interval = if config.interval.is_zero() {
            Duration::from_secs(1)
        } else {
            config.interval
        };
        let mut state = Self {
            sort: config.sort,
            tree_mode: false,
            filter: config.filter,
            filter_before_search: String::new(),
            mode: Mode::Normal,
            selected: 0,
            selected_pid: None,
            snapshot: Snapshot::new(0, crate::model::SystemMetrics::default(), Vec::new()),
            tree: ProcessTree::build(&[]),
            rows: Vec::new(),
            cpu_history: RingBuffer::new(SPARKLINE_SAMPLES),
            mem_history: RingBuffer::new(SPARKLINE_SAMPLES),
            series: HashMap::new(),
            store,
            no_record: config.no_record,
            interval,
            status: None,
            should_quit: false,
            refresh_requested: false,
        };
        if let Some(warning) = warning {
            state.set_status(warning, true);
        }
        state
    }

    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some(Status {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    fn selected_process(&self) -> Option<&ProcessInfo> {
        let row = self.rows.get(self.selected)?;
        self.tree.node(row.pid).map(|n| &n.process)
    }

    fn recompute_rows(&mut self) {
        let prior_pid = self.selected_pid;
        let own_pid = std::process::id();
        self.rows = if self.tree_mode {
            self.tree
                .flatten_filtered_for_display(self.sort, &self.filter, own_pid)
        } else {
            sorted_filtered_for_display(&self.snapshot.processes, &self.filter, self.sort, own_pid)
                .into_iter()
                .map(|p| FlatNode {
                    pid: p.pid,
                    depth: 0,
                    prefix: String::new(),
                    has_children: false,
                })
                .collect()
        };

        if self.rows.is_empty() {
            self.selected = 0;
            self.selected_pid = None;
            return;
        }
        if let Some(pid) = prior_pid {
            if let Some(pos) = self.rows.iter().position(|r| r.pid == pid) {
                self.selected = pos;
                self.selected_pid = Some(pid);
                return;
            }
        }
        self.selected = self.selected.min(self.rows.len() - 1);
        self.selected_pid = Some(self.rows[self.selected].pid);
    }

    fn set_selected(&mut self, index: usize) {
        if self.rows.is_empty() {
            self.selected = 0;
            self.selected_pid = None;
            return;
        }
        self.selected = index.min(self.rows.len() - 1);
        self.selected_pid = Some(self.rows[self.selected].pid);
    }

    fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let current = self.selected as isize;
        let next = (current + delta).clamp(0, self.rows.len() as isize - 1) as usize;
        self.set_selected(next);
    }

    /// Applies a new snapshot: rebuilds the tree, updates every ring buffer,
    /// recomputes visible rows, and records one rewind sample for the currently
    /// selected process.
    fn apply_snapshot(&mut self, snapshot: Snapshot) {
        let desired_pid = self
            .selected_pid
            .or_else(|| self.rows.get(self.selected).map(|r| r.pid));

        self.tree = ProcessTree::build(&snapshot.processes);

        let alive: HashSet<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
        self.series.retain(|pid, _| alive.contains(pid));
        for process in &snapshot.processes {
            let entry = self
                .series
                .entry(process.pid)
                .or_insert_with(ProcessSeries::new);
            entry.cpu.push(clean_cpu(process.cpu_percent) as f64);
            entry.mem.push(process.memory_bytes as f64);
        }

        self.cpu_history
            .push(clean_cpu(snapshot.system.cpu_percent).min(100.0) as f64);
        self.mem_history
            .push((snapshot.system.mem_percent() as f64).clamp(0.0, 100.0));

        self.snapshot = snapshot;
        self.selected_pid = desired_pid;
        self.recompute_rows();

        let mut write_error = None;
        if let Some(store) = self.store.as_mut() {
            let tracked: Vec<u32> = self.selected_pid.into_iter().collect();
            let sample = HistorySample::from_snapshot(&self.snapshot, &tracked);
            if let Err(err) = store.record(sample) {
                write_error = Some(format!("history write failed: {err}"));
            }
        }
        if let Some(err) = write_error {
            self.set_status(err, true);
        }
    }

    fn take_refresh_request(&mut self) -> bool {
        std::mem::take(&mut self.refresh_requested)
    }

    fn request_kill(&mut self) {
        let Some(process) = self.selected_process().cloned() else {
            return;
        };
        if let Err(reason) =
            guard_target(process.pid, &process.name, Some(std::process::id()), false)
        {
            self.set_status(reason, true);
            return;
        }
        self.mode = Mode::ConfirmKill {
            pid: process.pid,
            name: process.name,
        };
    }

    fn execute_kill(&mut self, tree: bool) {
        let Mode::ConfirmKill { pid, name } = std::mem::replace(&mut self.mode, Mode::Normal)
        else {
            return;
        };
        let targets: Vec<u32> = if tree {
            self.tree.kill_order(pid).unwrap_or_else(|| vec![pid])
        } else {
            vec![pid]
        };
        let self_pid = std::process::id();
        for &target in &targets {
            let target_name = self
                .tree
                .node(target)
                .map(|n| n.process.name.as_str())
                .unwrap_or(name.as_str());
            if let Err(reason) = guard_target(target, target_name, Some(self_pid), false) {
                self.set_status(reason, true);
                return;
            }
        }

        let results = kill_many(&targets);
        let total = results.len();
        let mut ok = 0usize;
        let mut errors = Vec::new();
        for (target, result) in results {
            match result {
                Ok(()) => ok += 1,
                Err(err) => errors.push(format!("PID {target}: {err}")),
            }
        }
        if errors.is_empty() {
            let suffix = if tree && total > 1 {
                format!(" and {} descendant(s)", total - 1)
            } else {
                String::new()
            };
            self.set_status(format!("Killed PID {pid} ({name}){suffix}"), false);
        } else if ok == 0 {
            self.set_status(
                format!("Kill failed for PID {pid}: {}", errors.join("; ")),
                true,
            );
        } else {
            self.set_status(
                format!("Killed {ok} of {total}; failed: {}", errors.join("; ")),
                true,
            );
        }
        self.refresh_requested = true;
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
        {
            self.should_quit = true;
            return;
        }

        match self.mode.clone() {
            Mode::Search => match key.code {
                KeyCode::Esc => {
                    self.mode = Mode::Normal;
                    self.filter = self.filter_before_search.clone();
                    self.recompute_rows();
                }
                KeyCode::Enter => {
                    self.mode = Mode::Normal;
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.recompute_rows();
                }
                KeyCode::Char(c) if !c.is_control() => {
                    self.filter.push(c);
                    self.recompute_rows();
                }
                _ => {}
            },
            Mode::ConfirmKill { .. } => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => self.execute_kill(false),
                KeyCode::Char('t') | KeyCode::Char('T') => self.execute_kill(true),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.mode = Mode::Normal;
                    self.set_status("Kill cancelled", false);
                }
                _ => {}
            },
            Mode::Normal => match key.code {
                KeyCode::Char('q') | KeyCode::Char('Q') => self.should_quit = true,
                KeyCode::Char('c') | KeyCode::Char('C') => {
                    self.sort = SortKey::Cpu;
                    self.recompute_rows();
                }
                KeyCode::Char('m') | KeyCode::Char('M') => {
                    self.sort = SortKey::Mem;
                    self.recompute_rows();
                }
                KeyCode::Char('p') | KeyCode::Char('P') => {
                    self.sort = SortKey::Pid;
                    self.recompute_rows();
                }
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.sort = SortKey::Name;
                    self.recompute_rows();
                }
                KeyCode::Char('t') | KeyCode::Char('T') => {
                    self.tree_mode = !self.tree_mode;
                    self.recompute_rows();
                }
                KeyCode::Char('/') => {
                    self.filter_before_search = self.filter.clone();
                    self.mode = Mode::Search;
                }
                KeyCode::Char('k') | KeyCode::Char('K') => self.request_kill(),
                KeyCode::Char('r') | KeyCode::Char('R') => self.refresh_requested = true,
                KeyCode::Esc => {
                    if !self.filter.is_empty() {
                        self.filter.clear();
                        self.recompute_rows();
                        self.set_status("Filter cleared", false);
                    }
                }
                KeyCode::Up => self.move_selection(-1),
                KeyCode::Down => self.move_selection(1),
                KeyCode::PageUp => self.move_selection(-10),
                KeyCode::PageDown => self.move_selection(10),
                KeyCode::Home => self.set_selected(0),
                KeyCode::End => {
                    let last = self.rows.len().saturating_sub(1);
                    self.set_selected(last);
                }
                _ => {}
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn cell_text(text: impl Into<String>, align: Alignment) -> Cell<'static> {
    Cell::from(Line::from(text.into()).alignment(align))
}

fn kv(label: &'static str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<8}"), Style::default().fg(Color::DarkGray)),
        Span::raw(value.into()),
    ])
}

fn draw(frame: &mut Frame, state: &TuiState) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(6),
            Constraint::Length(1),
        ])
        .split(area);

    draw_header(frame, state, chunks[0]);
    draw_body(frame, state, chunks[1]);
    draw_footer(frame, state, chunks[2]);

    if let Mode::ConfirmKill { pid, name } = &state.mode {
        draw_confirm(frame, area, *pid, name);
    }
}

fn draw_header(frame: &mut Frame, state: &TuiState, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(Line::from(vec![
            Span::styled(
                " WinPulse ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("· rewind buffer", Style::default().fg(Color::DarkGray)),
        ]));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let sys = &state.snapshot.system;
    let cpu_spark = sparkline_scaled(&state.cpu_history.to_vec(), Some(100.0));
    let mem_spark = sparkline_scaled(&state.mem_history.to_vec(), Some(100.0));
    let spark_w = (inner.width as usize).saturating_sub(13);
    let cpu_shown = tail_chars(&cpu_spark, spark_w);
    let mem_shown = tail_chars(&mem_spark, spark_w);

    let cpu_line = Line::from(vec![
        Span::styled(
            " CPU ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{:>6}", format_percent(sys.cpu_percent)),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(cpu_shown, Style::default().fg(Color::Cyan)),
    ]);
    let mem_line = Line::from(vec![
        Span::styled(
            " MEM ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{:>6}", format_percent(sys.mem_percent())),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(mem_shown, Style::default().fg(Color::Green)),
    ]);

    let rewind = match &state.store {
        Some(store) => format!("{}/{}", store.len(), store.capacity()),
        None => "off".to_string(),
    };
    let tree_label = if state.tree_mode { "on" } else { "off" };
    let mut info = format!(
        " {} procs · sort {} {} · tree {} · rewind {} · {} refresh",
        state.snapshot.processes.len(),
        state.sort.as_str(),
        state.sort.arrow(),
        tree_label,
        rewind,
        fmt_interval(state.interval)
    );
    if !state.filter.trim().is_empty() {
        info.push_str(&format!(" · /{}", sanitize_terminal(state.filter.trim())));
    }
    if state.no_record {
        info.push_str(" · recording off");
    }
    let info_line = Line::from(Span::styled(info, Style::default().fg(Color::Gray)));

    frame.render_widget(Paragraph::new(vec![cpu_line, mem_line, info_line]), inner);
}

fn draw_body(frame: &mut Frame, state: &TuiState, area: Rect) {
    let (table_area, detail_area) = if area.width >= 118 {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(40), Constraint::Length(44)])
            .split(area);
        (chunks[0], chunks[1])
    } else {
        let detail_height = (area.height / 3).clamp(8, 12);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(5), Constraint::Length(detail_height)])
            .split(area);
        (chunks[0], chunks[1])
    };

    draw_table(frame, state, table_area);
    draw_detail(frame, state, detail_area);
}

fn draw_table(frame: &mut Frame, state: &TuiState, area: Rect) {
    let title = format!(
        " Processes · sort {} {} ",
        state.sort.as_str(),
        state.sort.arrow()
    );
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(Line::from(Span::styled(
            title,
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )));

    if state.rows.is_empty() {
        let message = if state.filter.trim().is_empty() {
            "No processes reported".to_string()
        } else {
            format!(
                "No processes match \"{}\"",
                sanitize_terminal(state.filter.trim())
            )
        };
        let paragraph = Paragraph::new(vec![
            Line::from(""),
            Line::from(""),
            Line::from(Span::styled(message, Style::default().fg(Color::DarkGray))),
        ])
        .alignment(Alignment::Center)
        .block(block)
        .wrap(Wrap { trim: true });
        frame.render_widget(paragraph, area);
        return;
    }

    // When the table shares the row with the detail pane it gets narrow, and
    // tree prefixes eat into the name column. Drop PPID and STATUS there; both
    // remain visible in the detail pane and return in wide/stacked layouts.
    let compact = area.width < 100;
    let arrow = state.sort.arrow();
    let header_cell = |label: &str, key: SortKey, align: Alignment| -> Cell<'static> {
        let text = if state.sort == key {
            format!("{label} {arrow}")
        } else {
            label.to_string()
        };
        cell_text(text, align)
    };
    let mut header_cells = vec![header_cell("PID", SortKey::Pid, Alignment::Right)];
    if !compact {
        header_cells.push(header_cell("PPID", SortKey::Pid, Alignment::Right));
    }
    header_cells.push(header_cell("NAME", SortKey::Name, Alignment::Left));
    header_cells.push(header_cell("CPU%", SortKey::Cpu, Alignment::Right));
    header_cells.push(header_cell("MEM", SortKey::Mem, Alignment::Right));
    header_cells.push(header_cell("USER", SortKey::Mem, Alignment::Left));
    if !compact {
        header_cells.push(header_cell("STATUS", SortKey::Mem, Alignment::Left));
    }
    let header = Row::new(header_cells).style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    );

    let mut table_rows: Vec<Row> = Vec::with_capacity(state.rows.len());
    for flat in &state.rows {
        let Some(node) = state.tree.node(flat.pid) else {
            continue;
        };
        let p = &node.process;
        let name = if state.tree_mode {
            format!("{}{}", flat.prefix, p.name)
        } else {
            p.name.clone()
        };
        let cpu_style = if p.cpu_percent >= 50.0 {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        } else if p.cpu_percent >= 10.0 {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default()
        };
        let mut cells = vec![cell_text(p.pid.to_string(), Alignment::Right)];
        if !compact {
            cells.push(cell_text(
                p.ppid
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                Alignment::Right,
            ));
        }
        let name = sanitize_terminal(&name);
        cells.push(Cell::from(Line::from(name)));
        cells.push(Cell::from(
            Line::from(Span::styled(format_percent(p.cpu_percent), cpu_style))
                .alignment(Alignment::Right),
        ));
        cells.push(cell_text(format_bytes(p.memory_bytes), Alignment::Right));
        cells.push(cell_text(
            sanitize_terminal(p.user.as_deref().unwrap_or("-")),
            Alignment::Left,
        ));
        if !compact {
            cells.push(cell_text(sanitize_terminal(&p.status), Alignment::Left));
        }
        table_rows.push(Row::new(cells));
    }

    let widths: Vec<Constraint> = if compact {
        vec![
            Constraint::Length(7),
            Constraint::Min(16),
            Constraint::Length(7),
            Constraint::Length(10),
            Constraint::Length(10),
        ]
    } else {
        vec![
            Constraint::Length(7),
            Constraint::Length(7),
            Constraint::Min(16),
            Constraint::Length(7),
            Constraint::Length(10),
            Constraint::Length(11),
            Constraint::Length(8),
        ]
    };
    let table = Table::new(table_rows, widths)
        .header(header)
        .block(block)
        .row_highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut table_state = TableState::default();
    table_state.select(Some(state.selected.min(state.rows.len().saturating_sub(1))));
    frame.render_stateful_widget(table, area, &mut table_state);
}

fn draw_detail(frame: &mut Frame, state: &TuiState, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(Line::from(Span::styled(
            " Process ",
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )));
    let inner_w = area.width.saturating_sub(2) as usize;

    let Some(p) = state.selected_process() else {
        let paragraph = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "No process selected",
                Style::default().fg(Color::DarkGray),
            )),
        ])
        .alignment(Alignment::Center)
        .block(block);
        frame.render_widget(paragraph, area);
        return;
    };

    let now = state.snapshot.timestamp;
    let total_mem = state.snapshot.system.mem_total_bytes;
    let mem_pct = if total_mem > 0 {
        (p.memory_bytes as f64 / total_mem as f64 * 100.0) as f32
    } else {
        0.0
    };
    let mut lines: Vec<Line> = vec![
        Line::from(Span::styled(
            truncate_for_pane(&sanitize_terminal(&p.name), inner_w),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        kv(
            "PID",
            format!(
                "{} (parent {})",
                p.pid,
                p.ppid
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".to_string())
            ),
        ),
        kv("Status", sanitize_terminal(&p.status)),
        kv("User", sanitize_terminal(p.user.as_deref().unwrap_or("-"))),
        kv("CPU", format_percent(p.cpu_percent)),
        kv(
            "Memory",
            format!(
                "{} ({:.1}% of RAM)",
                format_bytes(p.memory_bytes),
                mem_pct.clamp(0.0, 100.0)
            ),
        ),
        if p.start_time < EARLIEST_PLAUSIBLE_START_TIME {
            kv("Started", "unknown")
        } else {
            kv(
                "Started",
                format!(
                    "{} ({})",
                    format_datetime_utc(p.start_time),
                    format_duration(now.saturating_sub(p.start_time))
                ),
            )
        },
    ];

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("REWIND · last {} samples", SPARKLINE_SAMPLES),
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )));
    if let Some(series) = state.series.get(&p.pid) {
        let cpu_values = series.cpu.to_vec();
        let cpu_max = cpu_values.iter().copied().fold(100.0_f64, f64::max);
        let cpu_spark = sparkline_scaled(&cpu_values, Some(cpu_max));
        let mem_spark = sparkline_scaled(&series.mem.to_vec(), None);
        let spark_w = inner_w.saturating_sub(5);
        lines.push(Line::from(vec![
            Span::styled("CPU  ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                tail_chars(&cpu_spark, spark_w),
                Style::default().fg(Color::Cyan),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("MEM  ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                tail_chars(&mem_spark, spark_w),
                Style::default().fg(Color::Green),
            ),
        ]));
    } else {
        lines.push(Line::from(Span::styled(
            "collecting…",
            Style::default().fg(Color::DarkGray),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "EXE",
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(sanitize_terminal(
        &p.exe
            .clone()
            .unwrap_or_else(|| "(not available)".to_string()),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "CMD",
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(sanitize_terminal(&if p.cmdline.is_empty() {
        "(not available)".to_string()
    } else {
        p.cmdline_string()
    })));

    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, area);
}

fn truncate_for_pane(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else if max_chars <= 1 {
        "…".chars().take(max_chars).collect()
    } else {
        let mut out: String = text.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

fn draw_footer(frame: &mut Frame, state: &TuiState, area: Rect) {
    let line = match &state.mode {
        Mode::Search => Line::from(vec![
            Span::styled(
                " / ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(sanitize_terminal(&state.filter)),
            Span::styled(
                "█",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "   Enter keep · Esc cancel",
                Style::default().fg(Color::DarkGray),
            ),
        ]),
        _ => {
            let active_status = state
                .status
                .as_ref()
                .filter(|status| status.at.elapsed() < STATUS_TTL);
            if let Some(status) = active_status {
                let color = if status.error {
                    Color::Red
                } else {
                    Color::Green
                };
                Line::from(Span::styled(
                    format!(" {}", sanitize_terminal(&status.text)),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(Span::styled(
                    " ↑↓/PgUp/PgDn select · c/m/p/n sort · t tree · / search · k kill · r refresh · q quit",
                    Style::default().fg(Color::DarkGray),
                ))
            }
        }
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_confirm(frame: &mut Frame, area: Rect, pid: u32, name: &str) {
    let width = area.width.saturating_sub(2).min(66);
    let height = area.height.saturating_sub(2).min(7);
    if width < 10 || height < 3 {
        return;
    }
    let popup_area = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, popup_area);

    let lines = vec![
        Line::from(Span::styled(
            format!(" {}", sanitize_terminal(name)),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled(
                " [y] ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("kill process   "),
            Span::styled(
                "[t] ",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            ),
            Span::raw("kill process tree   "),
            Span::styled(
                "[Esc] ",
                Style::default()
                    .fg(Color::Gray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("cancel"),
        ]),
        Line::from(Span::styled(
            " Killing a process can lose unsaved work.",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    let popup = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Double)
            .border_style(Style::default().fg(Color::Yellow))
            .title(Line::from(Span::styled(
                format!(" Kill PID {pid}? "),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ))),
    );
    frame.render_widget(popup, popup_area);
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Runs the interactive TUI until the user quits. Restores the terminal on
/// normal exit, error, and panic (via ratatui's panic hook).
pub fn run(config: TuiConfig, state_dir: &Path) -> Result<(), String> {
    let mut store = None;
    let mut warning = None;
    if !config.no_record {
        let path = history_path(state_dir);
        match HistoryStore::open(&path, config.keep) {
            Ok(opened) => store = Some(opened),
            Err(err) => warning = Some(format!("history disabled: {err}")),
        }
    }
    let no_record = config.no_record;
    let interval = if config.interval.is_zero() {
        Duration::from_secs(1)
    } else {
        config.interval
    };
    let config = TuiConfig {
        interval,
        no_record,
        ..config
    };

    let mut state = TuiState::new(config, store, warning);

    // Collect the first snapshot before entering the alternate screen so the
    // table appears fully populated.
    let mut collector = Collector::new();
    let initial = collector.snapshot_after_warmup(WARMUP);
    state.apply_snapshot(initial);

    let mut terminal = ratatui::try_init()
        .map_err(|err| format!("failed to initialize terminal for TUI: {err}"))?;

    struct RestoreGuard;
    impl Drop for RestoreGuard {
        fn drop(&mut self) {
            ratatui::restore();
        }
    }
    let _guard = RestoreGuard;

    let mut last_tick = Instant::now();
    loop {
        terminal
            .draw(|frame| draw(frame, &state))
            .map_err(|err| format!("failed to draw TUI: {err}"))?;
        if state.should_quit {
            break;
        }

        let wait = state
            .interval
            .saturating_sub(last_tick.elapsed())
            .min(Duration::from_millis(100));
        if event::poll(wait).map_err(|err| format!("failed to poll terminal events: {err}"))? {
            loop {
                match event::read()
                    .map_err(|err| format!("failed to read terminal event: {err}"))?
                {
                    Event::Key(key) if key.kind != KeyEventKind::Release => state.handle_key(key),
                    _ => {}
                }
                if state.should_quit || !event::poll(Duration::ZERO).unwrap_or(false) {
                    break;
                }
            }
        }
        if state.should_quit {
            break;
        }

        if state.take_refresh_request() || last_tick.elapsed() >= state.interval {
            let snapshot = collector.snapshot();
            state.apply_snapshot(snapshot);
            last_tick = Instant::now();
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SystemMetrics;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    const BASE_TS: u64 = 1_798_209_000; // 2026-12-25 14:30:00 UTC

    fn wave(step: usize, base: f32, amp: f32, phase: f32) -> f32 {
        base + amp * (0.5 + 0.5 * (step as f32 * 0.36 + phase).sin())
    }

    fn fixture_processes(step: usize) -> Vec<ProcessInfo> {
        let started = BASE_TS.saturating_sub(8_000);
        vec![
            ProcessInfo::new(0, None, "System Idle Process")
                .with_cpu(0.0)
                .with_memory(8 * 1024)
                .with_user("SYSTEM")
                .with_status("Idle")
                .with_start_time(BASE_TS.saturating_sub(86_400)),
            ProcessInfo::new(4, None, "System")
                .with_cpu(0.2)
                .with_memory(144 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_400)),
            ProcessInfo::new(300, Some(4), "smss.exe")
                .with_cpu(0.1)
                .with_memory(1_200 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_300)),
            ProcessInfo::new(400, Some(300), "csrss.exe")
                .with_cpu(0.2)
                .with_memory(5_400 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_200)),
            ProcessInfo::new(500, Some(300), "wininit.exe")
                .with_cpu(0.0)
                .with_memory(6_800 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_200)),
            ProcessInfo::new(600, Some(500), "services.exe")
                .with_cpu(0.4)
                .with_memory(12_400 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_100)),
            ProcessInfo::new(800, Some(500), "lsass.exe")
                .with_cpu(0.3)
                .with_memory(18_200 * 1024)
                .with_user("SYSTEM")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(86_100)),
            ProcessInfo::new(1000, Some(500), "explorer.exe")
                .with_cpu(1.4)
                .with_memory(118 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_exe("C:\\Windows\\explorer.exe")
                .with_cmdline(["C:\\Windows\\explorer.exe"])
                .with_start_time(BASE_TS.saturating_sub(8_000)),
            ProcessInfo::new(1100, Some(1000), "WindowsTerminal.exe")
                .with_cpu(2.1)
                .with_memory(146 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_exe("C:\\Program Files\\WindowsApps\\Microsoft.WindowsTerminal\\WindowsTerminal.exe")
                .with_cmdline(["WindowsTerminal.exe"])
                .with_start_time(BASE_TS.saturating_sub(7_600)),
            ProcessInfo::new(1200, Some(1100), "pwsh.exe")
                .with_cpu(1.1)
                .with_memory(82 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(7_500)),
            ProcessInfo::new(1300, Some(1200), "cargo.exe")
                .with_cpu(wave(step, 22.0, 44.0, 0.4))
                .with_memory(238 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_exe("C:\\Users\\alice\\.cargo\\bin\\cargo.exe")
                .with_cmdline(["cargo.exe", "build", "--release"])
                .with_start_time(BASE_TS.saturating_sub(412)),
            ProcessInfo::new(1310, Some(1300), "rustc.exe")
                .with_cpu(wave(step, 26.0, 58.0, 0.1))
                .with_memory(486 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(398)),
            ProcessInfo::new(1400, Some(1000), "chrome.exe")
                .with_cpu(wave(step, 18.0, 30.0, 2.6))
                .with_memory((642.0 + wave(step, 0.0, 80.0, 0.5)) as u64 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_exe("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
                .with_cmdline([
                    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
                    "--profile-directory=Default",
                ])
                .with_start_time(BASE_TS.saturating_sub(5_400)),
            ProcessInfo::new(1401, Some(1400), "chrome.exe")
                .with_cpu(wave(step, 4.0, 9.0, 1.3))
                .with_memory(318 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(5_200)),
            ProcessInfo::new(1402, Some(1400), "chrome.exe")
                .with_cpu(wave(step, 2.0, 6.0, 0.7))
                .with_memory(274 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(5_100)),
            ProcessInfo::new(1500, Some(1000), "Code.exe")
                .with_cpu(wave(step, 5.0, 12.0, 1.9))
                .with_memory(534 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(12_000)),
            ProcessInfo::new(1501, Some(1500), "rust-analyzer.exe")
                .with_cpu(wave(step, 6.0, 24.0, 3.1))
                .with_memory(352 * 1024 * 1024)
                .with_user("alice")
                .with_status("Run")
                .with_start_time(BASE_TS.saturating_sub(11_800)),
            ProcessInfo::new(1600, Some(1000), "Spotify.exe")
                .with_cpu(4.1)
                .with_memory(252 * 1024 * 1024)
                .with_user("alice")
                .with_status("Sleep")
                .with_start_time(BASE_TS.saturating_sub(18_000)),
            ProcessInfo::new(1700, Some(1000), "notepad.exe")
                .with_cpu(0.2)
                .with_memory(19 * 1024 * 1024)
                .with_user("alice")
                .with_status("Sleep")
                .with_start_time(started),
        ]
    }

    fn fixture_snapshot(step: usize) -> Snapshot {
        let processes = fixture_processes(step);
        let total_mem = 32u64 * 1024 * 1024 * 1024;
        let mem_pct = wave(step, 34.0, 38.0, 1.2) as f64;
        let system = SystemMetrics {
            cpu_percent: wave(step, 3.0, 80.0, 0.25),
            mem_used_bytes: (total_mem as f64 * mem_pct / 100.0) as u64,
            mem_total_bytes: total_mem,
            process_count: processes.len(),
            uptime_seconds: 3 * 86_400 + 5 * 3_600 + 17 * 60,
        };
        Snapshot::new(BASE_TS + step as u64, system, processes)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn populated_state(steps: usize) -> TuiState {
        let config = TuiConfig {
            no_record: true,
            ..TuiConfig::default()
        };
        let mut state = TuiState::new(config, None, None);
        for step in 0..steps {
            state.apply_snapshot(fixture_snapshot(step));
        }
        state
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        let mut out = String::new();
        for row in buffer.content().chunks(width) {
            let line: String = row.iter().map(|cell| cell.symbol()).collect();
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    #[test]
    fn snapshot_mode_handles_cycles_and_records_in_selectable_order() {
        let state = populated_state(3);
        assert_eq!(state.rows.len(), 19);
        // Default sort is CPU descending, so the first row is a busy process.
        let first = state.selected_process().unwrap();
        assert!(first.cpu_percent > 10.0);
        assert_eq!(state.cpu_history.len(), 3);
        assert_eq!(state.mem_history.len(), 3);
        // Per-process series were built for every process.
        assert_eq!(state.series.len(), 19);
        assert_eq!(state.series[&1400].cpu.len(), 3);
    }

    #[test]
    fn sorting_keys_and_tree_toggle_work() {
        let mut state = populated_state(2);
        state.handle_key(key(KeyCode::Char('p')));
        assert_eq!(state.sort, SortKey::Pid);
        assert_eq!(state.rows[0].pid, 0);
        state.handle_key(key(KeyCode::Char('n')));
        assert_eq!(state.sort, SortKey::Name);
        assert_eq!(
            state.tree.node(state.rows[0].pid).unwrap().process.name,
            "cargo.exe"
        );
        state.handle_key(key(KeyCode::Char('m')));
        assert_eq!(state.sort, SortKey::Mem);
        assert_eq!(state.rows[0].pid, 1400); // 642 MiB, the largest fixture process
        state.handle_key(key(KeyCode::Char('c')));
        assert_eq!(state.sort, SortKey::Cpu);

        let flat_len = state.rows.len();
        let selected = state.selected_pid;
        state.handle_key(key(KeyCode::Char('t')));
        assert!(state.tree_mode);
        assert_eq!(state.rows.len(), flat_len);
        assert_eq!(state.selected_pid, selected, "selection survives toggle");
        // Tree rows carry box-drawing prefixes for non-roots.
        assert!(state
            .rows
            .iter()
            .any(|r| r.prefix.starts_with("├─ ") || r.prefix.starts_with("└─ ")));
        state.handle_key(key(KeyCode::Char('t')));
        assert!(!state.tree_mode);
        assert!(state.rows.iter().all(|r| r.prefix.is_empty()));
    }

    #[test]
    fn navigation_clamps_and_keeps_selected_pid_in_sync() {
        let mut state = populated_state(2);
        state.handle_key(key(KeyCode::Home));
        assert_eq!(state.selected, 0);
        state.handle_key(key(KeyCode::Up));
        assert_eq!(state.selected, 0);
        state.handle_key(key(KeyCode::Down));
        assert_eq!(state.selected, 1);
        assert_eq!(state.selected_pid, Some(state.rows[1].pid));
        state.handle_key(key(KeyCode::End));
        assert_eq!(state.selected, state.rows.len() - 1);
        state.handle_key(key(KeyCode::Down));
        assert_eq!(state.selected, state.rows.len() - 1);
        state.handle_key(key(KeyCode::PageUp));
        assert_eq!(state.selected, state.rows.len() - 1 - 10);
    }

    #[test]
    fn search_filters_live_and_escape_restores_previous_filter() {
        let mut state = populated_state(2);
        state.handle_key(key(KeyCode::Char('/')));
        assert_eq!(state.mode, Mode::Search);
        for c in "rust".chars() {
            state.handle_key(key(KeyCode::Char(c)));
        }
        let pids: Vec<u32> = state.rows.iter().map(|r| r.pid).collect();
        // rustc.exe (1310) and rust-analyzer.exe (1501); ancestors only appear in tree mode.
        // Default sort is CPU descending, so rustc.exe comes first.
        assert_eq!(pids, vec![1310, 1501]);
        state.handle_key(key(KeyCode::Enter));
        assert_eq!(state.mode, Mode::Normal);
        assert_eq!(state.filter, "rust");

        state.handle_key(key(KeyCode::Char('/')));
        for c in "zz".chars() {
            state.handle_key(key(KeyCode::Char(c)));
        }
        assert!(state.rows.is_empty());
        state.handle_key(key(KeyCode::Esc));
        assert_eq!(state.filter, "rust");
        assert_eq!(state.rows.len(), 2);
        state.handle_key(key(KeyCode::Esc));
        assert!(state.filter.is_empty());
        assert_eq!(state.rows.len(), 19);
    }

    #[test]
    fn tree_search_keeps_ancestors() {
        let mut state = populated_state(2);
        state.handle_key(key(KeyCode::Char('t')));
        state.handle_key(key(KeyCode::Char('/')));
        for c in "rustc".chars() {
            state.handle_key(key(KeyCode::Char(c)));
        }
        state.handle_key(key(KeyCode::Enter));
        let pids: Vec<u32> = state.rows.iter().map(|r| r.pid).collect();
        // rustc.exe -> cargo.exe -> pwsh.exe -> WindowsTerminal.exe -> explorer.exe
        for expected in [1310, 1300, 1200, 1100, 1000] {
            assert!(
                pids.contains(&expected),
                "expected ancestor {expected} in {pids:?}"
            );
        }
        assert!(!pids.contains(&1400));
    }

    #[test]
    fn critical_pid_kill_is_refused_before_confirmation() {
        let mut state = populated_state(2);
        state.sort = SortKey::Pid;
        state.selected_pid = Some(4);
        state.recompute_rows();
        state.handle_key(key(KeyCode::Char('k')));
        assert_eq!(
            state.mode,
            Mode::Normal,
            "critical process must not open confirm dialog"
        );
        let status = state.status.as_ref().expect("refusal status");
        assert!(status.error);
        assert!(status.text.contains("PID 4"));
        assert!(state.selected_pid == Some(4));
    }

    #[test]
    fn non_critical_kill_opens_confirm_and_can_be_cancelled() {
        let mut state = populated_state(2);
        state.selected_pid = Some(1700); // notepad.exe
        state.recompute_rows();
        state.handle_key(key(KeyCode::Char('k')));
        match &state.mode {
            Mode::ConfirmKill { pid, name } => {
                assert_eq!(*pid, 1700);
                assert_eq!(name, "notepad.exe");
            }
            other => panic!("expected confirm mode, got {other:?}"),
        }
        state.handle_key(key(KeyCode::Esc));
        assert_eq!(state.mode, Mode::Normal);
        let status = state.status.as_ref().unwrap();
        assert!(status.text.contains("cancelled"));
    }

    #[test]
    fn text_snapshot_renders_all_panes() {
        // Use a real persisted store in a throwaway temp directory so the
        // capture shows the "rewind N/capacity" header state.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "winpulse-tui-snapshot-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = HistoryStore::open_in(&dir, 720).unwrap();
        let mut state = TuiState::new(
            TuiConfig {
                keep: 720,
                ..TuiConfig::default()
            },
            Some(store),
            None,
        );
        for step in 0..60 {
            state.apply_snapshot(fixture_snapshot(step));
        }
        state.tree_mode = true;
        state.selected_pid = Some(1400);
        state.recompute_rows();

        let backend = TestBackend::new(118, 38);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let text = buffer_text(&terminal);
        let _ = std::fs::remove_dir_all(&dir);

        if let Some(target) = std::env::var_os("WINPULSE_DUMP_TUI") {
            println!("\n{text}");
            // Set WINPULSE_DUMP_TUI=<file> (not just "1") to save a clean UTF-8 capture.
            if target != "1" && !target.is_empty() {
                let _ = std::fs::write(&target, &text);
            }
        }

        for needle in [
            "WinPulse",
            "CPU",
            "MEM",
            "Processes",
            "chrome.exe",
            "Process",
            "REWIND",
            "PID",
            "CPU%",
            "q quit",
        ] {
            assert!(
                text.contains(needle),
                "missing {needle:?} in rendered TUI:\n{text}"
            );
        }
        assert!(text.contains('▁') || text.contains('▂') || text.contains('▄'));
        assert!(text.contains("Files\\Google\\Chrome\\Application\\chrome.exe"));
        assert!(text.contains("--profile-directory=Default"));
    }

    #[test]
    fn confirm_popup_renders_when_in_confirm_mode() {
        let mut state = populated_state(5);
        state.selected_pid = Some(1700);
        state.recompute_rows();
        state.handle_key(key(KeyCode::Char('k')));
        let backend = TestBackend::new(110, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Kill PID 1700?"));
        assert!(text.contains("[y]"));
        assert!(text.contains("[t]"));
        assert!(text.contains("notepad.exe"));
    }

    #[test]
    fn control_characters_in_filter_are_escaped_in_tui() {
        let esc = char::from(27);
        let raw = format!("{esc}[31mPWNED{esc}[0m");
        let escaped = r"\u{1b}[31mPWNED\u{1b}[0m";
        let mut state = TuiState::new(
            TuiConfig {
                filter: raw,
                no_record: true,
                ..TuiConfig::default()
            },
            None,
            None,
        );
        for step in 0..2 {
            state.apply_snapshot(fixture_snapshot(step));
        }
        assert!(
            state.rows.is_empty(),
            "ESC filter should match no fixture process"
        );

        let backend = TestBackend::new(118, 38);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let text = buffer_text(&terminal);
        assert!(
            !text.contains(esc),
            "raw ESC reached the TUI buffer:\n{text}"
        );
        assert!(
            text.contains(escaped),
            "escaped filter missing from TUI header/empty state:\n{text}"
        );

        // The search-mode footer echoes the active filter as well.
        state.mode = Mode::Search;
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let text = buffer_text(&terminal);
        assert!(
            !text.contains(esc),
            "raw ESC reached the TUI footer:\n{text}"
        );
        assert!(text.contains(escaped));
    }
}
