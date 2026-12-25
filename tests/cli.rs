//! End-to-end tests that run the compiled `winpulse` binary.
//!
//! These tests never terminate a real process: kill checks only exercise
//! refusals and "not found" paths.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use winpulse::history::{HistorySample, TrackedProcess};
use winpulse::json::{parse_json, JsonValue};
use winpulse::store::{load_history, serialize_history};

const BIN: &str = env!("CARGO_BIN_EXE_winpulse");

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "winpulse-cli-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|err| panic!("failed to run {BIN} {args:?}: {err}"))
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn parse_stdout_json(output: &Output) -> JsonValue {
    let text = stdout(output);
    parse_json(text.trim()).unwrap_or_else(|err| {
        panic!(
            "stdout was not valid JSON: {err}\nstdout:\n{text}\nstderr:\n{}",
            stderr(output)
        )
    })
}

fn array<'a>(value: &'a JsonValue, key: &str) -> &'a [JsonValue] {
    value
        .get(key)
        .and_then(JsonValue::as_array)
        .unwrap_or_else(|| panic!("missing array field '{key}' in {}", value.to_json()))
}

#[test]
fn list_json_reports_sorted_limited_processes() {
    let output = run(&["list", "--limit", "5", "--json"]);
    assert!(output.status.success(), "list failed: {}", stderr(&output));
    let doc = parse_stdout_json(&output);
    let processes = array(&doc, "processes");
    assert!(
        !processes.is_empty(),
        "expected at least one running process"
    );
    assert!(processes.len() <= 5);
    assert_eq!(
        doc.get("count").unwrap().as_u64(),
        Some(processes.len() as u64)
    );
    assert_eq!(doc.get("sort").unwrap().as_str(), Some("cpu"));
    let total = doc.get("total_processes").unwrap().as_u64().unwrap();
    assert!(total >= processes.len() as u64);
    assert!(doc.get("matched").unwrap().as_u64().unwrap() >= processes.len() as u64);

    let system = doc.get("system").unwrap();
    let cpu = system.get("cpu_percent").unwrap().as_f64().unwrap();
    assert!((0.0..=100.0).contains(&cpu));
    assert!(system.get("mem_total_bytes").unwrap().as_u64().unwrap() > 0);
    assert!(system.get("mem_used_bytes").unwrap().as_u64().unwrap() > 0);

    // Sorted by CPU descending (rounded values remain monotonic).
    let cpus: Vec<f64> = processes
        .iter()
        .map(|p| p.get("cpu_percent").unwrap().as_f64().unwrap())
        .collect();
    assert!(
        cpus.windows(2).all(|w| w[0] >= w[1]),
        "not CPU-sorted: {cpus:?}"
    );

    // Required process model fields are present on every row.
    for p in processes {
        for field in [
            "pid",
            "ppid",
            "name",
            "exe",
            "cmdline",
            "status",
            "cpu_percent",
            "memory_bytes",
            "start_time",
            "user",
        ] {
            assert!(
                p.get(field).is_some(),
                "missing field {field} in {}",
                p.to_json()
            );
        }
        assert!(p.get("pid").unwrap().as_u32().is_some());
        assert!(p.get("cmdline").unwrap().as_array().is_some());
        assert!(!p.get("name").unwrap().as_str().unwrap().is_empty());
    }
}

