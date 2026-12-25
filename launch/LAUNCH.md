# winpulse launch kit

Everything needed to launch **winpulse 0.1.0** — *Windows Task Manager with a rewind buffer* — without sounding like a bot wrote it.

**Read before posting**

- The repo is the source of truth: `README.md`, `winpulse --help`, and the live TUI capture. If a draft below and the binary disagree, fix the draft.
- Do **not** claim startup time, RAM overhead, or benchmark numbers that are not measured in the repo. Safe facts: one ~1.7 MiB stripped release binary on Windows 11 x64 (1,815,040 bytes after the QA-fix build), **4 direct crates** (`sysinfo`, `ratatui`, `crossterm`, `clap`), **147 tests** (134 unit + 13 binary integration), hand-rolled JSON, MIT license, Windows 11 primary, Ubuntu + Windows CI.
- Honest limits to volunteer when asked: 720-sample default ring (~12 minutes at 1 s), top 10 CPU + top 5 memory tracked automatically, no GPU/disk/network/handles/threads, no GUI, no built-in MCP server, Argus keeps 30 days of richer history, Task Manager is already installed.
- Never ask for upvotes/stars in a post body or title. Put a single quiet star line at the end of the README, not in launch posts.
- Never tell people to run `--force`. Never demonstrate kill on a system-critical process.
- Disclose that you are the author in every post. Argus, WinRust, Arke, and winpulse are different tools; link Argus/WinRust respectfully in comments when asked for alternatives. Do not tear down other projects.

## Assets & links

| Asset | Path |
| --- | --- |
| Banner (README + X header) | `assets/banner.svg` |
| Social preview (1280×640 target; export PNG for Open Graph) | `assets/social-preview.svg` |
| Logo | `assets/logo.svg` |
| Text TUI capture | The `Screenshot` block in `README.md` (regenerate via `WINPULSE_DUMP_TUI=<path> cargo test --lib tui::tests::text_snapshot_renders_all_panes`) |
| Demo shot script | `docs/DEMO_SCRIPT.md` |
| Showcase workflows | `docs/SHOWCASE.md` |
| FAQ | `docs/FAQ.md` |
| Full comparison | `docs/COMPARISON.md` |
| Agent recipes | `extras/agent-recipes.md` |
| Repo | `https://github.com/starforge-dev/winpulse` |

Before launch: confirm CI is green on `main`, tag `v0.1.0`, replace the README package-manager hints with real Scoop/WinGet commands only if the manifests are merged, export `assets/social-preview.svg` to a 1280×640 PNG for the GitHub social preview, and record a 15–25 s terminal GIF following `docs/DEMO_SCRIPT.md`. Use the GIF in the X thread and as an image in the Reddit posts where allowed; keep the text capture in the README so nothing depends on an image CDN.

## 5 title hooks

1. **Show HN / GitHub:** `Show HN: WinPulse – Task Manager with a rewind buffer`
2. **r/rust:** `WinPulse: a Windows task manager with a rewind buffer in Rust — 4 crates, hand-rolled JSON, no serde`
3. **r/Windows11:** `I built a tiny terminal Task Manager that rewinds the last 12 minutes, so you can see what spiked`
4. **r/commandline:** `winpulse — process tree, sparklines, rewind history, and --json in one Windows binary`
5. **X / social hook:** `Your CPU spiked 40 seconds ago. Task Manager forgot. WinPulse rewinds it.`

Alternates if the first choice underperforms:

- `Task Manager with a rewind button (native Rust, 1.7 MiB, MIT)`
- `Stop guessing what spiked: a Windows task manager with a ring buffer and JSON output`
- `A 1.7 MiB Rust task manager for Windows 11 with a rewind buffer and an agent-friendly CLI`

## Schedule (Mon–Thu, 14:00–17:00 UTC)

