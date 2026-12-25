//! Persisted history: `%LOCALAPPDATA%\winpulse\history.jsonl` (or `--state-dir`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::history::{History, HistorySample, MAX_HISTORY_CAPACITY};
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

/// True for Windows device names such as `NUL`, `CON`, `COM1` (also with an
/// extension, e.g. `NUL.txt`). Used to reject state directories that name a
/// device instead of a real directory.
#[cfg(any(windows, test))]
fn is_reserved_device_name(name: &str) -> bool {
    let stem = name
        .trim_end_matches([' ', '.'])
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[cfg(windows)]
fn contains_windows_reserved_name(path: &Path) -> bool {
    use std::path::Component;
    path.components().any(|component| match component {
        Component::Normal(name) => is_reserved_device_name(&name.to_string_lossy()),
        _ => false,
    })
}

#[cfg(not(windows))]
fn contains_windows_reserved_name(_path: &Path) -> bool {
    false
}

/// Called when `history.jsonl` itself is missing. Distinguishes a fresh state
/// directory that simply has no history yet from an invalid state path whose
/// parent component is a regular file, a device (e.g. `NUL` on Windows), or
/// otherwise not a directory.
fn verify_missing_history_parent(path: &Path) -> io::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }

    let mut current = parent;
    loop {
        if contains_windows_reserved_name(current) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "state directory '{}' is not a valid directory path (reserved device name)",
                    current.display()
                ),
            ));
        }
        match fs::metadata(current) {
            Ok(meta) => {
                if meta.is_dir() {
                    return Ok(());
                }
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("state directory '{}' is not a directory", current.display()),
                ));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                // Walk up to the nearest existing ancestor. If that ancestor is a
                // directory (or we reach a relative root / the filesystem root),
                // the state directory is simply fresh and may be created later.
                match current.parent() {
                    Some(up) if !up.as_os_str().is_empty() => current = up,
                    Some(_) => return Ok(()),
                    None => return Ok(()),
                }
            }
            Err(err) => return Err(err),
        }
    }
}

