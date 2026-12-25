# winpulse — Showcase: five real workflows

Five things people actually do with winpulse, end to end. Each workflow shows
the live TUI path where one exists, then the CLI equivalent for scripts. Every
command and flag below matches winpulse 0.1.0 (`winpulse --help`, `src/cli.rs`);
the names, PIDs, timestamps and numbers in the outputs are **examples** — yours
will differ.

**Before you start**

- Windows 11, with `winpulse.exe` on your `PATH` (or run it from the build
  directory as `.\target\release\winpulse.exe`).
- A terminal that renders Unicode box characters and block sparklines
  (`▁▂▃▄▅▆▇█`): Windows Terminal, conhost, WezTerm, Alacritty or the VS Code
  terminal. PowerShell 7 or Windows PowerShell 5.1 both work for the examples.
- No administrator rights needed. See `docs/FAQ.md` for what changes if you do
  elevate.
- The TUI keymap lives in `src/tui.rs` and `extras/keybinding-cheatsheet.md`.
  The footer of the TUI always shows the main keys.

The example session used throughout: a 16-core laptop with 32 GiB RAM, 347
processes, and a development API server whose `node.exe` worker pool runs away
at 06:39 UTC on 2026-12-25. PIDs:

| PID | PPID | Process | Role |
| --- | --- | --- | --- |
| 21344 | 1620 | `node.exe` | parent launcher (idle, 0.4%) |
| 48212 | 21344 | `node.exe` | runaway worker pool (392.4% CPU, 700.0 MiB) |
| 48604 | 48212 | `node.exe` | hot worker (104.8% CPU, 182.5 MiB) |
| 48990 | 48212 | `node.exe` | warm worker (48.1% CPU, 141.0 MiB) |
| 49002 | 21344 | `esbuild.exe` | file watcher (idle, 22.4 MiB) |

PID 1620 was the terminal that launched `21344`; it has already exited, so
`21344` is an orphan and shows up as a **root** in the tree views below.

---

## Workflow 1 — Find the runaway `node` process

**The situation:** the fans spin up, the editor stutters, and you know it is
"probably Node". Several `node.exe` processes are running. You want the one
actually burning CPU, its command line, and how long it has been like that.

### In the TUI

1. Run `winpulse`. The table is sorted by CPU descending by default
   (`sort cpu ▼`), and rows at or above 50% CPU are drawn in red — the runaway
   is at the top before you type anything.
2. Press `/`, type `node`, press `Enter`. The filter is a case-insensitive
   substring match across process name, PID, user, executable path, command
   line and status (winpulse's own command line is excluded so the tool never
   matches itself). The header shows `/node` so you know a filter is active.
3. Use `↑` / `↓` (or `PageUp` / `PageDown`) to select the red `node.exe`.
   The **Process** pane on the right (or below, on a terminal narrower than
   118 columns) updates live with everything you need to identify it:
   PID and parent PID, status, user, CPU, memory and % of RAM, start time in
   UTC and age, a 60-sample **REWIND** CPU and memory sparkline, the executable
   path, and the full command line.
4. Press `t` to flip into tree view with the `node` filter still applied (see
   Workflow 2) if you need to see which worker belongs to which parent.
5. Press `r` at any time to take an immediate sample instead of waiting for
   the next 1-second tick. `Esc` clears the filter; `q` quits and restores
   the terminal.

A sketch of what the screen looks like at this point (simplified, not
pixel-exact; `README.md` has a real captured TUI frame). The table is in tree
mode with the `/node` filter applied, sorted by CPU, with the runaway
`48212` selected:

