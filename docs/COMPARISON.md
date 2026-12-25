# winpulse vs. the alternatives — an honest comparison

winpulse is a terminal-first, native Rust task manager for Windows 11 with a
rewind ring buffer. It is not the biggest or the prettiest tool on this page,
and it is not trying to be. This document compares it against the tools you are
most likely to weigh it against, including the places where winpulse loses.

**Snapshot date:** December 25, 2026.
**Versions reviewed:** winpulse 0.1.0; Windows Task Manager on Windows 11;
Argus v0.9.2 (released December 21, 2026); WinRust v0.8.9 (released December
24, 2026), specifically its `rtaskmgr-win32` task manager plugin; Sysinternals
Process Explorer; current htop-style TUIs (htop, btop, bottom).

Feature sets in this space move weekly. When a cell says "not verified", we
could not confirm it from the project's own docs or release notes at the
snapshot date; check that project's documentation before relying on it.

## Legend

| Symbol | Meaning |
| --- | --- |
| ✅ | Built in, documented and first-class |
| ◐ | Partial, indirect, limited, or only under conditions |
| ❌ | Not available, or not applicable to that tool |
| — | Not verified in our review |

## The one-paragraph summary

- **Windows Task Manager** is already installed, has GPU/disk columns and is
  the safest default. It has no per-process rewind, no scriptable JSON and no
  real forest-wide kill tree.
- **Argus** is the heavy-duty GUI alternative: 30 days of history you can click
  back through, hardware sensors, file locks, ports, services, a polished GPU
  UI and a read-only MCP server for AI clients. If you want a Task Manager
  replacement with deep history and you live in a GUI, use Argus.
- **WinRust** is not a task manager alone; it is a whole Windows shell
  replacement (taskbar, Explorer, search, task manager, cleanup). Its task
  manager is one plugin inside an admin-installed suite.
- **Process Explorer** remains the deepest inspection tool for handles, DLLs,
  threads, .NET and process security. It is live-only: no history, no rewind,
  no JSON, no CLI.
- **htop-style TUIs** (htop, btop, bottom) are excellent terminal monitors,
  but htop and btop do not run natively on Windows (WSL only) and none of them
  has a persisted rewind buffer or a scriptable JSON interface.
- **winpulse** is the smallest thing that gives you a Windows-native process
  manager in the terminal: tree, sparklines, search, guard-railed kill-tree,
  JSON for agents, and a rewind buffer you can query from the CLI.

## Matrix 1 — What each tool is

| | **winpulse** | **Windows Task Manager** | **Argus** | **WinRust task manager** | **Process Explorer** | **htop-style TUIs** |
| --- | --- | --- | --- | --- | --- | --- |
| Interface | Terminal (TUI + CLI) | GUI | Native GUI (GPUI, DirectX 11) | Native GUI (Win32/GDI) | Native GUI (Win32) | Terminal (TUI) |
| Windows 11 support | ✅ native | ✅ built in | ✅ (Windows 10 22H2+) | ✅ (Windows 10/11 x64) | ✅ | ◐ WSL for htop/btop; bottom has a native build |
| Runs natively on Windows without WSL | ✅ | ✅ | ✅ | ✅ | ✅ | ◐ (bottom only) |
| License | MIT | Proprietary (bundled with Windows) | AGPL-3.0 | Apache-2.0 | Freeware proprietary (Sysinternals) | Open source (GPL/MIT, per project) |
| Install | Single binary (`cargo install` or copy `winpulse.exe`) | Preinstalled | Installer (~15 MiB) or portable (~61 MiB) | Admin installer that replaces shell components | Single portable exe | Package manager / binary |
| Extra footprint | One ~1.7 MiB binary; no admin, no service | None | GUI app, optional privileged service and tray | Whole shell suite: taskbar, Explorer, search, services | One GUI app | One terminal process |
| Elevation needed to view | No | No | No | Installer needs admin; elevated background helper | No (more detail when elevated) | No (root not required on Windows; WSL) |
| Scriptable CLI | ✅ | ❌ | ❌ (no general-purpose JSON CLI documented) | ❌ | ❌ | ❌ |
| One-shot JSON output | ✅ `--json` on list/tree/kill/watch/history/summary/top | ❌ | ❌ (MCP instead, see below) | ❌ | ❌ | ❌ |
| Agent / MCP access | ◐ CLI + JSON, no built-in MCP server | ❌ | ✅ read-only MCP (`argus.exe --mcp`), opt-in, GUI must be running | ❌ | ❌ | ❌ |

