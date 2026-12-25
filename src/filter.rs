//! Case-insensitive process filtering.

use std::collections::{HashMap, HashSet};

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
    if proc.cmdline.is_empty() {
        return false;
    }
    if proc
        .cmdline
        .iter()
        .any(|arg| contains_ci(arg, needle_lower))
    {
        return true;
    }
    // Also match across argument boundaries, exactly as `cmdline_string()`
    // displays the command line (e.g. "cargo.exe build" or "build --release").
    contains_ci(&proc.cmdline.join(" "), needle_lower)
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

/// Display filter for a single process.
///
/// `winpulse list --filter chrome` puts the literal text `chrome` into
/// winpulse's own command line, which would otherwise make winpulse match its
/// own query. For `own_pid` only non-command-line fields are searched, so a
/// search for "winpulse" still finds the tool by name while a search for
/// "chrome" never returns winpulse just because of its arguments.
///
/// This single-process helper only knows about `own_pid`. Table and tree
/// display filtering also suppress the command lines of winpulse's ancestor
/// chain (wrapper shells such as `cmd /c` and `powershell -Command`); use
/// [`matches_filter_for_display_with_ignored`] or
/// [`sorted_filtered_for_display`] for that.
pub fn matches_filter_for_display(proc: &ProcessInfo, needle: &str, own_pid: u32) -> bool {
    if proc.pid == own_pid {
        matches_filter_without_cmdline(proc, needle)
    } else {
        matches_filter(proc, needle)
    }
}

/// Display filter that ignores the command line of every PID in
/// `ignored_cmdline_pids` (normally winpulse plus its ancestor chain) while
/// still searching their name, PID, user, status and executable path.
pub fn matches_filter_for_display_with_ignored(
    proc: &ProcessInfo,
    needle: &str,
    ignored_cmdline_pids: &HashSet<u32>,
) -> bool {
    if ignored_cmdline_pids.contains(&proc.pid) {
        matches_filter_without_cmdline(proc, needle)
    } else {
        matches_filter(proc, needle)
    }
}