```text
╭ WinPulse · rewind buffer ───────────────────────────────────────────────────────╮
│ CPU  87.4%  ▁▂▁▃▂▁▂▁▇█▇▆▅▃▂▁▂▁▂▃▁▂▁▂▁▁▂▁▂▁▂▃▁▂▁▂▁▂▁▁▂▃▂▁▂▁▂▁               │
│ MEM  62.5%  ▃▃▄▄▄▄▄▅▅▅▅▅▆▆▅▅▆▆▅▅▆▆▅▅▆▅▅▅▆▆▅▅▅▅▆▆▅▅▆▆▅▅▆▅▅▅▆▆▅▅▅▅▅▅▅         │
│ 347 procs · sort cpu ▼ · tree on · rewind 12/720 · 1s refresh · /node           │
╰─────────────────────────────────────────────────────────────────────────────────╯
╭─ Processes · sort cpu ▼ ──────────────────╮╭─ Process ─────────────────────────╮
│    PID NAME                  CPU%      MEM ││ node.exe                          │
│  21344 node.exe               0.4% 96.0 MiB││ PID     48212 (parent 21344)      │
│ ▶48212 ├─ node.exe          392.4% 700.0…  ││ Status  Run                       │
│  48604 │  ├─ node.exe       104.8% 182.5…  ││ User    k1yr5                     │
│  48990 │  └─ node.exe        48.1% 141.0…  ││ CPU     392.4%                    │
│  49002 └─ esbuild.exe         0.0% 22.4 MiB││ Memory  700.0 MiB (2.1% of RAM)   │
│                                            ││ Started 2026-12-25 06:20:00 UTC…  │
│                                            ││                                   │
│                                            ││ REWIND · last 60 samples          │
│                                            ││ CPU  ▁▁▂▁▂▁▂█▇▆▅▃▂▂▁▂▁▂▁          │
│                                            ││ MEM  ▁▁▁▂▂▂▃▃▄▄▄▄▅▅▆▆▇▇▇▇▇          │
│                                            ││                                   │
│                                            ││ EXE                               │
│                                            ││ C:\Program Files\nodejs\node.exe  │
│                                            ││                                   │
│                                            ││ CMD                               │
│                                            ││ node.exe dist\server.js           │
╰────────────────────────────────────────────╯╰───────────────────────────────────╯
 ↑↓/PgUp/PgDn select · c/m/p/n sort · t tree · / search · k kill · r refresh · q quit
```

When the table area is narrower than 100 columns (side-by-side with the
44-column Process pane on a narrow terminal), winpulse drops the PPID and
STATUS columns from the table and keeps them in the Process pane; on a wide
terminal or the stacked layout all seven columns are shown.

### From the CLI

```powershell
winpulse list --filter node --sort cpu --limit 10
```

```text
winpulse · 347 processes · sort cpu ▼ · showing 5 of 5 · filter "node"
CPU 87.4%   MEM 62.5% 20.0 GiB / 32.0 GiB   347 processes   up 5h 04m

  PID   PPID  NAME           CPU%        MEM  USER   STATUS     AGE
48212  21344  node.exe     392.4%  700.0 MiB  k1yr5  Run     1h 12m
48604  48212  node.exe     104.8%  182.5 MiB  k1yr5  Run     1h 11m
48990  48212  node.exe      48.1%  141.0 MiB  k1yr5  Run     1h 11m
21344   1620  node.exe       0.4%   96.0 MiB  k1yr5  Run     1h 14m
49002  21344  esbuild.exe    0.0%   22.4 MiB  k1yr5  Run     1h 13m
```

`esbuild.exe` is in the list because the filter also matches the executable
path, and its path contains `node_modules`. winpulse deliberately ignores its
own command line when matching, so the `winpulse list --filter node`
invocation never matches itself.

Useful variations:

- `--filter server.js` finds the runaway process through its **command line**,
  even when the filter text appears in no name, path or user (`--filter` also
  matches PID, user and status).
- `--sort mem` switches to memory; `--limit 0` prints every match.
- `--json` gives the same data for scripts (Workflow 4) — it is the only way
  to get the full command line from `list`.
- `winpulse top --filter node --limit 10` prints the same table *and* records
  one sample into the rewind buffer on the way out (skip that with
  `--no-record`). `winpulse list` never touches the history file.

**What to remember:** `392.4%` means 3.9 logical cores saturated (winpulse
reports per-process CPU with 100% = one logical core, so multi-threaded
processes can exceed 100%). The age column tells you it has been running for
over an hour, not just since the last refresh.

---

## Workflow 2 — Inspect a process tree

**The situation:** you have the suspect (or a whole `node`/`Code`/`docker`
constellation) and need to know who spawned whom, and which branch is
responsible for the load.

### In the TUI

1. Press `t` to toggle **tree mode**. The footer hint does not change, but the
   info line in the header switches to `tree on`, and the NAME column now
   carries box-drawing prefixes (`├─`, `└─`, `│`) showing the hierarchy.
