//! Stable, total-order sorting for process rows.

use std::cmp::Ordering;
use std::str::FromStr;

use crate::model::ProcessInfo;

/// The four sort keys exposed on the command line and in the TUI (`c`/`m`/`p`/`n`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortKey {
    Cpu,
    Mem,
    Name,
    Pid,
}

impl SortKey {
    pub const ALL: [SortKey; 4] = [SortKey::Cpu, SortKey::Mem, SortKey::Name, SortKey::Pid];

    pub fn as_str(self) -> &'static str {
        match self {
            SortKey::Cpu => "cpu",
            SortKey::Mem => "mem",
            SortKey::Name => "name",
            SortKey::Pid => "pid",
        }
    }

    /// Human column label used by the TUI header and table.
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Cpu => "CPU",
            SortKey::Mem => "MEM",
            SortKey::Name => "NAME",
            SortKey::Pid => "PID",
        }
    }

    /// True when larger values come first (CPU and memory, like Task Manager).
    pub fn descending(self) -> bool {
        matches!(self, SortKey::Cpu | SortKey::Mem)
    }

    /// Arrow used in table headers and status lines.
    pub fn arrow(self) -> &'static str {
        if self.descending() {
            "▼"
        } else {
            "▲"
        }
    }
}

impl FromStr for SortKey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cpu" | "c" => Ok(SortKey::Cpu),
            "mem" | "memory" | "m" => Ok(SortKey::Mem),
            "name" | "n" => Ok(SortKey::Name),
            "pid" | "p" => Ok(SortKey::Pid),
            other => Err(format!(
                "unknown sort key '{other}' (expected cpu, mem, name, or pid)"
            )),
        }
    }
}

impl std::fmt::Display for SortKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Sanitized CPU value: NaN, infinities and negatives become 0.
#[inline]
fn cpu_of(p: &ProcessInfo) -> f32 {
    if p.cpu_percent.is_finite() && p.cpu_percent > 0.0 {
        p.cpu_percent
    } else {
        0.0
    }
}

/// Case-insensitive name comparison without allocating.
#[inline]
fn compare_names_ci(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
        .then_with(|| a.cmp(b))
}

/// Compares two processes for the given sort key.
///
/// Every key ends with `pid` as its final tiebreaker, so the ordering is total
/// and independent of the (randomized) input order.
///
/// * `Cpu`  — CPU desc, memory desc, name asc, pid asc
/// * `Mem`  — memory desc, CPU desc, name asc, pid asc
/// * `Name` — case-insensitive name asc, exact name asc, pid asc
/// * `Pid`  — pid asc, name asc
pub fn compare_processes(key: SortKey, a: &ProcessInfo, b: &ProcessInfo) -> Ordering {
    match key {
        SortKey::Cpu => cpu_of(b)
            .total_cmp(&cpu_of(a))
            .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            .then_with(|| compare_names_ci(&a.name, &b.name))
            .then_with(|| a.pid.cmp(&b.pid)),
        SortKey::Mem => b
            .memory_bytes
            .cmp(&a.memory_bytes)
            .then_with(|| cpu_of(b).total_cmp(&cpu_of(a)))
            .then_with(|| compare_names_ci(&a.name, &b.name))
            .then_with(|| a.pid.cmp(&b.pid)),
        SortKey::Name => compare_names_ci(&a.name, &b.name).then_with(|| a.pid.cmp(&b.pid)),
        SortKey::Pid => a
            .pid
            .cmp(&b.pid)
            .then_with(|| compare_names_ci(&a.name, &b.name)),
    }
}