#[test]
fn list_handles_filter_sort_all_and_human_output() {
    let output = run(&[
        "list",
        "--filter",
        "zzz_definitely_not_a_process_zzz",
        "--json",
    ]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(0));
    assert_eq!(doc.get("matched").unwrap().as_u64(), Some(0));
    assert!(array(&doc, "processes").is_empty());

    let output = run(&["list", "--sort", "pid", "--limit", "0", "--json"]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    let total = doc.get("total_processes").unwrap().as_u64().unwrap();
    let processes = array(&doc, "processes");
    assert_eq!(
        doc.get("count").unwrap().as_u64(),
        Some(total),
        "limit 0 = all"
    );
    let pids: Vec<u64> = processes
        .iter()
        .map(|p| p.get("pid").unwrap().as_u64().unwrap())
        .collect();
    assert!(
        pids.windows(2).all(|w| w[0] < w[1]),
        "PIDs not strictly ascending"
    );

    let output = run(&["list", "--sort", "mem", "--limit", "3"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("PID"));
    assert!(text.contains("CPU%"));
    assert!(text.contains("NAME"));
    assert!(text.contains("showing 3 of"));
}

#[test]
fn tree_json_is_nested_and_covers_every_process() {
    let output = run(&["tree", "--json", "--sort", "pid"]);
    assert!(output.status.success(), "tree failed: {}", stderr(&output));
    let doc = parse_stdout_json(&output);
    let total = doc.get("total_processes").unwrap().as_u64().unwrap();
    let roots = array(&doc, "roots");
    assert!(!roots.is_empty());

    fn walk(node: &JsonValue, pids: &mut Vec<u32>, me: u32, depth: usize) -> usize {
        let pid = node.get("pid").unwrap().as_u32().unwrap();
        if pid == me {
            assert!(depth >= 2, "winpulse should sit under a parent in the tree");
        }
        pids.push(pid);
        let subtree_count = node.get("subtree_process_count").unwrap().as_u64().unwrap() as usize;
        let children = node.get("children").unwrap().as_array().unwrap();
        let mut counted = 1usize;
        for child in children {
            counted += walk(child, pids, me, depth + 1);
            // Subtree totals must be at least the sum of children.
            assert!(
                node.get("subtree_memory_bytes").unwrap().as_u64().unwrap()
                    >= child.get("subtree_memory_bytes").unwrap().as_u64().unwrap()
            );
        }
        assert_eq!(
            counted, subtree_count,
            "subtree process count mismatch at pid {pid}"
        );
        counted
    }

    let mut pids = Vec::new();
    let mut counted = 0usize;
    for root in roots {
        counted += walk(root, &mut pids, std::process::id(), 0);
    }
    assert_eq!(
        counted as u64, total,
        "tree must contain every process exactly once"
    );
    assert_eq!(pids.len() as u64, total);
    assert!(
        pids.contains(&std::process::id()),
        "the test process should be present in the tree"
    );

    // Filter for something absent prunes to an empty forest.
    let output = run(&["tree", "--filter", "zzz_definitely_absent_zzz", "--json"]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(0));
    assert!(array(&doc, "roots").is_empty());

    // Human tree output.
    let output = run(&["tree", "--filter", "winpulse"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("winpulse tree"));
    assert!(text.contains("PROCESS"));
    assert!(text.contains("winpulse"));
}

#[cfg(windows)]
#[test]
fn kill_guard_refuses_critical_pids_without_touching_them() {
    for (args, requested) in [
        (vec!["kill", "4", "--json"], 4u64),
        (vec!["kill", "0", "--json"], 0u64),
        (vec!["kill", "0", "--tree", "--json"], 0u64),
    ] {
        let output = run(&args);
        assert!(!output.status.success(), "expected refusal for {args:?}");
        let doc = parse_stdout_json(&output);
        assert_eq!(doc.get("ok").unwrap().as_bool(), Some(false));
        assert_eq!(doc.get("refused").unwrap().as_bool(), Some(true));
        assert_eq!(doc.get("requested_pid").unwrap().as_u64(), Some(requested));
        assert!(
            array(&doc, "results").is_empty(),
            "nothing may be terminated"
        );
        let error = doc.get("error").unwrap().as_str().unwrap();
        assert!(
            error.contains("refusing to kill"),
            "unexpected error: {error}"
        );
        assert!(error.contains("--force"));
    }

    // Human refusal goes to stderr and exits non-zero.
    let output = run(&["kill", "4"]);
    assert!(!output.status.success());
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("refusing to kill PID 4"));

    // Missing PID reports a structured JSON error. u32::MAX cannot be a real PID.
    let output = run(&["kill", "4294967295", "--json"]);
    assert!(!output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("ok").unwrap().as_bool(), Some(false));
    assert_eq!(doc.get("refused").unwrap().as_bool(), Some(false));
    assert!(doc
        .get("error")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("not found"));
}

#[test]
fn rewind_pipeline_watch_once_history_summary_and_top() {
    let dir = TempDir::new("rewind");
    let me = std::process::id().to_string();

    // Empty state: history and summary fail with JSON errors.
    let output = run(&["history", "--json", "--state-dir", dir.path()]);
    assert!(!output.status.success());
    let doc = parse_stdout_json(&output);
    assert!(doc
        .get("error")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("no history recorded"));
    let output = run(&["summary", "--json", "--state-dir", dir.path()]);
    assert!(!output.status.success());
    let doc = parse_stdout_json(&output);
    assert!(doc
        .get("error")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("no history recorded"));

    // Two watch --once samples for this test process.
    for _ in 0..2 {
        let output = run(&[
            "watch",
            "--once",
            "--json",
            "--pid",
            &me,
            "--state-dir",
            dir.path(),
        ]);
        assert!(
            output.status.success(),
            "watch --once failed: {}",
            stderr(&output)
        );
        let text = stdout(&output);
        assert_eq!(
            text.lines().count(),
            1,
            "watch --once --json must emit one JSON line"
        );
        let sample = parse_stdout_json(&output);
        assert!(sample.get("ts").unwrap().as_u64().unwrap() > 1_600_000_000);
        let tracked = array(&sample, "tracked");
        assert_eq!(tracked.len(), 1, "only the requested PID is tracked");
        assert_eq!(
            tracked[0].get("pid").unwrap().as_u64(),
            Some(std::process::id() as u64)
        );
        assert!(tracked[0].get("memory_bytes").unwrap().as_u64().unwrap() > 0);
        assert!(sample.get("mem_total_bytes").unwrap().as_u64().unwrap() > 0);
        assert!(array(&sample, "tracked").len() == 1);
    }

    // A third sample with --keep 2 trims the persisted ring to two lines.
    let output = run(&[
        "watch",
        "--once",
        "--json",
        "--pid",
        &me,
        "--keep",
        "2",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));

    let history_file = PathBuf::from(dir.path()).join("history.jsonl");
    let persisted = load_history(&history_file).expect("load history.jsonl");
    assert_eq!(
        persisted.len(),
        2,
        "ring capacity must bound persisted samples"
    );
    let file_lines: Vec<String> = fs::read_to_string(&history_file)
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(file_lines.len(), 2);

    // System history (text and JSON).
    let output = run(&["history", "--last", "10", "--state-dir", dir.path()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("winpulse rewind · system · 2 samples"));
    assert!(text.contains("TIME (UTC)"));
    assert!(text.contains("CPU%"));
    assert!(text.contains("MEM USED"));
    assert!(text.chars().any(|c| "▁▂▃▄▅▆▇█".contains(c)));

    let output = run(&[
        "history",
        "--json",
        "--last",
        "10",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("scope").unwrap().as_str(), Some("system"));
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(2));
    assert_eq!(
        doc.get("sparkline_cpu")
            .unwrap()
            .as_str()
            .unwrap()
            .chars()
            .count(),
        2
    );
    assert_eq!(
        doc.get("sparkline_mem")
            .unwrap()
            .as_str()
            .unwrap()
            .chars()
            .count(),
        2
    );
    assert_eq!(array(&doc, "samples").len(), 2);

    // Per-process history (text and JSON).
    let output = run(&["history", &me, "--last", "10", "--state-dir", dir.path()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains(&format!("winpulse rewind · pid {me}")));
    assert!(text.contains("CPU  avg"));
    assert!(text.contains("MEM  avg"));

    let output = run(&[
        "history",
        &me,
        "--json",
        "--last",
        "10",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("scope").unwrap().as_str(), Some("process"));
    assert_eq!(
        doc.get("pid").unwrap().as_u64(),
        Some(std::process::id() as u64)
    );
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(2));
    let samples = array(&doc, "samples");
    assert_eq!(samples.len(), 2);
    for s in samples {
        assert!(s.get("memory_bytes").unwrap().as_u64().unwrap() > 0);
        assert!(s.get("cpu_percent").unwrap().as_f64().unwrap() >= 0.0);
        assert!(!s.get("name").unwrap().as_str().unwrap().is_empty());
    }

    // --last 1 limits both sparkline and table to the newest sample.
    let output = run(&[
        "history",
        "--json",
        "--last",
        "1",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(1));
    assert_eq!(array(&doc, "samples").len(), 1);

    // An untracked PID gets a helpful error. u32::MAX cannot be a real PID.
    let output = run(&["history", "4294967295", "--json", "--state-dir", dir.path()]);
    assert!(!output.status.success());
    let doc = parse_stdout_json(&output);
    let error = doc.get("error").unwrap().as_str().unwrap();
    assert!(
        error.contains("was not tracked"),
        "unexpected error: {error}"
    );
    assert!(
        error.contains(&me),
        "error should list tracked PIDs: {error}"
    );

    // Summary JSON aggregates both system and per-process samples.
    let output = run(&[
        "summary",
        "--since",
        "5m",
        "--json",
        "--state-dir",
        dir.path(),
    ]);
    assert!(
        output.status.success(),
        "summary failed: {}",
        stderr(&output)
    );
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("window_seconds").unwrap().as_u64(), Some(300));
    assert_eq!(doc.get("samples").unwrap().as_u64(), Some(2));
    let system = doc.get("system").unwrap();
    assert!(system
        .get("cpu")
        .unwrap()
        .get("avg")
        .unwrap()
        .as_f64()
        .is_some());
    assert!(system
        .get("memory")
        .unwrap()
        .get("peak_percent")
        .unwrap()
        .as_f64()
        .is_some());
    assert!(
        system
            .get("sparkline_cpu")
            .unwrap()
            .as_str()
            .unwrap()
            .chars()
            .count()
            == 2
    );
    let processes = array(&doc, "processes");
    let mine = processes
        .iter()
        .find(|p| p.get("pid").unwrap().as_u64() == Some(std::process::id() as u64))
        .expect("test process should appear in summary");
    assert_eq!(mine.get("samples").unwrap().as_u64(), Some(2));
    assert!(mine.get("avg_memory_bytes").unwrap().as_u64().unwrap() > 0);

    let output = run(&["summary", "--since", "5m", "--state-dir", dir.path()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("winpulse summary · last 300s · 2 samples"));
    assert!(text.contains("TOP TRACKED PROCESSES BY AVG CPU"));
    assert!(text.contains("CPU    avg"));

    // top --json records one more sample as a side effect.
    let output = run(&["top", "--json", "--limit", "3", "--state-dir", dir.path()]);
    assert!(output.status.success(), "top failed: {}", stderr(&output));
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("recorded").unwrap().as_bool(), Some(true));
    assert!(doc.get("history_path").unwrap().as_str().is_some());
    assert!(array(&doc, "processes").len() <= 3);
    let persisted = load_history(&history_file).unwrap();
    assert_eq!(
        persisted.len(),
        3,
        "top --json must append one sample (ring was trimmed to 2, +1)"
    );
    assert!(
        !persisted[2].tracked.is_empty(),
        "top auto-tracks top CPU/memory processes"
    );

    // top --no-record leaves the ring untouched.
    let output = run(&["top", "--json", "--no-record", "--state-dir", dir.path()]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("recorded").unwrap().as_bool(), Some(false));
    assert!(doc.get("history_path").unwrap().is_null());
    assert_eq!(load_history(&history_file).unwrap().len(), 3);
}

#[test]
fn keep_bounds_reject_huge_or_zero_values_without_allocating() {
    let dir = TempDir::new("keep-bounds");
    let state = dir.path();
    let cases: Vec<Vec<&str>> = vec![
        vec!["watch", "--once", "--json", "--keep", "1000000000"],
        vec!["watch", "--once", "--json", "--keep", "4294967295"],
        vec!["watch", "--once", "--json", "--keep", "10001"],
        vec!["watch", "--once", "--json", "--keep", "0"],
        vec!["watch", "--once", "--json", "--keep", "-5"],
        vec!["watch", "--once", "--json", "--keep", "4294967296"],
        vec!["top", "--json", "--keep", "1000000000"],
        vec!["top", "--json", "--no-record", "--keep", "1000000000"],
        vec!["tui", "--keep", "1000000000"],
        vec!["tui", "--no-record", "--keep", "4294967295"],
        vec!["top", "--keep", "0", "--json"],
    ];
    for extra in cases {
        let mut args = vec!["--state-dir", state];
        args.extend(extra.iter().copied());
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "args {args:?} should be rejected as a usage error, status={:?} stderr={}",
            output.status,
            stderr(&output)
        );
        assert!(
            stdout(&output).is_empty(),
            "usage errors must not write to stdout for {args:?}"
        );
        let err = stderr(&output);
        // A bare negative value such as `--keep -5` is rejected by clap before
        // the value parser runs, so it says "unexpected argument" instead.
        assert!(
            err.contains("--keep") || err.contains("unexpected argument"),
            "stderr should explain the rejected value for {args:?}: {err}"
        );
        assert!(
            !err.contains("memory allocation of"),
            "unexpected allocator abort for {args:?}: {err}"
        );
    }
    let history_file = PathBuf::from(state).join("history.jsonl");
    assert!(
        !history_file.exists(),
        "rejected --keep values must not create history"
    );

    // The maximum accepted capacity is safe (lazy ring allocation) and works.
    let output = run(&[
        "top",
        "--json",
        "--no-record",
        "--keep",
        "10000",
        "--state-dir",
        state,
    ]);
    assert!(
        output.status.success(),
        "top --keep 10000 failed: {}",
        stderr(&output)
    );
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("recorded").unwrap().as_bool(), Some(false));
}

#[test]
fn utf8_bom_history_file_keeps_the_first_sample() {
    let dir = TempDir::new("bom");
    let me = std::process::id();
    let samples = vec![
        HistorySample {
            timestamp: 1_800_000_001,
            cpu_percent: 12.5,
            mem_used_bytes: 1_000_000,
            mem_total_bytes: 4_000_000,
            process_count: 12,
            tracked: vec![TrackedProcess {
                pid: me,
                name: "bom-first.exe".to_string(),
                cpu_percent: 1.5,
                memory_bytes: 2048,
            }],
        },
        HistorySample {
            timestamp: 1_800_000_002,
            cpu_percent: 25.0,
            mem_used_bytes: 2_000_000,
            mem_total_bytes: 4_000_000,
            process_count: 13,
            tracked: vec![TrackedProcess {
                pid: me,
                name: "bom-second.exe".to_string(),
                cpu_percent: 2.5,
                memory_bytes: 4096,
            }],
        },
    ];
    let path = PathBuf::from(dir.path()).join("history.jsonl");
    // Windows PowerShell 5.1's `Set-Content -Encoding utf8` prepends a BOM.
    fs::write(&path, format!("\u{feff}{}", serialize_history(&samples))).unwrap();

    let output = run(&[
        "history",
        "--json",
        "--last",
        "10",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(2));
    let rows = array(&doc, "samples");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("ts").unwrap().as_u64(), Some(1_800_000_001));
    assert_eq!(
        rows[0].get("tracked").unwrap().as_array().unwrap()[0]
            .get("name")
            .unwrap()
            .as_str(),
        Some("bom-first.exe")
    );
    assert_eq!(
        doc.get("from_ts").unwrap().as_u64(),
        Some(1_800_000_001),
        "first sample must not be dropped"
    );

    let me_string = me.to_string();
    let output = run(&[
        "history",
        &me_string,
        "--json",
        "--last",
        "10",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("count").unwrap().as_u64(), Some(2));
    assert_eq!(
        array(&doc, "samples")[0].get("name").unwrap().as_str(),
        Some("bom-first.exe")
    );

    let output = run(&["history", "--last", "10", "--state-dir", dir.path()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("winpulse rewind · system · 2 samples"),
        "unexpected history text: {text}"
    );
}

#[test]
fn invalid_state_dir_reports_a_path_error_not_missing_history() {
    let dir = TempDir::new("state-error");
    let file = dir.0.join("afile.txt");
    fs::write(&file, "x").unwrap();
    let file_str = file.to_str().unwrap();

    // JSON history
    let output = run(&["--state-dir", file_str, "history", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let doc = parse_stdout_json(&output);
    let err = doc.get("error").unwrap().as_str().unwrap();
    assert!(
        err.to_ascii_lowercase().contains("not a directory"),
        "unexpected error: {err}"
    );
    assert!(
        !err.contains("no history recorded yet"),
        "misleading no-history message: {err}"
    );

    // Text history
    let output = run(&["--state-dir", file_str, "history"]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(
        err.to_ascii_lowercase().contains("not a directory"),
        "unexpected stderr: {err}"
    );
    assert!(!err.contains("no history recorded yet"));

    // Summary JSON
    let output = run(&["--state-dir", file_str, "summary", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let doc = parse_stdout_json(&output);
    let err = doc.get("error").unwrap().as_str().unwrap();
    assert!(
        err.to_ascii_lowercase().contains("not a directory"),
        "unexpected error: {err}"
    );
    assert!(!err.contains("no history recorded yet"));

    // watch --once fails with the same clear path error.
    let output = run(&["--state-dir", file_str, "watch", "--once", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let doc = parse_stdout_json(&output);
    let err = doc.get("error").unwrap().as_str().unwrap();
    assert!(
        err.to_ascii_lowercase().contains("not a directory"),
        "unexpected error: {err}"
    );
    assert!(!err.contains("no history recorded yet"));

    // A nested state dir under the regular file is invalid too.
    let nested = file.join("nested");
    let output = run(&["--state-dir", nested.to_str().unwrap(), "history", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let doc = parse_stdout_json(&output);
    let err = doc.get("error").unwrap().as_str().unwrap();
    assert!(
        err.to_ascii_lowercase().contains("not a directory"),
        "unexpected error: {err}"
    );
    assert!(!err.contains("no history recorded yet"));

    // Windows reserved device path (NUL) must not masquerade as empty history.
    #[cfg(windows)]
    {
        let output = run(&["--state-dir", "NUL", "history", "--json"]);
        assert_eq!(output.status.code(), Some(1));
        let doc = parse_stdout_json(&output);
        let err = doc.get("error").unwrap().as_str().unwrap();
        assert!(
            !err.contains("no history recorded yet"),
            "NUL misreported as empty: {err}"
        );
        assert!(
            err.contains("reserved device name") || err.contains("not a directory"),
            "unexpected NUL error: {err}"
        );
        let output = run(&["--state-dir", "NUL", "history"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(!stderr(&output).contains("no history recorded yet"));
    }

    // A genuinely fresh nested state dir still gets the helpful no-history hint.
    let fresh = dir.0.join("fresh").join("state");
    let output = run(&["--state-dir", fresh.to_str().unwrap(), "history", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let doc = parse_stdout_json(&output);
    assert!(doc
        .get("error")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("no history recorded yet"));
    assert!(
        !fresh.exists(),
        "history read must not create the state dir"
    );
}

#[test]
fn filter_control_characters_are_never_echoed_raw_in_text_output() {
    let esc = char::from(27);
    let ansi = format!("{esc}[31mPWNED{esc}[0m");
    let escaped_ansi = r"\u{1b}[31mPWNED\u{1b}[0m";
    let dir = TempDir::new("filter-controls");

    // list (text): ESC is visible as an escape, never raw.
    let output = run(&["list", "--limit", "0", "--filter", ansi.as_str()]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(
        !text.contains(esc),
        "raw ESC leaked in list output: {text:?}"
    );
    assert!(
        text.contains(escaped_ansi),
        "escaped filter missing from list output: {text}"
    );
    assert!(!text.chars().any(|c| c.is_control() && c != '\n'));

    // list (JSON): valid JSON, raw filter preserved (JSON escapes it).
    let output = run(&["list", "--json", "--limit", "0", "--filter", ansi.as_str()]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("filter").unwrap().as_str(), Some(ansi.as_str()));

    // Newline, CR, and another ESC sequence must not forge lines in list.
    let multiline = format!("aa\nbb\rc{esc}[2J");
    let output = run(&["list", "--limit", "0", "--filter", multiline.as_str()]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(!text.contains(esc), "raw ESC leaked with newline filter");
    assert!(
        !text.contains("aa\nbb"),
        "raw LF from filter leaked: {text:?}"
    );
    assert!(
        !text.contains("bb\rc"),
        "raw CR from filter leaked: {text:?}"
    );
    assert!(
        text.contains(r"aa\nbb\rc\u{1b}[2J"),
        "escaped multiline filter missing: {text}"
    );

    // tree (text)
    let output = run(&["tree", "--filter", ansi.as_str()]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(!text.contains(esc), "raw ESC leaked in tree output");
    assert!(text.contains(escaped_ansi));

    // top (text, no recording)
    let output = run(&[
        "top",
        "--no-record",
        "--filter",
        ansi.as_str(),
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains(esc), "raw ESC leaked in top output");
    assert!(text.contains(escaped_ansi));

    // watch --once (text)
    let output = run(&[
        "watch",
        "--once",
        "--filter",
        ansi.as_str(),
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains(esc), "raw ESC leaked in watch output");
    assert!(text.contains(escaped_ansi));
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "unexpected raw control character in watch text output"
    );
}

#[cfg(windows)]
#[test]
fn display_filter_does_not_match_parent_cmd_shell_argv() {
    let needle = "qa_t06_ancestor_needle_4f9c2a";

    // The needle literal only exists in the invoking cmd.exe's command line.
    let list_cmd = format!("{BIN} list --json --limit 0 --filter {needle}");
    let output = Command::new("cmd")
        .args(["/c", &list_cmd])
        .output()
        .expect("run cmd /c winpulse list");
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    let doc = parse_json(text.trim()).expect("list json");
    assert_eq!(
        doc.get("matched").unwrap().as_u64(),
        Some(0),
        "cmd.exe matched its own argv: {text}"
    );
    assert!(array(&doc, "processes").is_empty());

    let tree_cmd = format!("{BIN} tree --json --filter {needle}");
    let output = Command::new("cmd")
        .args(["/c", &tree_cmd])
        .output()
        .expect("run cmd /c winpulse tree");
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    let doc = parse_json(text.trim()).expect("tree json");
    assert_eq!(
        doc.get("count").unwrap().as_u64(),
        Some(0),
        "wrapper shell ancestor matched tree filter: {text}"
    );
    assert!(array(&doc, "roots").is_empty());

    // Text output through cmd /c must not list the wrapper shell either.
    let state = TempDir::new("ancestor-filter");
    let top_cmd = format!(
        "{BIN} top --no-record --limit 0 --filter {needle} --state-dir {}",
        state.path()
    );
    let output = Command::new("cmd")
        .args(["/c", &top_cmd])
        .output()
        .expect("run cmd /c winpulse top");
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        !text.contains("cmd.exe"),
        "wrapper shell leaked into top output: {text}"
    );
    assert!(text.contains("No processes matched"), "{text}");

    // The tool remains searchable by its own image name, and no ancestor
    // suppression hides it.
    let output = run(&["list", "--json", "--limit", "0", "--filter", "winpulse"]);
    assert!(output.status.success());
    let doc = parse_stdout_json(&output);
    assert!(
        array(&doc, "processes").iter().any(|p| {
            p.get("name")
                .unwrap()
                .as_str()
                .unwrap()
                .to_ascii_lowercase()
                .contains("winpulse")
        }),
        "filtering for winpulse by name should still find the running tool"
    );
}

#[cfg(windows)]
#[test]
fn cmdline_filter_matches_text_spanning_arguments_via_cli() {
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    // A live child whose command line spans several arguments: "ping -n 15 127.0.0.1".
    // The guard kills and reaps it even if an assertion below fails.
    let _child = ChildGuard(
        Command::new("cmd")
            .args(["/c", "ping -n 15 127.0.0.1 > NUL"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn ping sleeper"),
    );
    let output = run(&[
        "list",
        "--json",
        "--limit",
        "0",
        "--filter",
        "ping -n 15 127.0.0.1",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let doc = parse_stdout_json(&output);
    let names: Vec<String> = array(&doc, "processes")
        .iter()
        .map(|p| p.get("name").unwrap().as_str().unwrap().to_string())
        .collect();
    assert!(
        names.iter().any(|n| n.eq_ignore_ascii_case("cmd.exe")),
        "needle spanning cmd.exe arguments should match; got {names:?}"
    );
}

#[test]
fn history_and_summary_agree_on_average_memory_bytes() {
    let dir = TempDir::new("avg-memory");
    let me = std::process::id();
    let me_text = me.to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sample = |ts: u64, memory_bytes: u64| HistorySample {
        timestamp: ts,
        cpu_percent: 1.0,
        mem_used_bytes: 10,
        mem_total_bytes: 100,
        process_count: 1,
        tracked: vec![TrackedProcess {
            pid: me,
            name: "worker.exe".to_string(),
            cpu_percent: 1.0,
            memory_bytes,
        }],
    };
    let path = PathBuf::from(dir.path()).join("history.jsonl");
    // Average of 100 and 101 is 100.5; both documents must use the same rule.
    fs::write(
        &path,
        serialize_history(&[sample(now - 4, 100), sample(now - 3, 101)]),
    )
    .unwrap();

    let output = run(&["history", &me_text, "--json", "--state-dir", dir.path()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let history_doc = parse_stdout_json(&output);
    let hist_avg = history_doc
        .get("avg_memory_bytes")
        .unwrap()
        .as_u64()
        .unwrap();

    let output = run(&[
        "summary",
        "--since",
        "5m",
        "--json",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let summary_doc = parse_stdout_json(&output);
    let sum_avg = array(&summary_doc, "processes")
        .iter()
        .find(|p| p.get("pid").unwrap().as_u64() == Some(me as u64))
        .expect("tracked process in summary")
        .get("avg_memory_bytes")
        .unwrap()
        .as_u64()
        .unwrap();

    assert_eq!(hist_avg, 100, "byte averages use floor division");
    assert_eq!(sum_avg, hist_avg, "history and summary must agree");
}

#[test]
fn history_and_summary_json_preserve_u64_above_i64_max() {
    const BIG: u64 = 9_223_372_036_854_775_809;
    let dir = TempDir::new("big-u64");
    let me = std::process::id();
    let me_text = me.to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sample = HistorySample {
        timestamp: now - 2,
        cpu_percent: 1.0,
        mem_used_bytes: 10,
        mem_total_bytes: 100,
        process_count: 1,
        tracked: vec![TrackedProcess {
            pid: me,
            name: "big.exe".to_string(),
            cpu_percent: 1.0,
            memory_bytes: BIG,
        }],
    };
    let path = PathBuf::from(dir.path()).join("history.jsonl");
    fs::write(&path, serialize_history(&[sample])).unwrap();

    let output = run(&["history", &me_text, "--json", "--state-dir", dir.path()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    for field in ["avg_memory_bytes", "peak_memory_bytes", "memory_bytes"] {
        assert!(
            text.contains(&format!("\"{field}\":{BIG}")),
            "history JSON lost precision for {field}: {text}"
        );
    }
    let doc = parse_stdout_json(&output);
    assert_eq!(doc.get("avg_memory_bytes").unwrap().as_u64(), Some(BIG));
    assert_eq!(doc.get("peak_memory_bytes").unwrap().as_u64(), Some(BIG));
    assert_eq!(doc.get("peak_memory_bytes").unwrap().as_i64(), None);

    let output = run(&[
        "summary",
        "--since",
        "5m",
        "--json",
        "--state-dir",
        dir.path(),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    for field in ["avg_memory_bytes", "peak_memory_bytes"] {
        assert!(
            text.contains(&format!("\"{field}\":{BIG}")),
            "summary JSON lost precision for {field}: {text}"
        );
    }
    let doc = parse_stdout_json(&output);
    let process = array(&doc, "processes")
        .iter()
        .find(|p| p.get("pid").unwrap().as_u64() == Some(me as u64))
        .expect("tracked process in summary");
    assert_eq!(process.get("avg_memory_bytes").unwrap().as_u64(), Some(BIG));
    assert_eq!(
        process.get("peak_memory_bytes").unwrap().as_u64(),
        Some(BIG)
    );
}
