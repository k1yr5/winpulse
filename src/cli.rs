//! Command-line definitions for the `winpulse` binary.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::format::parse_duration;
use crate::history::MAX_HISTORY_CAPACITY;
use crate::sort::SortKey;

/// Windows Task Manager with a rewind buffer.
#[derive(Debug, Parser)]
#[command(
    name = "winpulse",
    version,
    about = "Windows Task Manager with a rewind buffer: process tree, sparklines, history, and JSON for agents.",
    long_about = "winpulse is a fast native task manager with a rewind buffer. Run it with no command for the \
interactive TUI, or use the non-interactive commands with --json to feed process data to agents and scripts."
)]
pub struct Cli {
    /// Directory for persisted history (default: %LOCALAPPDATA%\winpulse)
    #[arg(long, global = true, value_name = "DIR")]
    pub state_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Interactive task manager TUI with live sparklines and rewind (default)
    Tui(TuiArgs),
    /// Print one sorted, filtered process list
    List(ListArgs),
    /// Print the process tree
    Tree(TreeArgs),
    /// Terminate a process, optionally with all of its descendants
    Kill(KillArgs),
    /// Record CPU/memory history continuously until Ctrl+C
    Watch(WatchArgs),
    /// Rewind: print sparklines and recent samples from history.jsonl
    History(HistoryArgs),
    /// Aggregate recorded history over a time window
    Summary(SummaryArgs),
    /// One-shot top snapshot that also records a sample for the rewind buffer
    Top(TopArgs),
}

/// Sort keys exposed to clap (mapped onto the data layer's `SortKey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortArg {
    Cpu,
    Mem,
    Name,
    Pid,
}

impl From<SortArg> for SortKey {
    fn from(value: SortArg) -> Self {
        match value {
            SortArg::Cpu => SortKey::Cpu,
            SortArg::Mem => SortKey::Mem,
            SortArg::Name => SortKey::Name,
            SortArg::Pid => SortKey::Pid,
        }
    }
}

fn parse_positive_seconds(input: &str) -> Result<f64, String> {
    let value: f64 = input
        .trim()
        .parse()
        .map_err(|_| format!("'{input}' is not a number of seconds"))?;
    if !value.is_finite() || value <= 0.0 {
        return Err("interval must be a positive number of seconds".to_string());
    }
    if value > 86_400.0 {
        return Err("interval must be at most 86400 seconds".to_string());
    }
    Ok(value)
}

fn parse_since(input: &str) -> Result<String, String> {
    parse_duration(input)?;
    Ok(input.trim().to_string())
}

/// Parses `--keep`: a positive sample count no larger than
/// [`MAX_HISTORY_CAPACITY`]. Rejecting huge values at parse time keeps a typo
/// such as `--keep 1000000000` from ever reaching ring allocation.
fn parse_keep(input: &str) -> Result<u32, String> {
    let value: u32 = input.trim().parse().map_err(|_| {
        format!("'{input}' is not a valid sample count (expected 1..={MAX_HISTORY_CAPACITY})")
    })?;
    if value == 0 {
        return Err("--keep must be at least 1 sample".to_string());
    }
    if value as usize > MAX_HISTORY_CAPACITY {
        return Err(format!(
            "--keep must be at most {MAX_HISTORY_CAPACITY} samples"
        ));
    }
    Ok(value)
}

#[derive(Debug, Clone, Args)]
pub struct TuiArgs {
    /// Refresh interval in seconds
    #[arg(long, default_value = "1", value_parser = parse_positive_seconds, value_name = "SECONDS")]
    pub interval: f64,
    /// Initial sort key (keys: c = cpu, m = mem, p = pid, n = name)
    #[arg(long, value_enum, default_value = "cpu")]
    pub sort: SortArg,
    /// Initial case-insensitive search filter
    #[arg(long, default_value = "", value_name = "SUBSTR")]
    pub filter: String,
    /// Ring buffer capacity, 1..=10000 (number of samples kept in history.jsonl)
    #[arg(long, default_value_t = 720, value_parser = parse_keep, value_name = "N")]
    pub keep: u32,
    /// Run without writing samples to history.jsonl
    #[arg(long)]
    pub no_record: bool,
}

