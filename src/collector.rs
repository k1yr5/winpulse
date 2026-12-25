//! Platform collection layer: the only module that talks to `sysinfo`/the OS.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, RefreshKind, System, UpdateKind, Users};

use crate::model::{ProcessInfo, Snapshot, SystemMetrics};

/// Seconds since the Unix epoch, saturating to 0 for pre-1970 clocks.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Stable short label for a `sysinfo::ProcessStatus`.
pub fn status_label(status: ProcessStatus) -> &'static str {
    match status {
        ProcessStatus::Idle => "Idle",
        ProcessStatus::Run => "Run",
        ProcessStatus::Sleep => "Sleep",
        ProcessStatus::Stop => "Stop",
        ProcessStatus::Zombie => "Zombie",
        ProcessStatus::Tracing => "Tracing",
        ProcessStatus::Dead => "Dead",
        ProcessStatus::Wakekill => "Wakekill",
        ProcessStatus::Waking => "Waking",
        ProcessStatus::Parked => "Parked",
        ProcessStatus::LockBlocked => "LockBlocked",
        ProcessStatus::UninterruptibleDiskSleep => "DiskSleep",
        ProcessStatus::Unknown(_) => "Unknown",
    }
}

#[inline]
fn clean_cpu(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Collects snapshots from `sysinfo`.
///
/// `new()` performs a baseline refresh. CPU percentages are deltas measured
/// between refreshes, so the first [`snapshot`](Self::snapshot) should happen
/// after a warm-up of at least ~200 ms
/// ([`snapshot_after_warmup`](Self::snapshot_after_warmup) does that for you).
pub struct Collector {
    system: System,
    users: Users,
}

impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}

impl Collector {
    /// Creates a collector and records the baseline CPU counters.
    pub fn new() -> Self {
        let system = System::new_with_specifics(RefreshKind::everything());
        let users = Users::new_with_refreshed_list();
        Self { system, users }
    }

    /// Refreshes memory, CPU and process data and returns a snapshot.
    pub fn snapshot(&mut self) -> Snapshot {
        self.system.refresh_memory();
        self.system.refresh_cpu_usage();
        self.system.refresh_processes_specifics(
            ProcessRefreshKind::new()
                .with_cpu()
                .with_memory()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        self.build_snapshot()
    }

    /// Sleeps for `warmup`, then captures a snapshot with meaningful CPU deltas.
    pub fn snapshot_after_warmup(&mut self, warmup: Duration) -> Snapshot {
        if !warmup.is_zero() {
            std::thread::sleep(warmup);
        }
        self.snapshot()
    }

    /// Number of logical CPUs reported by the OS.
    pub fn cpu_count(&self) -> usize {
        self.system.cpus().len()
    }

    fn build_snapshot(&self) -> Snapshot {
        let mut processes: Vec<ProcessInfo> = self
            .system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let user = process
                    .user_id()
                    .and_then(|uid| self.users.get_user_by_id(uid))
                    .map(|u| u.name().to_string());
                let exe = process
                    .exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty());
                ProcessInfo {
                    pid: pid.as_u32(),
                    ppid: process.parent().map(|p| p.as_u32()),
                    name: process.name().to_string(),
                    exe,
                    cmdline: process.cmd().to_vec(),
                    status: status_label(process.status()).to_string(),
                    cpu_percent: clean_cpu(process.cpu_usage()),
                    memory_bytes: process.memory(),
                    start_time: process.start_time(),
                    user,
                }
            })
            .collect();
        processes.sort_by_key(|p| p.pid);

        let raw_cpu = self.system.global_cpu_info().cpu_usage();
        let cpu_percent = if raw_cpu.is_finite() {
            raw_cpu.clamp(0.0, 100.0)
        } else {
            0.0
        };

        let system = SystemMetrics {
            cpu_percent,
            mem_used_bytes: self.system.used_memory(),
            mem_total_bytes: self.system.total_memory(),
            process_count: processes.len(),
            uptime_seconds: System::uptime(),
        };

        Snapshot::new(unix_now(), system, processes)
    }
}

/// Terminates each PID in order, using one fresh process table.
///
/// Returns one result per input PID in the same order. Each entry is
/// `Ok(())` when the OS accepted the termination request, otherwise an error
/// describing whether the process vanished or the OS refused it.
pub fn kill_many(pids: &[u32]) -> Vec<(u32, Result<(), String>)> {
    if pids.is_empty() {
        return Vec::new();
    }
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessRefreshKind::new());
    pids.iter()
        .map(|&pid| {
            let result = match system.process(Pid::from_u32(pid)) {
                Some(process) => {
                    if process.kill() {
                        Ok(())
                    } else {
                        Err(format!(
                            "the OS refused to terminate PID {pid} (access denied or already exited)"
                        ))
                    }
                }
                None => Err(format!("process {pid} not found")),
            };
            (pid, result)
        })
        .collect()
}

/// Terminates a single PID.
pub fn kill_one(pid: u32) -> Result<(), String> {
    kill_many(&[pid])
        .into_iter()
        .next()
        .map(|(_, result)| result)
        .unwrap_or_else(|| Err("no process to terminate".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_labels_are_stable() {
        assert_eq!(status_label(ProcessStatus::Run), "Run");
        assert_eq!(status_label(ProcessStatus::Sleep), "Sleep");
        assert_eq!(status_label(ProcessStatus::Zombie), "Zombie");
        assert_eq!(status_label(ProcessStatus::Idle), "Idle");
        assert_eq!(
            status_label(ProcessStatus::UninterruptibleDiskSleep),
            "DiskSleep"
        );
        assert_eq!(status_label(ProcessStatus::Unknown(99)), "Unknown");
    }

    #[test]
    fn kill_many_empty_is_noop() {
        assert!(kill_many(&[]).is_empty());
    }

    #[test]
    fn snapshot_contains_the_current_process() {
        let mut collector = Collector::new();
        let snapshot = collector.snapshot_after_warmup(Duration::from_millis(220));
        assert!(!snapshot.processes.is_empty());
        let me = std::process::id();
        let mine = snapshot
            .processes
            .iter()
            .find(|p| p.pid == me)
            .expect("current process should be listed");
        assert!(!mine.name.is_empty());
        assert!(mine.memory_bytes > 0);
        assert!(snapshot.system.mem_total_bytes > 0);
        assert!(snapshot.system.cpu_percent >= 0.0 && snapshot.system.cpu_percent <= 100.0);
        assert_eq!(snapshot.system.process_count, snapshot.processes.len());
        assert_eq!(
            snapshot.timestamp,
            unix_now().max(snapshot.timestamp.saturating_sub(2))
        );
        // Snapshot rows are sorted by PID.
        assert!(snapshot.processes.windows(2).all(|w| w[0].pid <= w[1].pid));
    }
}
