//! Persisted history: `%LOCALAPPDATA%\winpulse\history.jsonl` (or `--state-dir`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::history::{History, HistorySample};
use crate::json::{parse_sample, sample_to_json};

/// File name of the persisted ring buffer inside the state directory.
pub const HISTORY_FILE_NAME: &str = "history.jsonl";

/// Default state directory.
///
/// * Windows: `%LOCALAPPDATA%\winpulse`
/// * Other platforms: `$XDG_STATE_HOME/winpulse`, else `~/.local/state/winpulse`
/// * Last resort: `<temp>/winpulse`
pub fn default_state_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            if !base.is_empty() {
                return PathBuf::from(base).join("winpulse");
            }
        }
    }
    if let Some(base) = std::env::var_os("XDG_STATE_HOME") {
        if !base.is_empty() {
            return PathBuf::from(base).join("winpulse");
        }
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("winpulse");
        }
    }
    std::env::temp_dir().join("winpulse")
}

/// Uses an explicit `--state-dir` when provided, otherwise the default.
pub fn resolve_state_dir(explicit: Option<&Path>) -> PathBuf {
    match explicit {
        Some(dir) => dir.to_path_buf(),
        None => default_state_dir(),
    }
}

/// Full path of `history.jsonl` inside `state_dir`.
pub fn history_path(state_dir: &Path) -> PathBuf {
    state_dir.join(HISTORY_FILE_NAME)
}

/// Loads samples from a JSONL history file.
///
/// A missing file is an empty history. Blank and malformed lines are skipped
/// (for example a torn line left by a crash), so valid samples remain readable.
pub fn load_history(path: &Path) -> io::Result<Vec<HistorySample>> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| parse_sample(line).ok())
            .collect()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(err),
    }
}

/// Serializes samples as JSON Lines, one compact object per line.
pub fn serialize_history(samples: &[HistorySample]) -> String {
    let mut out = String::new();
    for sample in samples {
        out.push_str(&sample_to_json(sample).to_json());
        out.push('\n');
    }
    out
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| HISTORY_FILE_NAME.to_string());
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

/// Atomically writes the full ring buffer to `path`, creating parent
/// directories as needed. The write goes to a sibling temp file which is then
/// renamed over the destination.
pub fn save_history(path: &Path, samples: &[HistorySample]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp = temp_path(path);
    fs::write(&tmp, serialize_history(samples))?;

    if let Err(first_err) = fs::rename(&tmp, path) {
        // Windows may temporarily refuse replacing the destination. Retry once
        // after removing it; restore a meaningful error if the retry fails.
        let _ = fs::remove_file(path);
        if let Err(second_err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(if path.exists() { first_err } else { second_err });
        }
    }
    Ok(())
}

/// A persisted ring buffer backed by `history.jsonl`.
///
/// Every [`record`](Self::record) appends in memory, evicts the oldest sample
/// when the ring is full, and rewrites the JSONL file atomically.
#[derive(Debug, Clone)]
pub struct HistoryStore {
    path: PathBuf,
    history: History,
}

impl HistoryStore {
    /// Loads the newest `capacity` samples from `path` (creating nothing yet).
    pub fn open(path: impl Into<PathBuf>, capacity: usize) -> io::Result<Self> {
        let path = path.into();
        let loaded = load_history(&path)?;
        let history = History::from_samples(capacity, loaded);
        Ok(Self { path, history })
    }

    /// Opens `<state_dir>/history.jsonl`.
    pub fn open_in(state_dir: &Path, capacity: usize) -> io::Result<Self> {
        Self::open(history_path(state_dir), capacity)
    }