2. Your active sort and filter stay applied. With `/node` still active, the
   tree shows only matching processes **plus the ancestors needed to keep the
   hierarchy honest**; prefixes are recomputed for the pruned tree so no branch
   points at a hidden row.
3. Siblings and roots are ordered by the active sort key (`c` CPU desc,
   `m` memory desc, `p` PID asc, `n` name asc). Press `c`, `m`, `p` or `n`
   while in tree mode to re-order the branches.
4. Move with `↑` / `↓`, `PageUp` / `PageDown`, `Home` / `End`. The Process
   pane always describes the selected row.
5. Press `t` again to return to the flat list.

Version 0.1.0 always shows the whole tree (there are no collapse/expand keys
yet). Orphaned processes — parent PID missing from the snapshot — appear as
roots, and a reused parent PID is rejected when the "parent" started after its
child. `src/tree.rs` guarantees the result is always a forest where every
process appears exactly once.

### From the CLI

```powershell
winpulse tree --filter node --sort pid
```

```text
winpulse tree · 347 processes · showing 5 · sort pid ▲ · filter "node"

PROCESS                   CPU%        MEM  STATUS
node.exe (21344)          0.4%   96.0 MiB  Run
├─ node.exe (48212)     392.4%  700.0 MiB  Run
│  ├─ node.exe (48604)  104.8%  182.5 MiB  Run
│  └─ node.exe (48990)   48.1%  141.0 MiB  Run
└─ esbuild.exe (49002)    0.0%   22.4 MiB  Run
```

`winpulse tree` defaults to `--sort pid`; try `--sort cpu` to float the
hottest branch to the top. Without `--filter` you get the entire forest.

Two details in that output are worth noticing:

- `node.exe (21344)` is a **root** because its parent (PID 1620, the exited
  terminal) is not in the snapshot. Orphans become roots; nothing is hidden.
- `esbuild.exe` is listed under `--filter node` because the filter also
  matches the executable path, and its path contains `node_modules`.

For scripts and agents, `--json` returns a nested structure with subtree
totals already rolled up for every node:

```powershell
winpulse tree --filter node --json
```

```json
{"ts":1798180800,"sort":"pid","filter":"node","total_processes":347,"count":5,"system":{"cpu_percent":87.4,"mem_used_bytes":21474836480,"mem_total_bytes":34359738368,"mem_percent":62.5,"process_count":347,"uptime_seconds":18240},"roots":[{"pid":21344,"ppid":1620,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","launcher.js"],"status":"Run","cpu_percent":0.4,"memory_bytes":100663296,"start_time":1798178400,"user":"k1yr5","subtree_cpu_percent":545.7,"subtree_memory_bytes":1197368934,"subtree_process_count":5,"children":[{"pid":48212,"ppid":21344,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","dist\\server.js"],"status":"Run","cpu_percent":392.4,"memory_bytes":734003200,"start_time":1798179600,"user":"k1yr5","subtree_cpu_percent":545.3,"subtree_memory_bytes":1073217536,"subtree_process_count":3,"children":[{"pid":48604,"ppid":48212,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","dist\\worker.js","--shard","0"],"status":"Run","cpu_percent":104.8,"memory_bytes":191365120,"start_time":1798180200,"user":"k1yr5","subtree_cpu_percent":104.8,"subtree_memory_bytes":191365120,"subtree_process_count":1,"children":[]},{"pid":48990,"ppid":48212,"name":"node.exe","exe":"C:\\Program Files\\nodejs\\node.exe","cmdline":["node.exe","dist\\worker.js","--shard","1"],"status":"Run","cpu_percent":48.1,"memory_bytes":147849216,"start_time":1798180200,"user":"k1yr5","subtree_cpu_percent":48.1,"subtree_memory_bytes":147849216,"subtree_process_count":1,"children":[]}]},{"pid":49002,"ppid":21344,"name":"esbuild.exe","exe":"C:\\work\\api\\node_modules\\@esbuild\\win32-x64\\esbuild.exe","cmdline":["esbuild.exe","--watch"],"status":"Run","cpu_percent":0.0,"memory_bytes":23488102,"start_time":1798178500,"user":"k1yr5","subtree_cpu_percent":0.0,"subtree_memory_bytes":23488102,"subtree_process_count":1,"children":[]}]}]}
```