/// Sorts a slice in place using the total-order comparator above.
pub fn sort_processes(processes: &mut [ProcessInfo], key: SortKey) {
    processes.sort_by(|a, b| compare_processes(key, a, b));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo::new(300, None, "zeta.exe")
                .with_cpu(10.0)
                .with_memory(200),
            ProcessInfo::new(100, None, "Alpha.exe")
                .with_cpu(10.0)
                .with_memory(200),
            ProcessInfo::new(200, None, "alpha.exe")
                .with_cpu(10.0)
                .with_memory(900),
            ProcessInfo::new(50, None, "beta.exe")
                .with_cpu(40.0)
                .with_memory(100),
            ProcessInfo::new(400, None, "gamma.exe")
                .with_cpu(10.0)
                .with_memory(200),
        ]
    }

    fn pids(procs: &[ProcessInfo]) -> Vec<u32> {
        procs.iter().map(|p| p.pid).collect()
    }

    #[test]
    fn sort_by_cpu_uses_memory_name_pid_tiebreakers() {
        let mut procs = sample();
        sort_processes(&mut procs, SortKey::Cpu);
        // beta has the highest CPU. The 10% group is ordered by memory (900 first),
        // then case-insensitive name (Alpha.exe 100, gamma.exe 400, zeta.exe 300).
        assert_eq!(pids(&procs), vec![50, 200, 100, 400, 300]);
    }

    #[test]
    fn sort_by_memory_uses_cpu_then_name_then_pid() {
        let mut procs = sample();
        sort_processes(&mut procs, SortKey::Mem);
        // Memory 900 first, then memory 200 (100) and memory 100 (50). The three
        // processes with 200 bytes tie on memory and CPU, so name decides:
        // Alpha.exe (100), gamma.exe (400), zeta.exe (300).
        assert_eq!(pids(&procs), vec![200, 100, 400, 300, 50]);
    }

    #[test]
    fn sort_by_name_is_case_insensitive_with_exact_and_pid_tiebreaks() {
        let mut procs = vec![
            ProcessInfo::new(9, None, "alpha.exe"),
            ProcessInfo::new(3, None, "Alpha.exe"),
            ProcessInfo::new(7, None, "Beta.exe"),
            ProcessInfo::new(1, None, "aardvark.exe"),
        ];
        sort_processes(&mut procs, SortKey::Name);
        // ASCII order: "Alpha.exe" < "alpha.exe"; same case-insensitive key falls through
        // to the exact-name tiebreaker.
        assert_eq!(pids(&procs), vec![1, 3, 9, 7]);
    }

    #[test]
    fn sort_by_pid_is_ascending() {
        let mut procs = sample();
        sort_processes(&mut procs, SortKey::Pid);
        assert_eq!(pids(&procs), vec![50, 100, 200, 300, 400]);
    }

    #[test]
    fn ordering_is_independent_of_input_order() {
        let mut forward = sample();
        let mut backward = sample();
        backward.reverse();
        for key in SortKey::ALL {
            sort_processes(&mut forward, key);
            sort_processes(&mut backward, key);
            assert_eq!(pids(&forward), pids(&backward), "key {key:?}");
        }
    }

    #[test]
    fn nan_and_negative_cpu_are_treated_as_zero() {
        let mut procs = vec![
            ProcessInfo::new(1, None, "nan.exe").with_cpu(f32::NAN),
            ProcessInfo::new(2, None, "neg.exe").with_cpu(-5.0),
            ProcessInfo::new(3, None, "real.exe").with_cpu(0.5),
        ];
        sort_processes(&mut procs, SortKey::Cpu);
        // nan.exe and neg.exe sanitize to 0.0, below real.exe; the tie breaks by name.
        assert_eq!(pids(&procs), vec![3, 1, 2]);
    }

    #[test]
    fn sort_key_parses_names_and_shorthands() {
        assert_eq!("cpu".parse::<SortKey>().unwrap(), SortKey::Cpu);
        assert_eq!("MEM".parse::<SortKey>().unwrap(), SortKey::Mem);
        assert_eq!("name".parse::<SortKey>().unwrap(), SortKey::Name);
        assert_eq!("pid".parse::<SortKey>().unwrap(), SortKey::Pid);
        assert_eq!("c".parse::<SortKey>().unwrap(), SortKey::Cpu);
        assert!("bogus".parse::<SortKey>().is_err());
    }
}
