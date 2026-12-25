# winpulse — Frequently Asked Questions

Twelve questions people actually ask before trusting a task manager with their
process list. Answers describe winpulse 0.1.0 on Windows 11 and point at the
source when the behavior matters.

---

## 1. Do I need administrator rights?

**No. Run winpulse as a standard user.**

- Viewing processes, sparklines, history and JSON all work without elevation.
- As a standard user, Windows hides executable paths, owners and command lines
  for some processes owned by other accounts or by services, so a few fields
  show `(not available)` / `null`, and killing an elevated or protected process
  fails with an "access denied" style error. That is Windows protecting those
  processes, not a winpulse bug.
- In an **elevated** terminal, winpulse can usually see executable paths, users
  and full command lines for more processes, and terminate processes owned by
  other accounts or by services. The critical-process guard still applies to
  every non-`--force` kill.
- winpulse never asks for or stores credentials and never auto-elevates. UAC
  belongs to Windows: open an elevated terminal only when a task genuinely
  needs it, then go back to a normal one.
- If you do run elevated, remember that recorded samples can describe services
  and processes your normal account cannot see. Treat that history as more
  sensitive.

See `SECURITY.md` ("Administrator privileges") for the full policy.

---

## 2. Why do the memory numbers differ from Task Manager?

Three reasons, all of them honest accounting differences rather than bugs:

1. **Per-process memory is measured differently.** winpulse reads process
   memory from `sysinfo`, which on Windows reports the process **working set**:
   every physical page currently resident for that process, including shared
   DLLs and shared sections. Task Manager's default Memory column shows the
   **private working set**, which excludes pages the process shares with other
   processes. For processes that map a lot of shared code (browsers, Electron
   apps, service hosts), winpulse will typically read **higher** than Task
   Manager's default column; the two can agree closely for simple processes.
2. **System memory is total minus available.** winpulse's `MEM` figure is
   `total physical RAM − available physical RAM`. Task Manager's "In use"
   figure is built from performance counters and memory compression, so it can
   differ by a few hundred megabytes or a percentage point, especially on a
   busy machine.
3. **They are different snapshots.** Task Manager refreshes on its own
   schedule; winpulse samples at its own interval (and one-shot commands
   deliberately warm up for 200 ms first). Memory moves between the two reads.

JSON always carries raw bytes (`memory_bytes`, `mem_used_bytes`,
`mem_total_bytes`) so you can compare on your own terms. Pick one tool when
tracking a trend; do not mix columns from two tools in one spreadsheet.

CPU has a related difference worth knowing: winpulse reports per-process CPU
where **100% = one logical core**, so a multi-threaded process can legitimately
show more than 100% (up to 100% × core count). `winpulse summary` clamps
tracked CPU to 100 when aggregating for its sparkline scale; `list`/`tree`/
`watch` JSON do not. System CPU (`system.cpu_percent`) is machine-wide 0–100.

---

## 3. How does the process tree handle orphans, reused PIDs and cycles?

`ProcessTree::build` (in `src/tree.rs`) is built to survive a real, messy
process table and always produces a forest:

- **Orphans:** a process whose `ppid` is not present in the snapshot becomes a
  **root** at the top level. Nothing disappears just because its parent exited.
- **Reused PIDs:** when both start times are known and the alleged parent
  started *after* its child, the parent link is ignored and the child becomes a
  root. Windows reuses PIDs, and a younger "parent" cannot be the real one.
- **Cycles and self-parenting:** a self-parent link is ignored; any longer
  parent cycle is cut by making the lowest-PID member of the cycle a root.
- **Every process appears exactly once**, even if the snapshot contains
  duplicate PIDs (the first occurrence wins).
- **Filtered trees** (`winpulse tree --filter node` or `/` in tree mode) keep
  matching processes plus the ancestors needed to preserve the hierarchy, and
  recompute the box-drawing prefixes so nothing points at a hidden row.
- **Kill order** for `--tree` is children before parents, leaves first, root
  last, so a dying parent cannot respawn or orphan its children mid-walk.

---