Reading the totals: `48212` plus its two workers is **3 processes, 545.3%
CPU and 1023.5 MiB**. The whole `node.exe` launcher branch (including
`esbuild.exe`) is 5 processes, 545.7% CPU and 1141.9 MiB. Numbers like these
are what you want before deciding what to kill next.

---

## Workflow 3 — Kill a hung subtree

**The situation:** `48212` is wedged and its two workers are stuck behind it.
The parent launcher (`21344`) and the file watcher (`esbuild.exe`, `49002`)
are fine and must keep running. You want `48212` and its descendants gone, and
nothing else.

### Step 1 — Look before you kill

PIDs get reused on Windows, so confirm **PID + name + command line** right
before pulling the trigger:

```powershell
winpulse tree --filter node              # shows 48212 together with its two workers
winpulse list --filter 48212 --json      # confirms PID 48212 is still node.exe running dist\server.js
```

The first command shows the branch you are about to end; the second confirms
that PID 48212 is still the same `node.exe` (check `name` and `cmdline`, and
compare `start_time` with the value you saw a minute ago).

### Step 2a — From the TUI

1. Select `node.exe (48212)` (use `/node` to narrow the list, and `t` for tree
   view if you want to see its children at the same time).
2. Press `k` (or `K`). The critical-process guard runs **first**: if the
   selection is protected, a red status message explains why and no dialog
   opens at all.
3. Otherwise the confirmation dialog appears, titled `Kill PID 48212?`, naming
   the process and offering three choices:

   ```text
   [y] kill process   [t] kill process tree   [Esc] cancel
   Killing a process can lose unsaved work.
   ```

4. Press `t` to kill the process **and its descendants**. winpulse re-checks
   the guard on every node in the subtree before terminating anything, then
   kills leaves first, root last: `48604`, `48990`, then `48212`.
5. The footer reports the result for six seconds, e.g.
   `Killed PID 48212 (node.exe) and 2 descendant(s)` in green. If Windows
   refuses (elevated or protected target), the footer shows the error in red
   and the process stays in the list.

`y` kills only the selected process; `n`, `N` or `Esc` cancels, and any other
key is ignored inside the dialog. There is no `--force` key in the TUI. Tree
kills never touch the parent (`21344`) or its other child (`esbuild.exe`).

### Step 2b — From the CLI

```powershell
winpulse kill 48212 --tree
```

```text
killed PID 48604 (node.exe)
killed PID 48990 (node.exe)
killed PID 48212 (node.exe)
killed 3 of 3 process(es)
```

Exit code is `0`. For scripts, add `--json`:

```json
{"ok":true,"requested_pid":48212,"tree":true,"force":false,"refused":false,"killed":3,"total":3,"results":[{"pid":48604,"name":"node.exe","ok":true,"error":null},{"pid":48990,"name":"node.exe","ok":true,"error":null},{"pid":48212,"name":"node.exe","ok":true,"error":null}]}
```

### When winpulse says no

- **Guard refusal** (for example `winpulse kill 4`): nothing is touched, exit
  code `1`, stderr says
  `winpulse: refusing to kill PID 4: PID 4 is the System process (kernel-critical); pass --force to override`.
  With `--json` the document on stdout is
  `{"error":"refusing to kill PID 4: PID 4 is the System process (kernel-critical); pass --force to override","ok":false,"requested_pid":4,"tree":false,"force":false,"refused":true,"results":[]}`.
- **Partial failure** (target exited on its own, or access denied): each PID
  gets its own `results[]` entry, the summary line reads e.g.
  `killed 2 of 3 process(es)`, and the exit code is `1`.
- **Protected descendant**: one protected node anywhere in the subtree refuses
  the whole tree kill before any process is terminated — no half-killed trees.
  Real captured example: `winpulse kill 4 --tree --json` was refused because a
  descendant (PID 148, `Registry`) is protected, so nothing was killed:

  ```json
  {"error":"refusing to kill PID 148: 'Registry' is on winpulse's system-critical process list; pass --force to override","ok":false,"requested_pid":4,"tree":true,"force":false,"refused":true,"results":[]}
  ```
