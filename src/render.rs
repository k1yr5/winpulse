//! Human-readable rendering for non-TUI commands.

use std::path::Path;

use crate::format::{
    format_age, format_bytes, format_clock_utc, format_datetime_utc, format_duration,
    format_percent, plural_count, sanitize_terminal, truncate_chars,
};
use crate::history::{process_stats, HistorySample, ProcessSample};
use crate::model::{ProcessInfo, SystemMetrics};
use crate::sparkline::sparkline_scaled;
use crate::summary::Summary;
use crate::tree::{FlatNode, ProcessTree};

fn clean_cpu_f64(value: f32) -> f64 {
    if value.is_finite() && value > 0.0 {
        value as f64
    } else {
        0.0
    }
}

fn fmt_pct_f64(value: f64) -> String {
    let clean = if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    };
    format!("{clean:.1}%")
}

/// Renders a plain-text table.
///
/// * `max_widths[i] == 0` means column `i` is unlimited; otherwise cells are
///   truncated with `…` to that many characters.
/// * Column widths are the max of the header and all rendered cells.
/// * Trailing whitespace is removed from every line.
/// * Every cell passes through [`sanitize_terminal`], so process names,
///   user names, or history data containing ESC/newline/control characters can
///   never inject terminal sequences or forge extra lines.
pub fn format_table(
    headers: &[&str],
    rows: &[Vec<String>],
    right_align: &[bool],
    max_widths: &[usize],
) -> String {
    let cols = headers.len();
    if cols == 0 {
        return String::new();
    }
    let mut cells: Vec<Vec<String>> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut rendered = Vec::with_capacity(cols);
        for col in 0..cols {
            let raw = sanitize_terminal(row.get(col).map(String::as_str).unwrap_or(""));
            let limit = max_widths.get(col).copied().unwrap_or(0);
            rendered.push(if limit > 0 {
                truncate_chars(&raw, limit)
            } else {
                raw
            });
        }
        cells.push(rendered);
    }

    let mut widths = vec![0usize; cols];
    for (i, header) in headers.iter().enumerate() {
        widths[i] = header.chars().count();
    }
    for row in &cells {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    let is_right = |col: usize| right_align.get(col).copied().unwrap_or(false);

    let mut lines = Vec::with_capacity(rows.len() + 1);
    let header_line: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, header)| {
            if is_right(i) {
                format!("{header:>width$}", width = widths[i])
            } else {
                format!("{header:<width$}", width = widths[i])
            }
        })
        .collect();
    lines.push(header_line.join("  ").trim_end().to_string());

    for row in &cells {
        let line: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                if is_right(i) {
                    format!("{cell:>width$}", width = widths[i])
                } else {
                    format!("{cell:<width$}", width = widths[i])
                }
            })
            .collect();
        lines.push(line.join("  ").trim_end().to_string());
    }
    lines.join("\n")
}

/// Standard process table used by `list`, `top` and `watch`.
pub fn process_table(processes: &[&ProcessInfo], now: u64) -> String {
    let headers = [
        "PID", "PPID", "NAME", "CPU%", "MEM", "USER", "STATUS", "AGE",
    ];
    let right = [true, true, false, true, true, false, false, true];
    let widths = [7, 7, 28, 7, 11, 14, 10, 10];
    let rows: Vec<Vec<String>> = processes
        .iter()
        .map(|p| {
            vec![
                p.pid.to_string(),
                p.ppid
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                p.name.clone(),
                format_percent(p.cpu_percent),
                format_bytes(p.memory_bytes),
                p.user.clone().unwrap_or_else(|| "-".to_string()),
                p.status.clone(),
                format_age(now, p.start_time),
            ]
        })
        .collect();
    format_table(&headers, &rows, &right, &widths)
}

/// Tree table used by `winpulse tree`.
pub fn tree_table(tree: &ProcessTree, rows: &[FlatNode]) -> String {
    let headers = ["PROCESS", "CPU%", "MEM", "STATUS"];
    let right = [false, true, true, false];
    let widths = [52, 7, 11, 10];
    let rendered: Vec<Vec<String>> = rows
        .iter()
        .filter_map(|row| {
            let process = &tree.node(row.pid)?.process;
            let label = format!("{}{} ({})", row.prefix, process.name, process.pid);
            Some(vec![
                label,
                format_percent(process.cpu_percent),
                format_bytes(process.memory_bytes),
                process.status.clone(),
            ])
        })
        .collect();
    format_table(&headers, &rendered, &right, &widths)
}