/// Loads samples from a JSONL history file.
///
/// A genuinely missing file is an empty history. A missing file under an
/// invalid state path (for example `--state-dir` pointing at a regular file or
/// a Windows device) is an error rather than a misleading "no history" result.
///
/// A leading UTF-8 BOM is stripped before parsing (Windows PowerShell 5.1's
/// `Set-Content -Encoding utf8` writes one). Blank and malformed lines —
/// including lines with invalid UTF-8 — are skipped, so valid samples remain
/// readable after a torn write or stray garbage.
pub fn load_history(path: &Path) -> io::Result<Vec<HistorySample>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            verify_missing_history_parent(path)?;
            return Ok(Vec::new());
        }
        Err(err) => return Err(err),
    };

    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| parse_sample(line).ok())
        .collect())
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
    ///
    /// `capacity` must be in `1..=MAX_HISTORY_CAPACITY`; zero or excessive
    /// values fail with `InvalidInput` instead of risking a panic or a huge
    /// allocation.
    pub fn open(path: impl Into<PathBuf>, capacity: usize) -> io::Result<Self> {
        if capacity == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "history capacity must be at least 1 sample",
            ));
        }
        if capacity > MAX_HISTORY_CAPACITY {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "history capacity {capacity} exceeds the maximum of {MAX_HISTORY_CAPACITY} samples"
                ),
            ));
        }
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

    #[test]
    fn utf8_bom_does_not_drop_the_first_sample() {
        let dir = temp_dir("bom");
        let path = history_path(&dir);
        let first = sample(101, 1.25, "first.exe");
        let second = sample(102, 2.5, "second.exe");
        let body = serialize_history(&[first.clone(), second.clone()]);
        // Windows PowerShell 5.1 `Set-Content -Encoding utf8` writes this BOM.
        fs::write(&path, format!("\u{feff}{body}")).unwrap();

        let loaded = load_history(&path).unwrap();
        assert_eq!(loaded, vec![first, second]);

        let store = HistoryStore::open(&path, 10).unwrap();
        assert_eq!(store.len(), 2);
        assert_eq!(store.samples()[0].tracked[0].name, "first.exe");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_utf8_garbage_line_is_skipped_with_valid_neighbours() {
        let dir = temp_dir("invalid-utf8");
        let path = history_path(&dir);
        let good1 = sample_to_json(&sample(10, 5.5, "ok-one")).to_json();
        let good2 = sample_to_json(&sample(11, 6.5, "ok-two")).to_json();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(good1.as_bytes());
        bytes.extend_from_slice(b"\n\xFF\xFE not utf8\n");
        bytes.extend_from_slice(good2.as_bytes());
        bytes.push(b'\n');
        fs::write(&path, bytes).unwrap();

        let loaded = load_history(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].timestamp, 10);
        assert_eq!(loaded[1].tracked[0].name, "ok-two");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn state_dir_that_is_a_file_is_an_error_not_empty_history() {
        let dir = temp_dir("file-state");
        let file = dir.join("afile.txt");
        fs::write(&file, "x").unwrap();

        let err = load_history(&history_path(&file)).unwrap_err();
        assert!(
            matches!(
                err.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::NotADirectory
            ),
            "unexpected error kind {:?}: {err}",
            err.kind()
        );
        assert!(
            err.to_string()
                .to_ascii_lowercase()
                .contains("not a directory"),
            "unexpected error: {err}"
        );

        // A nested state dir below a regular file is equally invalid.
        let nested = file.join("sub");
        let err = load_history(&history_path(&nested)).unwrap_err();
        assert!(
            err.to_string()
                .to_ascii_lowercase()
                .contains("not a directory"),
            "unexpected error: {err}"
        );

        // Opening the store reports the same path error.
        let err = HistoryStore::open_in(&file, 720).unwrap_err();
        assert!(
            err.to_string()
                .to_ascii_lowercase()
                .contains("not a directory"),
            "unexpected error: {err}"
        );

        // A genuinely fresh nested directory is still an empty history (watch
        // will create it on the first write).
        let fresh = dir.join("fresh").join("state");
        assert!(load_history(&history_path(&fresh)).unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reserved_windows_device_names_are_detected() {
        for name in [
            "NUL", "nul", "NUL.txt", "con", "PRN", "aux", "COM1", "com9.log", "LPT1",
        ] {
            assert!(is_reserved_device_name(name), "{name} should be reserved");
        }
        for name in [
            "console",
            "null",
            "nul_file",
            "COM0",
            "COM10",
            "LPT10",
            "auxiliary",
            "normal-dir",
            "",
        ] {
            assert!(!is_reserved_device_name(name), "{name} should be allowed");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_nul_state_dir_is_a_clear_error() {
        let err = load_history(&history_path(Path::new("NUL"))).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("reserved device name") || text.contains("not a directory"),
            "unexpected error: {text}"
        );
        let err = HistoryStore::open_in(Path::new("NUL"), 720).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("reserved device name") || text.contains("not a directory"),
            "unexpected error: {text}"
        );
    }

    #[test]
    fn store_open_rejects_zero_and_excessive_capacity_without_allocating() {
        let dir = temp_dir("capacity-bounds");
        let path = history_path(&dir);

        let err = HistoryStore::open(&path, 0).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("at least 1"));

        let err = HistoryStore::open(&path, MAX_HISTORY_CAPACITY + 1).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("maximum"));

        // A billion samples would be tens of gigabytes if it were preallocated.
        // It must return a clean error immediately.
        let err = HistoryStore::open(&path, 1_000_000_000).unwrap_err();
        assert!(err.to_string().contains("maximum"));

        assert!(!path.exists(), "open must not create files");
        assert!(HistoryStore::open(&path, MAX_HISTORY_CAPACITY).is_ok());
        assert!(!path.exists());
        let _ = fs::remove_dir_all(dir);
    }
}