- **`--force`** bypasses the critical list and the self-check. Windows can
  still deny the kill, and a forced kill of a system process can crash the
  machine. Do not use it from automation; treat a refusal as "you are probably
  targeting the wrong thing."

### Safety checklist

- Killing is immediate — Windows has no polite close here, so unsaved work in
  the target is lost. Save first when you can.
- Do not kill a shell's, terminal's or agent's tree: it may include your
  editor, your agent or the terminal you are typing in. winpulse refuses to
  kill itself during a tree walk unless forced, but it cannot know what else
  you still need.
- `Access denied` is an answer from Windows, not a prompt to escalate. Only
  elevate when ending an elevated process is genuinely what you want.

---

## Workflow 4 — Feed `--json` to an agent

**The situation:** a coding agent (or a CI step, or a scheduled script) needs
to see what is consuming the machine, decide whether to act, and report back.
Text tables are for humans; `--json` is for the agent.

### The commands an agent should know

| Goal | Command | Output shape |
| --- | --- | --- |
| Snapshot of processes, no side effects | `winpulse list --sort cpu --limit 10 --json` | One JSON object with `system` and `processes[]` |
| Snapshot that also feeds the rewind ring | `winpulse top --sort cpu --limit 10 --json` | Same, plus `recorded` and `history_path` |
| Parent-child structure with subtree totals | `winpulse tree --json` | `roots[]` with nested `children[]` |
| One history sample (for streaming) | `winpulse watch --once --json` | One JSON line: system metrics + `tracked[]` |
| Continuous history stream | `winpulse watch --json` | One JSON line per tick until Ctrl+C |
| Recent history on disk | `winpulse history --last 60 --json` or `winpulse history <pid> --json` | Sparklines, stats, `samples[]` |
| Windowed aggregate | `winpulse summary --since 60s --json` | System averages/peaks + top tracked processes |
| Kill one process or a subtree | `winpulse kill <pid> [--tree] --json` | `ok`, `refused`, `killed`, `total`, `results[]` |

All single-shot documents are compact JSON on one line; `watch --json` is JSON
Lines. `winpulse list --json` is read-only — it never writes history. The full
field list is in `docs/FAQ.md` question 6.

### Example: an agent that restarts a runaway dev server

```powershell
# 1. Read the current table. 100% CPU = one logical core, so 200% is two cores.
$doc = winpulse list --sort cpu --limit 20 --json | ConvertFrom-Json

$hot = $doc.processes |
    Where-Object { $_.name -eq 'node.exe' -and $_.cpu_percent -ge 200 } |
    Select-Object -First 1

if (-not $hot) {
    "No runaway node.exe (system CPU $($doc.system.cpu_percent)%)"
    return
}

# 2. Look before you kill: confirm identity and measure the blast radius.
$tree = winpulse tree --json | ConvertFrom-Json

function Find-Node($nodes, [int]$targetPid) {
    foreach ($n in $nodes) {
        if ($n.pid -eq $targetPid) { return $n }
        $hit = Find-Node $n.children $targetPid
        if ($hit) { return $hit }
    }
}

$node = Find-Node $tree.roots $hot.pid
if (-not $node) {
    "PID $($hot.pid) exited before the tree snapshot; nothing to do"
    return
}
"pid=$($hot.pid) cpu=$($hot.cpu_percent)% mem=$([math]::Round($hot.memory_bytes/1MB))MiB text=$($hot.cmdline -join ' ')"
"subtree: $($node.subtree_process_count) proc, $($node.subtree_cpu_percent)% CPU, $([math]::Round($node.subtree_memory_bytes/1MB)) MiB"

# 3. Policy guard in the caller: only restart our own dev server, only if small.
$isDevServer = ($hot.cmdline -join ' ') -match 'dist\\server\.js'
$smallTree   = ($node.subtree_process_count -le 8)

if ($isDevServer -and $smallTree) {
    $result = winpulse kill $hot.pid --tree --json | ConvertFrom-Json
    if ($LASTEXITCODE -eq 0 -and $result.ok) {
        "Restarted: killed $($result.killed) process(es) under PID $($hot.pid)"
    } else {
        "Kill failed or refused: $($result.error) (exit $LASTEXITCODE)"
    }
} else {
    "Skipped: identity or blast-radius check failed"
}
```

Why it is written this way:

- **Exit codes are part of the contract.** `0` = success, `1` = the command
  ran but failed (refused kill, OS denied kill, PID missing, no history, empty
  summary window), `2` = bad arguments from clap. With `--json`, stdout still
  carries a JSON document on failure: an `"error"` object for refusals, missing
  PIDs, missing history and empty windows, or the normal result object with
  `"ok": false` and per-PID `error` entries when Windows denied a termination.
  Parse stdout rather than assuming it is empty.
- **Use `list --json` for the process table, not `watch --once --json`.** The
  latter emits a *history sample* (`ts`, `cpu_percent`, `mem_*`,
  `process_count`, `tracked[]`) — smaller and command-line-free, ideal for
  trend logging, but it does not contain every process.
- **`top --json` records history; `list --json` does not.** Pick deliberately:
  `top` is how a one-shot agent tick also feeds the rewind buffer.
- **Never pass `--force` from an agent.** Let the guard refuse; verify PID,
  name and command line yourself and only kill what matches your policy.
- **Mind secrets.** `list --json`, `top --json` and `tree --json` include
  `cmdline`, which often carries tokens, passwords and connection strings.
  Redact before sending output to a remote model or pasting into an issue.
  History samples are safer: `watch --json`, `watch --once --json`,
  `history --json` and `summary --json` never contain command lines.

A compact `jq` one-liner for machines that have it:

```powershell
winpulse list --json | jq -r '.processes[] | select(.name=="node.exe") | "\(.pid)\t\(.cpu_percent)%\t\(.memory_bytes)"'
```

### Example: agent-readable rewind in one call

```powershell
winpulse watch --once --json | Out-Null        # seed one sample (or leave `winpulse watch` running)
$s = winpulse summary --since 60s --json | ConvertFrom-Json
"CPU peak $($s.system.cpu.peak)% avg $($s.system.cpu.avg)% over $($s.samples) samples"
$s.processes | Select-Object -First 3 pid, name, avg_cpu_percent, peak_cpu_percent, peak_memory_bytes
```

### More ready-made recipes

- **`extras/agent-recipes.md`** — ten reviewed recipes with the same JSON
  shapes used here: Recipe 1 (kill a runaway Node.js process safely,
  interactive and non-interactive), Recipe 6 (history query: what spiked in
  the rewind buffer), Recipe 8 (scheduled `watch --once --json` log with daily
  rotation), Recipe 9 (a hardened PowerShell wrapper with start-time pinning
  and subtree vetting) and Recipe 10 (CI gate on leaked build processes or a
  memory budget).
- **`examples/triage.ps1`** — one-shot CPU triage for PowerShell 5.1/7; never
  kills anything.
- **`examples/rewind-report.py`** — Python 3 standard-library script that
  records a few `watch --once` samples and prints a Markdown rewind report.
- **`examples/library_usage.rs`** — tour of the data layer as a Rust library
  (`cargo run --example library_usage`).
- **`README.md`** — captured, real CLI output from a release build on Windows
  11: `list --json`, `history` and `summary`.

---

## Workflow 5 — Rewind: see what spiked in the last 60 seconds

**The situation:** the machine froze for a few seconds while you were typing.
By the time Task Manager is open, everything looks normal again. That is the
problem the rewind buffer exists for.

### How the buffer fills

- **`winpulse watch`** takes a sample every interval (default 1 s) and appends
  it to the ring. Without `--pid` it automatically tracks the top 10 processes
  by CPU **plus** the top 5 by memory on every tick, so whichever process
  spiked will usually be in the recorded `tracked[]` list.
- **`winpulse watch --once`** records exactly one sample and exits. **`winpulse top`**
  prints a table and also records one auto-tracked sample; pass `--no-record`
  to `winpulse` / `winpulse tui` or `winpulse top` to skip recording.
- **The TUI** records one sample per refresh for the **currently selected
  process** (so select the suspect while you watch it). Its header shows
  `rewind 12/720` — the ring usage — and the Process pane shows that PID's
  live 60-sample CPU/mem sparkline.
- The ring holds **720 samples by default** (`--keep N` changes it): about 12
  minutes at 1 s, or an hour at 1 s with `--keep 3600`. The oldest sample is
  evicted when full. Everything is in
  `%LOCALAPPDATA%\winpulse\history.jsonl` (one JSON object per line, no
  command lines), and it survives restarts.

