# winpulse — 45-second demo recording script

**Format:** 1920×1080, 60 fps, one terminal, no talking head. Burned-in captions
and a quiet heartbeat pulse in the music. The full 45 seconds tells one story:
*find the hot process → see who it spawned → end the subtree → watch a new
spike happen and vanish → rewind the last 60 seconds and catch it.*

**Primary deliverables**

| File | Use | Spec |
| --- | --- | --- |
| `winpulse-demo-45s.mp4` | Master video: README video link, Show HN follow-up, YouTube/X native upload | 1920×1080, H.264, 60 fps, AAC 128 kbps, 45.0 s |
| `winpulse-demo-20s.gif` | README hero, X thread, Reddit posts (the launch kit asks for a 15–25 s GIF) | 20.0 s cut from the master, 960×540, 12 fps, ≤ 8 MB; cut list in §5 |
| `winpulse-demo-poster.png` | Video thumbnail and the GitHub social preview PNG the launch kit asks for | 1280×640, exported from `assets/social-preview.svg` |
| `winpulse-demo-45s.srt` | Captions / accessibility for the 45 s master | English, timing matches the table below |

**The one-line concept:** you see a CPU spike, the processes that caused it
have already exited, and winpulse still shows you exactly what happened.

---

## 1. Pre-roll setup (do this once; not recorded)

### Machine and terminal

- Use a clean Windows 11 VM/snapshot or a dedicated demo profile. No personal
  paths, tokens, browser tabs or notifications on screen.
- Machine with at least **4 logical cores** (8+ is better): the demo workload
  burns one core per worker, so more cores make the system-wide CPU spike
  bigger. Close everything else heavy.
- Windows Terminal, **150 columns × 40 rows**, dark theme (dark navy background
  such as `#0B1020`, light text, cyan/green accents), font **Cascadia Mono
  14 pt** or Cascadia Code, no acrylic/transparency, block cursor.
- Turn on **Focus / Do Not Disturb**, hide desktop icons, mute system sounds,
  and stop one-off tray apps.
- Recorder: OBS or Xbox Game Bar at 1920×1080 / 60 fps, capturing the terminal
  window only, with 1.25× scale so 150 columns fill the frame. Record a
  separate clean VO track in the same session or afterwards.

### Demo directory

```powershell
New-Item -ItemType Directory -Force C:\demo | Out-Null
Set-Location C:\demo
```