## Matrix 2 — Process troubleshooting

| | **winpulse** | **Windows Task Manager** | **Argus** | **WinRust task manager** | **Process Explorer** | **htop-style TUIs** |
| --- | --- | --- | --- | --- | --- | --- |
| Process tree | ✅ flat + tree views, `winpulse tree`, orphan/cycle safe | ◐ expandable app groups, not a full parent-PID forest | ✅ Apps, Tree, List and Distribution views | — (parent PID is collected; a tree view is not documented in what we reviewed) | ✅ canonical parent-child tree | ◐ varies: htop and bottom have tree mode; btop's list is flat by default |
| Per-process CPU and memory | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Inline sparklines | ✅ header (system CPU/mem) + detail pane (selected process) | ❌ (system graphs only) | ✅ GPU-drawn charts | ❌ (system-level performance graphs) | ❌ (graphs in System Information window) | ◐ system graphs (btop, bottom); htop shows meters |
| Rewind: what was busy N seconds ago | ✅ ring buffer, default 720 samples (~12 min at 1 s), queryable offline | ❌ (Performance graphs show the last 60 s at system level, with no per-process look-back) | ✅ 30 days retained by default; click any moment to see busiest processes | ❌ (no rewind buffer; 60-sample system graphs) | ❌ live only | ❌ live, in-memory graphs only |
| Search / filter | ✅ `/` in TUI, `--filter` on CLI | ✅ filter box | ✅ | ✅ search box | ✅ find process/handle/DLL | ✅ (htop F3/F4, btop, bottom) |
| Kill one process | ✅ TUI `k` + confirm, `winpulse kill <pid>` | ✅ End task / End process | ✅ | ✅ | ✅ | ✅ |
| Kill whole subtree | ✅ `k` then `t` in TUI; `winpulse kill <pid> --tree` (leaves first) | ◐ End task ends an app group, not an arbitrary forest subtree | ✅ end process tree; multi-select end | — (priority/affinity/suspend are documented; tree kill not confirmed) | ✅ Kill Process Tree | ❌ (htop kills one PID; btop kills one selection) |
| Built-in critical-process guard | ✅ PID 0/4, 15 critical names, self-protection, checked on every tree node before anything is killed | ◐ Windows refuses protected processes ("Access denied"); no documented guard list | ◐ Windows-enforced; no critical-list guard documented in our review | ◐ Windows-enforced | ◐ Windows-enforced; warns for some system processes | ◐ OS-enforced |
| Priority, affinity, suspend/resume | ❌ | ◐ priority and efficiency mode | ✅ priority, efficiency mode, rules, core selection | ✅ priority, affinity, suspend | ✅ priority, suspend/resume, kill, threads | ✅ (htop/bottom renice; suspend varies) |
| Multi-select actions | ❌ one target per kill | ◐ End task on app group | ✅ | — | ◐ (multiple windows / some actions) | ◐ (varies) |

## Matrix 3 — Depth and system coverage