| Day | Time (UTC) | Where | What |
| --- | --- | --- | --- |
| Mon | 14:30 | Hacker News | Show HN post. Stay in the thread for 4+ hours. |
| Mon | 15:30 | X/Twitter | 8-post thread with the TUI GIF, pinned. |
| Tue | 15:00 | r/rust | Technical post: architecture, crates, hand-rolled JSON, testing. |
| Wed | 15:00 | r/Windows11 | User story post: rewind, tree, safe kill; lead with the GIF/capture. |
| Thu | 15:00 | r/commandline | CLI + `--json` post with copy-paste commands. |

Only one Show HN per day across the crew; stagger with sibling launches. Reply to every substantive comment within 48 hours. If a post flops, do not repost the same link the same week; write a follow-up with a real fix or feature instead.

## Show HN

**Title:** Show HN: WinPulse – Task Manager with a rewind buffer

**URL:** `https://github.com/starforge-dev/winpulse`

**Body (also post as the first comment if HN strips text):**

> Hi HN — I built winpulse, a native Rust task manager for Windows 11 with a rewind buffer.
>
> I kept hitting the same annoying loop: something makes my fans spin up, I open Task Manager, and by the time I sort by CPU the culprit is idle again. Task Manager shows live numbers and about 60 seconds of system-level graphs; Process Explorer is amazing for inspection but live-only; htop-style tools don't run natively on Windows and don't persist per-process history.
>
> winpulse is my small answer:
>
> - A terminal UI with a process tree, live search (`/`), sort keys (`c/m/p/n`), a detail pane, and a 60-sample CPU/memory sparkline header.
> - A ring buffer: `winpulse watch` (or the TUI) records system CPU/memory plus tracked per-process metrics to `%LOCALAPPDATA%\winpulse\history.jsonl` (720 samples by default, about 12 minutes at 1 s). `winpulse history --last 60`, `winpulse history <pid>`, and `winpulse summary --since 5m` read it back later, even when winpulse isn't running.
> - Agent-friendly output: every non-TUI command supports `--json` (`watch --json` is JSON Lines), with stable fields and structured refusal/error objects instead of prose. That's the part I use most from coding agents — "what was busy over the last five minutes, and who is its parent?"
> - Guard-railed kills: PID 0, PID 4, 15 critical Windows process names, and winpulse itself are refused unless `--force` is passed. Tree kills check every node first, then terminate leaves before the root. The TUI never exposes `--force`.
>
> Implementation notes: Rust (edition 2021), four direct crates (sysinfo, ratatui, crossterm, clap). JSON parsing/serialization and UTC date math are hand-rolled — no serde, tokio, or chrono. The pure data layer (tree building with orphan/PID-reuse/cycle handling, total-order sorting, filtering, subtree aggregation, ring history, summary, sparklines, safety guards) is OS-independent and unit-tested; only `collector.rs` talks to sysinfo. Release binary is 1.7 MiB on my Windows 11 machine. CI runs fmt, clippy `-D warnings`, 147 tests, and a release build on windows-latest and ubuntu-latest.
>
> Trade-offs I'm explicit about: history is a bounded 720-sample ring, not a 30-day database like Argus; auto-tracking only keeps the top 10 CPU + top 5 memory processes unless you pass `--pid`; per-process CPU follows sysinfo's convention where 100% = one logical core (so values can exceed 100%); there is no GPU/disk/network/handle data and no GUI. It complements Task Manager/Process Explorer; it doesn't replace them. On non-Windows it compiles and tests run, but Windows 11 is the target.
>
> I'd especially value feedback on the JSON schema for agents, the history file format/tracking heuristics, and whether the default ring size/interval makes sense. Install today is `cargo install --git https://github.com/starforge-dev/winpulse` (Scoop/WinGet manifests are on the roadmap). MIT licensed. Thanks for looking!

**Founder first comment (post immediately after submitting):**

