//! Non-TUI command implementations and dispatch.

use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use crossterm::cursor::MoveTo;
use crossterm::execute;
use crossterm::terminal::{Clear, ClearType};

use crate::aggregate::{all_subtree_totals, SubtreeTotals};
use crate::cli::{
    Command, HistoryArgs, KillArgs, ListArgs, SummaryArgs, TopArgs, TreeArgs, TuiArgs, WatchArgs,
};
use crate::collector::{kill_many, unix_now, Collector};
use crate::filter::sorted_filtered_for_display;
use crate::format::{format_datetime_utc, parse_duration, plural_count, sanitize_terminal};
use crate::history::{process_history, resolve_tracked_pids, HistorySample};
use crate::json::{
    process_history_to_json, process_to_json, round2, sample_to_json, summary_to_json,
    system_history_to_json, system_to_json, JsonValue,
};
use crate::model::{ProcessInfo, Snapshot};
use crate::render;
use crate::safety::guard_target;
use crate::sort::SortKey;
use crate::store::{history_path, load_history, HistoryStore};
use crate::summary::summarize;
use crate::tree::{FlatNode, ProcessTree};

/// Warm-up used before one-shot CPU readings. sysinfo needs ~200 ms between
/// refreshes to produce a meaningful CPU delta.
const WARMUP: Duration = Duration::from_millis(200);

fn warm_snapshot() -> Snapshot {
    let mut collector = Collector::new();
    collector.snapshot_after_warmup(WARMUP)
}

fn emit_doc(text: &str) -> Result<(), String> {
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(text.as_bytes())
        .and_then(|_| lock.write_all(b"\n"))
        .and_then(|_| lock.flush())
        .map_err(|err| format!("failed to write output: {err}"))
}

fn filter_json(filter: &str) -> JsonValue {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        JsonValue::Null
    } else {
        JsonValue::from(trimmed)
    }
}

fn rows_for<'a>(
    snapshot: &'a Snapshot,
    sort: SortKey,
    filter: &str,
    limit: usize,
) -> (Vec<&'a ProcessInfo>, usize) {
    let all = sorted_filtered_for_display(&snapshot.processes, filter, sort, std::process::id());
    let matched = all.len();
    let rows = if limit == 0 {
        all
    } else {
        all.into_iter().take(limit).collect()
    };
    (rows, matched)
}

fn fail_message(json: bool, message: &str, extra: Vec<(&str, JsonValue)>) -> ExitCode {
    if json {
        let mut entries = vec![("error", JsonValue::from(message))];
        entries.extend(extra);
        let _ = emit_doc(&JsonValue::object(entries).to_json());
    } else {
        eprintln!("winpulse: {}", sanitize_terminal(message));
    }
    ExitCode::from(1)
}

/// Path string that is safe to embed in human-readable terminal output.
fn display_path(path: &Path) -> String {
    sanitize_terminal(&path.display().to_string())
}

fn default_tui_args() -> TuiArgs {
    TuiArgs {
        interval: 1.0,
        sort: crate::cli::SortArg::Cpu,
        filter: String::new(),
        keep: 720,
        no_record: false,
    }
}

/// Runs the selected command (or the TUI when none was given).
pub fn dispatch(command: Option<Command>, state_dir: &Path) -> Result<ExitCode, String> {
    match command.unwrap_or_else(|| Command::Tui(default_tui_args())) {
        Command::Tui(args) => run_tui(args, state_dir),
        Command::List(args) => run_list(args),
        Command::Tree(args) => run_tree(args),
        Command::Kill(args) => run_kill(args),
        Command::Watch(args) => run_watch(args, state_dir),
        Command::History(args) => run_history(args, state_dir),
        Command::Summary(args) => run_summary(args, state_dir),
        Command::Top(args) => run_top(args, state_dir),
    }
}

