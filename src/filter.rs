//! Case-insensitive process filtering.

use crate::model::ProcessInfo;
use crate::sort::{compare_processes, SortKey};

fn normalized_needle(needle: &str) -> Option<String> {
    let trimmed = needle.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_lowercase())
    }
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

/// Matches every field except the command line.
fn matches_non_cmdline(proc: &ProcessInfo, needle_lower: &str) -> bool {
    contains_ci(&proc.name, needle_lower)
        || contains_ci(&proc.pid.to_string(), needle_lower)
        || contains_ci(&proc.status, needle_lower)
        || proc
            .user
            .as_deref()
            .is_some_and(|user| contains_ci(user, needle_lower))
        || proc
            .exe
            .as_deref()
            .is_some_and(|exe| contains_ci(exe, needle_lower))
}

fn matches_cmdline(proc: &ProcessInfo, needle_lower: &str) -> bool {
    proc.cmdline
        .iter()
        .any(|arg| contains_ci(arg, needle_lower))
}

/// Returns true when `needle` is a substring of the process name, PID, user,
/// executable path, command line or status. Matching is case-insensitive and
/// Unicode-aware. An empty (or whitespace-only) needle matches everything.
pub fn matches_filter(proc: &ProcessInfo, needle: &str) -> bool {
    let Some(needle_lower) = normalized_needle(needle) else {
        return true;
    };
    matches_non_cmdline(proc, &needle_lower) || matches_cmdline(proc, &needle_lower)
}

/// Like [`matches_filter`], but never looks at the command line.
pub fn matches_filter_without_cmdline(proc: &ProcessInfo, needle: &str) -> bool {
    match normalized_needle(needle) {
        None => true,
        Some(needle_lower) => matches_non_cmdline(proc, &needle_lower),
    }
}

/// Display filter used by the CLI and TUI.
///
/// `winpulse list --filter chrome` puts the literal text `chrome` into
/// winpulse's own command line, which would otherwise make winpulse match its
/// own query. For `own_pid` only non-command-line fields are searched, so a
/// search for "winpulse" still finds the tool by name while a search for
/// "chrome" never returns winpulse just because of its arguments.
pub fn matches_filter_for_display(proc: &ProcessInfo, needle: &str, own_pid: u32) -> bool {
    if proc.pid == own_pid {
        matches_filter_without_cmdline(proc, needle)
    } else {
        matches_filter(proc, needle)
    }
}

/// Returns all processes matching `needle`, preserving input order.
pub fn filter_processes<'a>(processes: &'a [ProcessInfo], needle: &str) -> Vec<&'a ProcessInfo> {
    processes
        .iter()
        .filter(|p| matches_filter(p, needle))
        .collect()
}

/// Filters and sorts in one pass without the self-cmdline display rule.
pub fn sorted_filtered<'a>(
    processes: &'a [ProcessInfo],
    needle: &str,
    sort: SortKey,
) -> Vec<&'a ProcessInfo> {
    let mut rows = filter_processes(processes, needle);
    rows.sort_by(|a, b| compare_processes(sort, a, b));
    rows
}

/// Filters and sorts for display, ignoring the running process's own command
/// line as described on [`matches_filter_for_display`].
pub fn sorted_filtered_for_display<'a>(
    processes: &'a [ProcessInfo],
    needle: &str,
    sort: SortKey,
    own_pid: u32,
) -> Vec<&'a ProcessInfo> {
    let mut rows: Vec<&ProcessInfo> = processes
        .iter()
        .filter(|p| matches_filter_for_display(p, needle, own_pid))
        .collect();
    rows.sort_by(|a, b| compare_processes(sort, a, b));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo::new(101, Some(1), "chrome.exe")
                .with_user("alice")
                .with_exe("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
                .with_cmdline(["chrome.exe", "--type=renderer", "--extension-process"]),
            ProcessInfo::new(202, Some(1), "notepad.exe")
                .with_user("bob")
                .with_cmdline(["notepad.exe", "C:\\notes\\todo.txt"]),
            ProcessInfo::new(303, Some(1), "rust-analyzer.exe")
                .with_status("Run")
                .with_user("alice"),
        ]
    }

    #[test]
    fn empty_needle_matches_everything() {
        let procs = fixtures();
        assert_eq!(filter_processes(&procs, "").len(), 3);
        assert_eq!(filter_processes(&procs, "   ").len(), 3);
    }

    #[test]
    fn matches_name_case_insensitively() {
        let procs = fixtures();
        let hits = filter_processes(&procs, "CHROME");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].pid, 101);
    }

    #[test]
    fn matches_command_line_and_exe_path() {
        let procs = fixtures();
        let hits: Vec<u32> = filter_processes(&procs, "--type=renderer")
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![101]);

        let hits: Vec<u32> = filter_processes(&procs, "program files\\google")
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![101]);
    }

    #[test]
    fn matches_pid_user_and_status() {
        let procs = fixtures();
        let pids = |needle: &str| -> Vec<u32> {
            filter_processes(&procs, needle)
                .iter()
                .map(|p| p.pid)
                .collect()
        };
        assert_eq!(pids("202"), vec![202]);
        assert_eq!(pids("bob"), vec![202]);
        assert_eq!(pids("alice"), vec![101, 303]);
        assert_eq!(pids("run"), vec![303]);
    }

    #[test]
    fn no_matches_returns_empty() {
        let procs = fixtures();
        assert!(filter_processes(&procs, "definitely-not-here").is_empty());
    }

    #[test]
    fn sorted_filtered_applies_sort_and_filter() {
        let procs = fixtures();
        let rows = sorted_filtered(&procs, "alice", SortKey::Pid);
        let pids: Vec<u32> = rows.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![101, 303]);

        let rows = sorted_filtered(&procs, ".exe", SortKey::Name);
        let names: Vec<&str> = rows.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["chrome.exe", "notepad.exe", "rust-analyzer.exe"]
        );
    }

    #[test]
    fn display_filter_ignores_only_the_running_process_cmdline() {
        let mut procs = fixtures();
        let pinwheel = ProcessInfo::new(777, None, "winpulse.exe").with_cmdline([
            "winpulse.exe",
            "list",
            "--filter",
            "renderer",
        ]);
        procs.push(pinwheel);

        // The literal query appears in the tool's own cmdline, so the pure
        // matcher sees it, but the display matcher must not.
        let hits = filter_processes(&procs, "renderer");
        assert_eq!(
            hits.iter().map(|p| p.pid).collect::<Vec<_>>(),
            vec![101, 777]
        );
        let hits: Vec<u32> = procs
            .iter()
            .filter(|p| matches_filter_for_display(p, "renderer", 777))
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![101]);

        // Searching the tool by name still finds it.
        let hits: Vec<u32> = sorted_filtered_for_display(&procs, "winpulse", SortKey::Pid, 777)
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![777]);

        // Another process's cmdline is still searchable.
        let hits: Vec<u32> =
            sorted_filtered_for_display(&procs, "--type=renderer", SortKey::Pid, 777)
                .iter()
                .map(|p| p.pid)
                .collect();
        assert_eq!(hits, vec![101]);
    }
}