> Author here. A couple of details people usually ask about:
>
> 1. **Why a ring buffer instead of SQLite?** The whole state is small (720 lines of compact JSONL by default), survives crashes via atomic temp-file rename, and can be inspected with `Get-Content` or parsed by any agent without a database driver. If you want a longer window, `--keep` raises the ring size; I'm exploring an optional SQLite/Parquet backend and instance identity (`pid + start_time`) for v0.2.
> 2. **Why hand-rolled JSON?** The no-serde constraint keeps the build tiny and fast; `src/json.rs` has a recursive-descent parser with tests for escapes, surrogate pairs, and malformed input. It is not trying to replace serde for general Rust apps.
> 3. **Safety:** try `winpulse kill 4 --tree --json` — it exits 1 with a refusal object and kills nothing. In the TUI, `k` opens a confirm popup; `y` kills the process, `t` kills the tree, `Esc` cancels.
> 4. **What it doesn't do:** GPU, disk/network per process, handles/DLLs/threads, services, suspend/priority. See the comparison in `docs/COMPARISON.md`, which also says where Argus, WinRust, Process Explorer, Task Manager and htop-style tools beat winpulse.
>
> Happy to answer anything about the tree/cycle handling, the ratatui layout, or the JSON shapes.

## X / Twitter thread

Attach the 15–25 s TUI GIF to post 1. Keep each post under 280 characters.

1. Your CPU spiked 40 seconds ago. Task Manager already forgot. I built winpulse: a native Rust task manager for Windows 11 with a rewind buffer. It remembers the last 12 minutes so you can see what actually did it. 🧵
2. The TUI: process tree, live search `/`, sort keys `c/m/p/n`, a detail pane, and 60-sample CPU/mem sparklines in the header. One 1.7 MiB binary. No Electron, no browser, no service. [GIF]
3. The rewind bit: `winpulse watch` records system + tracked-process samples to `%LOCALAPPDATA%\winpulse\history.jsonl` (bounded ring, atomic writes). After the spike: `winpulse history --last 60` or `winpulse history <pid>` … even when winpulse isn't running.
4. `winpulse summary --since 5m` rolls it up: avg/min/peak CPU, memory stats, and the busiest tracked processes. [terminal capture of summary]
5. Built for agents too: every non-TUI command has `--json`. `winpulse list --json`, `tree --json`, `watch --once --json`, `summary --json`, `kill --json`. Stable fields, JSON errors, exit code 1 on refusal. Point your coding agent at it and ask "what was busy 40s ago?"
6. Killing is guarded: PID 0 and 4, 15 critical Windows names, and winpulse itself are refused unless `--force`. Tree kills check every node before touching anything, then kill leaves first. The TUI's confirm popup has no force key.
7. Rust, 4 direct crates (sysinfo, ratatui, crossterm, clap). JSON parser/serializer and date math hand-rolled — no serde/tokio/chrono. Pure data layer with 147 tests covering cycles, orphans, tiebreakers, ring eviction, JSON round-trips, and guards. CI on Windows + Ubuntu.
8. Trade-offs: 720-sample default ring, top 10 CPU + top 5 memory tracked by default, no GPU/disk/network/handles, no GUI, no built-in MCP. Argus does 30-day history with a GUI; Task Manager is already installed. winpulse is the small terminal-first, agent-friendly option. MIT. Code + docs: https://github.com/starforge-dev/winpulse — feedback welcome!

**Follow-up quote-tweet (day 2, only if there are useful questions):** pick one real question (for example, "Why can per-process CPU exceed 100%?") and answer with a short capture/snippet. Do not quote-tweet your own announcement without new information.

## Reddit — r/rust

**Title:** WinPulse: a Windows task manager with a rewind buffer in Rust — 4 crates, hand-rolled JSON, no serde

**Body:**

