//! Windowed aggregation over recorded history (`winpulse summary --since 60s`).

use std::collections::BTreeMap;

use crate::history::{average_bytes, HistorySample, TrackedProcess};
use crate::sparkline::sparkline_scaled;

/// Basic statistics for a numeric time series (CPU percentages).
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesStats {
    pub avg: f64,
    pub min: f64,
    pub peak: f64,
    pub last: f64,
}

/// Aggregated system memory statistics.
#[derive(Debug, Clone, PartialEq)]
pub struct MemorySummary {
    pub avg_percent: f64,
    pub peak_percent: f64,
    pub avg_used_bytes: u64,
    pub peak_used_bytes: u64,
    pub last_used_bytes: u64,
    pub total_bytes: u64,
}

/// Aggregated metrics for one tracked process.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessSummary {
    pub pid: u32,
    pub name: String,
    pub samples: usize,
    pub avg_cpu_percent: f64,
    pub peak_cpu_percent: f32,
    pub avg_memory_bytes: u64,
    pub peak_memory_bytes: u64,
}

/// Everything `winpulse summary` reports for a window.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub window_seconds: u64,
    pub from_ts: u64,
    pub to_ts: u64,
    pub sample_count: usize,
    pub cpu: SeriesStats,
    pub memory: MemorySummary,
    pub cpu_sparkline: String,
    pub mem_sparkline: String,
    pub process_count_avg: f64,
    pub process_count_peak: usize,
    /// Top tracked processes by average CPU, capped by `top`.
    pub processes: Vec<ProcessSummary>,
}

#[inline]
fn clean_cpu(value: f32) -> f64 {
    if value.is_finite() && value > 0.0 {
        (value as f64).min(100.0)
    } else {
        0.0
    }
}

#[derive(Default)]
struct ProcessAcc {
    name: String,
    samples: usize,
    cpu_sum: f64,
    peak_cpu: f32,
    mem_sum: u128,
    peak_mem: u64,
}

impl ProcessAcc {
    fn add(&mut self, tracked: &TrackedProcess) {
        let cpu = clean_cpu(tracked.cpu_percent) as f32;
        self.name = tracked.name.clone();
        self.samples += 1;
        self.cpu_sum += cpu as f64;
        if cpu > self.peak_cpu {
            self.peak_cpu = cpu;
        }
        self.mem_sum += tracked.memory_bytes as u128;
        if tracked.memory_bytes > self.peak_mem {
            self.peak_mem = tracked.memory_bytes;
        }
    }
}

