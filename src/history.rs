//! Rewind buffer model: samples, tracked processes, in-memory ring and helpers.

use crate::model::{ProcessInfo, Snapshot};
use crate::ring::RingBuffer;
use crate::sort::{compare_processes, SortKey};

/// Default number of samples kept in memory and in `history.jsonl`
/// (12 minutes at the default 1 second interval).
pub const DEFAULT_HISTORY_CAPACITY: usize = 720;

/// Hard upper bound for a history ring capacity. The CLI rejects `--keep`
/// values outside `1..=MAX_HISTORY_CAPACITY`, and [`crate::store::HistoryStore::open`]
/// enforces the same bound for library callers so a mistyped value can never
/// request a multi-gigabyte allocation.
pub const MAX_HISTORY_CAPACITY: usize = 10_000;

/// How many processes the automatic tracking selection keeps by CPU.
pub const AUTO_TRACK_CPU_TOP: usize = 10;

/// How many processes the automatic tracking selection keeps by memory.
pub const AUTO_TRACK_MEM_TOP: usize = 5;

/// Number of samples shown in the TUI header sparklines and per-process detail pane.
pub const SPARKLINE_SAMPLES: usize = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct TrackedProcess {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

/// One persisted tick: system-level metrics plus metrics for the tracked processes.
#[derive(Debug, Clone, PartialEq)]
pub struct HistorySample {
    pub timestamp: u64,
    pub cpu_percent: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub process_count: usize,
    pub tracked: Vec<TrackedProcess>,
}

#[inline]
fn clean_cpu(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

impl HistorySample {
    /// System memory usage as a percentage, clamped to 0..=100.
    pub fn mem_percent(&self) -> f32 {
        if self.mem_total_bytes == 0 {
            return 0.0;
        }
        ((self.mem_used_bytes as f64 / self.mem_total_bytes as f64) * 100.0).clamp(0.0, 100.0)
            as f32
    }

    /// Looks up the tracked metrics for `pid` in this sample.
    pub fn tracked_process(&self, pid: u32) -> Option<&TrackedProcess> {
        self.tracked.iter().find(|t| t.pid == pid)
    }

    /// Builds a sample from a snapshot, retaining only requested PIDs that are
    /// alive in the snapshot. Tracked entries are sorted by PID for stable output.
    pub fn from_snapshot(snapshot: &Snapshot, tracked_pids: &[u32]) -> Self {
        let mut requested = tracked_pids.to_vec();
        requested.sort_unstable();
        requested.dedup();

        let tracked = requested
            .into_iter()
            .filter_map(|pid| {
                snapshot
                    .processes
                    .iter()
                    .find(|p| p.pid == pid)
                    .map(|p| TrackedProcess {
                        pid: p.pid,
                        name: p.name.clone(),
                        cpu_percent: clean_cpu(p.cpu_percent),
                        memory_bytes: p.memory_bytes,
                    })
            })
            .collect();

        Self {
            timestamp: snapshot.timestamp,
            cpu_percent: clean_cpu(snapshot.system.cpu_percent).min(100.0),
            mem_used_bytes: snapshot.system.mem_used_bytes,
            mem_total_bytes: snapshot.system.mem_total_bytes,
            process_count: snapshot.processes.len(),
            tracked,
        }
    }
}

/// Picks PIDs to track automatically: the top CPU processes plus the top
/// memory processes (by the same deterministic comparators used for sorting).
pub fn auto_tracked_pids(processes: &[ProcessInfo]) -> Vec<u32> {
    let mut by_cpu: Vec<&ProcessInfo> = processes.iter().collect();
    by_cpu.sort_by(|a, b| compare_processes(SortKey::Cpu, a, b));
    by_cpu.truncate(AUTO_TRACK_CPU_TOP);

    let mut by_mem: Vec<&ProcessInfo> = processes.iter().collect();
    by_mem.sort_by(|a, b| compare_processes(SortKey::Mem, a, b));
    by_mem.truncate(AUTO_TRACK_MEM_TOP);

    let mut pids: Vec<u32> = by_cpu.into_iter().chain(by_mem).map(|p| p.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

/// Resolves the tracked PID list for a tick: explicit PIDs win; otherwise the
/// automatic CPU+memory selection is used.
pub fn resolve_tracked_pids(processes: &[ProcessInfo], requested: &[u32]) -> Vec<u32> {
    if requested.is_empty() {
        auto_tracked_pids(processes)
    } else {
        let mut pids = requested.to_vec();
        pids.sort_unstable();
        pids.dedup();
        pids
    }
}

/// One per-process point extracted from the history ring for `history <pid>`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessSample {
    pub timestamp: u64,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

/// Aggregate stats for a per-process history slice.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessStats {
    pub avg_cpu_percent: f64,
    pub peak_cpu_percent: f32,
    pub avg_memory_bytes: u64,
    pub peak_memory_bytes: u64,
}

/// Integer average of non-negative byte counts, rounded down (floor division).
///
/// Shared by [`process_stats`] and [`crate::summary::summarize`] so the
/// `avg_memory_bytes` field has identical semantics in `history <pid> --json`
/// and `summary --json`. Uses `u128` accumulation to avoid overflow and
/// saturates only at `u64::MAX`.
pub fn average_bytes(sum: u128, count: usize) -> u64 {
    if count == 0 {
        return 0;
    }
    (sum / count as u128).min(u64::MAX as u128) as u64
}

/// Extracts the chronological samples in which `pid` was tracked.
pub fn process_history(samples: &[HistorySample], pid: u32) -> Vec<ProcessSample> {
    samples
        .iter()
        .filter_map(|sample| {
            sample.tracked_process(pid).map(|tracked| ProcessSample {
                timestamp: sample.timestamp,
                name: tracked.name.clone(),
                cpu_percent: tracked.cpu_percent,
                memory_bytes: tracked.memory_bytes,
            })
        })
        .collect()
}

/// Computes average and peak CPU/memory for a non-empty process history.
pub fn process_stats(points: &[ProcessSample]) -> Option<ProcessStats> {
    if points.is_empty() {
        return None;
    }
    let count = points.len() as f64;
    let cpu_sum: f64 = points.iter().map(|p| clean_cpu(p.cpu_percent) as f64).sum();
    let mem_sum: u128 = points.iter().map(|p| p.memory_bytes as u128).sum();
    let peak_cpu = points
        .iter()
        .map(|p| clean_cpu(p.cpu_percent))
        .fold(0.0_f32, f32::max);
    let peak_memory_bytes = points.iter().map(|p| p.memory_bytes).max().unwrap_or(0);
    Some(ProcessStats {
        avg_cpu_percent: cpu_sum / count,
        peak_cpu_percent: peak_cpu,
        avg_memory_bytes: average_bytes(mem_sum, points.len()),
        peak_memory_bytes,
    })
}

/// In-memory ring of history samples. Oldest samples are evicted automatically.
#[derive(Debug, Clone)]
pub struct History {
    ring: RingBuffer<HistorySample>,
}

impl History {
    /// Creates an empty history with the given sample capacity (must be > 0).
    pub fn new(capacity: usize) -> Self {
        Self {
            ring: RingBuffer::new(capacity),
        }
    }

    /// Creates a history from an iterator of samples, keeping only the newest
    /// `capacity` samples.
    pub fn from_samples<I: IntoIterator<Item = HistorySample>>(
        capacity: usize,
        samples: I,
    ) -> Self {
        Self {
            ring: RingBuffer::from_iter_keep_last(capacity, samples),
        }
    }

    /// Appends a sample, evicting the oldest when full.
    pub fn push(&mut self, sample: HistorySample) -> Option<HistorySample> {
        self.ring.push(sample)
    }

    pub fn len(&self) -> usize {
        self.ring.len()
    }

    pub fn capacity(&self) -> usize {
        self.ring.capacity()
    }

    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    pub fn clear(&mut self) {
        self.ring.clear();
    }

    /// Iterates oldest to newest.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &HistorySample> {
        self.ring.iter()
    }

    /// Most recent sample.
    pub fn last(&self) -> Option<&HistorySample> {
        self.ring.last()
    }

    /// Oldest retained sample.
    pub fn oldest(&self) -> Option<&HistorySample> {
        self.ring.oldest()
    }

    /// Clones all samples, oldest to newest.
    pub fn samples(&self) -> Vec<HistorySample> {
        self.ring.to_vec()
    }

    /// Clones the newest `n` samples, oldest to newest.
    pub fn last_n(&self, n: usize) -> Vec<HistorySample> {
        self.ring.last_n(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SystemMetrics;

    fn sample(ts: u64, cpu: f32, pid: Option<u32>, name: &str) -> HistorySample {
        let mut tracked = Vec::new();
        if let Some(pid) = pid {
            tracked.push(TrackedProcess {
                pid,
                name: name.to_string(),
                cpu_percent: cpu,
                memory_bytes: pid as u64 * 100,
            });
        }
        HistorySample {
            timestamp: ts,
            cpu_percent: cpu,
            mem_used_bytes: 4 * 1024 * 1024 * 1024,
            mem_total_bytes: 16 * 1024 * 1024 * 1024,
            process_count: 100 + ts as usize,
            tracked,
        }
    }

    fn fixtures() -> Vec<ProcessInfo> {
        (1..=20)
            .map(|i| {
                ProcessInfo::new(i, None, format!("p{i}.exe"))
                    .with_cpu(i as f32)
                    .with_memory((21 - i) as u64 * 1024)
            })
            .collect()
    }

    #[test]
    fn history_ring_evicts_oldest_and_keeps_newest() {
        let mut history = History::new(3);
        assert!(history.push(sample(1, 10.0, None, "")).is_none());
        assert!(history.push(sample(2, 20.0, None, "")).is_none());
        assert!(history.push(sample(3, 30.0, None, "")).is_none());
        let evicted = history.push(sample(4, 40.0, None, "")).unwrap();
        assert_eq!(evicted.timestamp, 1);
        assert_eq!(history.len(), 3);
        assert_eq!(history.capacity(), 3);
        assert_eq!(history.oldest().unwrap().timestamp, 2);
        assert_eq!(history.last().unwrap().timestamp, 4);
        let timestamps: Vec<u64> = history.iter().map(|s| s.timestamp).collect();
        assert_eq!(timestamps, vec![2, 3, 4]);
        assert_eq!(
            history
                .last_n(2)
                .iter()
                .map(|s| s.timestamp)
                .collect::<Vec<_>>(),
            vec![3, 4]
        );
    }

    #[test]
    fn from_samples_keeps_only_capacity_newest() {
        let history = History::from_samples(2, (1..=5).map(|ts| sample(ts, 1.0, None, "")));
        assert_eq!(history.len(), 2);
        assert_eq!(
            history
                .samples()
                .iter()
                .map(|s| s.timestamp)
                .collect::<Vec<_>>(),
            vec![4, 5]
        );
    }

    #[test]
    fn from_snapshot_tracks_only_alive_requested_pids_sorted_and_unique() {
        let snapshot = Snapshot::new(
            1_700_000_000,
            SystemMetrics {
                cpu_percent: 33.3,
                mem_used_bytes: 500,
                mem_total_bytes: 1000,
                process_count: 2,
                uptime_seconds: 42,
            },
            vec![
                ProcessInfo::new(20, None, "twenty")
                    .with_cpu(5.0)
                    .with_memory(200),
                ProcessInfo::new(10, None, "ten")
                    .with_cpu(2.0)
                    .with_memory(100),
            ],
        );
        let s = HistorySample::from_snapshot(&snapshot, &[20, 10, 20, 999]);
        assert_eq!(s.timestamp, 1_700_000_000);
        assert!((s.cpu_percent - 33.3).abs() < 1e-4);
        assert_eq!(s.mem_used_bytes, 500);
        assert_eq!(s.mem_total_bytes, 1000);
        assert_eq!(s.process_count, 2);
        assert_eq!(s.tracked.len(), 2);
        assert_eq!(s.tracked[0].pid, 10);
        assert_eq!(s.tracked[1].pid, 20);
        assert_eq!(s.tracked[0].name, "ten");
        assert_eq!(s.tracked[0].memory_bytes, 100);
        assert!((s.mem_percent() - 50.0).abs() < 1e-4);
    }

    #[test]
    fn from_snapshot_sanitizes_cpu() {
        let snapshot = Snapshot::new(
            1,
            SystemMetrics {
                cpu_percent: f32::NAN,
                ..SystemMetrics::default()
            },
            vec![ProcessInfo::new(1, None, "nan").with_cpu(f32::INFINITY)],
        );
        let s = HistorySample::from_snapshot(&snapshot, &[1]);
        assert_eq!(s.cpu_percent, 0.0);
        assert_eq!(s.tracked[0].cpu_percent, 0.0);
        assert_eq!(s.mem_percent(), 0.0);
    }

    #[test]
    fn auto_tracked_pids_is_union_of_cpu_and_mem_leaders() {
        let procs = fixtures();
        let pids = auto_tracked_pids(&procs);
        // CPU leaders: 20..=11 (10 PIDs). Memory leaders: 1..=5 (5 PIDs).
        let mut expected: Vec<u32> = (11..=20).chain(1..=5).collect();
        expected.sort_unstable();
        assert_eq!(pids, expected);
        assert_eq!(pids.len(), AUTO_TRACK_CPU_TOP + AUTO_TRACK_MEM_TOP);
    }

    #[test]
    fn explicit_pids_override_auto_selection() {
        let procs = fixtures();
        assert_eq!(resolve_tracked_pids(&procs, &[7, 3, 7]), vec![3, 7]);
        assert_eq!(resolve_tracked_pids(&procs, &[]), auto_tracked_pids(&procs));
    }

    #[test]
    fn process_history_extracts_and_aggregates_points() {
        let samples = vec![
            sample(1, 10.0, Some(42), "chrome.exe"),
            sample(2, 20.0, None, ""),
            sample(3, 30.0, Some(42), "chrome.exe"),
        ];
        let points = process_history(&samples, 42);
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].timestamp, 1);
        assert_eq!(points[1].cpu_percent, 30.0);
        assert!(process_history(&samples, 7).is_empty());

        let stats = process_stats(&points).unwrap();
        assert!((stats.avg_cpu_percent - 20.0).abs() < 1e-9);
        assert_eq!(stats.peak_cpu_percent, 30.0);
        assert_eq!(stats.avg_memory_bytes, 4200);
        assert_eq!(stats.peak_memory_bytes, 4200);
        assert!(process_stats(&[]).is_none());
    }
}