### Step 1 — Have history when the spike happens

Keep a recorder running in a second terminal, or start one before a risky
operation:

```powershell
winpulse watch
```

```text
winpulse watch · every 1s · 1 sample in ring (capacity 720) · history: C:\Users\k1yr5\AppData\Local\winpulse\history.jsonl
CPU 87.4% ▁   MEM 62.5% 20.0 GiB / 32.0 GiB ▁   347 processes   up 5h 04m

  PID   PPID  NAME          CPU%        MEM  USER   STATUS     AGE
...
Ctrl+C to stop
```

The `CPU` and `MEM` sparklines at the top grow one block per tick, showing the
last 60 samples. Press `Ctrl+C` after the spike passes.

To make sure a specific PID is always tracked, name it:

```powershell
winpulse watch --pid 48212,48604
```

To keep the raw stream for later (JSON Lines, one sample per tick):

```powershell
winpulse watch --json | Tee-Object -FilePath .\samples.jsonl
```

### Step 2 — Ask what happened in the last 60 seconds

```powershell
winpulse summary --since 60s
```

```text
winpulse summary · last 60s · 60 samples · 2026-12-25 06:39:00 UTC → 2026-12-25 06:39:59 UTC
history: C:\Users\k1yr5\AppData\Local\winpulse\history.jsonl

CPU    avg 38.6%  min 9.8%  peak 98.2%  last 14.1%
       ▁▂▁▂▁▁▂▁▇█▇▆▅▃▂▁▁▂
MEM    avg 70.9%  peak 71.6%  avg 22.7 GiB  peak 22.9 GiB / 32.0 GiB
       ▃▃▃▃▄▄▄▄▄▅▅▅▅▅▅▅▆▆
PROCS  avg 346.2  peak 349

TOP TRACKED PROCESSES BY AVG CPU
  PID  NAME      SAMPLES  AVG CPU  PEAK CPU    AVG MEM   PEAK MEM
48212  node.exe       60    68.4%    100.0%  612.0 MiB  700.0 MiB
48604  node.exe       60    41.7%     96.2%  170.0 MiB  182.5 MiB
48990  node.exe       60    22.9%     48.1%  132.0 MiB  141.0 MiB
 8412  Code.exe       60     3.1%      9.4%  410.0 MiB  418.0 MiB
21344  node.exe       60     0.4%      0.6%   94.0 MiB   96.0 MiB
```

Now you have the answer the Task Manager cannot give you after the fact:
system CPU peaked at **98.2%**, and `node.exe` PID 48212 was the busiest tracked
process across the window, peaking at 700.0 MiB. (The aggregate table clamps
tracked CPU to 100.0; for the raw multi-core figure use `history 48212`,
below.)

### Step 3 — Drill into the timeline and the suspect

System view, last 60 samples (`--last` defaults to 60):

```powershell
winpulse history --last 60
```

```text
winpulse rewind · system · 60 samples · 2026-12-25 06:39:00 UTC → 2026-12-25 06:39:59 UTC
history: C:\Users\k1yr5\AppData\Local\winpulse\history.jsonl
CPU  14.1%  ▁▂▁▂▁▁▂▁▇█▇▆▅▃▂▁▁▂
MEM  71.3%  ▃▃▃▃▄▄▄▄▄▅▅▅▅▅▅▅▆▆

TIME (UTC)   CPU%  MEM USED   MEM%  PROCS
06:39:00    11.2%  21.6 GiB  67.5%    344
06:39:05    14.8%  21.7 GiB  67.8%    344
06:39:10    97.6%  22.9 GiB  71.6%    349
06:39:15    98.2%  22.9 GiB  71.6%    349
06:39:20    52.1%  22.5 GiB  70.3%    348
06:39:25    15.3%  21.8 GiB  68.1%    346
06:39:59    14.1%  22.8 GiB  71.3%    347
```

