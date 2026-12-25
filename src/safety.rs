//! Kill safety guards.
//!
//! winpulse refuses to terminate kernel-critical PIDs or system-critical process
//! names unless the caller explicitly passes `--force`. It also protects the
//! running `winpulse` process itself (which matters for `kill --tree`, because
//! winpulse is usually a descendant of the caller's shell).

/// PIDs that are never killed without `--force`:
/// 0 = System Idle Process, 4 = System (Windows kernel).
pub const CRITICAL_PIDS: &[u32] = &[0, 4];

/// Process names that are never killed without `--force` (matched
/// case-insensitively, ignoring any directory prefix).
pub const CRITICAL_NAMES: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "memory compression",
    "secure system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "lsm.exe",
    "winlogon.exe",
    "svchost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
];

fn base_name(name: &str) -> String {
    name.trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Returns a human-readable reason when the PID or name is protected.
///
/// `None` means no critical-list rule applies (the OS may still deny access).
pub fn critical_reason(pid: u32, name: &str) -> Option<String> {
    if pid == 0 {
        return Some("PID 0 is the System Idle Process (kernel-critical)".to_string());
    }
    if pid == 4 {
        return Some("PID 4 is the System process (kernel-critical)".to_string());
    }
    let normalized = base_name(name);
    if CRITICAL_NAMES
        .iter()
        .any(|critical| *critical == normalized)
    {
        return Some(format!(
            "'{}' is on winpulse's system-critical process list",
            name.trim()
        ));
    }
    None
}

/// Checks whether killing `pid` (displayed as `name`) is allowed.
///
/// With `force == true` the critical-list check is bypassed; the operating
/// system can still refuse the termination.
pub fn check_kill(pid: u32, name: &str, force: bool) -> Result<(), String> {
    if force {
        return Ok(());
    }
    match critical_reason(pid, name) {
        Some(reason) => Err(format!(
            "refusing to kill PID {pid}: {reason}; pass --force to override"
        )),
        None => Ok(()),
    }
}

/// Full guard used before terminating a target from this process.
///
/// Refuses critical PIDs/names, and refuses to kill winpulse itself unless
/// `force` is set. The self check exists so `winpulse kill <shell-pid> --tree`
/// cannot terminate the tool halfway through its own tree walk.
pub fn guard_target(
    pid: u32,
    name: &str,
    self_pid: Option<u32>,
    force: bool,
) -> Result<(), String> {
    if force {
        return Ok(());
    }
    if Some(pid) == self_pid {
        return Err(format!(
            "refusing to kill PID {pid}: that process is winpulse itself; pass --force to override"
        ));
    }
    check_kill(pid, name, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_zero_and_four_are_critical() {
        assert!(critical_reason(0, "anything").is_some());
        assert!(critical_reason(4, "anything").is_some());
        assert!(critical_reason(1234, "anything").is_none());
    }

    #[test]
    fn critical_names_match_case_insensitively_and_with_paths() {
        assert!(critical_reason(500, "csrss.exe").is_some());
        assert!(critical_reason(501, "CSRSS.EXE").is_some());
        assert!(critical_reason(502, "System").is_some());
        assert!(critical_reason(503, "System Idle Process").is_some());
        assert!(critical_reason(504, "svchost.exe").is_some());
        assert!(critical_reason(505, "C:\\Windows\\System32\\wininit.exe").is_some());
        assert!(critical_reason(506, "LSASS.EXE").is_some());
    }

    #[test]
    fn ordinary_processes_are_not_critical() {
        for name in [
            "notepad.exe",
            "chrome.exe",
            "Code.exe",
            "cargo.exe",
            "System Informer.exe",
        ] {
            assert!(
                critical_reason(4321, name).is_none(),
                "{name} should be allowed"
            );
        }
    }

    #[test]
    fn check_kill_blocks_without_force_and_allows_with_force() {
        let err = check_kill(4, "System", false).unwrap_err();
        assert!(err.contains("PID 4"));
        assert!(err.contains("--force"));

        let err = check_kill(100, "lsass.exe", false).unwrap_err();
        assert!(err.contains("system-critical"));

        assert!(check_kill(4, "System", true).is_ok());
        assert!(check_kill(100, "lsass.exe", true).is_ok());
        assert!(check_kill(100, "notepad.exe", false).is_ok());
    }

    #[test]
    fn guard_target_blocks_self_unless_forced() {
        let err = guard_target(777, "winpulse.exe", Some(777), false).unwrap_err();
        assert!(err.contains("winpulse itself"));
        assert!(guard_target(777, "winpulse.exe", Some(777), true).is_ok());
        assert!(guard_target(778, "notepad.exe", Some(777), false).is_ok());
    }

    #[test]
    fn guard_target_blocks_critical_descendants_too() {
        let err = guard_target(4, "System", Some(777), false).unwrap_err();
        assert!(err.contains("PID 4"));
    }
}