fn run_tui(args: TuiArgs, state_dir: &Path) -> Result<ExitCode, String> {
    let config = crate::tui::TuiConfig {
        sort: args.sort.into(),
        filter: args.filter,
        interval: Duration::from_secs_f64(args.interval),
        keep: args.keep as usize,
        no_record: args.no_record,
    };
    crate::tui::run(config, state_dir)?;
    Ok(ExitCode::SUCCESS)
}

fn run_list(args: ListArgs) -> Result<ExitCode, String> {
    let snapshot = warm_snapshot();
    let sort: SortKey = args.sort.into();
    let (rows, matched) = rows_for(&snapshot, sort, &args.filter, args.limit);

    if args.json {
        let doc = JsonValue::object(vec![
            ("ts", JsonValue::from(snapshot.timestamp)),
            ("sort", JsonValue::from(sort.as_str())),
            ("filter", filter_json(&args.filter)),
            ("limit", JsonValue::from(args.limit)),
            ("total_processes", JsonValue::from(snapshot.processes.len())),
            ("matched", JsonValue::from(matched)),
            ("count", JsonValue::from(rows.len())),
            ("system", system_to_json(&snapshot.system)),
            (
                "processes",
                JsonValue::Array(rows.iter().map(|p| process_to_json(p)).collect()),
            ),
        ]);
        emit_doc(&doc.to_json())?;
        return Ok(ExitCode::SUCCESS);
    }

    let safe_filter = sanitize_terminal(args.filter.trim());
    let mut header = format!(
        "winpulse · {} processes · sort {} {} · showing {} of {}",
        snapshot.processes.len(),
        sort.as_str(),
        sort.arrow(),
        rows.len(),
        matched
    );
    if !safe_filter.is_empty() {
        header.push_str(&format!(" · filter \"{safe_filter}\""));
    }
    let mut out = String::new();
    out.push_str(&header);
    out.push('\n');
    out.push_str(&render::system_status_line(&snapshot.system, "", ""));
    out.push_str("\n\n");
    if rows.is_empty() {
        out.push_str(&format!("No processes matched \"{safe_filter}\".\n"));
    } else {
        out.push_str(&render::process_table(&rows, snapshot.timestamp));
        out.push('\n');
    }
    emit_doc(&out)?;
    Ok(ExitCode::SUCCESS)
}

fn tree_node_json(
    tree: &ProcessTree,
    totals: &HashMap<u32, SubtreeTotals>,
    visible: &HashSet<u32>,
    pid: u32,
    sort: SortKey,
) -> Option<JsonValue> {
    let node = tree.node(pid)?;
    let mut fields = match process_to_json(&node.process) {
        JsonValue::Object(entries) => entries,
        _ => Vec::new(),
    };
    let total = totals.get(&pid).copied().unwrap_or_default();
    fields.push((
        "subtree_cpu_percent".to_string(),
        JsonValue::Float(round2(total.cpu_percent)),
    ));
    fields.push((
        "subtree_memory_bytes".to_string(),
        JsonValue::from(total.memory_bytes),
    ));
    fields.push((
        "subtree_process_count".to_string(),
        JsonValue::from(total.process_count),
    ));
    let children: Vec<JsonValue> = tree
        .sorted_children(pid, sort)
        .into_iter()
        .filter(|child| visible.contains(child))
        .filter_map(|child| tree_node_json(tree, totals, visible, child, sort))
        .collect();
    fields.push(("children".to_string(), JsonValue::Array(children)));
    Some(JsonValue::Object(fields))
}

