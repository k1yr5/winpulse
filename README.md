# winpulse

**Windows Task Manager with a rewind buffer.** See what spiked 40 seconds ago, which child process did it, and end the whole tree from one keystroke — in a native Rust TUI or from `--json` for your agents.

[![CI](https://github.com/starforge-dev/winpulse/actions/workflows/ci.yml/badge.svg)](https://github.com/starforge-dev/winpulse/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.74+](https://img.shields.io/badge/rust-1.74%2B-orange.svg)](https://www.rust-lang.org)
[![Windows 11](https://img.shields.io/badge/platform-Windows%2011-0078D6.svg)](#platform-notes)
[![Dependencies: 4](https://img.shields.io/badge/direct%20deps-4-brightgreen.svg)](#architecture)

![winpulse banner](assets/banner.svg)

```powershell
cargo install --path .     # one ~1.7 MiB binary, no admin, no service, no Electron
winpulse                   # TUI · process tree · sparklines · search · kill with confirm
winpulse history --last 60 # rewind: what was actually running when the fan spun up?
```

## Why now

December 2026 is the moment Rust Windows utilities went mainstream: the recon behind this crew logged **Argus at +14.9k stars/month, Arke at +11.1k/month, rustyfiles at +9.3k/month, and WinRust at +7.8k/month** — all native, fast, Windows-first tools. In parallel, coding agents became real operators of the desktop and started asking for clean, scriptable machine telemetry instead of screenshots of Task Manager.

`winpulse` sits where those two waves cross:

- **For humans:** a tiny native TUI with a real process forest, 60-sample CPU/memory sparklines, live search, and leaf-first kill-tree behind an explicit confirmation.
- **For agents:** every non-TUI command speaks `--json`, has deterministic sorting and exit codes, and uses a hand-rolled JSON parser/serializer — no serde, no runtime, no GUI required.
- **For the morning after the spike:** `watch`, `top`, and the TUI append samples to a bounded ring buffer on disk. `history` and `summary` read it back without winpulse running, so "what ate my CPU 40 seconds ago?" has an answer.

## Why another task manager?

Task Manager shows you the spike after it's already gone. Process Explorer is deep but live-only and GUI-only. htop-style TUIs are great but mostly live-only, in-memory, and not natively Windows. `winpulse` makes four opinionated trade-offs:

| | What you get |
| --- | --- |
| **Rewind** | A persisted ring of system CPU/memory plus tracked per-process metrics (`%LOCALAPPDATA%\winpulse\history.jsonl`, 720 samples by default). Query it with `winpulse history`, `winpulse history <pid>`, or `winpulse summary --since 5m`. |
| **Real process tree** | Built from PPID every tick. Missing parents become roots, orphaned children keep their subtrees, PID reuse is detected via start times, and parent cycles are broken at the lowest PID — so the tree never loops or panics. Tree mode keeps ancestors visible when you filter. |
| **Agent-native output** | Every non-TUI command takes `--json`; `watch --json` is JSON Lines. Stable field names, `null` instead of missing values, and structured error/refusal objects with exit code `1`. |
| **Guard-railed kills** | PID 0, PID 4, 15 system-critical names, and winpulse itself are refused unless `--force` is passed. Tree kills check every target before killing anything, then terminate leaves first and the root last. `--force` is never bound in the TUI. |

## Screenshot

Real text capture of the TUI, rendered by the `TestBackend` snapshot test (`tui::tests::text_snapshot_renders_all_panes`) against a synthetic 19-process fixture — colors omitted, layout and glyphs exact. Your terminal renders the same panes with cyan/green/yellow/red highlights.

```text
╭ WinPulse · rewind buffer───────────────────────────────────────────────────────────────────────────────────────────╮
│ CPU  62.2%  ▅▆▆▇▇▆▆▅▄▃▂▂▁▁▂▂▃▄▅▆▇▇▇▆▅▄▃▃▂▁▁▁▂▃▄▅▆▆▇▇▆▆▅▄▃▂▂▁▁▂▂▃▄▅▆▇▇▇▆▅                                           │
│ MEM  44.8%  ▆▆▆▆▅▅▄▄▄▃▃▄▄▄▅▅▆▆▆▆▆▆▅▅▄▄▄▃▃▄▄▄▅▅▆▆▆▆▆▅▅▄▄▄▃▃▄▄▄▅▅▆▆▆▆▆▅▅▅▄                                           │
│ 19 procs · sort cpu ▼ · tree on · rewind 60/720 · 1s refresh                                                       │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯
╭ Processes · sort cpu ▼ ────────────────────────────────────────────────╮╭ Process ─────────────────────────────────╮
│      PID NAME                              CPU% ▼        MEM USER      ││chrome.exe                                │
│     1500 Code.exe                            5.5%  534.0 MiB alice     ││PID     1400 (parent 1000)                │
│     1501 └─ rust-analyzer.exe                9.5%  352.0 MiB alice     ││Status  Run                               │
│     1600 Spotify.exe                         4.1%  252.0 MiB alice     ││User    alice                             │
│        4 System                              0.2%  144.0 KiB SYSTEM    ││CPU     18.6%                             │
│      300 └─ smss.exe                         0.1%    1.2 MiB SYSTEM    ││Memory  691.0 MiB (2.1% of RAM)           │
│      400    ├─ csrss.exe                     0.2%    5.3 MiB SYSTEM    ││Started 2026-12-25 13:00:00 UTC (1h 30m)  │
│      500    └─ wininit.exe                   0.0%    6.6 MiB SYSTEM    ││                                          │
│     1000       ├─ explorer.exe               1.4%  118.0 MiB alice     ││REWIND · last 60 samples                  │
│▶    1400       │  ├─ chrome.exe             18.6%  691.0 MiB alice     ││CPU  ▂▂▂▃▃▃▄▄▄▄▄▄▄▃▃▃▂▂▂▂▃▃▃▄▄▄▄▄▄▄▄▃▃▃▂▂▂│
│     1401       │  │  ├─ chrome.exe           6.2%  318.0 MiB alice     ││MEM  ███▇▇▇▇▇▇▇███████████▇▇▇▇▇▇▇█████████│
│     1402       │  │  └─ chrome.exe           5.2%  274.0 MiB alice     ││                                          │
│     1100       │  ├─ WindowsTerminal.exe     2.1%  146.0 MiB alice     ││EXE                                       │
│     1200       │  │  └─ pwsh.exe             1.1%   82.0 MiB alice     ││C:\Program                                │
│     1300       │  │     └─ cargo.exe        51.6%  238.0 MiB alice     ││Files\Google\Chrome\Application\chrome.exe│
│     1310       │  │        └─ rustc.exe     72.6%  486.0 MiB alice     ││                                          │
│     1700       │  └─ notepad.exe             0.2%   19.0 MiB alice     ││CMD                                       │
│      600       ├─ services.exe               0.4%   12.1 MiB SYSTEM    ││C:\Program                                │
│      800       └─ lsass.exe                  0.3%   17.8 MiB SYSTEM    ││Files\Google\Chrome\Application\chrome.exe│
│        0 System Idle Process                 0.0%    8.0 KiB SYSTEM    ││--profile-directory=Default               │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
│                                                                        ││                                          │
╰────────────────────────────────────────────────────────────────────────╯╰──────────────────────────────────────────╯
 ↑↓/PgUp/PgDn select · c/m/p/n sort · t tree · / search · k kill · r refresh · q quit
```

The header shows two 60-sample sparklines (system CPU and memory). `t` toggles the tree; the detail pane carries PID, parent, status, user, CPU, memory, absolute start time, executable, command line, and a 60-sample per-process rewind sparkline. The layout switches from side-by-side to stacked below 118 columns. Regenerate the capture with:

```powershell
$env:WINPULSE_DUMP_TUI = "$env:TEMP\winpulse-tui.txt"
cargo test --lib tui::tests::text_snapshot_renders_all_panes
```

## Install

**From source (works today):**

```powershell
git clone https://github.com/starforge-dev/winpulse.git
cd winpulse
cargo install --path .
# or, without cloning:
cargo install --git https://github.com/starforge-dev/winpulse
```

Or build an optimized binary and copy it anywhere on `PATH`:

```powershell
cargo build --release --locked
Copy-Item .\target\release\winpulse.exe "$env:USERPROFILE\bin\winpulse.exe"
```

Requirements: Rust 1.74+ to build; Windows 10/11 x64 to run (primary target: Windows 11). Measured size of the stripped release binary on this machine: **1,815,040 bytes (~1.7 MiB)**. No admin rights, service, installer, or network access.

**Package-manager hints (manifests are on the roadmap, not published yet):**

```powershell
# Roadmap: Scoop manifest in a bucket — use cargo install until then
scoop install winpulse

# Roadmap: WinGet manifest — use cargo install until then
winget install starforge.WinPulse
```

Prefer a prebuilt archive? Roadmap item; watch releases or build from source today.

## 30-second quickstart

```powershell
winpulse                               # 1. TUI — default when no command is given
winpulse list --limit 10               # 2. one-shot table, sorted by CPU
winpulse tree --filter svchost         # 3. pruned forest (matches + ancestors)
winpulse watch --once                  # 4. record one sample and print it
winpulse watch                         # 5. keep recording every second (Ctrl+C to stop)
#    ... reproduce the spike, wait, then press Ctrl+C ...
winpulse history --last 60             # 6. rewind: sparklines + table of the last 60 samples
winpulse history 884 --last 60        # 7. rewind one tracked PID
winpulse summary --since 5m            # 8. avg / min / peak + busiest tracked processes
```

Which PIDs get tracked?

- `winpulse watch` with no `--pid`: automatically the **top 10 by CPU plus the top 5 by memory** each tick.
- `winpulse watch --pid 18444 --pid 884` (repeatable, or comma-separated): exactly those PIDs.
- `winpulse top`: auto selection (one sample recorded; skip with `--no-record`).
- TUI: whichever process is selected on each tick (use `/` to find it, or start with `--filter`/`--sort`).
- `winpulse history <pid>` only finds PIDs that were tracked in the requested window; the error lists what *was* tracked, and `watch --pid <pid>` pins it next time.

## Commands

`winpulse` with no subcommand starts the TUI. All non-TUI commands accept `--json`. `--state-dir DIR` is global (before or after the subcommand) and overrides the default state directory.

| Command | What it does | Flags (defaults) | `--json` |
| --- | --- | --- | --- |
| `tui` | Interactive task manager with live sparklines, tree toggle, search, confirm-kill, and detail pane. Records the selected process each tick. | `--interval SECONDS` (1), `--sort cpu\|mem\|name\|pid` (cpu), `--filter SUBSTR`, `--keep N` (720; 1–10,000), `--no-record` | - |
| `list` | One sorted, filtered process table; never writes history. | `--sort cpu\|mem\|name\|pid` (cpu), `--limit N` (25; `0` = all), `--filter SUBSTR` | ✅ single document |
| `tree` | Process forest with box-drawing prefixes. Filters keep matches and their ancestors, with prefixes recomputed for the pruned tree. | `--sort cpu\|mem\|name\|pid` (pid), `--filter SUBSTR` | ✅ nested roots + subtree totals |
| `kill <pid>` | Terminate one process, or a whole subtree leaves-first. Guards run before anything is killed. | `--tree`, `--force`, `--json` | ✅ results / refusal object |
| `watch` | Continuously record samples to `history.jsonl` and display the top table (or stream JSON). First sample warms up for 200 ms so CPU deltas are meaningful. | `--interval SECONDS` (1), `--once`, `--pid PID[,PID]` (repeatable), `--sort` (cpu), `--limit N` (20; 0 = all), `--filter SUBSTR`, `--keep N` (720; 1–10,000), `--json` | ✅ JSON Lines; `--once` = one line |
| `history [pid]` | Rewind buffer reader. Without PID: system sparklines + one row per sample. With PID: per-process sparklines, stats, and rows. | `--last N` (60), `--json` | ✅ system or process document |
| `summary` | Aggregates history samples in `[now − since, now]`: CPU avg/min/peak/last, memory stats, process-count stats, top tracked processes by average CPU. | `--since DURATION` (`60s`; supports `s`, `m`, `h`, `d`), `--top N` (5), `--json` | ✅ summary document |
| `top` | One-shot snapshot like `list`, plus records one auto-tracked rewind sample. Prints a warning to stderr if recording fails. | `--sort` (cpu), `--limit N` (20; 0 = all), `--filter SUBSTR`, `--keep N` (720; 1–10,000), `--no-record`, `--json` | ✅ list shape + `recorded`/`history_path` |

Examples: `winpulse list --sort mem --limit 0 --filter python --json`, `winpulse tree --sort cpu --filter chrome`, `winpulse watch --interval 0.5 --pid 18444 --pid 884`, `winpulse summary --since 1h --top 10 --json`.

**Filtering** is a case-insensitive, Unicode-aware substring match over name, PID, user, status, executable path, and command line. Command-line matching checks each argument and the joined `cmdline_string()`, so phrases spanning arguments (for example `cargo.exe build` or `build --release`) match. The user-facing filter deliberately ignores the command line of winpulse **and its ancestor chain**: typing `winpulse list --filter chrome` puts `chrome` into winpulse's argv, and running it through a wrapper such as `cmd /c "winpulse ... --filter chrome"` or `powershell -Command "winpulse ... --filter chrome"` puts it into the wrapper shell's argv too. Command-line-only matches from winpulse and those ancestors are suppressed so `--filter X` never returns the shell you ran it from; those processes remain searchable by name, PID, user, status, and executable path, and unrelated processes' command lines stay searchable. Filtering for `winpulse` still finds the tool by name. In human-readable output, control characters in filters, process names, and history data are escaped (ESC becomes `\u{1b}`, LF becomes `\n`), so they cannot inject terminal escape sequences or forge lines; `--json` output keeps the raw value JSON-escaped.

### TUI keys

| Key | Action |
| --- | --- |
| `↑` / `↓`, `PgUp` / `PgDn`, `Home` / `End` | Move selection (selection follows the PID across refreshes and sort/tree toggles). |
| `c` / `m` / `p` / `n` | Sort by CPU (desc), memory (desc), PID (asc), name (asc, case-insensitive). |
| `t` | Toggle flat table ↔ process tree (tree prefixes, CPU-sorted siblings by default). |
| `/` | Live search. Typing filters as you go; `Enter` keeps the filter; `Esc` restores the previous filter. |
| `Esc` (normal mode) | Clear the active filter. |
| `k` | Refuse immediately for critical/self PIDs, otherwise open a confirmation popup: `y` kills the process, `t` kills its whole tree (guards every node first), `n`/`Esc` cancels. |
| `r` | Refresh immediately instead of waiting for the interval. |
| `q` / `Ctrl+C` | Quit; the terminal is restored via ratatui's panic hook and a drop guard. |

The confirmation popup never offers `--force`. For a critical process, the TUI shows the refusal reason in the status line and does not open the popup.

## Rewind buffer

While `watch` runs, the TUI is open, or `top` takes a snapshot, winpulse keeps a ring buffer of system-level and tracked per-process metrics and persists it:

- **Default path:** `%LOCALAPPDATA%\winpulse\history.jsonl` (non-Windows fallbacks: `$XDG_STATE_HOME/winpulse`, `~/.local/state/winpulse`, else `<temp>/winpulse`).
- **Override:** `--state-dir DIR` → `<DIR>\history.jsonl`.
- **Capacity:** 720 samples by default (`--keep N`, allowed range 1–10,000), i.e. about 12 minutes at the default 1 s interval. History depth is bounded; the oldest sample is evicted when the ring is full, and the rewritten file contains at most `N` lines.
- **Format:** JSON Lines, one compact object per sample:

```json
{"ts":1798171087,"cpu_percent":25.63,"mem_used_bytes":13851234304,"mem_total_bytes":17102135296,"process_count":274,"tracked":[{"pid":18444,"name":"python.exe","cpu_percent":100.0,"memory_bytes":1601232896}]}
```

- **Durability:** writes go to a sibling temp file and are atomically renamed over `history.jsonl`; parent directories are created on demand. On read, blank and malformed lines are skipped so one torn line cannot hide the rest of the ring. There is no cross-process lock: if two recorders write at the same instant, the last atomic rename wins (the file is never half-written).
- **What is stored:** timestamps (Unix seconds), system CPU/memory/process count, and `pid`, `name`, `cpu_percent`, `memory_bytes` for tracked processes only. Executable paths, command lines, and users are **not** written to history.
- **Identity caveat:** per-process history is keyed by PID. If Windows reuses a PID during the window, the new process's samples continue under the same PID. `summary` uses the latest name seen.

Real smoke output from a short recording on this Windows 11 machine (temp state dir, two pinned samples + one auto-tracked sample):

```text
> winpulse history --last 5 --state-dir $env:TEMP\winpulse-smoke-state
winpulse rewind · system · 3 samples · 2026-12-25 03:58:07 UTC → 2026-12-25 03:58:08 UTC
history: C:\Users\k1yr5\AppData\Local\Temp\winpulse-smoke-state\history.jsonl
CPU  25.3%  ▃▃▃
MEM  80.9%  ▇▇▇

TIME (UTC)   CPU%  MEM USED   MEM%  PROCS
03:58:07    25.6%  12.9 GiB  81.1%    274
03:58:08    23.6%  12.9 GiB  81.1%    274
03:58:08    25.3%  12.9 GiB  80.9%    274

> winpulse history 2816 --last 5 --state-dir $env:TEMP\winpulse-smoke-state
winpulse rewind · pid 2816 · powershell.exe · 2 samples · 2026-12-25 03:58:07 UTC → 2026-12-25 03:58:08 UTC
history: C:\Users\k1yr5\AppData\Local\Temp\winpulse-smoke-state\history.jsonl
CPU  avg 0.0%  peak 0.0%  last 0.0%  ▁▁
MEM  avg 59.2 MiB  peak 59.3 MiB  last 59.3 MiB  ██

TIME (UTC)  CPU%       MEM
03:58:07    0.0%  59.1 MiB
03:58:08    0.0%  59.3 MiB

> winpulse summary --since 1m --state-dir $env:TEMP\winpulse-smoke-state
winpulse summary · last 60s · 3 samples · 2026-12-25 03:58:07 UTC → 2026-12-25 03:58:08 UTC
history: C:\Users\k1yr5\AppData\Local\Temp\winpulse-smoke-state\history.jsonl

CPU    avg 24.8%  min 23.6%  peak 25.6%  last 25.3%
       ▃▃▃
MEM    avg 81.0%  peak 81.1%  avg 12.9 GiB  peak 12.9 GiB / 15.9 GiB
       ▇▇▇
PROCS  avg 274.0  peak 274

TOP TRACKED PROCESSES BY AVG CPU
  PID  NAME          SAMPLES  AVG CPU  PEAK CPU    AVG MEM   PEAK MEM
18444  python.exe          1   100.0%    100.0%    1.8 GiB    1.8 GiB
18984  Discord.exe         1    13.3%     13.3%  827.9 MiB  827.9 MiB
  884  opencode.exe        1    13.3%     13.3%  764.8 MiB  764.8 MiB
21636  conhost.exe         1     6.7%      6.7%   17.0 MiB   17.0 MiB
 8168  chrome.exe          1     0.0%      0.0%  572.5 MiB  572.5 MiB
```

`summary --since` only counts samples inside the window; if nothing is recent enough it exits `1` and tells you how old the newest sample is (and when it was taken). Sparklines use the eight Unicode blocks `▁▂▃▄▅▆▇█`; system CPU and memory sparklines use a fixed 0–100% scale, per-process CPU expands beyond 100% when a multi-threaded process does, and per-process memory is auto-scaled.

## `--json` for agents

Every non-TUI command supports `--json` and prints one compact document per invocation (except continuous `watch --json`, which is JSON Lines, one sample per tick). Agent-relevant behavior:

- **Exit codes:** `0` success, `1` error or refusal (clap usage errors exit `2`). With `--json`, failures are still valid JSON on stdout with `"error"` so an agent can parse one stream.
- **No self-matches:** display filters ignore the command line of winpulse and its ancestor chain — wrapper shells such as `cmd /c` and `powershell -Command` do not match the query literal in their own argv (see [Commands](#commands)).
- **Stable fields:** field names and order are deterministic; optional values are JSON `null`, never omitted. Numbers are rounded to two decimals where they come from `f32` CPU measurements; byte counts and timestamps are integers, and `u64` values above `i64::MAX` are emitted with exact digits (never rounded through `f64`). `history <pid> --json` and `summary --json` use the same floor-division rule for `avg_memory_bytes`.
- **Safe defaults:** `kill --json` refuses critical PIDs/names with `"refused": true` and an empty `results` array. Never pass `--force` from automation.
- **Headless rewind:** `history`, `history <pid>`, `summary`, `kill`, `list`, `tree`, and `top` never need the TUI or another daemon.

### Real smoke run

```powershell
> .\target\release\winpulse.exe list --limit 5 --json
```

Exit code `0`, measured on this Windows 11 machine on 2026-12-25 while several parallel builds were running (`ts` and aggregates verbatim; long command lines elided in this README; every row has the full schema below):

```json
{
  "ts": 1798171862,
  "sort": "cpu",
  "filter": null,
  "limit": 5,
  "total_processes": 280,
  "matched": 280,
  "count": 5,
  "system": {
    "cpu_percent": 39.03,
    "mem_used_bytes": 16035954688,
    "mem_total_bytes": 17102135296,
    "mem_percent": 93.77,
    "process_count": 280,
    "uptime_seconds": 133896
  },
  "processes": [
    {"pid": 18444, "ppid": 17428, "name": "python.exe", "exe": "C:\\Users\\k1yr5\\AppData\\Local\\Programs\\Python\\Python312\\python.exe", "cmdline": ["…"], "status": "Run", "cpu_percent": 164.29, "memory_bytes": 4278603776, "start_time": 1798170944, "user": "k1yr5"},
    {"pid": 16912, "ppid": 16952, "name": "rustc.exe", "exe": "C:\\Users\\k1yr5\\.rustup\\toolchains\\stable-x86_64-pc-windows-msvc\\bin\\rustc.exe", "cmdline": ["…"], "status": "Run", "cpu_percent": 100.0, "memory_bytes": 1764925440, "start_time": 1798171822, "user": "k1yr5"},
    {"pid": 884, "ppid": 20612, "name": "opencode.exe", "exe": "C:\\Users\\k1yr5\\AppData\\Roaming\\npm\\node_modules\\@opencode\\cli\\bin\\opencode.exe", "cmdline": ["…"], "status": "Run", "cpu_percent": 20.0, "memory_bytes": 950222848, "start_time": 1798152628, "user": "k1yr5"},
    {"pid": 18984, "ppid": 28048, "name": "Discord.exe", "exe": "C:\\Users\\k1yr5\\AppData\\Local\\Discord\\app-1.0.9275\\Discord.exe", "cmdline": ["…"], "status": "Run", "cpu_percent": 20.0, "memory_bytes": 789327872, "start_time": 1798165243, "user": "k1yr5"},
    {"pid": 28028, "ppid": 20060, "name": "winpulse.exe", "exe": "C:\\Users\\k1yr5\\starforge\\winpulse\\target\\release\\winpulse.exe", "cmdline": ["…"], "status": "Run", "cpu_percent": 7.14, "memory_bytes": 15056896, "start_time": 1798171861, "user": "k1yr5"}
  ]
}
```

The live process's `cmdline` is a JSON array of argument strings (for example `["winpulse.exe","list","--limit","5","--json"]`), `exe`/`user`/`ppid` may be `null` for protected processes, and `cpu_percent` can exceed `100` because 100% = one logical core.

### JSON shapes at a glance

| Command | Top-level shape |
| --- | --- |
| `list --json` | `ts, sort, filter, limit, total_processes, matched, count, system, processes[]` |
| `top --json` | same as `list` plus `recorded` (bool) and `history_path` (string or `null`) |
| `tree --json` | `ts, sort, filter, total_processes, count, system, roots[]`; each node is a process object plus `subtree_cpu_percent`, `subtree_memory_bytes`, `subtree_process_count`, `children[]` |
| `watch --once --json` | one history sample (below); continuous mode = one sample per line |
| `history --json` | `scope:"system", pid:null, count, from_ts, to_ts, sparkline_cpu, sparkline_mem, samples[]` |
| `history <pid> --json` | `scope:"process", pid, name, count, from_ts, to_ts, sparkline_cpu, sparkline_memory, avg_cpu_percent, peak_cpu_percent, avg_memory_bytes, peak_memory_bytes, samples[{ts,name,cpu_percent,memory_bytes}]` |
| `summary --json` | `window_seconds, from_ts, to_ts, samples, system{cpu{avg,min,peak,last}, memory{avg_percent,peak_percent,avg_used_bytes,peak_used_bytes,last_used_bytes,total_bytes}, process_count{avg,peak}, sparkline_cpu, sparkline_mem}, processes[{pid,name,samples,avg_cpu_percent,peak_cpu_percent,avg_memory_bytes,peak_memory_bytes}]` |
| `kill --json` (success/attempt) | `ok, requested_pid, tree, force, refused:false, killed, total, results[{pid,name,ok,error}]` |
| `kill --json` (refused / not found) | `error, ok:false, requested_pid, tree, force, refused:true\|false, results:[]` |
| any JSON error | `error` plus command-specific context (for example `samples:[]`, `window_seconds`, `pid`) |

### Agent recipes

PowerShell, one snapshot → triage hot processes:

```powershell
$snap = winpulse list --json --limit 50 | ConvertFrom-Json
$hot  = $snap.processes | Where-Object { $_.cpu_percent -ge 25 }
$hot  | Select-Object pid, ppid, name, cpu_percent, memory_bytes | ConvertTo-Json -Depth 4

# Trace who owns a hot process, with ancestors:
winpulse tree --json --filter $hot[0].name | ConvertFrom-Json | ConvertTo-Json -Depth 12
```

Python, record then summarize a spike (stdlib only):

```powershell
winpulse watch --once --json | Out-File -Encoding utf8 sample.jsonl
winpulse summary --since 60s --json | ConvertFrom-Json | Select-Object -ExpandProperty processes
```

Prompt block for a coding agent:

```text
You are diagnosing a slow Windows 11 machine with winpulse on PATH.
1. Run `winpulse top --json --limit 30` and inspect `system` plus the `processes` array.
2. For any process above 25% CPU, run `winpulse tree --json --filter <name>` to find its parent/children.
3. Use `winpulse watch --once --json` a few times, then `winpulse summary --since 5m --json` and
   `winpulse history <pid> --json --last 30` to describe what changed.
4. Only suggest `winpulse kill <pid> --tree --json` for non-critical processes you can name and justify.
   Never pass --force. Treat refusal objects as final.
Output: likely culprit, evidence (PIDs, CPU/memory numbers, timeline), and one safe next action.
```

More copy-paste recipes: [`extras/agent-recipes.md`](extras/agent-recipes.md) (ten PowerShell recipes), [`examples/rewind-report.py`](examples/rewind-report.py), [`examples/triage.ps1`](examples/triage.ps1), and [`examples/library_usage.rs`](examples/library_usage.rs).

## Safety

Killing processes is the one destructive thing winpulse does, so the rules live in one small module (`src/safety.rs`) and every path goes through them:

- **Critical PIDs:** `0` (System Idle Process) and `4` (System) are always refused unless `--force`.
- **Critical names** (case-insensitive, path prefix stripped): `system`, `system idle process`, `registry`, `memory compression`, `secure system`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `lsm.exe`, `winlogon.exe`, `svchost.exe`, `dwm.exe`, `fontdrvhost.exe`.
- **Self-protection:** winpulse refuses to kill its own PID unless `--force`. This matters for `winpulse kill <shell-pid> --tree`, where winpulse is usually a descendant of the target tree.
- **Tree kills are all-or-nothing at the guard stage:** `kill --tree` computes the post-order target list (descendants first, root last), checks **every** target before the first termination, and aborts with nothing killed if any target is refused. Then it terminates in that order so orphaning does not let children escape.
- **`--force` is explicit and never automatic:** it bypasses only winpulse's guard list. Windows can still refuse (access denied, protected process); those failures are reported per PID, and the command exits `1` if any target failed.
- **TUI confirmation:** `k` never kills immediately. `y` kills one process, `t` kills the tree (all nodes guarded first), `n`/`Esc` cancels. The TUI has no force key.
- **No auto-elevation, no UAC prompts, no credentials:** a standard user can view processes and history; elevated or protected processes may hide metadata or refuse termination. That is Windows protecting them.

Refusal example (verbatim from the smoke run; exit code `1`, nothing terminated):

```json
{"error":"refusing to kill PID 148: 'Registry' is on winpulse's system-critical process list; pass --force to override","ok":false,"requested_pid":4,"tree":true,"force":false,"refused":true,"results":[]}
```

## Architecture

```text
src/
  model.rs        ProcessInfo, SystemMetrics, Snapshot — plain data, no OS calls
  tree.rs         orphan / PID-reuse / cycle-safe forest builder, tree prefixes, pruned flatten
  sort.rs         SortKey (cpu/mem/name/pid) + total-order comparators ending in PID
  filter.rs       case-insensitive matching + self-cmdline display rule
  aggregate.rs    subtree CPU/memory/process-count totals
  ring.rs         fixed-capacity RingBuffer<T>
  history.rs      HistorySample, tracked-PID selection, per-process extraction/stats
  summary.rs      windowed avg/min/peak aggregation and top-process ranking
  sparkline.rs    eight-level Unicode block sparkline renderer
  format.rs       bytes, duration, percent, UTC date/time, duration parser, truncation
  json.rs         hand-rolled JsonValue, serializer, recursive-descent parser, schema builders
  safety.rs       critical PID/name lists, kill guards
  store.rs        history.jsonl load / atomic save / HistoryStore ring
  collector.rs    the only sysinfo caller: snapshots + kill_many
  cli.rs          clap parser, defaults and validation
  commands.rs     list / tree / kill / watch / history / summary / top + dispatch
  render.rs       text tables, history and summary rendering
  tui.rs          ratatui TUI, event loop, TestBackend snapshot tests
  main.rs         entry point
examples/         library_usage.rs, rewind-report.py, triage.ps1
tests/cli.rs      binary-level integration tests (isolated --state-dir, never kills real processes)
```

**Data flow**

1. `Collector` refreshes `sysinfo` (200 ms warm-up on first tick) and maps OS records into `Snapshot { timestamp, system, processes }`. Rows are sorted by PID before leaving the collector.
2. The pure data layer resolves the forest, sorts with deterministic tiebreakers, filters, and aggregates subtrees. Nothing above `collector.rs` knows about Windows.
3. Commands either render a table/JSON snapshot or feed a `HistorySample` into `HistoryStore`: push into the ring, evict the oldest if full, serialize the whole ring, write temp, rename over `history.jsonl`.
4. `history` reloads the ring and extracts either system series or per-process series for a PID; `summary` filters by timestamp, aggregates, and ranks tracked processes. The TUI keeps a 60-sample header ring and a 60-sample per-process series for every live process in memory while persisting the selected process each tick.

**Dependencies (4 direct):** [`sysinfo`](https://crates.io/crates/sysinfo) 0.30 (process/memory/CPU collection, default features off), [`ratatui`](https://crates.io/crates/ratatui) 0.29 (TUI, crossterm-only features), [`crossterm`](https://crates.io/crates/crossterm) 0.28 (terminal backend/events), [`clap`](https://crates.io/crates/clap) 4.5 with `derive` (CLI). No serde, tokio, chrono, or anyhow; JSON and date math are hand-rolled. No `unsafe` in winpulse code. Release profile: thin LTO, one codegen unit, stripped.

**Tests:** `cargo test` covers tree building (orphans, cycles, duplicate PIDs, PID reuse, prefixes, pruned filters), sorting tiebreakers, filtering (self-cmdline and wrapper-ancestor rules, phrases spanning arguments), sparkline levels/tails, formatters and UTC dates, ring buffer eviction, history store persistence/corruption tolerance, subtree aggregation, summary aggregation, consistent byte-average rounding, JSON parser/serializer/schema round-trips (including exact `u64` digits above `i64::MAX` and non-saturating integer accessors), critical-PID/self guards, TUI key handling and TestBackend snapshots, `--keep` bounds, control-character escaping, invalid state paths, BOM/invalid-UTF-8 history files, plus 13 binary-level integration tests. The live collector test checks the current process appears in a real snapshot; integration tests guard against killing anything real.

**CI:** `.github/workflows/ci.yml` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, and `cargo build --release --locked` on `windows-latest` and `ubuntu-latest`.

## Comparison

Snapshot: 2026-12-25. Task Manager and Argus cells summarize their public docs/behavior at that date; Argus is a moving target, so check upstream. The full six-tool matrix (adding WinRust's task manager plugin, Process Explorer, and htop-style TUIs) lives in [`docs/COMPARISON.md`](docs/COMPARISON.md).

| | Windows Task Manager | Argus | **winpulse** |
| --- | --- | --- | --- |
| Interface | GUI, preinstalled | Native GUI (30-day history, sensors, ports, services, MCP) | Terminal TUI + scriptable CLI |
| Process tree | Expandable app groups, not a full parent-PID forest | Apps / Tree / List / Distribution views | Parent-PID forest; flat ↔ tree toggle; pruned filter keeps ancestors; orphan/cycle-safe |
| Per-process sparklines | System graphs only | GPU-drawn charts | 60-sample header + per-selected-process detail |
| Look back after a spike | System Performance graphs (~60 s), no per-process rewind | 30 days of retained history in the GUI | 720-sample persisted JSONL ring (~12 min at 1 s), queryable offline per PID and windowed |
| Search / filter | GUI filter box | Built-in filters | `/` live search in TUI, `--filter` on CLI, ancestors preserved in tree mode |
| Kill tree | End task on app group | End process tree | Leaves-first subtree kill; every target guarded before anything is killed |
| Agent access | None | Read-only MCP server (opt-in, GUI must be running) | `--json` on every non-TUI command; exit-code + error-object contract; recipes for PowerShell/Python |
| Headless rewind / JSON without a GUI | ❌ | ❌ (MCP needs the GUI) | ✅ |
| Install / footprint | Built into Windows | Installer (~15 MiB) or portable (~61 MiB), optional service | One ~1.7 MiB binary, 4 direct crates, no admin |
| License | Proprietary, bundled with Windows | AGPL-3.0 | MIT |

**Where winpulse loses (honestly):** Argus keeps 30 days of rich history and has GPU/handles/ports/services/MCP depth; Task Manager has GPU, disk, network, services, startup apps, and is already installed; Process Explorer remains the inspection king. winpulse has no GPU/disk/network/handle/thread columns, no GUI, no built-in MCP server, and a 720-sample default ring. It is a complement for terminal-first people and agents, not a replacement for Task Manager or Argus.

## Platform notes & limitations

- **Primary target:** Windows 11 (Windows 10 should work). Windows 11 x64 is what the smoke tests and release build were run on; Windows 10 is not separately verified.
- **Cross-platform compile:** the data layer is OS-agnostic and `sysinfo` supports Linux/macOS, so the code builds and the test suite is designed to run there; CI runs it on Ubuntu as well. Non-Windows state falls back to XDG/HOME paths. This is not a promise of first-class Unix process semantics.
- **CPU units:** system CPU is clamped to 0–100%. Per-process CPU is sysinfo's raw value where **100% = one logical core**, so a busy multi-threaded process can exceed 100% (you will see 120–200% values on multi-core machines, as in the smoke output).
- **Protected processes:** Windows hides metadata for some processes to standard users; `exe`, `cmdline`, or `user` may be empty/`null`, and a few protected processes report implausible start times. winpulse displays an unknown age as `-` (and `Started: unknown` in the TUI) rather than "20812d".
- **History scope:** only system-level metrics plus tracked PIDs are stored; per-process tracking is bounded (top 10 CPU + top 5 memory by default, explicit `--pid` for precision, selected row in the TUI). PID reuse is indistinguishable inside the ring. There is no disk, GPU, network, thread, handle, service, or startup data.
- **Concurrent writers:** atomic rename prevents torn files, but there is no lock file; running `watch` in two terminals against the same state dir makes the last writer win. Use separate `--state-dir` values or one recorder.
- **Not included:** elevation, suspend/resume, priority/affinity controls, multi-select actions, GPU/disk/network columns, built-in MCP server, GUI, installer, telemetry (none is collected or sent anywhere).

## Roadmap

**v0.1.0 — this release**
TUI (sortable table, tree toggle, `/` search, confirm-kill, detail pane, 60-sample header sparklines, configurable interval); `list`, `tree`, `kill`, `watch`, `history`, `summary`, `top`; hand-rolled JSON everywhere; persisted atomic ring buffer; orphan/cycle-safe tree; subtree aggregation; critical-PID/name/self guards; 147 tests; Windows + Ubuntu CI.

**v0.2 — near term**
- Config file + TUI themes and high-contrast preset (aligning with the previews in `extras/themes/`).
- Optional per-process disk I/O and network rates, plus additive JSON fields.
- Process-instance identity in history (`pid + start_time`) so PID reuse can be separated.
- `winpulse replay` timeline scrubber over `history.jsonl` (step/play through recorded samples in a TUI view).
- CSV/NDJSON export flags for `list`; configurable history retention policy beyond a simple ring.
- Scoop manifest and WinGet manifest; signed release archives and checksums.

**v0.3 — later**
- ETW-backed CPU/wakeup attribution on Windows.
- Optional read-only MCP shim over the JSON CLI (community contribution welcome).
- Alert rules (`--notify` thresholds) and baseline comparison in `summary`.
- Prometheus/OpenMetrics exporter.

**Non-goals:** GUI replacement, kernel driver, auto-elevation, handle/DLL/thread inspection, becoming Process Explorer or Argus. We stay small, terminal-first, and scriptable.

## Documentation map

- [`docs/SHOWCASE.md`](docs/SHOWCASE.md) — five end-to-end workflows with example outputs.
- [`docs/COMPARISON.md`](docs/COMPARISON.md) — honest six-tool comparison, including where winpulse loses.
- [`docs/FAQ.md`](docs/FAQ.md) — admin rights, history contents, CPU units, kill behavior, and more.
- [`docs/DEMO_SCRIPT.md`](docs/DEMO_SCRIPT.md) — shot-by-shot terminal demo script.
- [`docs/PITCH.md`](docs/PITCH.md) — taglines and short blurbs.
- [`extras/agent-recipes.md`](extras/agent-recipes.md) — ten PowerShell recipes for agents.
- [`extras/keybinding-cheatsheet.md`](extras/keybinding-cheatsheet.md) — TUI keys reference (`src/tui.rs` is the source of truth).
- [`SECURITY.md`](SECURITY.md) — threat model and reporting policy. [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) — community standards.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — build, test, design rules, and PR checklist.
- [`launch/LAUNCH.md`](launch/LAUNCH.md) — Show HN, X thread, Reddit drafts, and title hooks.
- Brand assets: [`assets/banner.svg`](assets/banner.svg), [`assets/logo.svg`](assets/logo.svg), [`assets/social-preview.svg`](assets/social-preview.svg).

## Related

Two sibling projects from the same December 2026 Starforge Rust/agent-tooling crew:

- **[binlens-mcp](https://github.com/starforge-dev/binlens-mcp)** — reverse-engineer any binary from your agent over MCP, with pure-stdlib parsers. Pair it with winpulse when a process in the tree is an executable you don't recognize: winpulse tells you *what is running and when it spiked*; binlens-mcp helps your agent inspect the binary itself.
- **[millmesh](https://github.com/starforge-dev/millmesh)** — a ~1 MB agent-native parametric 3D engine in Rust (DSL + CSG + STL/OBJ + MCP). Another small, single-binary Rust tool built for agents: winpulse watches the machine, millmesh builds geometry on it.

If you are building an agent that operates a Windows desktop, these three repos are designed to compose over plain files, CLI, and JSON.

## Contributing & star CTA

Contributions are welcome — read [`CONTRIBUTING.md`](CONTRIBUTING.md) first. The data layer is pure and easy to test, the safety rules are short and strict, and good first issues are listed on the roadmap. If winpulse just saved you a spike hunt, **star this repo**, watch releases, and share the terminal capture with a friend who still refreshes Task Manager hoping to catch the culprit. ⭐

MIT licensed. Built with Rust, `sysinfo`, `ratatui`, `crossterm`, and `clap` — nothing else.