## 4. Why did a kill fail or get refused? (kill permissions)

There are three different outcomes:

| Outcome | What happened | Exit code |
| --- | --- | --- |
| `killed PID 1234 (name.exe)` | Windows accepted the termination request | `0` |
| `could not kill PID 1234 (name.exe): the OS refused to terminate PID 1234 (access denied or already exited)` | Windows denied the kill (elevated, protected, EDR/antivirus defended) or the process had already exited | `1` |
| `refusing to kill PID 4: PID 4 is the System process (kernel-critical); pass --force to override` | winpulse's own critical-process guard blocked it; nothing was touched | `1` |

**The guard (`src/safety.rs`).** Without `--force`, winpulse refuses to kill:

- PID `0` (System Idle Process) or PID `4` (System);
- these process names, matched case-insensitively after stripping any directory
  prefix: `System`, `System Idle Process`, `Registry`, `Memory Compression`,
  `Secure System`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`,
  `lsass.exe`, `lsm.exe`, `winlogon.exe`, `svchost.exe`, `dwm.exe`,
  `fontdrvhost.exe`;
- the running `winpulse` process itself (this also stops
  `winpulse kill <shell-pid> --tree` from ending winpulse partway through its
  own tree walk).

For a tree kill, **every node in the subtree is checked before the first
process is terminated**. One protected descendant refuses the whole operation;
nothing is half-killed. `--force` bypasses the guard list and the self-check,
but Windows can still refuse. There is no `--force` key in the TUI.

**What the guard is not:** it is a rail against mistyped or misdirected kills,
not proof of identity. It does not protect `explorer.exe`, antivirus, databases
or anything else critical to *your* machine. Image names can be spoofed. Put
your own allow/deny logic in scripts, and never pass `--force` from automation.

**Kills are immediate and final.** Windows has no portable "polite close" for
arbitrary processes, so there is no save prompt and no undo. In the TUI, `k`
opens a confirmation dialog; in the CLI, `winpulse kill` executes right away.

---

## 5. What are the TUI keybindings?

Run `winpulse` — with no command at all it opens the TUI — or `winpulse tui`.
The footer shows the Normal-mode keys (or the live search prompt in search
mode), the kill popup lists its own choices, and the implemented keymap in
`src/tui.rs` is the source of truth.

| Mode | Key | Action |
| --- | --- | --- |
| Any | `Ctrl+C` | Quit immediately from any mode |
| Normal | `↑` / `↓` | Move selection one row |
| Normal | `PageUp` / `PageDown` | Move selection ten rows |
| Normal | `Home` / `End` | Jump to first / last row |
| Normal | `c` | Sort by CPU (descending) |
| Normal | `m` | Sort by memory (descending) |
| Normal | `p` | Sort by PID (ascending) |
| Normal | `n` | Sort by name (ascending, case-insensitive) |
| Normal | `t` | Toggle tree mode on/off (filter and sort stay applied) |
| Normal | `/` | Start searching; typing filters live |
| Normal | `k` (or `K`) | Ask to kill the selected process (opens confirmation) |
| Normal | `r` (or `R`) | Refresh immediately instead of waiting for the next tick |
| Normal | `Esc` | Clear the active filter |
| Normal | `q` (or `Q`) | Quit cleanly and restore the terminal |
| Search | `Enter` | Keep the filter and return to the table |
| Search | `Esc` | Cancel the search and restore the previous filter |
| Search | `Backspace` | Delete the last character |
| Confirm kill | `y` (or `Y`) | Kill the selected process only |
| Confirm kill | `t` (or `T`) | Kill the selected process **and its descendants** (leaves first) |
| Confirm kill | `n` (or `N`) or `Esc` | Cancel (any other key is ignored) |

Notes:

- The search filter is a case-insensitive substring match across process name,
  PID, user, executable path, command line and status. winpulse's own command
  line is excluded from the match set, so typing a word into `/` never matches
  the running winpulse process through its own arguments.
- Pressing `k` on a protected process never opens the dialog: the guard's
  refusal appears in the footer (red, for six seconds) and nothing happens.
- In the confirmation dialog, `t` is the tree kill. The subtitle in the
  dialog always reminds you that killing can lose unsaved work.
- There are no pause, step-rewind or help-overlay keys in v0.1.0. Rewind data
  in the TUI is shown as the header counter (`rewind 12/720`) and the selected
  process's "REWIND · last 60 samples" CPU/memory sparklines in the detail
  pane; to query recorded history, use `winpulse history` /
  `winpulse summary` (or `winpulse watch`) from a terminal.
- `extras/keybinding-cheatsheet.md` documents the same v0.1.0 keymap in more
  detail, plus a separate list of ideas that are **not** bound yet (help
  overlay, expand/collapse in the tree, pause-and-scrub rewind, reverse sort,
  `j`/`k` navigation, detail-pane toggle). If a future build adds a key, the
  footer and `src/tui.rs` win.

---

## 6. What does the JSON output look like?

Every non-TUI command accepts `--json` and prints **one compact JSON document**
(plus a trailing newline) to stdout. `winpulse watch --json` is the exception:
it prints **JSON Lines**, one history sample per tick.

### Process object

Used inside `list`, `top` and nested `tree` nodes. Field order is stable.

```json
{
  "pid": 48212,
  "ppid": 21344,
  "name": "node.exe",
  "exe": "C:\\Program Files\\nodejs\\node.exe",
  "cmdline": ["node.exe", "dist\\server.js"],
  "status": "Run",
  "cpu_percent": 392.4,
  "memory_bytes": 734003200,
  "start_time": 1798179600,
  "user": "k1yr5"
}
```

`ppid`, `exe` and `user` may be `null`. `cmdline` is always an array
(possibly empty). `start_time` is Unix seconds. `cpu_percent` is rounded to two
decimals, and 100% = one logical core (so it can exceed 100).

### `system` object

```json
{
  "cpu_percent": 87.4,
  "mem_used_bytes": 21474836480,
  "mem_total_bytes": 34359738368,
  "mem_percent": 62.5,
  "process_count": 347,
  "uptime_seconds": 18240
}
```

### Per-command documents

| Command | Top-level fields |
| --- | --- |
| `list --json` | `ts`, `sort`, `filter` (string or `null`), `limit`, `total_processes`, `matched`, `count`, `system`, `processes[]` |
| `top --json` | Same as `list`, plus `recorded` (bool) and `history_path` (string or `null`) |
| `tree --json` | `ts`, `sort`, `filter`, `total_processes`, `count`, `system`, `roots[]` — each node has the process fields plus `subtree_cpu_percent`, `subtree_memory_bytes`, `subtree_process_count`, `children[]` |
| `kill --json` | `ok`, `requested_pid`, `tree`, `force`, `refused`, `killed`, `total`, `results[]` (`pid`, `name`, `ok`, `error`); refusal/not-found docs omit `killed`/`total` and set `refused` or `error` |
| `watch --once --json` | One history sample per line: `ts`, `cpu_percent`, `mem_used_bytes`, `mem_total_bytes`, `process_count`, `tracked[]` (`pid`, `name`, `cpu_percent`, `memory_bytes`) |
| `history --json` | `scope` (`"system"`), `pid` (`null`), `count`, `from_ts`, `to_ts`, `sparkline_cpu`, `sparkline_mem`, `samples[]` |
| `history <pid> --json` | `scope` (`"process"`), `pid`, `name`, `count`, `from_ts`, `to_ts`, `sparkline_cpu`, `sparkline_memory`, `avg_cpu_percent`, `peak_cpu_percent`, `avg_memory_bytes`, `peak_memory_bytes`, `samples[]` (`ts`, `name`, `cpu_percent`, `memory_bytes`) |
| `summary --json` | `window_seconds`, `from_ts`, `to_ts`, `samples`, `system` (`cpu{avg,min,peak,last}`, `memory{...}`, `process_count{avg,peak}`, `sparkline_cpu`, `sparkline_mem`), `processes[]` |

Example — `winpulse list --filter node --sort cpu --limit 2 --json`:

```json
{"ts":1798180800,"sort":"cpu","filter":"node","limit":2,"total_processes":347,"matched":5,"count":2,"system":{"cpu_percent":87.4,"mem_used_bytes":21474836480,"mem_total_bytes":34359738368,"mem_percent":62.5,"process_count":347,"uptime_seconds":18240},"processes":[{"pid":48212,"ppid":21344,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","dist\\server.js"],"status":"Run","cpu_percent":392.4,"memory_bytes":734003200,"start_time":1798179600,"user":"k1yr5"},{"pid":48604,"ppid":48212,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","dist\\worker.js","--shard","0"],"status":"Run","cpu_percent":104.8,"memory_bytes":191365120,"start_time":1798180200,"user":"k1yr5"}]}
```

(`matched` is 5 because the filter also matches executable paths — `esbuild.exe`
lives under `node_modules`; `limit` then keeps the top two by CPU.)

### Errors and exit codes

- Success: exit code `0`.
- Command failure (refused kill, OS denied kill, PID not found, no history,
  empty `summary` window): exit code `1`. With `--json`, stdout still carries
  a JSON document on failure. Refusals, missing PIDs, missing history and empty
  windows produce an object with an `"error"` string plus command-specific
  fields (for example `"ok":false,"refused":true,"results":[]` for a refused
  kill, or `"samples":[]` for missing history). When Windows denies a
  termination, the result object comes back with `"ok":false`, per-PID
  `error` strings in `results[]`, and no top-level `"error"` key.
- Without `--json`, errors go to stderr prefixed `winpulse:`.
- Bad arguments: clap prints usage to stderr and exits `2`.
- There is no separate `schema_version` field in v0.1.0; the schema ships with
  the binary. Fields are additive, and `--version` identifies the build.
- Practical parsing tip: `watch --json` gives you **history samples**, not the
  process table. Use `list --json` or `top --json` when you need every process
  with its command line.

---

## 7. Where is the history file stored, and how does rotation work?

**Location:** `%LOCALAPPDATA%\winpulse\history.jsonl`.
Override the directory with the global `--state-dir <DIR>` flag (it works
before or after the subcommand: `winpulse --state-dir D:\wp watch` or
`winpulse history --state-dir D:\wp`).

**Format:** JSON Lines, one compact object per sample:

```json
{"ts":1798180800,"cpu_percent":87.4,"mem_used_bytes":21474836480,"mem_total_bytes":34359738368,"process_count":347,"tracked":[{"pid":48212,"name":"node.exe","cpu_percent":392.4,"memory_bytes":734003200}]}
```

Tracked entries contain only `pid`, `name`, `cpu_percent` and
`memory_bytes` — **no command lines and no executable paths**.

**Rotation is a ring buffer, not a rolling file.**

- Capacity defaults to **720 samples**, set by `--keep N` on `tui`, `watch`
  and `top` (minimum 1). At the default 1-second interval that is about
  **12 minutes** of history; `--keep 3600` at 1 s gives an hour.
- When the ring is full, the oldest sample is evicted. The file never holds
  more than `keep` lines (roughly a megabyte at defaults, depending on how
  many processes were tracked per tick).
- Every recorded sample rewrites the whole ring atomically: winpulse writes a
  sibling temp file and renames it over `history.jsonl` (with one retry on
  Windows if the destination is briefly locked). A crash cannot leave a
  half-written history file; a stray `.history.jsonl.<pid>.tmp` can be deleted.
- Loading skips blank and malformed lines, so one torn line does not lose the
  rest of the file. A missing file simply means "no history yet".
- **One recorder per state directory.** There is no cross-process lock: if two
  recorders (say two `watch` windows) write to the same `history.jsonl` at the
  same instant, the last atomic rename wins and the file is never
  half-written, but samples can be lost. Run one recorder, or give each its own
  `--state-dir`.
- **PID reuse inside the ring.** Per-process history is keyed by PID only.
  If Windows reuses a PID during the window, the new process's samples
  continue under the same PID, and `summary` shows the latest name seen for
  that PID. Start times are not stored in `history.jsonl`.

**Who writes and who does not:**

| Command | Records a sample? | What gets tracked |
| --- | --- | --- |
| `winpulse` / `winpulse tui` | Yes, every refresh — unless `--no-record` | The currently selected process only |
| `winpulse watch` (and `watch --once`) | Yes, every tick | Auto: top 10 CPU + top 5 memory; or exactly the `--pid` values you pass |
| `winpulse top` | Yes, once — unless `--no-record` | Auto: top 10 CPU + top 5 memory |
| `list`, `tree`, `kill`, `history`, `summary` | No | — |

If `history.jsonl` is missing or empty, `winpulse history` and
`winpulse summary` exit `1` with a message telling you to run `winpulse watch`
(or `winpulse watch --once`) first. `winpulse summary --since 60s` only counts
samples between "now minus 60 seconds" and now, so an old history file gives
"no samples in the last 60s" — pass a larger `--since` or start `watch` again.

To clear recorded history, delete `history.jsonl` (or point `--state-dir` at
a fresh directory). The file is private user data but is **not encrypted** and
reveals which programs you run, when, and how much CPU/memory they use.

---

## 8. What is winpulse's own performance overhead?

We do not publish a single hand-picked overhead number; it depends on your
process count, refresh interval and ring size. Here is exactly what winpulse
does so you can reason about it and measure it yourself:

- **One refresh** asks `sysinfo` for memory, CPU usage and the process table
  (name, PID/PPID, CPU, memory, status, and — once per process — user, command
  line and executable path). The TUI does this once per interval (default
  **1 second**) and rebuilds the process tree and visible rows.
- **The TUI keeps small in-memory rings** (60 samples per process for the
  detail sparklines), so memory growth is bounded by process count and does not
  grow with uptime.
- **Disk writes:** each recorded sample rewrites the whole `history.jsonl` ring
  atomically. At default settings that is at most 720 lines per write, once per
  second. If you want zero disk I/O, pass `--no-record` to `winpulse`/`tui` or
  `winpulse top`.
- **`watch`** also rewrites the ring every tick and, without `--pid`, tracks
  the top 10 CPU plus top 5 memory processes each time.
- **One-shot commands** (`list`, `tree`, `kill`, `top`, first tick of `watch`,
  TUI's first snapshot) wait **200 ms** before sampling so CPU percentages are
  a real delta rather than zero.
- **Tuning knobs** (flags on the subcommand, not global): `winpulse watch
  --interval 2 --keep 300` polls half as often and keeps a smaller ring;
  `winpulse --no-record` (TUI) and `winpulse top --no-record` remove disk
  writes; `--filter` and a lower `--limit` only affect rendering and JSON size,
  not collection.

If winpulse itself shows up high in your own process list, that is useful
feedback: open a performance report (`.github/ISSUE_TEMPLATE/perf_report.yml`)
with the numbers and your interval/keep settings.

---

## 9. Is winpulse Windows-only? Does it run under WSL, on Windows 10, or on ARM64?

winpulse is built and documented for **Windows (x64)**, with **Windows 11 as
the primary target**. That is what the release build and smoke tests run on,
and what its process collection, termination behavior, state directory and
docs are designed around.

- **Windows 10:** should work (same Win32/`sysinfo` surface), but it is not
  separately verified in v0.1.0. Treat Windows 11 as the supported target.
- **ARM64:** not verified for v0.1.0. There are no x64-only intrinsics in the
  Rust code, but no ARM64 build has been tested, so treat it as unsupported
  until the release notes say otherwise.
- **Linux / macOS:** not a supported product platform. The data layer is
  OS-agnostic and CI runs the test suite on Ubuntu, with history falling back
  to `$XDG_STATE_HOME/winpulse` or `~/.local/state/winpulse`, but that is a
  build-and-test convenience, not a promise of first-class Unix process
  semantics. On Linux or macOS use htop, btop or bottom.
- **WSL:** winpulse is a Windows process manager. Run inside WSL and it would
  see the Linux VM, not the Windows host; run it on the Windows side to see
  Windows processes. Either way, WSL is not the supported environment.

The README puts it the same way: primary target Windows 11, Windows 10 "should
work", cross-platform compile exists for the data layer and CI, and none of
that is a support promise for other platforms.

---

## 10. How fast does it start?

Short answer: the first useful output is designed to appear in a fraction of a
second, and the fixed part you can count on is a deliberate 200 ms warm-up.

- **One-shot commands** (`list`, `tree`, `kill`, `top`, `watch --once`) create
  a collector, wait **200 ms** so `sysinfo` has two CPU counter readings, then
  take one snapshot and render. So wall time is roughly 0.2 s plus process
  enumeration and your terminal's startup cost.
- **The TUI** takes the same 200 ms warm-up and builds the full first snapshot
  *before* switching to the alternate screen, so the very first frame already
  has the process table and detail pane populated instead of an empty screen
  that fills in a second later. After that, a new snapshot is taken on the
  interval (default 1 s), and between snapshots the event loop polls for keys
  at least every 100 ms, so navigation does not wait for the next tick.
- **`history` and `summary`** do no process collection at all; they only read
  `history.jsonl` from disk, so they are effectively instant.
- **`kill`** warms up, reads the process table once, checks the guard, then
  terminates the target(s) with one fresh process table.

We do not claim a hard millisecond figure in the docs because it depends on
your machine, process count and antivirus. Measure it on your own system:

```powershell
Measure-Command { winpulse list --json | Out-Null }
```

If startup feels slow on your machine, a performance report with that
measurement is welcome.

---

## 11. Does it support themes?

Not via a flag or config file in v0.1.0. The TUI uses a fixed, high-contrast
palette built from your terminal's **standard 16 ANSI colors**, so it adapts
automatically when you switch your terminal's color scheme (Windows Terminal
themes, `colortool`, etc.).

What the fixed palette does:

- **Cyan** — CPU figures and header sparkline, table header, selected row,
  selected process name, accent title.
- **Green** — memory figures and sparkline, successful status messages.
- **Yellow** — CPU rows at 10% and above, the kill confirmation border, search
  prompt.
- **Red** — CPU rows at 50% and above, guard refusals, errors.
- **Dark gray / white** — borders, muted labels and titles.

The repository ships three reference palettes in `extras/themes/`
(`midnight.json`, `nord.json`, `high-contrast.json`) with the keys `name`,
`bg`, `fg`, `accent`, `cpu`, `mem`, `warn`, `crit`, `muted`. They document the
intended color roles and are useful if you want to mirror winpulse's roles in
your terminal profile, but the v0.1.0 binary does **not** load them — the
README roadmap lists a config file plus TUI themes and a high-contrast preset
for v0.2. The project's banner, social preview and logo in `assets/` use the
same green/cyan-on-dark identity.

Want first-class themes (a `--theme` flag, custom palette files, no-color
mode)? Open a feature request with the palette you want to use.

---

## 12. How do I uninstall winpulse completely?

winpulse is a single binary with no installer, no service, no driver, no
scheduled task, no auto-start entry and no registry keys. Uninstalling is
deleting two things:

1. **The binary.**
   - Installed with Cargo: `cargo uninstall winpulse`.
   - Copied `winpulse.exe` by hand: delete that file (check
     `where.exe winpulse` to find every copy on your `PATH`).
   - Built from source: delete the repository folder (including `target\`).
2. **The history directory.** Delete `%LOCALAPPDATA%\winpulse\` (it contains
   `history.jsonl`). If you ever passed `--state-dir <DIR>`, delete
   `<DIR>\history.jsonl` there too.

Then remove any shell aliases, scripts, scheduled jobs or agent prompts that
call `winpulse`. That is everything — no reboot required.

To keep your history but remove only the program, skip step 2; a future
install will pick the old ring buffer back up. To clear history without
uninstalling, just delete `history.jsonl` while winpulse is not running (or
at any time — a running recorder will rewrite the file on its next tick).
