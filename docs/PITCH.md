# winpulse — Pitch Kit

Copy for launch posts, README headers, social bios, and directory listings.
Everything here is original and MIT-licensed with the rest of the repo.

---

## 10 taglines

1. **Task Manager with a rewind button.**
2. **See what spiked. Rewind. Kill the tree.**
3. **Windows Task Manager, with a memory of the last 60 seconds.**
4. **Your CPU spiked 40 seconds ago. winpulse shows you exactly what did it.**
5. **Every spike leaves a trail. winpulse rewinds it.**
6. **Process trees, sparklines, rewind buffer, JSON. One native Rust binary.**
7. **Kill the parent, not just the child.**
8. **The 60-second black box for your Windows process list.**
9. **Built for Windows 11. Scriptable for agents.**
10. **Stop guessing what spiked. Rewind.**

### Short variants (for bios and badges)

- **winpulse** — a native Rust task manager for Windows 11 with a rewind ring buffer.
- **winpulse** — process tree, sparklines, kill-tree, `--json`, live TUI.
- **winpulse** — Task Manager with a rewind button.

---

## 3 blurbs (each ≤ 280 characters)

### A. For Windows power users

> winpulse is a fast native Rust task manager for Windows 11. Get a real process tree, live CPU and memory sparklines, instant search, confirmed kill-tree, and a rewind ring buffer that shows exactly what spiked in the last 60 seconds. No Electron, no browser.

### B. For agent builders and automation

> Give your agent eyes on the machine. winpulse --json returns a clean snapshot of every Windows process: PID, parent, command line, CPU, memory, plus a rewind buffer of the last 60 seconds. Search, inspect and kill whole trees from scripts, CI or a coding agent.

### C. For Rust developers

> A native Rust process explorer for Windows 11 with a rewind ring buffer. Built on sysinfo, ratatui and crossterm, winpulse ships as one binary with a scriptable CLI, a live TUI and --json output for tooling. Process trees, sparklines and kill-tree that work on Windows.

---

## Usage notes

- **GitHub "About" description:** Task Manager with a rewind button. Native Rust process explorer for Windows 11: process tree, CPU/mem sparklines, 60-second rewind buffer, kill-tree, JSON and TUI.
- **Primary tagline everywhere:** "Task Manager with a rewind button."
- **Secondary line for README first screen:** "See what spiked, when it spiked, and which child process did it — then end the whole subtree in one keystroke."
- **Claims policy:** Say "native Rust", "single binary" and "Windows 11". Do not claim exact startup, memory or overhead numbers in copy; point readers to the measured table in `docs/COMPARISON.md` and to `--help` for the exact flags of the version they installed.
- **Do not say:** "replaces Task Manager / Process Explorer", "works on Linux/macOS", or "kills protected system processes". winpulse is a focused Windows 11 tool that complements the built-in tools, and the docs say so.