/// Aggregates the samples whose timestamps fall in `[now - window_seconds, now]`.
///
/// Returns `None` when no samples are in the window. Samples are ordered by
/// timestamp (stable) before computing "last" values. CPU sparklines use a fixed
/// 0..=100 scale; memory uses the same percentage scale.
pub fn summarize(
    samples: &[HistorySample],
    window_seconds: u64,
    now: u64,
    top: usize,
) -> Option<Summary> {
    let cutoff = now.saturating_sub(window_seconds);
    let mut selected: Vec<&HistorySample> = samples
        .iter()
        .filter(|s| s.timestamp >= cutoff && s.timestamp <= now)
        .collect();
    if selected.is_empty() {
        return None;
    }
    selected.sort_by_key(|s| s.timestamp);
    let count = selected.len();
    let count_f = count as f64;

    let cpu_values: Vec<f64> = selected.iter().map(|s| clean_cpu(s.cpu_percent)).collect();
    let mem_percents: Vec<f64> = selected
        .iter()
        .map(|s| (s.mem_percent() as f64).clamp(0.0, 100.0))
        .collect();

    let cpu_avg = cpu_values.iter().sum::<f64>() / count_f;
    let cpu_min = cpu_values.iter().copied().fold(f64::INFINITY, f64::min);
    let cpu_peak = cpu_values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let cpu_last = *cpu_values.last().unwrap_or(&0.0);

    let mem_avg_percent = mem_percents.iter().sum::<f64>() / count_f;
    let mem_peak_percent = mem_percents.iter().copied().fold(0.0_f64, f64::max);
    let mem_used_sum: u128 = selected.iter().map(|s| s.mem_used_bytes as u128).sum();
    let mem_peak_used = selected.iter().map(|s| s.mem_used_bytes).max().unwrap_or(0);
    let mem_last = selected.last().map(|s| s.mem_used_bytes).unwrap_or(0);
    let mem_total = selected.last().map(|s| s.mem_total_bytes).unwrap_or(0);

    let proc_count_sum: u128 = selected.iter().map(|s| s.process_count as u128).sum();
    let proc_count_avg = proc_count_sum as f64 / count_f;
    let proc_count_peak = selected.iter().map(|s| s.process_count).max().unwrap_or(0);

    let mut acc: BTreeMap<u32, ProcessAcc> = BTreeMap::new();
    for sample in &selected {
        for tracked in &sample.tracked {
            acc.entry(tracked.pid).or_default().add(tracked);
        }
    }
    let mut processes: Vec<ProcessSummary> = acc
        .into_iter()
        .map(|(pid, a)| ProcessSummary {
            pid,
            name: a.name,
            samples: a.samples,
            avg_cpu_percent: if a.samples == 0 {
                0.0
            } else {
                a.cpu_sum / a.samples as f64
            },
            peak_cpu_percent: a.peak_cpu,
            avg_memory_bytes: average_bytes(a.mem_sum, a.samples),
            peak_memory_bytes: a.peak_mem,
        })
        .collect();
    processes.sort_by(|a, b| {
        b.avg_cpu_percent
            .total_cmp(&a.avg_cpu_percent)
            .then_with(|| b.peak_cpu_percent.total_cmp(&a.peak_cpu_percent))
            .then_with(|| b.avg_memory_bytes.cmp(&a.avg_memory_bytes))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    processes.truncate(top);

    Some(Summary {
        window_seconds,
        from_ts: selected.first().map(|s| s.timestamp).unwrap_or(0),
        to_ts: selected.last().map(|s| s.timestamp).unwrap_or(0),
        sample_count: count,
        cpu: SeriesStats {
            avg: cpu_avg,
            min: cpu_min,
            peak: cpu_peak,
            last: cpu_last,
        },
        memory: MemorySummary {
            avg_percent: mem_avg_percent,
            peak_percent: mem_peak_percent,
            avg_used_bytes: average_bytes(mem_used_sum, count),
            peak_used_bytes: mem_peak_used,
            last_used_bytes: mem_last,
            total_bytes: mem_total,
        },
        cpu_sparkline: sparkline_scaled(&cpu_values, Some(100.0)),
        mem_sparkline: sparkline_scaled(&mem_percents, Some(100.0)),
        process_count_avg: proc_count_avg,
        process_count_peak: proc_count_peak,
        processes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::TrackedProcess;

    fn sample(
        ts: u64,
        cpu: f32,
        mem_used: u64,
        process_count: usize,
        tracked: Vec<(u32, &str, f32, u64)>,
    ) -> HistorySample {
        HistorySample {
            timestamp: ts,
            cpu_percent: cpu,
            mem_used_bytes: mem_used,
            mem_total_bytes: 1_000,
            process_count,
            tracked: tracked
                .into_iter()
                .map(|(pid, name, cpu, memory_bytes)| TrackedProcess {
                    pid,
                    name: name.to_string(),
                    cpu_percent: cpu,
                    memory_bytes,
                })
                .collect(),
        }
    }

    fn fixtures() -> Vec<HistorySample> {
        vec![
            // Outside a 60s window ending at t=130.
            sample(50, 99.0, 900, 999, vec![(7, "old.exe", 90.0, 900)]),
            sample(
                100,
                10.0,
                400,
                300,
                vec![(1, "chrome.exe", 20.0, 200), (2, "code.exe", 5.0, 300)],
            ),
            sample(
                110,
                30.0,
                500,
                310,
                vec![(1, "chrome.exe", 40.0, 400), (2, "code.exe", 5.0, 500)],
            ),
            sample(120, 20.0, 600, 320, vec![(1, "chrome.exe", 0.0, 600)]),
            // Future sample, excluded when now = 130.
            sample(200, 80.0, 1000, 500, vec![(9, "future.exe", 80.0, 1000)]),
        ]
    }

    #[test]
    fn aggregates_cpu_memory_and_counts_within_window() {
        let summary = summarize(&fixtures(), 60, 130, 5).unwrap();
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.from_ts, 100);
        assert_eq!(summary.to_ts, 120);
        assert_eq!(summary.window_seconds, 60);

        assert!((summary.cpu.avg - 20.0).abs() < 1e-9);
        assert_eq!(summary.cpu.min, 10.0);
        assert_eq!(summary.cpu.peak, 30.0);
        assert_eq!(summary.cpu.last, 20.0);

        assert!((summary.memory.avg_percent - 50.0).abs() < 1e-9);
        assert!((summary.memory.peak_percent - 60.0).abs() < 1e-9);
        assert_eq!(summary.memory.avg_used_bytes, 500);
        assert_eq!(summary.memory.peak_used_bytes, 600);
        assert_eq!(summary.memory.last_used_bytes, 600);
        assert_eq!(summary.memory.total_bytes, 1_000);

        assert!((summary.process_count_avg - 310.0).abs() < 1e-9);
        assert_eq!(summary.process_count_peak, 320);

        assert_eq!(summary.cpu_sparkline.chars().count(), 3);
        assert_eq!(summary.mem_sparkline.chars().count(), 3);
    }

    #[test]
    fn aggregates_tracked_processes_and_sorts_by_avg_cpu() {
        let summary = summarize(&fixtures(), 60, 130, 5).unwrap();
        assert_eq!(summary.processes.len(), 2);

        let chrome = &summary.processes[0];
        assert_eq!(chrome.pid, 1);
        assert_eq!(chrome.name, "chrome.exe");
        assert_eq!(chrome.samples, 3);
        assert!((chrome.avg_cpu_percent - 20.0).abs() < 1e-9);
        assert_eq!(chrome.peak_cpu_percent, 40.0);
        assert_eq!(chrome.avg_memory_bytes, 400);
        assert_eq!(chrome.peak_memory_bytes, 600);

        let code = &summary.processes[1];
        assert_eq!(code.pid, 2);
        assert_eq!(code.samples, 2);
        assert!((code.avg_cpu_percent - 5.0).abs() < 1e-9);
        assert_eq!(code.avg_memory_bytes, 400);
    }

    #[test]
    fn top_limit_truncates_process_list() {
        let summary = summarize(&fixtures(), 60, 130, 1).unwrap();
        assert_eq!(summary.processes.len(), 1);
        assert_eq!(summary.processes[0].pid, 1);

        let summary = summarize(&fixtures(), 60, 130, 0).unwrap();
        assert!(summary.processes.is_empty());
        assert_eq!(summary.sample_count, 3);
    }

    #[test]
    fn returns_none_when_window_is_empty() {
        assert!(summarize(&fixtures(), 5, 130, 5).is_none());
        assert!(summarize(&[], 60, 130, 5).is_none());
        // Sample at exactly now - window is included.
        let summary = summarize(&[sample(70, 5.0, 10, 1, vec![])], 60, 130, 5).unwrap();
        assert_eq!(summary.sample_count, 1);
    }

    #[test]
    fn byte_averages_floor_and_agree_with_history_process_stats() {
        let samples = vec![
            sample(10, 10.0, 100, 1, vec![(9, "worker.exe", 1.0, 100)]),
            sample(11, 10.0, 101, 1, vec![(9, "worker.exe", 1.0, 101)]),
        ];
        let summary = summarize(&samples, 60, 20, 5).unwrap();
        assert_eq!(summary.memory.avg_used_bytes, 100, "floor of 100.5");
        let proc_summary = &summary.processes[0];
        assert_eq!(proc_summary.avg_memory_bytes, 100, "floor of 100.5");

        let points = crate::history::process_history(&samples, 9);
        let hist_stats = crate::history::process_stats(&points).unwrap();
        assert_eq!(hist_stats.avg_memory_bytes, proc_summary.avg_memory_bytes);
        assert_eq!(crate::history::average_bytes(101, 2), 50);
        assert_eq!(crate::history::average_bytes(0, 0), 0);
    }

    #[test]
    fn unsorted_input_is_sorted_before_computing_last() {
        let samples = vec![
            sample(120, 20.0, 600, 320, vec![]),
            sample(100, 10.0, 400, 300, vec![]),
        ];
        let summary = summarize(&samples, 60, 130, 5).unwrap();
        assert_eq!(summary.cpu.last, 20.0);
        assert_eq!(summary.from_ts, 100);
        assert_eq!(summary.to_ts, 120);
    }
}