/// One-line system status used in `watch`, `top`, and `list` headers.
pub fn system_status_line(system: &SystemMetrics, spark_cpu: &str, spark_mem: &str) -> String {
    let mut out = format!("CPU {}", format_percent(system.cpu_percent));
    if !spark_cpu.is_empty() {
        out.push(' ');
        out.push_str(spark_cpu);
    }
    out.push_str(&format!(
        "   MEM {} {} / {}",
        format_percent(system.mem_percent()),
        format_bytes(system.mem_used_bytes),
        format_bytes(system.mem_total_bytes)
    ));
    if !spark_mem.is_empty() {
        out.push(' ');
        out.push_str(spark_mem);
    }
    out.push_str(&format!(
        "   {} processes   up {}",
        system.process_count,
        format_duration(system.uptime_seconds)
    ));
    out
}

/// Sparklines for the newest history samples, using fixed 0..=100 scales.
pub fn system_sparklines(samples: &[HistorySample]) -> (String, String) {
    let cpu_values: Vec<f64> = samples
        .iter()
        .map(|s| clean_cpu_f64(s.cpu_percent).min(100.0))
        .collect();
    let mem_values: Vec<f64> = samples
        .iter()
        .map(|s| (s.mem_percent() as f64).clamp(0.0, 100.0))
        .collect();
    (
        sparkline_scaled(&cpu_values, Some(100.0)),
        sparkline_scaled(&mem_values, Some(100.0)),
    )
}

/// Path string that is safe to embed in human-readable terminal output.
fn display_path(path: &Path) -> String {
    sanitize_terminal(&path.display().to_string())
}

fn range_label(from: Option<u64>, to: Option<u64>) -> String {
    match (from, to) {
        (Some(a), Some(b)) if a == b => format_datetime_utc(a),
        (Some(a), Some(b)) => format!("{} → {}", format_datetime_utc(a), format_datetime_utc(b)),
        _ => "no samples".to_string(),
    }
}

/// `winpulse history` (system scope).
pub fn history_system(samples: &[HistorySample], path: &Path) -> String {
    let first = samples.first().map(|s| s.timestamp);
    let last = samples.last().map(|s| s.timestamp);
    let (cpu_spark, mem_spark) = system_sparklines(samples);
    let last_cpu = samples.last().map(|s| s.cpu_percent).unwrap_or(0.0);
    let last_mem = samples.last().map(|s| s.mem_percent()).unwrap_or(0.0);

    let mut out = String::new();
    out.push_str(&format!(
        "winpulse rewind · system · {} · {}\n",
        plural_count(samples.len(), "sample"),
        range_label(first, last)
    ));
    out.push_str(&format!("history: {}\n", display_path(path)));
    out.push_str(&format!(
        "CPU  {:>5}  {}\n",
        format_percent(last_cpu),
        cpu_spark
    ));
    out.push_str(&format!(
        "MEM  {:>5}  {}\n\n",
        format_percent(last_mem),
        mem_spark
    ));

    let headers = ["TIME (UTC)", "CPU%", "MEM USED", "MEM%", "PROCS"];
    let right = [false, true, true, true, true];
    let widths = [10, 7, 11, 7, 7];
    let rows: Vec<Vec<String>> = samples
        .iter()
        .map(|s| {
            vec![
                format_clock_utc(s.timestamp),
                format_percent(s.cpu_percent),
                format_bytes(s.mem_used_bytes),
                format_percent(s.mem_percent()),
                s.process_count.to_string(),
            ]
        })
        .collect();
    out.push_str(&format_table(&headers, &rows, &right, &widths));
    out
}

/// `winpulse history <pid>` (process scope).
pub fn history_process(pid: u32, points: &[ProcessSample], path: &Path) -> String {
    let first = points.first().map(|p| p.timestamp);
    let last = points.last().map(|p| p.timestamp);
    let name = sanitize_terminal(
        points
            .last()
            .map(|p| p.name.as_str())
            .unwrap_or("(unknown)"),
    );
    let cpu_values: Vec<f64> = points
        .iter()
        .map(|p| clean_cpu_f64(p.cpu_percent))
        .collect();
    let mem_values: Vec<f64> = points.iter().map(|p| p.memory_bytes as f64).collect();
    let cpu_spark = sparkline_scaled(&cpu_values, None);
    let mem_spark = sparkline_scaled(&mem_values, None);
    let stats = process_stats(points);

    let mut out = String::new();
    out.push_str(&format!(
        "winpulse rewind · pid {} · {} · {} · {}\n",
        pid,
        name,
        plural_count(points.len(), "sample"),
        range_label(first, last)
    ));
    out.push_str(&format!("history: {}\n", display_path(path)));
    if let Some(stats) = stats {
        out.push_str(&format!(
            "CPU  avg {}  peak {}  last {}  {}\n",
            fmt_pct_f64(stats.avg_cpu_percent),
            format_percent(stats.peak_cpu_percent),
            format_percent(points.last().map(|p| p.cpu_percent).unwrap_or(0.0)),
            cpu_spark
        ));
        out.push_str(&format!(
            "MEM  avg {}  peak {}  last {}  {}\n\n",
            format_bytes(stats.avg_memory_bytes),
            format_bytes(stats.peak_memory_bytes),
            format_bytes(points.last().map(|p| p.memory_bytes).unwrap_or(0)),
            mem_spark
        ));
    }

    let headers = ["TIME (UTC)", "CPU%", "MEM"];
    let right = [false, true, true];
    let widths = [10, 7, 11];
    let rows: Vec<Vec<String>> = points
        .iter()
        .map(|p| {
            vec![
                format_clock_utc(p.timestamp),
                format_percent(p.cpu_percent),
                format_bytes(p.memory_bytes),
            ]
        })
        .collect();
    out.push_str(&format_table(&headers, &rows, &right, &widths));
    out
}