Save the script from [Appendix A](#appendix-a-demohangjs) as
`C:\demo\demo-hang.js`. It starts one idle parent `node.exe` and one busy
worker per logical core minus one, then exits on its own after the given
number of seconds. All demo commands pass `--state-dir .\demo-state`, so the
recording never reads or writes your real `%LOCALAPPDATA%\winpulse` history.

### The setup command (run at T−12 s)

Start the **pre-roll burners** (for the TUI shots) and the **timed spike** (for
the watch/summary shots) right before you press Record:

```powershell
# T-12 s: clean slate
Remove-Item -Recurse -Force .\demo-state -ErrorAction SilentlyContinue

# T-12 s: leave running during the TUI segment; the tree kill ends it on camera
Start-Process node -ArgumentList '.\demo-hang.js', '300' -WorkingDirectory C:\demo -WindowStyle Hidden

# T-12 s: fires at T+24 s of the recording and burns for 10 s, then exits by itself
Start-Job -Name spike -ScriptBlock {
    Start-Sleep -Seconds 36
    Set-Location C:\demo
    node .\demo-hang.js 10
} | Out-Null

# Leave this typed on the prompt (do NOT press Enter yet):
winpulse --state-dir .\demo-state
```

Start recording. At **T+0:00** the prompt already shows the command; press
Enter at 0:03.

### Rehearsal checklist

- Run the whole thing twice without recording and check the clock: the spike
  must begin around **0:24** and you must press `Ctrl+C` at **0:32**.
- Confirm `winpulse --state-dir .\demo-state summary --since 60s` shows a CPU
  peak above 70% and `node.exe` rows in `TOP TRACKED PROCESSES`.
- In the TUI tree view, note how many `↓` presses reach the **parent**
  `node.exe`: select rows and watch the Process pane until `CMD` reads
  `node.exe .\demo-hang.js 300` and **not** `--worker`. It is usually the
  fourth or fifth row, but it depends on the ancestor chain, so count it in
  rehearsal.
- Clear PowerShell history noise with `Clear-Host` before the take. Keep the
  commands in PSReadLine history (press `↑`) so you type them cleanly.
- If you overshoot 0:34, the spike job is done and `summary --since 60s` at
  0:35 still includes the peak; just do not start `summary` later than 0:35.

---

## 2. The 45-second timeline

Times are approximate; cut on action, not on the clock. "VO" is voiceover,
"Overlay" is burned-in text.

| Time | Picture / action | Overlay | VO |
| --- | --- | --- | --- |
| **0:00–0:03** | Terminal at the prompt with `winpulse --state-dir .\demo-state` typed, cursor blinking. Brand title card fades in over the top. | Logo + **winpulse** + "Task Manager with a rewind button." | "Task Manager with a rewind button." |
| **0:03–0:06** | Press `Enter`. The TUI paints a fully populated table on the first frame: top rows are red `node.exe` processes at 90–100% CPU, header CPU is high with a climbing sparkline. Hold 1 s. | `native Rust · Windows 11` | "This is winpulse: a native Rust process explorer for Windows 11." |
| **0:06–0:10** | Type `/demo-hang`, press `Enter` (filter applies live). Press `t` for tree view. Press `↓` until the Process pane's `CMD` section reads `node.exe .\demo-hang.js 300` (the parent, not a `--worker`). | `search-as-you-type · tree view · 60-sample sparklines` | "Filter as you type. Flip to a real process tree." |
| **0:10–0:14** | Hold on the Process pane (slow push-in in the edit): PID and parent, memory as % of RAM, start time, the REWIND CPU/MEM sparklines, executable path, command line. | `Process pane: PID, parent, cmdline, REWIND sparklines` | "Select a process to see its command line and its last sixty samples of CPU and memory." |
| **0:14–0:16** | Press `k`. The yellow double-border popup appears: `Kill PID …?` with `[y] kill process  [t] kill process tree  [Esc] cancel`. Hold so viewers can read it. | `k → confirm` | "Kill one process…" |
| **0:16–0:19** | Press `t`. The rows vanish. The footer shows the green status: `Killed PID … (node.exe) and N descendant(s)`. | `tree kill: leaves first, root last` · `critical PIDs refused before anything dies` | "…or end the whole subtree, leaves first, root last. Critical system processes are refused before anything is killed." |
| **0:19–0:21** | Press `q`. The terminal restores cleanly to the prompt. | — | — |
| **0:21–0:26** | Type and run `winpulse --state-dir .\demo-state watch` → `Enter`. The live view shows the CPU/MEM sparklines and table. At **0:24** the timed job fires: CPU shoots up, the header sparkline jumps from flat to a tall green/cyan block, the `node.exe` workers climb to the top in red. | `winpulse watch` · `1 sample / second` | "Now watch a spike happen." |
| **0:26–0:32** | Hold on the climb for 3–4 s. If the sparkline is short, let it run to 0:32. Press `Ctrl+C` at **0:32** (the spike's processes exit on their own by ~0:34). | `the processes are about to exit by themselves` | "By the time you look, they can already be gone." |
| **0:32–0:36** | At the prompt, run `winpulse --state-dir .\demo-state summary --since 60s` → `Enter`. The report shows `CPU avg … min … peak 9x% last …`, the two sparklines, and `TOP TRACKED PROCESSES BY AVG CPU` with the `node.exe` workers at the top. Slow push-in on the peak and the table. | `rewind: the last 60 seconds` | "Rewind. Peak CPU in the last sixty seconds, and the processes that did it." |
| **0:36–0:40** | Run `winpulse --state-dir .\demo-state history --last 15` → `Enter`. The table shows the flat seconds, the spike bump, and the fall — with the `CPU` and `MEM` sparklines on top. | `history.jsonl · no command lines stored` | "Every second lives in a small local ring buffer — no command lines, no secrets." |
| **0:40–0:45** | Cut to the end card (dimmed terminal behind it): `assets/banner.svg` (or its mark + wordmark), tagline, feature chips and the repo URL. | **winpulse** — "Task Manager with a rewind button." · `process tree · sparklines · rewind buffer · --json for agents` · `github.com/starforge-dev/winpulse` · `MIT` | "winpulse. Task Manager with a rewind button." |

**Full voiceover script (114 words; about 42 seconds at 165 words per minute):**

> Task Manager with a rewind button.
> This is winpulse: a native Rust process explorer for Windows 11.
> Filter as you type. Flip to a real process tree. Select a process to see its
> command line and its last sixty samples of CPU and memory.
> Kill one process, or end the whole subtree, leaves first. Critical system
> processes are refused before anything is killed.
> Now watch a spike happen. By the time you look, the processes can already be
> gone.
> Rewind. Peak CPU in the last sixty seconds, and the processes that did it.
> Every second lives in a small local ring buffer — no command lines, no
> secrets.
> winpulse. Task Manager with a rewind button.

If you prefer no voiceover, the burned-in captions and overlays carry the
story on their own. Keep the captions identical to the VO lines.

---

## 3. Fallback: manual spike in a second pane

Use this if the timed `Start-Job` is unreliable on your machine. It is easier
to hit the beat and just as honest on camera.

1. Use the same pre-roll, but skip the `Start-Job` lines. Open Windows
   Terminal as a **vertical split**: left pane 120 columns (winpulse), right
   pane ~40 columns (the "workload" shell).
2. Run the whole TUI segment (0:00–0:21) in the left pane.
3. At 0:21, run `winpulse --state-dir .\demo-state watch` in the left pane.
4. At 0:24, type `node .\demo-hang.js 10` in the right pane and press Enter.
   The left pane's CPU line jumps within a second; the right pane shows the
   parent `node.exe` plus its workers for ten seconds.
5. Press `Ctrl+C` in the left pane at 0:32 and finish with `summary` and
   `history` as scripted.

If you have no second pane, run the timed job on a stopwatch; a one-second
drift does not matter.

---

## 4. What to emphasize while recording

- **First frame:** the TUI must already be populated when the alternate screen
  appears (winpulse warms up before switching screens). Do not cut to an empty
  table.
- **Red rows:** CPU at or above 50% is red, at or above 10% is yellow. Make
  sure the pre-roll burners are the only heavy load so the top rows are red.
- **The tree:** in the filtered tree the `demo-hang` processes sit under the
  chain of ancestors that launched them (for example
  `… → explorer.exe → WindowsTerminal.exe → pwsh.exe → node.exe → workers`),
  because a filtered tree keeps the ancestors needed to show the real
  hierarchy. That is the real forest, not a bug. The `--worker` children are
  the hot red rows; the parent without `--worker` is the row to select for the
  tree kill. There can be more than two workers, depending on core count.
- **The confirmation popup:** pause for two full seconds before pressing `t`.
  It is the only destructive moment in the video and viewers should read the
  choices.
- **Truthfulness:** do not speed up or reorder the `watch` → `summary` → `history`
  outputs; the timestamps, peak and top-process table must be the real ones
  from the same run. Do not show `--force`, and never kill anything except the
  demo `demo-hang.js` processes.
- **Clean frame:** no user names or host names you would not publish. The
  demo's `USER` column is fine if the account is called `demo` or similar; on
  a personal machine, record in a clean VM.
- **Keep it 45.0 s.** If a take runs long, trim dead time at the prompt (not
  the confirmation popup, not the spike).

---

## 5. Editing notes

- **Cut rhythm:** hard cuts at 0:03, 0:21, 0:32, 0:40. Add 0.15 s dip-to-dark
  before the end card.
- **Punch-ins:** 1.25–1.4× over the Process pane (0:10–0:14), the kill popup
  (0:14–0:19), the summary peak/table (0:32–0:36) and the history bump
  (0:36–0:40). Keep the full terminal readable in the wide shots.
- **Safe areas:** 90 px margin on all sides for 16:9 crops; keep captions in
  the lower third with a solid or 80% dark pill behind them.
- **Brand kit:** use `assets/banner.svg` for the end card, `assets/logo.svg`
  for the corner watermark, `assets/social-preview.svg` for the poster.
  Palette: background `#070C14`–`#0B1524`, green `#34F5A4`, cyan `#22D3EE`,
  text `#F2F8FF`, muted `#8FA9C2`. Overlay headings in Segoe UI / Inter Bold,
  commands in Cascadia Code / Consolas.
- **Motion:** subtle; no spinning transitions. The heartbeat motif can run as
  a thin ECG line along the bottom during the title and end cards, pulsing
  once when the spike hits at 0:24.
- **Music:** soft synth pulse around 100 BPM with a heartbeat kick on beats 1
  and 3; duck it 8–10 dB under the VO; let it cut to one low hit on the end
  card. Use a track you have the right to publish.
- **Captions:** burn in the VO lines (two lines max, 32–40 px), plus small
  mono labels for each command as it is typed. Export a matching `.srt`.
- **The 20-second GIF (cut from the 45 s master, for the README, X thread and
  Reddit posts):** 960×540, 12 fps, two-pass palette, loop forever, ≤ 8 MB.
  Use these source ranges so the story stays intact:

  | GIF time | Source (master) | What it shows |
  | --- | --- | --- |
  | 0:00–0:02 | 0:03–0:06 | TUI first frame, hot red `node.exe` rows, climbing header sparkline; tagline overlay "Task Manager with a rewind button." |
  | 0:02–0:06 | 0:06–0:11 | `/demo-hang` typed, `t` tree view, `↓` to the parent, Process pane visible |
  | 0:06–0:09 | 0:10–0:13 | Push-in on the Process pane: PID, parent, cmdline, REWIND sparklines |
  | 0:09–0:13 | 0:14–0:19 | `k` → popup (hold ~1.5 s) → `t` → green "Killed PID … and N descendant(s)" status |
  | 0:13–0:17 | 0:32–0:36 | `summary --since 60s` output: peak CPU and top tracked `node.exe` rows; overlay "rewind: the last 60 seconds" |
  | 0:17–0:20 | 0:36–0:40 + end card | `history --last 15` sparkline bump, then the wordmark + tagline + repo URL overlay |

  If the GIF is over 8 MB, drop it to 800×450 or trim the push-in beat — never
  cut the kill popup or the summary peak.

---

## 6. Export and publishing checklist

- [ ] 45.0 s master, 1920×1080, 60 fps, H.264 high profile, AAC 128 kbps,
      faststart enabled; loudness about −16 LUFS.
- [ ] No notifications, personal paths, tokens or unintended process
      command lines visible in any frame (pause on frame 0:10 and check the
      Process pane; the demo command lines contain only `demo-hang.js`).
- [ ] `winpulse-demo-20s.gif` ≤ 8 MB; `winpulse-demo-poster.png` exported at
      1280×640 from `assets/social-preview.svg` for the video thumbnail and
      GitHub social preview.
- [ ] `.srt` uploaded; captions also burned in.
- [ ] Alt text written for the GIF and poster: "winpulse TUI showing the
      process tree, red hot node.exe workers, a kill-tree confirmation, and a
      rewind summary of the last 60 seconds."
- [ ] Cross-check every claim against `README.md`, `docs/FAQ.md` and
      `docs/COMPARISON.md`; do not add numbers the docs cannot back up.
- [ ] Clean up the demo machine afterwards: the pre-roll burners are ended on
      camera at 0:18 and the spike exits by itself around 0:34; if a rehearsal
      was aborted, find stragglers with `winpulse list --filter demo-hang` and
      end the parent with `winpulse kill <pid> --tree`. Then run
      `Get-Job | Remove-Job -Force`, `Set-Location C:\demo`,
      `Remove-Item -Recurse -Force .\demo-state` (and delete `C:\demo` if you
      do not want to keep the script).

---

## Appendix A: `demo-hang.js`

Throwaway demo workload. One parent `node.exe` (idle) plus one busy worker
per logical core minus one, so the machine-wide CPU total climbs; everything
exits by itself after the given number of seconds. Only run and kill these
processes on the demo machine.

```js
// demo-hang.js — throwaway demo workload: one idle parent + busy workers.
// Usage: node demo-hang.js [seconds]      (default 120)
//        node demo-hang.js --worker <s>   (internal)
'use strict';

const os = require('node:os');
const { fork } = require('node:child_process');

if (process.argv[2] === '--worker') {
  const end = Date.now() + Number(process.argv[3] || 120) * 1000;
  // Burn one logical core until the deadline.
  while (Date.now() < end) {
    Math.sqrt(Math.random());
  }
  process.exit(0);
}

const seconds = Math.max(1, Number(process.argv[2] || 120));
const cpus = typeof os.availableParallelism === 'function'
  ? os.availableParallelism()
  : os.cpus().length;
const workers = Math.max(2, cpus - 1);

console.log(`demo-hang: parent ${process.pid}, ${workers} workers, ${seconds}s`);
for (let i = 0; i < workers; i += 1) {
  fork(__filename, ['--worker', String(seconds)]);
}
setTimeout(() => process.exit(0), seconds * 1000 + 1500);
```

Notes:

- On a 4-core laptop it starts 1 parent + 3 workers (about 75% total CPU);
  on a 16-thread desktop, 1 parent + 15 workers (about 94%).
- Workers inherit the parent's command line pattern `demo-hang.js --worker`,
  so `/demo-hang` in the TUI, `--filter demo-hang` and `--filter worker` all
  find them.
- The pre-roll instance runs with `300` seconds so it is alive for the TUI
  segment; the tree kill ends it around 0:18. The timed spike runs with `10`
  seconds and exits on its own around 0:34 — which is the point of the rewind
  beat.