fn run_tree(args: TreeArgs) -> Result<ExitCode, String> {
    let snapshot = warm_snapshot();
    let sort: SortKey = args.sort.into();
    let tree = ProcessTree::build(&snapshot.processes);
    let rows: Vec<FlatNode> =
        tree.flatten_filtered_for_display(sort, &args.filter, std::process::id());

    if args.json {
        let totals = all_subtree_totals(&tree);
        let visible: HashSet<u32> = rows.iter().map(|r| r.pid).collect();
        let roots: Vec<JsonValue> = tree
            .sorted_roots(sort)
            .into_iter()
            .filter(|pid| visible.contains(pid))
            .filter_map(|pid| tree_node_json(&tree, &totals, &visible, pid, sort))
            .collect();
        let doc = JsonValue::object(vec![
            ("ts", JsonValue::from(snapshot.timestamp)),
            ("sort", JsonValue::from(sort.as_str())),
            ("filter", filter_json(&args.filter)),
            ("total_processes", JsonValue::from(snapshot.processes.len())),
            ("count", JsonValue::from(rows.len())),
            ("system", system_to_json(&snapshot.system)),
            ("roots", JsonValue::Array(roots)),
        ]);
        emit_doc(&doc.to_json())?;
        return Ok(ExitCode::SUCCESS);
    }

    let safe_filter = sanitize_terminal(args.filter.trim());
    let mut header = format!(
        "winpulse tree · {} processes · showing {} · sort {} {}",
        snapshot.processes.len(),
        rows.len(),
        sort.as_str(),
        sort.arrow()
    );
    if !safe_filter.is_empty() {
        header.push_str(&format!(" · filter \"{safe_filter}\""));
    }
    let mut out = String::new();
    out.push_str(&header);
    out.push_str("\n\n");
    if rows.is_empty() {
        out.push_str(&format!("No processes matched \"{safe_filter}\".\n"));
    } else {
        out.push_str(&render::tree_table(&tree, &rows));
        out.push('\n');
    }
    emit_doc(&out)?;
    Ok(ExitCode::SUCCESS)
}