/// `winpulse summary`.
pub fn summary(summary: &Summary, path: Option<&Path>) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "winpulse summary · last {}s · {} · {}\n",
        summary.window_seconds,
        plural_count(summary.sample_count, "sample"),
        range_label(Some(summary.from_ts), Some(summary.to_ts))
    ));
    if let Some(path) = path {
        out.push_str(&format!("history: {}\n", display_path(path)));
    }
    out.push('\n');
    out.push_str(&format!(
        "CPU    avg {}  min {}  peak {}  last {}\n",
        fmt_pct_f64(summary.cpu.avg),
        fmt_pct_f64(summary.cpu.min),
        fmt_pct_f64(summary.cpu.peak),
        fmt_pct_f64(summary.cpu.last)
    ));
    out.push_str(&format!("       {}\n", summary.cpu_sparkline));
    out.push_str(&format!(
        "MEM    avg {}  peak {}  avg {}  peak {} / {}\n",
        fmt_pct_f64(summary.memory.avg_percent),
        fmt_pct_f64(summary.memory.peak_percent),
        format_bytes(summary.memory.avg_used_bytes),
        format_bytes(summary.memory.peak_used_bytes),
        format_bytes(summary.memory.total_bytes)
    ));
    out.push_str(&format!("       {}\n", summary.mem_sparkline));
    out.push_str(&format!(
        "PROCS  avg {:.1}  peak {}\n\n",
        summary.process_count_avg, summary.process_count_peak
    ));

    if summary.processes.is_empty() {
        out.push_str("No tracked processes in this window.\n");
        return out;
    }

    out.push_str("TOP TRACKED PROCESSES BY AVG CPU\n");
    let headers = [
        "PID", "NAME", "SAMPLES", "AVG CPU", "PEAK CPU", "AVG MEM", "PEAK MEM",
    ];
    let right = [true, false, true, true, true, true, true];
    let widths = [7, 24, 7, 8, 8, 11, 11];
    let rows: Vec<Vec<String>> = summary
        .processes
        .iter()
        .map(|p| {
            vec![
                p.pid.to_string(),
                p.name.clone(),
                p.samples.to_string(),
                fmt_pct_f64(p.avg_cpu_percent),
                format_percent(p.peak_cpu_percent),
                format_bytes(p.avg_memory_bytes),
                format_bytes(p.peak_memory_bytes),
            ]
        })
        .collect();
    out.push_str(&format_table(&headers, &rows, &right, &widths));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{HistorySample, TrackedProcess};
    use crate::summary::summarize;

    #[test]
    fn table_aligns_and_truncates() {
        let headers = ["PID", "NAME", "CPU%"];
        let rows = vec![
            vec![
                "7".to_string(),
                "chrome.exe".to_string(),
                "12.5%".to_string(),
            ],
            vec![
                "12345".to_string(),
                "very-long-process-name.exe".to_string(),
                "3.0%".to_string(),
            ],
        ];
        let rendered = format_table(&headers, &rows, &[true, false, true], &[0, 10, 0]);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "  PID  NAME         CPU%");
        assert_eq!(lines[1], "    7  chrome.exe  12.5%");
        assert_eq!(lines[2], "12345  very-long…   3.0%");
    }

    #[test]
    fn system_status_line_contains_metrics_and_sparklines() {
        let system = SystemMetrics {
            cpu_percent: 12.5,
            mem_used_bytes: 8 * 1024 * 1024 * 1024,
            mem_total_bytes: 16 * 1024 * 1024 * 1024,
            process_count: 321,
            uptime_seconds: 3_725,
        };
        let line = system_status_line(&system, "▁▂▃", "▄▅▆");
        assert!(line.contains("CPU 12.5% ▁▂▃"));
        assert!(line.contains("MEM 50.0% 8.0 GiB / 16.0 GiB ▄▅▆"));
        assert!(line.contains("321 processes"));
        assert!(line.contains("up 1h 02m"));
    }

    #[test]
    fn history_rendering_includes_sparklines_and_rows() {
        let samples: Vec<HistorySample> = (0..4)
            .map(|i| HistorySample {
                timestamp: 1_700_000_000 + i * 10,
                cpu_percent: (i * 10) as f32,
                mem_used_bytes: 4_000_000_000,
                mem_total_bytes: 8_000_000_000,
                process_count: 100 + i as usize,
                tracked: vec![TrackedProcess {
                    pid: 42,
                    name: "chrome.exe".to_string(),
                    cpu_percent: 10.0 + i as f32,
                    memory_bytes: 100_000_000 + i * 10_000_000,
                }],
            })
            .collect();
        let sys = history_system(&samples, Path::new("C:\\state\\history.jsonl"));
        assert!(sys.contains("winpulse rewind · system · 4 samples"));
        assert!(sys.contains("TIME (UTC)"));
        assert!(sys.contains("22:13:50"));

        let points: Vec<ProcessSample> = samples
            .iter()
            .map(|s| {
                let t = &s.tracked[0];
                ProcessSample {
                    timestamp: s.timestamp,
                    name: t.name.clone(),
                    cpu_percent: t.cpu_percent,
                    memory_bytes: t.memory_bytes,
                }
            })
            .collect();
        let proc_text = history_process(42, &points, Path::new("history.jsonl"));
        assert!(proc_text.contains("winpulse rewind · pid 42 · chrome.exe · 4 samples"));
        assert!(proc_text.contains("CPU  avg"));
        assert!(proc_text.contains("MEM  avg"));
    }

    #[test]
    fn summary_rendering_shows_aggregates_and_top_table() {
        let samples = vec![
            HistorySample {
                timestamp: 100,
                cpu_percent: 10.0,
                mem_used_bytes: 400,
                mem_total_bytes: 1000,
                process_count: 10,
                tracked: vec![TrackedProcess {
                    pid: 9,
                    name: "worker.exe".to_string(),
                    cpu_percent: 4.0,
                    memory_bytes: 200,
                }],
            },
            HistorySample {
                timestamp: 110,
                cpu_percent: 30.0,
                mem_used_bytes: 500,
                mem_total_bytes: 1000,
                process_count: 12,
                tracked: vec![TrackedProcess {
                    pid: 9,
                    name: "worker.exe".to_string(),
                    cpu_percent: 6.0,
                    memory_bytes: 300,
                }],
            },
        ];
        let s = summarize(&samples, 60, 110, 5).unwrap();
        let text = summary(&s, Some(Path::new("history.jsonl")));
        assert!(text.contains("winpulse summary · last 60s · 2 samples"));
        assert!(text.contains("CPU    avg 20.0%  min 10.0%  peak 30.0%  last 30.0%"));
        assert!(text.contains("TOP TRACKED PROCESSES BY AVG CPU"));
        assert!(text.contains("worker.exe"));
        assert!(text.contains("5.0%"));
    }

    #[test]
    fn control_characters_in_names_are_escaped_in_text_output() {
        let esc = char::from(27);
        let proc_info = ProcessInfo::new(9, None, format!("ev{esc}[31m\nil.exe"))
            .with_user("bad\nuser")
            .with_cpu(1.0)
            .with_memory(1024);
        let table = process_table(&[&proc_info], 1_700_000_000);
        assert!(!table.contains(esc), "raw ESC leaked into table: {table:?}");
        assert!(
            !table.contains("bad\nuser"),
            "raw newline from user leaked: {table:?}"
        );
        assert!(table.contains(r"bad\nuser"));
        assert!(table.contains(r"ev\u{1b}[31m\nil.exe"));

        let evil_name = format!("evil{esc}[2J\nname");
        let points = vec![ProcessSample {
            timestamp: 1_700_000_000,
            name: evil_name,
            cpu_percent: 1.0,
            memory_bytes: 2048,
        }];
        let text = history_process(7, &points, Path::new("history.jsonl"));
        assert!(!text.contains(esc), "raw ESC leaked into history header");
        assert!(
            !text.contains("evil\u{1b}") && text.contains(r"evil\u{1b}[2J\nname"),
            "history header did not escape the stored name: {text:?}"
        );
    }
}