    /// Pushes a sample into the ring and persists the trimmed ring to disk.
    pub fn record(&mut self, sample: HistorySample) -> io::Result<()> {
        self.history.push(sample);
        save_history(&self.path, &self.history.samples())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn len(&self) -> usize {
        self.history.len()
    }

    pub fn is_empty(&self) -> bool {
        self.history.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.history.capacity()
    }

    pub fn samples(&self) -> Vec<HistorySample> {
        self.history.samples()
    }

    pub fn last_n(&self, n: usize) -> Vec<HistorySample> {
        self.history.last_n(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::TrackedProcess;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "winpulse-store-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample(ts: u64, cpu: f32, name: &str) -> HistorySample {
        HistorySample {
            timestamp: ts,
            cpu_percent: cpu,
            mem_used_bytes: 4_000_000_000,
            mem_total_bytes: 16_000_000_000,
            process_count: 123,
            tracked: vec![TrackedProcess {
                pid: 42,
                name: name.to_string(),
                cpu_percent: 1.25,
                memory_bytes: 2_000_000,
            }],
        }
    }

    #[test]
    fn history_jsonl_path_is_inside_state_dir() {
        let path = history_path(Path::new("C:\\state\\winpulse"));
        assert_eq!(path.file_name().unwrap(), "history.jsonl");
        assert!(path.starts_with("C:\\state\\winpulse"));
        assert!(default_state_dir().ends_with("winpulse"));
        assert_eq!(
            resolve_state_dir(Some(Path::new("relative-state"))),
            PathBuf::from("relative-state")
        );
    }

    #[test]
    fn missing_file_loads_as_empty() {
        let dir = temp_dir("missing");
        let loaded = load_history(&dir.join("nope.jsonl")).unwrap();
        assert!(loaded.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn store_records_trims_ring_and_reloads() {
        let dir = temp_dir("record");
        let state = dir.join("nested").join("state");
        let path = history_path(&state);
        assert!(!path.exists());

        let mut store = HistoryStore::open(&path, 2).unwrap();
        store.record(sample(1, 10.0, "a.exe")).unwrap();
        store.record(sample(2, 20.0, "b.exe")).unwrap();
        store.record(sample(3, 30.0, "c.exe")).unwrap();

        assert_eq!(store.len(), 2);
        assert_eq!(store.capacity(), 2);
        assert_eq!(
            store
                .samples()
                .iter()
                .map(|s| s.timestamp)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );

        let content = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "ring capacity must bound the persisted file"
        );
        assert_eq!(parse_sample(lines[0]).unwrap().timestamp, 2);
        assert_eq!(parse_sample(lines[1]).unwrap().timestamp, 3);

        let reopened = HistoryStore::open(&path, 10).unwrap();
        assert_eq!(reopened.len(), 2);
        assert_eq!(reopened.last_n(1)[0].timestamp, 3);
        assert_eq!(reopened.last_n(1)[0].tracked[0].name, "c.exe");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reopening_with_smaller_capacity_keeps_newest() {
        let dir = temp_dir("capacity");
        let path = history_path(&dir);
        save_history(
            &path,
            &[
                sample(1, 1.0, "a"),
                sample(2, 2.0, "b"),
                sample(3, 3.0, "c"),
            ],
        )
        .unwrap();
        let store = HistoryStore::open(&path, 2).unwrap();
        assert_eq!(
            store
                .samples()
                .iter()
                .map(|s| s.timestamp)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn malformed_lines_are_skipped_but_valid_lines_survive() {
        let dir = temp_dir("corrupt");
        let path = dir.join("history.jsonl");
        let good1 = sample_to_json(&sample(10, 5.5, "ok-one")).to_json();
        let good2 = sample_to_json(&sample(11, 6.5, "ok-two")).to_json();
        fs::write(
            &path,
            format!("{good1}\n{{this is torn json\n\nnot json either\n{good2}\n"),
        )
        .unwrap();

        let loaded = load_history(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].timestamp, 10);
        assert_eq!(loaded[1].tracked[0].name, "ok-two");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unicode_and_escapes_survive_disk_roundtrip() {
        let dir = temp_dir("unicode");
        let path = history_path(&dir);
        let tricky = "应用 \"quoted\" \\ path\nline";
        save_history(&path, &[sample(7, 12.5, tricky)]).unwrap();
        let loaded = load_history(&path).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].tracked[0].name, tricky);
        assert_eq!(loaded[0].cpu_percent, 12.5);
        let _ = fs::remove_dir_all(dir);
    }
}