> Hi r/rust — I'm the author of winpulse, a native Windows 11 task manager with a persisted rewind buffer. It's MIT licensed and the source is here: https://github.com/starforge-dev/winpulse
>
> **What it does:** a ratatui TUI (process tree, `/` search, sort keys, detail pane, 60-sample header sparklines, confirm-kill) plus non-TUI commands (`list`, `tree`, `kill`, `watch`, `history`, `summary`, `top`) that all support `--json`. While `watch`/TUI/`top` run, samples go into a bounded ring (`%LOCALAPPDATA%\winpulse\history.jsonl`, 720 samples by default). `history`/`summary` read it back later.
>
> **Rust-relevant bits:**
> - **4 direct dependencies:** sysinfo 0.30 (no default features), ratatui 0.29, crossterm 0.28, clap 4.5. No serde/tokio/chrono — `src/json.rs` is a small JSON value + serializer + recursive-descent parser, and `src/format.rs` does UTC conversion and duration parsing.
> - **Pure, testable data layer:** `model`, `tree`, `sort`, `filter`, `aggregate`, `ring`, `history`, `summary`, `sparkline`, `format`, `json`, `safety` never touch the OS. Only `collector.rs` calls sysinfo. `#![forbid(unsafe_code)]` is on for the crate and binary.
> - **Tree builder:** handles orphans (missing parent → root), PID reuse (parent start time after child → ignore link), duplicates, self-parent links, and parent cycles (cut at lowest PID), and flattens with recomputed box-drawing prefixes when filtering.
> - **Sorting:** total orders by CPU/memory/name/PID with deterministic tiebreakers ending in PID, so results don't depend on sysinfo's HashMap iteration order.
> - **Ring buffer:** fixed-capacity `RingBuffer<T>` plus `HistoryStore` that rewrites `history.jsonl` atomically (temp + rename) and skips malformed lines when loading.
> - **Safety module:** PID 0/4 + 15 critical names + self-PID guard, all checked for every node before a tree kill starts; process termination itself is leaf-first.
> - **Tests/CI:** 147 tests (134 unit + 13 binary-level integration), `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, release build on windows-latest and ubuntu-latest. TUI layout is regression-tested with ratatui's `TestBackend`.
>
> Release binary is ~1.7 MiB stripped on my Windows 11 x64 machine. Install: `cargo install --git https://github.com/starforge-dev/winpulse` (Scoop/WinGet manifests not merged yet).
>
> **Things I'd like feedback on:** (1) is the JSON schema sensible for tooling/agents, or are fields missing/renamed badly? (2) would you design the history ring differently (compaction, locking, instance identity)? (3) any Rust API/ergonomics issues if you'd use the data-layer modules as a library? I'm also happy to hear where the comparison in docs/COMPARISON.md is unfair — including where winpulse loses to Argus/Task Manager/Process Explorer.
>
> Thanks for reading. I'll be around to answer questions.

*Subreddit note: check r/rust's current self-promotion rules before posting; use a text post with the link in the body (as drafted) rather than a bare link, and answer every technical question.*

## Reddit — r/Windows11

**Title:** I built a tiny terminal Task Manager that rewinds the last 12 minutes, so you can see what spiked

**Body (image/GIF of the TUI at top if the subreddit allows it):**

> Hey r/Windows11. Like a lot of you I've done the "fans spin up → open Task Manager → sorted by CPU → culprit is already back to 0%" dance. Task Manager's Performance tab has system graphs, but it can't tell you which process was burning CPU 40 seconds ago.
>
> So I built **winpulse**, a small native Rust task manager with a rewind buffer. It's one ~1.7 MiB exe, no installer, no admin, no Electron, no background service, and no telemetry.
>
> **What you get in the terminal:**
> - A live process table with a real parent-child tree (`t`), sort keys (`c`, `m`, `p`, `n`), live search (`/`), and a detail pane with path, command line, user, start time, and per-process CPU/memory history.
> - CPU and memory sparklines in the header (last 60 samples).
> - A rewind buffer: while the TUI or `winpulse watch` runs, winpulse records system + tracked process metrics to `%LOCALAPPDATA%\winpulse\history.jsonl` (720 samples ≈ 12 minutes at 1 s). After the spike:
>   - `winpulse history --last 60` → sparklines + last 60 samples
>   - `winpulse history <pid>` → what one process was doing
>   - `winpulse summary --since 5m` → average/peak CPU, memory, busiest tracked processes
> - Safe killing: `k` opens a confirmation and lets you kill either the one process or its whole tree. System-critical processes (PID 0/4, critical names, winpulse itself) are refused by default; `--force` exists on the CLI only.
> - `--json` output on the CLI for scripts/agents.
>
> **Honest limitations:** it's terminal-only, tracks only the top 10 CPU + top 5 memory processes automatically (pin more with `--pid`), the default history is a 720-sample ring (not days of logging), and there's no GPU/disk/network/handle view. Windows 11 is the target; no admin required. Task Manager and Process Explorer still do plenty winpulse doesn't.
>
> **Install right now:** `cargo install --git https://github.com/starforge-dev/winpulse` (Rust toolchain required; Scoop/WinGet manifests are on the roadmap). MIT licensed, source + docs: https://github.com/starforge-dev/winpulse
>
> Demo GIF shows `winpulse` → tree → `/chrome` → kill confirm → `winpulse history --last 60` → `winpulse summary --since 5m`. I'd love feedback on defaults (1 s interval, 720 samples, top 10 CPU + top 5 memory tracking) — what would you want it to remember? I'm the author; happy to answer questions.

