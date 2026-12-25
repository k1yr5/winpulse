# winpulse keybinding cheatsheet

> **Reference sheet for the v0.1.0 TUI.** The TUI implemented in `src/tui.rs` is the source of truth.
> The keys below match the defaults in this release; the footer inside the app shows the main ones,
> and `winpulse --help` documents the flags. Ideas that are *not* bound yet are collected separately
> under [Proposed additions](#proposed-additions-not-in-v010) so this sheet never promises a key the
> app does not handle.

The footer hint line in Normal mode reads:

```text
↑↓/PgUp/PgDn select · c/m/p/n sort · t tree · / search · k kill · r refresh · q quit
```

## Starting the TUI

Run `winpulse` with no subcommand, or `winpulse tui`, to open the interactive view. The flags set
the starting state; every key below still works after launch.

| Flag | Default | Effect |
| --- | --- | --- |
| `--interval SECONDS` | `1` | Seconds between samples (fractional values such as `0.5` are allowed). |
| `--sort cpu\|mem\|name\|pid` | `cpu` | Initial sort key. |
| `--filter SUBSTR` | empty | Initial case-insensitive filter. |
| `--keep N` | `720` | Rewind ring capacity: samples kept in memory and in `history.jsonl`. |
| `--no-record` | off | Do not write samples to `history.jsonl`; the header shows `recording off`. |

The header summarises the state: CPU and memory percentages with sparklines, process count, active
sort, `tree on/off`, `rewind used/capacity`, refresh interval, the active filter (`/text`), and
whether recording is off.

## Normal mode

### Navigation

| Action | Keys | Notes |
| --- | --- | --- |
| Move selection down / up | `↓` / `↑` | Stops at the first and last row; the list does not wrap. |
| Move selection 10 rows down / up | `PageDown` / `PageUp` | Clamped to the list. |
| Jump to first row | `Home` | |
| Jump to last row | `End` | |

There is no `j`/`k` vim navigation: `k` is the kill key. The selection follows the same PID across
refreshes, sort changes and tree toggles as long as that process is still visible.

### Sort

| Action | Keys | Order |
| --- | --- | --- |
| Sort by CPU | `c` | Largest first. Default. |
| Sort by memory | `m` | Largest first. |
| Sort by PID | `p` | Ascending. |
| Sort by name | `n` | Ascending, case-insensitive, then exact name, then PID. |

Sorting takes effect immediately. Ties fall back to the other metric and then to name and PID, so
rows do not jitter between ticks. Uppercase letters work the same as lowercase (`C`, `M`, `P`, `N`).
There is no reverse-order toggle; `r` refreshes and does not reverse anything.

### Tree view

| Action | Keys | Notes |
| --- | --- | --- |
| Toggle flat list / process tree | `t` (or `T`) | The active sort and filter stay applied. |

In tree mode the tree is drawn fully expanded, with box-drawing prefixes. Roots and siblings are
ordered by the active sort key; the parent-child structure is never broken by sorting. Orphaned
processes (parent PID missing) appear as roots, and a parent that started after its alleged child is
not used as a link. Filtering keeps matching processes together with their ancestors, so you can see
where a match lives in the tree. There are no per-node collapse or expand keys in v0.1.0.

### Search and filter

| Action | Keys | Notes |
| --- | --- | --- |
| Open the search line | `/` | Remembers the current filter so `Esc` can restore it. |
| Type to filter | any printable character | Filters live, case-insensitively, across process name, PID, user, executable path, command line and status. |
| Delete the last character | `Backspace` | The list updates as you edit. |
| Keep the filter and return to the list | `Enter` | The filter stays active; the header shows `/text`. |
| Cancel the search | `Esc` | Restores whatever filter was active before you pressed `/`. |
| Clear an active filter (Normal mode) | `Esc` | Status line reports `Filter cleared`. |

While the search line is open the footer shows:

```text
 / text█   Enter keep · Esc cancel
```

Search mode captures printable keys, so `q`, `c`, `t`, `k` and friends are typed into the filter
rather than acting as commands. `Ctrl+C` still quits immediately. `↑`/`↓` do not move the selection
while you are typing; press `Enter` first, then navigate.

### Kill

| Action | Keys | Notes |
| --- | --- | --- |
| Kill the selected process | `k` (or `K`) | The critical-PID guard runs first. If it refuses, a red status message explains why and no dialog opens. |
| Kill only this process | `y` (or `Y`) | Inside the confirmation popup. |
| Kill this process and its descendants | `t` (or `T`) | Inside the confirmation popup. Descendants are terminated leaves-first, the root last. |
| Cancel | `n` (or `N`) or `Esc` | Status line reports `Kill cancelled`. |

The confirmation popup names the selected process and shows:

```text
[y] kill process   [t] kill process tree   [Esc] cancel
Killing a process can lose unsaved work.
```

Guard behaviour:

- Kernel-critical PIDs (0 = System Idle Process, 4 = System) and system-critical names (`System`,
  `System Idle Process`, `Registry`, `Memory Compression`, `Secure System`, `smss.exe`, `csrss.exe`,
  `wininit.exe`, `services.exe`, `lsass.exe`, `lsm.exe`, `winlogon.exe`, `svchost.exe`, `dwm.exe`,
  `fontdrvhost.exe`) are refused.
- A tree kill re-checks every descendant as well as the root *before* terminating anything. If any
  node is protected (or the tree contains winpulse itself), nothing is killed.
- `--force` is not available from the TUI. A guard refusal is final.
- If Windows denies the termination (for example an elevated process when winpulse is not elevated),
  the status line shows the failure and the process simply stays in the list.
- Note that `t` means "kill the tree" only inside this popup; in Normal mode `t` toggles tree view.
  Keys are matched case-insensitively, so Caps Lock does not turn `k` into a different command.

### Detail pane

The detail pane is always visible for the selected process; there is no toggle key. On terminals at
least 118 columns wide it sits on the right (44 columns); narrower terminals show it below the table.

It displays:

- name, PID and parent PID, status, user, CPU %, memory (size and % of RAM), start time in UTC and
  process age
- **REWIND**: the last 60 samples of CPU and memory for this process from the in-memory ring buffer,
  drawn as sparklines and updated every tick
- executable path (`EXE`) and full command line (`CMD`), or `(not available)` when Windows does not
  expose them to your privilege level

The pane follows the selection as you move. Command lines can contain secrets (tokens, passwords,
connection strings), so check what is on screen before sharing a screenshot or recording.

For history persisted on disk, use `winpulse history <pid> --json` or `winpulse summary --json`; the
TUI records one rewind sample per tick for the selected PID (unless `--no-record` is set).

### Help

There is no help overlay in v0.1.0: `?` and `F1` are not bound. The footer hint line, this sheet,
`README.md` and `winpulse --help` (for flags and subcommands) are the references.

### Refresh, status, and quit

| Action | Keys | Notes |
| --- | --- | --- |
| Refresh now | `r` (or `R`) | Takes an extra sample immediately instead of waiting for the next tick. |
| Quit | `q` (or `Q`) | From Normal mode; restores the terminal. |
| Quit from anywhere | `Ctrl+C` | Works in Normal mode, the search line and the kill popup. |

Status messages replace the footer hint line for about six seconds: green for confirmations such as
`Killed PID 4242 (node.exe) and 3 descendant(s)` or `Filter cleared`, red for guard refusals and kill
errors. In the kill popup, keys other than `y`, `t`, `n` and `Esc` are ignored.

## Quick card

```text
↑ ↓ PgUp PgDn Home End   move / jump        c m p n   sort cpu / mem / pid / name
t                        toggle tree view   /         search (Enter keep, Esc cancel)
k                        kill (confirm: y single, t tree, n/Esc cancel)
r                        refresh now        Esc       clear active filter
q                        quit               Ctrl+C    quit from anywhere
```

## Proposed additions (not in v0.1.0)

These came up while drafting this sheet. None of them is bound in the current TUI; they are listed
so future requests have a starting point, not as documentation of existing behaviour.

| Idea | Sketch | Why it is not trivial |
| --- | --- | --- |
| Help overlay | `?` or `F1` | Needs a modal overlay; the footer is the current reference. |
| Collapse / expand tree nodes | `←` / `→` | Needs per-node collapsed state in the tree view. |
| Pause and scrub the rewind buffer | `Space`, `[` / `]`, `L` | The buffer feeds the header and detail sparklines; a scrub mode would have to rewind the whole view. |
| Reverse current sort | `R` | `R` is currently a refresh alias, and `r` is taken. |
| Vim-style navigation | `j` / `k` | `k` is already kill; `j`/`k` would need a different kill key or a mode. |
| Toggle detail pane | `d` | The pane is always on so narrow terminals stay predictable. |
| Arbitrary filter expression / regex | — | Current matching is a plain case-insensitive substring. |

If you want one of these, open a feature request naming the action, the proposed key and the conflict
it avoids. Once a binding exists in `src/`, the tables above will be updated to match; until then,
the code wins.

## Terminal notes

- `Ctrl+C` is the only modifier combination the TUI relies on. Everything else is a plain key, so
  the map works in Windows Terminal, conhost, WezTerm, Alacritty and VS Code's terminal.
- On non-US keyboard layouts, `/` may need a modifier or sit on a different key; use the CLI's
  `--filter` flag to start with a filter instead.
- In Windows Terminal, `Ctrl+C` is delivered to the app when winpulse has focus; if a terminal
  profile intercepts it, use `q`.
- Keys not listed here are ignored in Normal mode, so stray typing cannot sort, kill or quit.