#[derive(Debug, Clone, Args)]
pub struct ListArgs {
    /// Sort key
    #[arg(long, value_enum, default_value = "cpu")]
    pub sort: SortArg,
    /// Maximum rows to print (0 = all)
    #[arg(long, default_value_t = 25, value_name = "N")]
    pub limit: usize,
    /// Case-insensitive substring filter (name, PID, user, exe, cmdline, status)
    #[arg(long, default_value = "", value_name = "SUBSTR")]
    pub filter: String,
    /// Emit JSON instead of a table
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct TreeArgs {
    /// Sibling ordering within the tree
    #[arg(long, value_enum, default_value = "pid")]
    pub sort: SortArg,
    /// Keep only matching processes and their ancestors
    #[arg(long, default_value = "", value_name = "SUBSTR")]
    pub filter: String,
    /// Emit nested JSON instead of a tree
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct KillArgs {
    /// Process ID to terminate
    pub pid: u32,
    /// Also terminate every descendant (leaves first, root last)
    #[arg(long)]
    pub tree: bool,
    /// Bypass the critical-PID/name and self-protection guards
    #[arg(long)]
    pub force: bool,
    /// Emit JSON instead of text
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct WatchArgs {
    /// Seconds between samples
    #[arg(long, default_value = "1", value_parser = parse_positive_seconds, value_name = "SECONDS")]
    pub interval: f64,
    /// Take a single sample, record it, print it, and exit
    #[arg(long)]
    pub once: bool,
    /// Track this PID every tick (repeatable or comma-separated). Default: auto top CPU + memory
    #[arg(long = "pid", value_name = "PID", value_delimiter = ',')]
    pub pids: Vec<u32>,
    /// Sort key for the human table
    #[arg(long, value_enum, default_value = "cpu")]
    pub sort: SortArg,
    /// Rows in the human table (0 = all)
    #[arg(long, default_value_t = 20, value_name = "N")]
    pub limit: usize,
    /// Case-insensitive substring filter for the human table
    #[arg(long, default_value = "", value_name = "SUBSTR")]
    pub filter: String,
    /// Emit one JSON sample per tick (JSON Lines)
    #[arg(long)]
    pub json: bool,
    /// Ring buffer capacity, 1..=10000 (samples kept in history.jsonl)
    #[arg(long, default_value_t = 720, value_parser = parse_keep, value_name = "N")]
    pub keep: u32,
}

#[derive(Debug, Clone, Args)]
pub struct HistoryArgs {
    /// Show per-process samples for this PID (default: system-level history)
    pub pid: Option<u32>,
    /// Number of most recent samples to show
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..), value_name = "N")]
    pub last: u32,
    /// Emit JSON instead of text
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct SummaryArgs {
    /// Window ending now, e.g. 60s, 5m, 1h
    #[arg(long, default_value = "60s", value_parser = parse_since, value_name = "DURATION")]
    pub since: String,
    /// Number of top tracked processes to include
    #[arg(long, default_value_t = 5, value_name = "N")]
    pub top: usize,
    /// Emit JSON instead of text
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct TopArgs {
    /// Sort key
    #[arg(long, value_enum, default_value = "cpu")]
    pub sort: SortArg,
    /// Maximum rows to print (0 = all)
    #[arg(long, default_value_t = 20, value_name = "N")]
    pub limit: usize,
    /// Case-insensitive substring filter
    #[arg(long, default_value = "", value_name = "SUBSTR")]
    pub filter: String,
    /// Emit JSON instead of a table
    #[arg(long)]
    pub json: bool,
    /// Ring buffer capacity, 1..=10000, used when recording the sample
    #[arg(long, default_value_t = 720, value_parser = parse_keep, value_name = "N")]
    pub keep: u32,
    /// Do not record this snapshot into history.jsonl
    #[arg(long)]
    pub no_record: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn no_subcommand_means_default_tui() {
        let cli = Cli::try_parse_from(["winpulse"]).unwrap();
        assert!(cli.command.is_none());
        assert!(cli.state_dir.is_none());
    }

    #[test]
    fn parses_list_options() {
        let cli = Cli::try_parse_from([
            "winpulse", "list", "--sort", "mem", "--limit", "5", "--filter", "chrome", "--json",
        ])
        .unwrap();
        assert!(cli.state_dir.is_none());
        match cli.command.unwrap() {
            Command::List(args) => {
                assert_eq!(args.sort, SortArg::Mem);
                assert_eq!(args.limit, 5);
                assert_eq!(args.filter, "chrome");
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_global_state_dir_before_or_after_subcommand() {
        let before = Cli::try_parse_from([
            "winpulse",
            "--state-dir",
            "C:\\tmp\\wp",
            "history",
            "4321",
            "--last",
            "10",
            "--json",
        ])
        .unwrap();
        assert_eq!(before.state_dir, Some(PathBuf::from("C:\\tmp\\wp")));
        match before.command.unwrap() {
            Command::History(args) => {
                assert_eq!(args.pid, Some(4321));
                assert_eq!(args.last, 10);
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let after =
            Cli::try_parse_from(["winpulse", "list", "--state-dir", "state", "--json"]).unwrap();
        assert_eq!(after.state_dir, Some(PathBuf::from("state")));
    }

    #[test]
    fn parses_watch_defaults_and_repeated_pids() {
        let cli = Cli::try_parse_from(["winpulse", "watch"]).unwrap();
        match cli.command.unwrap() {
            Command::Watch(args) => {
                assert_eq!(args.interval, 1.0);
                assert!(!args.once);
                assert!(!args.json);
                assert!(args.pids.is_empty());
                assert_eq!(args.limit, 20);
                assert_eq!(args.keep, 720);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let cli = Cli::try_parse_from([
            "winpulse",
            "watch",
            "--interval",
            "0.5",
            "--once",
            "--pid",
            "10",
            "--pid",
            "20,30",
            "--json",
        ])
        .unwrap();
        match cli.command.unwrap() {
            Command::Watch(args) => {
                assert_eq!(args.interval, 0.5);
                assert!(args.once);
                assert_eq!(args.pids, vec![10, 20, 30]);
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_kill_tree_and_force() {
        let cli = Cli::try_parse_from(["winpulse", "kill", "1234", "--tree", "--force", "--json"])
            .unwrap();
        match cli.command.unwrap() {
            Command::Kill(args) => {
                assert_eq!(args.pid, 1234);
                assert!(args.tree);
                assert!(args.force);
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_summary_since_duration() {
        let cli = Cli::try_parse_from([
            "winpulse", "summary", "--since", "5m", "--top", "3", "--json",
        ])
        .unwrap();
        match cli.command.unwrap() {
            Command::Summary(args) => {
                assert_eq!(args.since, "5m");
                assert_eq!(parse_duration(&args.since).unwrap(), 300);
                assert_eq!(args.top, 3);
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(Cli::try_parse_from(["winpulse", "watch", "--interval", "0"]).is_err());
        assert!(Cli::try_parse_from(["winpulse", "watch", "--interval", "-1"]).is_err());
        assert!(Cli::try_parse_from(["winpulse", "list", "--sort", "bogus"]).is_err());
        assert!(Cli::try_parse_from(["winpulse", "summary", "--since", "0s"]).is_err());
        assert!(Cli::try_parse_from(["winpulse", "history", "--last", "0"]).is_err());
        assert!(Cli::try_parse_from(["winpulse", "tui", "--keep", "0"]).is_err());
    }

    #[test]
    fn keep_is_bounded_for_every_command_that_accepts_it() {
        for command in ["tui", "watch", "top"] {
            for bad in [
                "0",
                "-1",
                "1.5",
                "abc",
                "10001",
                "1000000000",
                "4294967295",
                "4294967296",
            ] {
                assert!(
                    Cli::try_parse_from(["winpulse", command, "--keep", bad]).is_err(),
                    "{command} --keep {bad} should be rejected"
                );
            }
            let max = format!("{MAX_HISTORY_CAPACITY}");
            let cli = Cli::try_parse_from(["winpulse", command, "--keep", max.as_str()])
                .unwrap_or_else(|err| panic!("{command} --keep {max} should be accepted: {err}"));
            let keep = match cli.command.unwrap() {
                Command::Tui(args) => args.keep,
                Command::Watch(args) => args.keep,
                Command::Top(args) => args.keep,
                other => panic!("unexpected command: {other:?}"),
            };
            assert_eq!(keep as usize, MAX_HISTORY_CAPACITY);
        }
    }

    #[test]
    fn explicit_tui_and_tree_commands_parse() {
        let cli = Cli::try_parse_from([
            "winpulse",
            "tui",
            "--interval",
            "2",
            "--sort",
            "name",
            "--no-record",
        ])
        .unwrap();
        match cli.command.unwrap() {
            Command::Tui(args) => {
                assert_eq!(args.interval, 2.0);
                assert_eq!(args.sort, SortArg::Name);
                assert!(args.no_record);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        let cli = Cli::try_parse_from(["winpulse", "tree", "--filter", "svc", "--json"]).unwrap();
        match cli.command.unwrap() {
            Command::Tree(args) => {
                assert_eq!(args.filter, "svc");
                assert!(args.json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
