//! Core, platform-independent data model for winpulse.
//!
//! Nothing in this module touches the operating system. The collector in
//! [`crate::collector`] translates `sysinfo` records into these plain structs.

/// A single process row in a snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    /// Parent PID as reported by the OS (`None` when the OS has no parent record).
    pub ppid: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
    /// Command line split into arguments. `cmdline_string()` joins them for display.
    pub cmdline: Vec<String>,
    pub status: String,
    /// Per-process CPU usage as reported by sysinfo. 100% = one logical core, so
    /// multi-threaded processes can exceed 100%.
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    /// Process start time as seconds since the Unix epoch.
    pub start_time: u64,
    pub user: Option<String>,
}

impl ProcessInfo {
    /// Creates a minimal process record with zeroed metrics. Handy in tests and fixtures.
    pub fn new(pid: u32, ppid: Option<u32>, name: impl Into<String>) -> Self {
        Self {
            pid,
            ppid,
            name: name.into(),
            exe: None,
            cmdline: Vec::new(),
            status: "Unknown".to_string(),
            cpu_percent: 0.0,
            memory_bytes: 0,
            start_time: 0,
            user: None,
        }
    }

    pub fn with_cpu(mut self, cpu_percent: f32) -> Self {
        self.cpu_percent = cpu_percent;
        self
    }

    pub fn with_memory(mut self, memory_bytes: u64) -> Self {
        self.memory_bytes = memory_bytes;
        self
    }

    pub fn with_user(mut self, user: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self
    }

    pub fn with_exe(mut self, exe: impl Into<String>) -> Self {
        self.exe = Some(exe.into());
        self
    }

    pub fn with_cmdline<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.cmdline = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_status(mut self, status: impl Into<String>) -> Self {
        self.status = status.into();
        self
    }

    pub fn with_start_time(mut self, start_time: u64) -> Self {
        self.start_time = start_time;
        self
    }

    /// Command line rendered as a single display string.
    pub fn cmdline_string(&self) -> String {
        self.cmdline.join(" ")
    }

    /// True when `status` is one of the terminal states where the process no longer runs.
    pub fn is_dead(&self) -> bool {
        matches!(
            self.status.to_ascii_lowercase().as_str(),
            "zombie" | "dead" | "stop"
        )
    }
}

/// Whole-machine metrics captured at the same instant as [`Snapshot::processes`].
#[derive(Debug, Clone, PartialEq)]
pub struct SystemMetrics {
    /// Global CPU usage, 0..=100.
    pub cpu_percent: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub process_count: usize,
    pub uptime_seconds: u64,
}

impl SystemMetrics {
    /// Memory usage as a percentage of total RAM, clamped to 0..=100.
    pub fn mem_percent(&self) -> f32 {
        if self.mem_total_bytes == 0 {
            return 0.0;
        }
        ((self.mem_used_bytes as f64 / self.mem_total_bytes as f64) * 100.0).clamp(0.0, 100.0)
            as f32
    }
}

impl Default for SystemMetrics {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            mem_used_bytes: 0,
            mem_total_bytes: 0,
            process_count: 0,
            uptime_seconds: 0,
        }
    }
}

/// A point-in-time view of the machine.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// Unix timestamp in seconds.
    pub timestamp: u64,
    pub system: SystemMetrics,
    pub processes: Vec<ProcessInfo>,
}

impl Snapshot {
    pub fn new(timestamp: u64, system: SystemMetrics, processes: Vec<ProcessInfo>) -> Self {
        Self {
            timestamp,
            system,
            processes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_sets_fields() {
        let p = ProcessInfo::new(42, Some(7), "worker.exe")
            .with_cpu(12.5)
            .with_memory(2048)
            .with_user("alice")
            .with_exe("C:\\bin\\worker.exe")
            .with_cmdline(["worker.exe", "--jobs", "4"])
            .with_status("Run")
            .with_start_time(1000);

        assert_eq!(p.pid, 42);
        assert_eq!(p.ppid, Some(7));
        assert_eq!(p.name, "worker.exe");
        assert_eq!(p.cpu_percent, 12.5);
        assert_eq!(p.memory_bytes, 2048);
        assert_eq!(p.user.as_deref(), Some("alice"));
        assert_eq!(p.exe.as_deref(), Some("C:\\bin\\worker.exe"));
        assert_eq!(p.cmdline_string(), "worker.exe --jobs 4");
        assert_eq!(p.status, "Run");
        assert_eq!(p.start_time, 1000);
        assert!(!p.is_dead());
    }

    #[test]
    fn memory_percent_handles_edges() {
        let mut sys = SystemMetrics::default();
        assert_eq!(sys.mem_percent(), 0.0);

        sys.mem_total_bytes = 16 * 1024 * 1024 * 1024;
        sys.mem_used_bytes = 4 * 1024 * 1024 * 1024;
        assert!((sys.mem_percent() - 25.0).abs() < 1e-4);

        sys.mem_used_bytes = u64::MAX;
        assert_eq!(sys.mem_percent(), 100.0);
    }
}