| | **winpulse** | **Windows Task Manager** | **Argus** | **WinRust task manager** | **Process Explorer** | **htop-style TUIs** |
| --- | --- | --- | --- | --- | --- | --- |
| Per-process disk I/O | ❌ | ✅ | ✅ read/write rates | ✅ | ✅ | ◐ (bottom, btop) |
| Per-process GPU | ❌ | ✅ | ✅ | ✅ | ✅ | ◐ (btop/btop++ GPU; varies) |
| GPU / disk / network / temperature pages | ❌ | ◐ GPU, disk, network, memory, CPU; no temperature | ✅ including temperature, power, SMART, battery, per-core | ✅ GPU, disks, Ethernet, hardware sensors | ◐ system graphs, GPU columns, network tab per process | ◐ CPU/mem/disk/network/GPU graphs (btop, bottom) |
| Handles, DLLs, threads, modules | ❌ | ❌ | ✅ inspect handles, modules, threads | ❌ | ✅ best in class (plus .NET, stacks, VirusTotal) | ❌ |
| File locks and ports | ❌ | ❌ (Resource Monitor) | ✅ drop a file to find lockers; TCP/UDP connections by port | ❌ | ✅ Find Handle/DLL; TCP/IP tab | ❌ |
| Services and startup apps | ❌ | ✅ Services tab, Startup apps | ✅ manage services and startup items | ✅ services, startup and boot-impact analysis | ✅ services (Autoruns for deep startup) | ◐ systemd units on Linux; not Windows services |
| Binary size / install weight | ✅ ~1.7 MiB stripped single binary, 4 direct crates | ✅ preinstalled | ◐ 15 MiB installer, 61 MiB portable | ◐ full shell suite | ✅ single exe | ✅ small |
| Non-admin use | ✅ | ✅ | ✅ | ❌ installer requires admin | ✅ | ✅ |

## Where winpulse genuinely wins

1. **Terminal-native and scriptable on Windows.** `winpulse list --json`,
   `winpulse tree --json`, `winpulse watch --once --json` and
   `winpulse summary --since 60s --json` give an agent or CI job structured
   output with a `0`/`1` exit-code contract. Argus has a capable MCP server,
   but it is read-only, opt-in, and requires the GUI to be running.
2. **Rewind without a GUI.** `winpulse history`, `winpulse history <pid>` and
   `winpulse summary --since 60s` read the persisted ring from disk, even when
   winpulse is not running. Task Manager, Process Explorer and htop-style tools
   have no equivalent; WinRust does not either.
3. **Kill-tree with a guard rail you can read.** The critical-PID list lives in
   one small MIT-licensed module (`src/safety.rs`), is checked for every node
   in the subtree *before* the first process is terminated, and refuses to kill
   winpulse itself mid-walk. `--force` exists, is documented, and is not bound
   to any TUI key.
4. **MIT licensed and tiny.** Argus is AGPL-3.0 and a GUI; WinRust replaces
   your shell and needs admin; Process Explorer is proprietary freeware.
   winpulse is four direct crates and one binary.
5. **Transparent numbers.** Units, CPU semantics (100% = one logical core) and
   the exact contents of the history file are documented, including what is
   *not* stored.

## Where winpulse genuinely loses

1. **History depth.** Argus keeps 30 days of rich per-process and hardware
   history and lets you click back through it. winpulse keeps 720 compact
   samples by default (about 12 minutes at a 1-second interval) and only tracks
   the top 10 CPU plus top 5 memory processes per tick. If you want last
   Tuesday's spike, use Argus.
2. **Hardware and kernel depth.** winpulse has no GPU, disk, network, handle,
   DLL, thread, signature, service, startup, port, file-lock or temperature
   data. Task Manager, Argus, Process Explorer and WinRust all beat it here.
3. **No GUI experience.** Argus and Task Manager give you charts, columns,
   context menus and a mouse. winpulse is a keyboard-driven TUI plus text
   commands.
4. **No built-in MCP server.** Argus exposes its data to AI clients over MCP
   once you turn it on in Settings (read-only, and the GUI has to be running);
   with winpulse your agent calls the CLI and parses JSON, with no server
   process to keep alive.