Single-process view (raw, unclamped CPU; sparklines are auto-scaled to that
process's own range):

```powershell
winpulse history 48212 --last 60
```

```text
winpulse rewind · pid 48212 · node.exe · 60 samples · 2026-12-25 06:39:00 UTC → 2026-12-25 06:39:59 UTC
history: C:\Users\k1yr5\AppData\Local\winpulse\history.jsonl
CPU  avg 121.7%  peak 392.4%  last 18.3%  ▁▂▁▂▃▁█▇▆▅▃▂▁▁▂▁▂
MEM  avg 612.0 MiB  peak 700.0 MiB  last 645.2 MiB  ▁▂▂▃▄▄▆▇█▇▆▅▄▃▃▂▂

TIME (UTC)    CPU%        MEM
06:39:00     12.1%  540.0 MiB
06:39:05     18.4%  566.0 MiB
06:39:10    392.4%  700.0 MiB
06:39:15    367.9%  690.0 MiB
06:39:20    180.2%  655.0 MiB
06:39:25     96.5%  648.0 MiB
06:39:59     18.3%  645.2 MiB
```

Both views have `--json` equivalents for scripts: `winpulse history 48212 --last 60 --json`
returns `scope`, `pid`, `name`, `count`, `from_ts`, `to_ts`, `sparkline_cpu`,
`sparkline_memory`, `avg_cpu_percent`, `peak_cpu_percent`,
`avg_memory_bytes`, `peak_memory_bytes` and `samples[]`. Note the field names:
system scope uses `sparkline_mem`; process scope uses `sparkline_memory` and
adds the stats.

### Gotchas worth knowing

- **`--since` is relative to now.** `winpulse summary --since 60s` only counts
  samples between "now minus 60 seconds" and now. If you stopped `watch` more
  than a minute ago it exits `1` with `no samples in the last 60s: history has
  ... sample(s), latest is ...s old`; either pass a larger window
  (`--since 15m`) or look at `winpulse history --last 60`, which simply takes
  the newest samples regardless of wall-clock time.
- **An untracked PID gives a helpful error.** `winpulse history 99999` exits
  `1` and tells you which PIDs *were* tracked in the recent samples, and
  suggests `winpulse watch --pid 99999`. Run `watch --pid <pid>` for a process
  you care about, or select it in the TUI so it gets recorded.
- **Empty history is an error, not a blank screen.** With no
  `history.jsonl` yet, both `history` and `summary` exit `1` and tell you to
  run `winpulse watch` (or `winpulse watch --once`) first.
- **The TUI's rewind is live, not a scrubber.** v0.1.0 has no pause or
  step-back keys; the header counter and the Process pane's 60-sample
  sparklines show the ring at work, and the CLI (`history`, `summary`) is how
  you query recorded samples.
- **Longer memory:** `winpulse watch --keep 3600` (or `winpulse top --keep 3600`)
  keeps an hour at 1 s. `--keep` belongs to the `tui`, `watch` and `top`
  subcommands, so put it after the subcommand. The file is rewritten atomically
  each tick and never exceeds `--keep` samples.
- **More rewind examples:** `extras/agent-recipes.md` Recipe 6 queries system
  and per-process history from scripts, `examples/rewind-report.py` turns a
  few `watch --once` samples into a Markdown report, and
  `winpulse history --json` gives you the raw samples for anything else.

---

## Command cheat sheet

| I want to… | TUI | CLI |
| --- | --- | --- |
| Open the live view | `winpulse` | `winpulse tui --sort mem --filter node` |
| Sort by CPU / memory / PID / name | `c` / `m` / `p` / `n` | `--sort cpu|mem|pid|name` |
| Search / filter | `/` then type, `Enter` keeps, `Esc` cancels | `--filter SUBSTR` |
| Toggle tree view | `t` | `winpulse tree [--sort ...] [--filter ...]` |
| Refresh now | `r` | `winpulse top` (records a sample) or `winpulse list` |
| Kill one process | `k` then `y` | `winpulse kill <pid>` |
| Kill a subtree | `k` then `t` | `winpulse kill <pid> --tree` |
| Script / agent output | — | add `--json` to `list`, `tree`, `kill`, `watch`, `history`, `summary`, `top` |
| Record history | automatic (or `--no-record`) | `winpulse watch` / `winpulse watch --once` |
| Ask what spiked | read the header and Process pane | `winpulse summary --since 60s` |
| Inspect a PID's history | select it and read the REWIND sparklines | `winpulse history <pid> --last 60` |
| Quit | `q` or `Ctrl+C` | — |