fn run_kill(args: KillArgs) -> Result<ExitCode, String> {
    let snapshot = warm_snapshot();
    let tree = ProcessTree::build(&snapshot.processes);
    let self_pid = std::process::id();

    if tree.node(args.pid).is_none() {
        let message = format!("process {} not found", args.pid);
        return Ok(fail_message(
            args.json,
            &message,
            vec![
                ("ok", JsonValue::from(false)),
                ("requested_pid", JsonValue::from(args.pid)),
                ("tree", JsonValue::from(args.tree)),
                ("force", JsonValue::from(args.force)),
                ("refused", JsonValue::from(false)),
                ("results", JsonValue::Array(Vec::new())),
            ],
        ));
    }
    let targets: Vec<u32> = if args.tree {
        tree.kill_order(args.pid).unwrap_or_else(|| vec![args.pid])
    } else {
        vec![args.pid]
    };

    // Guard every target before terminating anything, so a refused subtree
    // (for example one that contains winpulse itself) is left untouched.
    if !args.force {
        for &pid in &targets {
            let name = tree
                .node(pid)
                .map(|n| n.process.name.as_str())
                .unwrap_or("unknown");
            if let Err(reason) = guard_target(pid, name, Some(self_pid), false) {
                return Ok(fail_message(
                    args.json,
                    &reason,
                    vec![
                        ("ok", JsonValue::from(false)),
                        ("requested_pid", JsonValue::from(args.pid)),
                        ("tree", JsonValue::from(args.tree)),
                        ("force", JsonValue::from(false)),
                        ("refused", JsonValue::from(true)),
                        ("results", JsonValue::Array(Vec::new())),
                    ],
                ));
            }
        }
    }

    let raw_results = kill_many(&targets);
    let mut results_json = Vec::with_capacity(raw_results.len());
    let mut human_lines = Vec::with_capacity(raw_results.len());
    let mut ok_count = 0usize;
    for (pid, result) in &raw_results {
        let name = tree
            .node(*pid)
            .map(|n| n.process.name.clone())
            .unwrap_or_else(|| "unknown".to_string());
        match result {
            Ok(()) => {
                ok_count += 1;
                human_lines.push(format!("killed PID {pid} ({})", sanitize_terminal(&name)));
                results_json.push(JsonValue::object(vec![
                    ("pid", JsonValue::from(*pid)),
                    ("name", JsonValue::from(name)),
                    ("ok", JsonValue::from(true)),
                    ("error", JsonValue::Null),
                ]));
            }
            Err(err) => {
                human_lines.push(format!(
                    "could not kill PID {pid} ({}): {}",
                    sanitize_terminal(&name),
                    sanitize_terminal(err)
                ));
                results_json.push(JsonValue::object(vec![
                    ("pid", JsonValue::from(*pid)),
                    ("name", JsonValue::from(name)),
                    ("ok", JsonValue::from(false)),
                    ("error", JsonValue::from(err.clone())),
                ]));
            }
        }
    }
    let all_ok = ok_count == raw_results.len();

    if args.json {
        let doc = JsonValue::object(vec![
            ("ok", JsonValue::from(all_ok)),
            ("requested_pid", JsonValue::from(args.pid)),
            ("tree", JsonValue::from(args.tree)),
            ("force", JsonValue::from(args.force)),
            ("refused", JsonValue::from(false)),
            ("killed", JsonValue::from(ok_count)),
            ("total", JsonValue::from(raw_results.len())),
            ("results", JsonValue::Array(results_json)),
        ]);
        emit_doc(&doc.to_json())?;
    } else {
        let mut out = human_lines.join("\n");
        out.push_str(&format!(
            "\nkilled {ok_count} of {} process(es)\n",
            raw_results.len()
        ));
        emit_doc(&out)?;
    }

    Ok(if all_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn record_top_sample(
    snapshot: &Snapshot,
    state_dir: &Path,
    keep: usize,
) -> (Option<String>, Option<String>) {
    let tracked = resolve_tracked_pids(&snapshot.processes, &[]);
    let sample = HistorySample::from_snapshot(snapshot, &tracked);
    match HistoryStore::open_in(state_dir, keep).and_then(|mut store| store.record(sample)) {
        Ok(()) => (Some(history_path(state_dir).display().to_string()), None),
        Err(err) => (
            None,
            Some(format!(
                "could not record history sample in {}: {err}",
                state_dir.display()
            )),
        ),
    }
}

fn run_top(args: TopArgs, state_dir: &Path) -> Result<ExitCode, String> {
    let snapshot = warm_snapshot();
    let sort: SortKey = args.sort.into();
    let (rows, matched) = rows_for(&snapshot, sort, &args.filter, args.limit);

    let (recorded_path, warning) = if args.no_record {
        (None, None)
    } else {
        record_top_sample(&snapshot, state_dir, args.keep as usize)
    };
    if let Some(warning) = &warning {
        eprintln!("winpulse: warning: {}", sanitize_terminal(warning));
    }

    if args.json {
        let doc = JsonValue::object(vec![
            ("ts", JsonValue::from(snapshot.timestamp)),
            ("sort", JsonValue::from(sort.as_str())),
            ("filter", filter_json(&args.filter)),
            ("limit", JsonValue::from(args.limit)),
            ("total_processes", JsonValue::from(snapshot.processes.len())),
            ("matched", JsonValue::from(matched)),
            ("count", JsonValue::from(rows.len())),
            ("recorded", JsonValue::from(recorded_path.is_some())),
            (
                "history_path",
                recorded_path
                    .as_deref()
                    .map(JsonValue::from)
                    .unwrap_or(JsonValue::Null),
            ),
            ("system", system_to_json(&snapshot.system)),
            (
                "processes",
                JsonValue::Array(rows.iter().map(|p| process_to_json(p)).collect()),
            ),
        ]);
        emit_doc(&doc.to_json())?;
        return Ok(ExitCode::SUCCESS);
    }

    let safe_filter = sanitize_terminal(args.filter.trim());
    let mut header = format!(
        "winpulse top · {} processes · sort {} {} · showing {} of {}",
        snapshot.processes.len(),
        sort.as_str(),
        sort.arrow(),
        rows.len(),
        matched
    );
    if !safe_filter.is_empty() {
        header.push_str(&format!(" · filter \"{safe_filter}\""));
    }
    let mut out = String::new();
    out.push_str(&header);
    out.push('\n');
    out.push_str(&render::system_status_line(&snapshot.system, "", ""));
    out.push_str("\n\n");
    if rows.is_empty() {
        out.push_str(&format!("No processes matched \"{safe_filter}\".\n"));
    } else {
        out.push_str(&render::process_table(&rows, snapshot.timestamp));
        out.push('\n');
    }
    out.push('\n');
    match (&recorded_path, &warning) {
        (Some(path), _) => out.push_str(&format!(
            "Recorded 1 rewind sample → {}\n",
            sanitize_terminal(path)
        )),
        (None, Some(_)) => out.push_str("History sample was not recorded (see warning above).\n"),
        (None, None) => out.push_str("Rewind sample not recorded (--no-record).\n"),
    }
    emit_doc(&out)?;
    Ok(ExitCode::SUCCESS)
}

fn run_watch(args: WatchArgs, state_dir: &Path) -> Result<ExitCode, String> {
    let path = history_path(state_dir);
    let keep = args.keep as usize;
    let mut store = match HistoryStore::open(&path, keep) {
        Ok(store) => store,
        Err(err) => {
            let message = format!("failed to open {}: {err}", path.display());
            return Ok(fail_message(
                args.json,
                &message,
                vec![("samples", JsonValue::Array(Vec::new()))],
            ));
        }
    };

    let interval = Duration::from_secs_f64(args.interval);
    let sort: SortKey = args.sort.into();
    let safe_filter = sanitize_terminal(args.filter.trim());
    let display_history_path = display_path(&path);
    let mut collector = Collector::new();
    let mut first_tick = true;
    let stdout_is_tty = io::stdout().is_terminal();

    loop {
        let snapshot = if first_tick {
            first_tick = false;
            collector.snapshot_after_warmup(WARMUP)
        } else {
            collector.snapshot()
        };

        let tracked = resolve_tracked_pids(&snapshot.processes, &args.pids);
        let sample = HistorySample::from_snapshot(&snapshot, &tracked);
        if let Err(err) = store.record(sample.clone()) {
            let message = format!("failed to write {}: {err}", path.display());
            return Ok(fail_message(
                args.json,
                &message,
                vec![("samples", JsonValue::Array(Vec::new()))],
            ));
        }

        if args.json {
            emit_doc(&sample_to_json(&sample).to_json())?;
        } else {
            let recent = store.last_n(crate::history::SPARKLINE_SAMPLES);
            let (cpu_spark, mem_spark) = render::system_sparklines(&recent);
            let (rows, matched) = rows_for(&snapshot, sort, &args.filter, args.limit);

            if !args.once && stdout_is_tty {
                let mut stdout = io::stdout();
                let _ = execute!(stdout, Clear(ClearType::All), MoveTo(0, 0));
                let _ = stdout.flush();
            } else if !args.once {
                // Piped output: separate frames with a blank line instead of ANSI clears.
                emit_doc("")?;
            }

            let mut out = String::new();
            out.push_str(&format!(
                "winpulse watch · every {}s · {} in ring (capacity {}) · history: {}\n",
                args.interval,
                plural_count(store.len(), "sample"),
                keep,
                display_history_path
            ));
            out.push_str(&render::system_status_line(
                &snapshot.system,
                &cpu_spark,
                &mem_spark,
            ));
            out.push_str("\n\n");
            if rows.is_empty() {
                out.push_str(&format!("No processes matched \"{safe_filter}\".\n"));
            } else {
                let _ = matched;
                out.push_str(&render::process_table(&rows, snapshot.timestamp));
                out.push('\n');
            }
            out.push('\n');
            if args.once {
                out.push_str(&format!(
                    "Recorded 1 sample · ring holds {} · history: {}\n",
                    plural_count(store.len(), "sample"),
                    display_history_path
                ));
            } else {
                out.push_str("Ctrl+C to stop\n");
            }
            emit_doc(&out)?;
        }

        if args.once {
            break;
        }
        std::thread::sleep(interval);
    }

    Ok(ExitCode::SUCCESS)
}

fn load_for_rewind(args_json: bool, path: &Path) -> Result<Vec<HistorySample>, ExitCode> {
    match load_history(path) {
        Ok(samples) => Ok(samples),
        Err(err) => Err(fail_message(
            args_json,
            &format!("failed to read {}: {err}", path.display()),
            vec![("samples", JsonValue::Array(Vec::new()))],
        )),
    }
}

fn no_history_message(path: &Path) -> String {
    format!(
        "no history recorded yet in {} — run `winpulse watch` (or `winpulse watch --once`) first",
        path.display()
    )
}

fn run_history(args: HistoryArgs, state_dir: &Path) -> Result<ExitCode, String> {
    let path = history_path(state_dir);
    let samples = match load_for_rewind(args.json, &path) {
        Ok(samples) => samples,
        Err(code) => return Ok(code),
    };
    if samples.is_empty() {
        return Ok(fail_message(
            args.json,
            &no_history_message(&path),
            vec![("samples", JsonValue::Array(Vec::new()))],
        ));
    }

    let last = args.last as usize;
    let start = samples.len().saturating_sub(last);
    let recent = &samples[start..];

    if let Some(pid) = args.pid {
        let points = process_history(recent, pid);
        if points.is_empty() {
            let mut pids: Vec<u32> = recent
                .iter()
                .flat_map(|s| s.tracked.iter().map(|t| t.pid))
                .collect();
            pids.sort_unstable();
            pids.dedup();
            let tracked = if pids.is_empty() {
                "no PIDs were tracked".to_string()
            } else {
                let shown: Vec<String> = pids.iter().take(12).map(|p| p.to_string()).collect();
                let suffix = if pids.len() > shown.len() {
                    ", …"
                } else {
                    ""
                };
                format!("tracked PIDs: {}{}", shown.join(", "), suffix)
            };
            let message = format!(
                "PID {pid} was not tracked in the last {} sample(s) ({}); run `winpulse watch --pid {pid}` or select it in the TUI",
                recent.len(),
                tracked
            );
            return Ok(fail_message(
                args.json,
                &message,
                vec![
                    ("samples", JsonValue::Array(Vec::new())),
                    ("pid", JsonValue::from(pid)),
                ],
            ));
        }
        if args.json {
            emit_doc(&process_history_to_json(pid, &points).to_json())?;
        } else {
            emit_doc(&render::history_process(pid, &points, &path))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    if args.json {
        emit_doc(&system_history_to_json(recent).to_json())?;
    } else {
        emit_doc(&render::history_system(recent, &path))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn run_summary(args: SummaryArgs, state_dir: &Path) -> Result<ExitCode, String> {
    let path = history_path(state_dir);
    let samples = match load_for_rewind(args.json, &path) {
        Ok(samples) => samples,
        Err(code) => return Ok(code),
    };
    let window = parse_duration(&args.since)?;
    if samples.is_empty() {
        return Ok(fail_message(
            args.json,
            &no_history_message(&path),
            vec![
                ("samples", JsonValue::Array(Vec::new())),
                ("window_seconds", JsonValue::from(window)),
            ],
        ));
    }

    let now = unix_now();
    let Some(summary) = summarize(&samples, window, now, args.top) else {
        let latest = samples.iter().map(|s| s.timestamp).max().unwrap_or(0);
        let age = now.saturating_sub(latest);
        let message = format!(
            "no samples in the last {}s: history has {} sample(s), latest is {}s old ({}); run `winpulse watch` or use a larger --since",
            window,
            samples.len(),
            age,
            format_datetime_utc(latest)
        );
        return Ok(fail_message(
            args.json,
            &message,
            vec![
                ("samples", JsonValue::Array(Vec::new())),
                ("window_seconds", JsonValue::from(window)),
            ],
        ));
    };

    if args.json {
        emit_doc(&summary_to_json(&summary).to_json())?;
    } else {
        emit_doc(&render::summary(&summary, Some(&path)))?;
    }
    Ok(ExitCode::SUCCESS)
}