5. **Not bundled with Windows.** Task Manager is already on every machine and
   starts with Ctrl+Shift+Esc. winpulse is a binary you have to download or
   build.
6. **Not a shell replacement.** WinRust gives you a taskbar, file manager and
   search alongside its task manager. winpulse only watches and kills
   processes.

## Rewind, compared honestly

"Rewind" means different things in different tools:

| Tool | What is kept | How far back | Per-process? | Survives exit? |
| --- | --- | --- | --- | --- |
| **winpulse** | System CPU/mem/process count + top 10 CPU and top 5 memory processes per tick | 720 samples by default (~12 min at 1 s; `--keep` adjustable, `--interval` too) | ✅ for tracked PIDs | ✅ `%LOCALAPPDATA%\winpulse\history.jsonl` |
| **Argus** | Detailed system and per-process resource history | 30 days by default | ✅ | ✅ (in its own data directory) |
| **Windows Task Manager** | System-level charts on the Performance tab | Rolling 60 s view | ❌ | ❌ |
| **WinRust task manager** | 60-sample system graphs (CPU, memory, disk, network, GPU) | ~60 samples | ❌ | ❌ |
| **Process Explorer** | Live system graphs; per-process history is not retained | Current session only | ❌ | ❌ |
| **htop / btop / bottom** | In-memory rolling graphs | Seconds to minutes, in memory | ❌ (system graphs) | ❌ |

The trade winpulse makes: a very small, plain-text ring of metrics that is
cheap to write, safe to inspect (no command lines or executable paths) and
queryable from scripts — in exchange for far less depth and retention than
Argus.

## htop-style TUIs, one by one

- **htop** — the classic. Process tree (F5), incremental search (F3/F4), kill
  (k), renice, user columns. No per-process sparkline rows, no rewind buffer,
  no JSON, no subtree kill. On Windows it runs only under WSL, where it sees
  the Linux VM, not Windows processes.
- **btop** — prettier, with braille graphs for CPU, memory, disks, network and
  GPU, mouse support and themes. Still Unix-first (Windows via WSL), no
  persisted rewind, no JSON, no subtree kill.
- **bottom** — cross-platform Rust monitor with a native Windows build, tree
  mode, configurable widgets and good graphs. It is the closest TUI competitor
  on Windows. It has no persisted history, no `--json`, no guard-railed
  kill-tree and no "what spiked 40 seconds ago" query.

If you already run WSL and only care about Linux guests, htop and btop are
excellent. They do not replace a Windows process manager.

## What would change this table

- If Argus adds a one-shot JSON CLI, winpulse's scripting edge narrows to
  "no GUI required".
- If Task Manager adds per-process history, winpulse's rewind stops being
  unique on Windows.
- If WinRust ships its task manager as a standalone, non-admin binary with a
  process tree, it becomes a direct GUI competitor to Argus.
- If winpulse later adds GPU/disk/handle data or long-term retention, rows in
  Matrix 3 and the rewind table should be updated first.

## Sources

- winpulse source and docs in this repository (`src/`, `SECURITY.md`,
  `docs/`).
- Microsoft Windows Task Manager documentation and Windows 11 Task Manager.
- Argus: <https://argustask.com/en/> (features, download and system
  requirements), Argus docs "What is Argus" and "AI access"
  (<https://argustask.com/en/docs/start/>, 
  <https://argustask.com/en/docs/guide/settings/ai-access/>), and
  <https://github.com/Ray-lea/Argus>.
- WinRust: <https://github.com/HuhDept/WinRust> README and release notes for
  v0.8.9, plus the `plugins/rtaskmgr-win32` plugin documentation.
- Sysinternals Process Explorer: Microsoft Sysinternals documentation.
- htop, btop and bottom project documentation and supported-platform lists.

Corrections are welcome. If a cell is wrong at the snapshot date, open an
issue with a link to the source and it will be fixed.