*Subreddit note: re-check r/Windows11 rules on self-promotion and images before posting; if link posts are restricted, keep it as a text post with the GIF and put the repo link in the body/comment. Do not cross-post to other Windows subreddits the same day.*

## Reddit — r/commandline

**Title:** winpulse — process tree, sparklines, rewind history, and --json in one Windows binary

**Body:**

> I made a CLI/TUI task manager for Windows 11 called **winpulse**. It's a single ~1.7 MiB Rust binary, MIT licensed: https://github.com/starforge-dev/winpulse
>
> The idea: Task Manager is fine live, but it forgets what happened. winpulse adds a rewind buffer.
>
> **Quick taste (PowerShell):**
>
> ```powershell
> winpulse                                # TUI: tree, / search, c/m/p/n sort, k kill w/ confirm
> winpulse list --sort mem --limit 10     # one-shot table
> winpulse tree --filter svchost          # pruned forest, ancestors kept
> winpulse top --json --limit 5 | ConvertFrom-Json
> winpulse watch --once                   # record a rewind sample (or run `winpulse watch` continuously)
> winpulse history --last 60              # sparklines + samples from history.jsonl
> winpulse history <pid> --last 60        # same for one tracked process
> winpulse summary --since 5m             # avg/min/peak + busiest tracked processes
> winpulse kill <pid> --tree --json       # leaves-first; refuses critical PIDs unless --force
> ```
>
> **Why it might fit your workflow:**
> - Every non-TUI command supports `--json` (compact, stable fields, JSON errors, exit code 1 on error/refusal). `watch --json` streams JSON Lines. Good for `jq`, PowerShell `ConvertFrom-Json`, or an agent.
> - History is plain JSONL at `%LOCALAPPDATA%\winpulse\history.jsonl` (override with `--state-dir`), bounded to `--keep` samples (default 720), written atomically. No database, no service, no GUI needed to query it.
> - `--limit 0` returns all rows; `--filter` matches name, PID, user, status, exe path, and cmdline case-insensitively, including phrases spanning arguments. Display filtering ignores the command line of winpulse and its ancestor wrapper shells, so `--filter chrome` never returns winpulse or the `cmd /c`/`powershell -Command` that launched it (ancestors remain searchable by name/exe/PID).
> - TUI keys: `c/m/p/n` sort, `t` tree, `/` search, `k` confirm-kill (`y` single, `t` tree, `Esc` cancel), `r` refresh now, `q` quit. `--interval`, `--sort`, `--filter`, `--keep` set the initial state.
> - Critical guard: PID 0/4, 15 critical names, and winpulse itself refused without `--force`; tree kills guard all nodes before killing anything.
>
> **Caveats:** Windows-first (the data layer and tests also run on Linux/macOS via sysinfo, but Unix process semantics aren't the target); 100% process CPU = one logical core, so values can exceed 100%; no disk/GPU/network/handles; tracking is top 10 CPU + top 5 memory by default unless you pass `--pid`; the 720-sample ring is ~12 minutes at 1 s, not long-term logging. Install today: `cargo install --git https://github.com/starforge-dev/winpulse` (Rust 1.74+); Scoop/WinGet manifests are planned.
>
> Repo, README, comparison with Task Manager/Argus/Process Explorer, and ten agent recipes: https://github.com/starforge-dev/winpulse — I'm the author, happy to answer questions or hear which flags you'd add.

*Subreddit note: r/commandline prefers text posts with the link in the body and real usage; keep the commands copy-pasteable and avoid marketing adjectives. If the subreddit's rules require a `[P]`/self-promo flair, add it.*

## Comment reply playbook

| Likely comment | Reply outline |
| --- | --- |
| "Why not just use Task Manager / Process Explorer / Argus?" | Agree they're better at X. Task Manager is preinstalled and has GPU/services; Process Explorer owns deep inspection; Argus has 30-day history, sensors, GUI, and MCP. winpulse is for terminal-first users and agents who want a small persistent ring + JSON without a GUI. Link `docs/COMPARISON.md` which lists where winpulse loses. |
| "Why not serde / SQLite / tokio?" | Four direct crates keeps the binary ~1.7 MiB and build fast. JSONL is human-inspectable, small at 720 samples (~200 KB–400 KB), and atomic rename handles crashes. Instance identity and optional storage backends are on the v0.2 roadmap. |
| "CPU can exceed 100% — bug?" | Not a bug: sysinfo reports per-process CPU where 100% = one logical core, so a busy multi-threaded process can hit 200%+. System CPU is clamped 0–100. It's documented in the README and `--help`-adjacent docs. |
| "Why does history <pid> say not tracked?" | Only tracked PIDs are stored: top 10 CPU + top 5 memory by default in `watch`/`top`, or the selected row in the TUI. Use `winpulse watch --pid <pid>`. The error lists which PIDs were tracked. This keeps `history.jsonl` small. |
| "Can it kill Windows Defender / System / PID 4?" | Safety guard refuses PID 0, PID 4, 15 critical names, and winpulse itself unless `--force` is explicit. The OS can still refuse protected processes; winpulse reports the per-PID failure and exits 1. The TUI has no `--force`. |
| "Does it work on Linux/macOS?" | It compiles and the 147 tests run on Linux in CI via sysinfo, and default state dirs fall back to XDG/HOME. Windows 11 is the target and the only platform manually smoked; Unix process semantics (status, users) differ. |
| "Where's the MCP server?" | Not in v0.1; the JSON CLI is designed to be wrapped by agents, and an MCP shim is on the v0.3 roadmap/community welcome. Argus already ships an MCP server today. |
| "What about themes?" | Preview presets and keybinding notes are in `extras/`; themes/config are v0.2. The current TUI sticks to 16 ANSI colors for compatibility. |
| "Nice, but only 12 minutes?" | Raise `--keep` and/or `--interval` (e.g. `--keep 3600 --interval 5` ≈ 5 hours) at the cost of file size. Long-term retention, instance identity, and compaction are v0.2 design topics. |
| "Does the filter match the shell I launched it from?" | Not for command-line-only text: winpulse ignores its own argv and the argv of its ancestor chain, so `cmd /c "winpulse ... --filter chrome"` and `powershell -Command ...` never self-match. Ancestors stay searchable by name, PID, exe, user and status; unrelated processes' command lines are searched, including phrases spanning arguments. |

## Post-launch checklist

- [ ] CI green on the tag; release binary and checksums attached (once release automation exists).
- [ ] README badges point at the real workflow; package-manager hints updated only when manifests are merged.
- [ ] Reply to every substantive HN/Reddit/X comment in the first 48 hours; merge a first external PR in week one.
- [ ] Open good-first issues from the roadmap (themes/config, replay view, Scoop manifest, instance identity, CSV export).
- [ ] Share the launch with the sibling lanes: mention [binlens-mcp](https://github.com/starforge-dev/binlens-mcp) (binary inspection over MCP) and [millmesh](https://github.com/starforge-dev/millmesh) (agent-native parametric 3D engine) where relevant, without hijacking threads.
- [ ] Log questions/critiques that repeat; turn the top three into docs or issues.