/// Returns `own_pid` plus every ancestor reachable through `ppid` in
/// `processes`. The walk is cycle-safe and always includes `own_pid`.
///
/// Display filtering uses this set to avoid matching wrapper shells (the
/// invoking `cmd.exe`, `powershell.exe`, `python.exe`, agent host, ...) merely
/// because the query literal appears in their command line. Those processes
/// stay searchable by name, PID, user, status and executable path.
pub fn self_and_ancestor_pids(processes: &[ProcessInfo], own_pid: u32) -> HashSet<u32> {
    let parents: HashMap<u32, Option<u32>> = processes
        .iter()
        .map(|proc_info| (proc_info.pid, proc_info.ppid))
        .collect();
    let mut ignored = HashSet::new();
    let mut current = Some(own_pid);
    while let Some(pid) = current {
        if !ignored.insert(pid) {
            break;
        }
        current = parents.get(&pid).copied().flatten();
    }
    ignored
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

/// Filters and sorts for display. Ignores the command line of `own_pid` and
/// all of its ancestors (see [`self_and_ancestor_pids`]) so wrapper shells
/// such as `cmd /c "winpulse list --filter explorer"` do not match themselves;
/// their name, PID, user, status and executable path remain searchable.
pub fn sorted_filtered_for_display<'a>(
    processes: &'a [ProcessInfo],
    needle: &str,
    sort: SortKey,
    own_pid: u32,
) -> Vec<&'a ProcessInfo> {
    let ignored = self_and_ancestor_pids(processes, own_pid);
    let mut rows: Vec<&ProcessInfo> = processes
        .iter()
        .filter(|p| matches_filter_for_display_with_ignored(p, needle, &ignored))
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

    #[test]
    fn cmdline_filter_matches_across_argument_boundaries() {
        let p = ProcessInfo::new(500, Some(1), "cargo.exe").with_cmdline([
            "C:\\Users\\dev\\.cargo\\bin\\cargo.exe",
            "build",
            "--release",
        ]);
        assert!(matches_filter(&p, "bin\\cargo.exe"));
        assert!(matches_filter(&p, "BUILD"));
        assert!(matches_filter(&p, "--release"));
        // Text spanning two arguments matches the joined command line.
        assert!(matches_filter(&p, "cargo.exe build"));
        assert!(matches_filter(&p, "build --release"));
        assert!(matches_filter(&p, "BIN\\CARGO.EXE BUILD --RELEASE"));
        assert!(!matches_filter(&p, "cargo.exe test"));
    }

    #[test]
    fn display_filter_ignores_own_and_ancestor_cmdlines_but_keeps_other_cmdlines() {
        let procs = vec![
            ProcessInfo::new(100, None, "opencode-pty.exe").with_cmdline([
                "opencode-pty.exe",
                "--session",
                "wrapped",
            ]),
            ProcessInfo::new(200, Some(100), "powershell.exe").with_cmdline([
                "powershell.exe",
                "-Command",
                "winpulse list --filter explorer",
            ]),
            ProcessInfo::new(300, Some(200), "cmd.exe").with_cmdline([
                "cmd.exe",
                "/c",
                "winpulse list --filter explorer",
            ]),
            // The running winpulse process.
            ProcessInfo::new(400, Some(300), "winpulse.exe").with_cmdline([
                "winpulse.exe",
                "list",
                "--filter",
                "explorer",
            ]),
            // A real explorer process (unrelated root).
            ProcessInfo::new(500, Some(1), "explorer.exe")
                .with_cmdline(["C:\\Windows\\explorer.exe"]),
            // Sibling of winpulse under cmd.exe: its argv is NOT an ancestor and stays searchable.
            ProcessInfo::new(600, Some(300), "helper.exe").with_cmdline([
                "helper.exe",
                "--target",
                "explorer",
            ]),
            // Child of winpulse: descendants are still ordinary processes.
            ProcessInfo::new(700, Some(400), "worker.exe").with_cmdline([
                "worker.exe",
                "--job",
                "explorer",
            ]),
        ];

        let ignored = self_and_ancestor_pids(&procs, 400);
        assert_eq!(ignored, HashSet::from([100, 200, 300, 400]));

        // "explorer" must find explorer.exe, helper.exe and worker.exe, never the
        // wrapper-shell ancestor chain or winpulse itself.
        let hits: Vec<u32> = sorted_filtered_for_display(&procs, "explorer", SortKey::Pid, 400)
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![500, 600, 700]);

        // A cmdline-only needle from the wrapper invocation matches nothing.
        let hits = sorted_filtered_for_display(&procs, "--filter explorer", SortKey::Pid, 400);
        assert!(
            hits.is_empty(),
            "wrapper argv must not self-match: {hits:?}"
        );
        // Ancestors remain searchable by name/exe/PID/user/status.
        let hits: Vec<u32> = sorted_filtered_for_display(&procs, "cmd.exe", SortKey::Pid, 400)
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![300]);
        let hits: Vec<u32> = sorted_filtered_for_display(&procs, "wrapped", SortKey::Pid, 400)
            .iter()
            .map(|p| p.pid)
            .collect();
        assert!(hits.is_empty(), "ancestor-only argv text is suppressed");

        // A process that is not related to own_pid is unaffected.
        let hits: Vec<u32> = sorted_filtered_for_display(&procs, "wrapped", SortKey::Pid, 999)
            .iter()
            .map(|p| p.pid)
            .collect();
        assert_eq!(hits, vec![100]);
    }

    #[test]
    fn ancestor_walk_is_cycle_safe_and_handles_missing_parents() {
        let procs = vec![
            ProcessInfo::new(10, Some(20), "a"),
            ProcessInfo::new(20, Some(30), "b"),
            ProcessInfo::new(30, Some(10), "c"),
            ProcessInfo::new(40, Some(999), "orphan"),
        ];
        assert_eq!(
            self_and_ancestor_pids(&procs, 10),
            HashSet::from([10, 20, 30])
        );
        assert_eq!(self_and_ancestor_pids(&procs, 40), HashSet::from([40, 999]));
        assert_eq!(self_and_ancestor_pids(&procs, 777), HashSet::from([777]));
    }
}
