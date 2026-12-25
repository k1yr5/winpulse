# winpulse agent recipes

Ten copy-paste recipes for agents and scripts driving winpulse's JSON CLI on Windows. Every recipe is
plain PowerShell (Windows PowerShell 5.1 or PowerShell 7) around `winpulse ... --json`; the same JSON
works from Python, Node, Go or `jq` if you prefer another language.

The commands and JSON shapes here were written against the v0.1.0 CLI (`src/cli.rs`,
`src/commands.rs`, `src/json.rs`). If `winpulse --help` in your build disagrees with anything below,
the binary is the source of truth.

## Before you paste

- Put `winpulse.exe` on `PATH`, or replace `winpulse` with the full path in the recipes.
- These snippets are written for a normal PowerShell prompt or a `.ps1` script. They avoid `exit` so
  pasting them does not close your shell.
- The examples were formed to work on both Windows PowerShell 5.1 and PowerShell 7.

### The CLI surface used here

| Command | What it does |
| --- | --- |
| `winpulse list --json [--sort cpu\|mem\|name\|pid] [--limit N] [--filter SUBSTR]` | One-shot process list. Default sort `cpu`, default `--limit 25`; `--limit 0` returns every row. Does not write history. |
| `winpulse top --json [--sort ...] [--limit N] [--filter SUBSTR] [--no-record] [--keep N]` | Same JSON as `list`, plus `recorded` / `history_path`. Records one rewind sample unless `--no-record`. |
| `winpulse watch --once --json [--pid N[,N...]] [--keep N]` | Records one rewind sample, prints it as a single JSON line, exits. Without `--once` it prints one JSON line per tick until `Ctrl+C`. |
| `winpulse tree --json [--sort pid] [--filter SUBSTR]` | Nested process forest. `--filter` keeps matches and their ancestors. |
| `winpulse kill <pid> [--tree] --json` | Terminates a process (or its subtree, leaves first). The critical-PID guard runs first. **Never add `--force` from automation.** |
| `winpulse history [pid] --json [--last N]` | Reads the persisted rewind buffer (`%LOCALAPPDATA%\winpulse\history.jsonl`). `--last` defaults to 60. |
| `winpulse summary --since <duration> [--top N] --json` | Aggregates history samples in the last `60s`, `5m`, `1h`, ... |
| `winpulse [--state-dir DIR] ...` | `--state-dir` is global (before or after the subcommand) and moves `history.jsonl` out of the default `%LOCALAPPDATA%\winpulse`. |

### JSON output shapes

| Command | Top-level keys |
| --- | --- |
| `list`, `top` | `ts`, `sort`, `filter`, `limit`, `total_processes`, `matched`, `count`, `system`, `processes[]` (+ `recorded`, `history_path` for `top`) |
| `watch --once --json` | One history sample: `ts`, `cpu_percent`, `mem_used_bytes`, `mem_total_bytes`, `process_count`, `tracked[]` where each entry is `{pid, name, cpu_percent, memory_bytes}` |
| `tree` | `ts`, `sort`, `filter`, `total_processes`, `count`, `system`, `roots[]`; each node is a process object plus `subtree_cpu_percent`, `subtree_memory_bytes`, `subtree_process_count`, `children[]` |
| `kill` | Attempt: `ok`, `requested_pid`, `tree`, `force`, `refused`, `killed`, `total`, `results[]`. Refusal or missing PID: `error`, `ok`, `requested_pid`, `tree`, `force`, `refused`, `results` (exit code 1) |
| `history` (system) | `scope: "system"`, `pid: null`, `count`, `from_ts`, `to_ts`, `sparkline_cpu`, `sparkline_mem`, `samples[]` |
| `history <pid>` (process) | `scope: "process"`, `pid`, `name`, `count`, `from_ts`, `to_ts`, `sparkline_cpu`, `sparkline_memory`, `avg_cpu_percent`, `peak_cpu_percent`, `avg_memory_bytes`, `peak_memory_bytes`, `samples[]` |
| `summary` | `window_seconds`, `from_ts`, `to_ts`, `samples`, `system{...}`, `processes[]` |

A process object has these fields:

| Field | Type | Notes |
| --- | --- | --- |
| `pid` | integer | Process ID. |
| `ppid` | integer or `null` | Parent PID when Windows reports one. |
| `name` | string | Image name, usually ending in `.exe`. |
| `exe` | string or `null` | Full executable path when Windows exposes it. |
| `cmdline` | array of strings | Arguments **already split**; join with spaces to display. Can be empty. |
| `status` | string | `Run`, `Sleep`, `Idle`, `Stop`, `Zombie`, ... |
| `cpu_percent` | number | 100 = one logical core; multi-threaded processes can exceed 100. |
| `memory_bytes` | integer | Working set in bytes. |
| `start_time` | integer | Unix seconds; `0` when unknown. |
| `user` | string or `null` | Owning account when Windows exposes it. |

`system` is `{cpu_percent, mem_used_bytes, mem_total_bytes, mem_percent, process_count, uptime_seconds}`.
`null` values mean Windows did not expose the field to your privilege level, not that the process is
suspicious.

### Failure handling

- With `--json`, winpulse reports errors as a JSON object on **stdout**, for example
  `{"error":"...","samples":[]}`, and exits with code 1. Check `$LASTEXITCODE` before parsing.
- `kill --json` exits 0 only when every intended target was terminated. A partial tree kill sets
  `ok: false`, lists per-target `results[]`, and exits 1. `refused: true` means the critical-PID guard
  stopped the operation before anything was touched.
- Every recipe below follows the same pattern: capture raw output, check `$LASTEXITCODE`, then parse.

### Ground rules for autonomous agents

1. **Never pass `--force`.** The guard refusing a kill means you are targeting the wrong thing. If a
   process is protected, report it; do not look for an override.
2. **Kill exact targets.** PID plus expected image name, plus `start_time` from the same snapshot
   where you can. Never kill by name, pattern or "first match".
3. **Do not parse the human table.** Use `--json`; the table is for people.
4. **Redact before you log or post.** `cmdline` can contain API keys, tokens and passwords. The
   persisted rewind buffer holds no command lines, but `list`, `top`, `tree` and `watch` output do.
   See `SECURITY.md`.
5. **Isolate scheduled work.** Use `--state-dir` for jobs that should not mix their samples with your
   interactive rewind buffer.

---

## Recipe 1 — Kill a runaway Node.js process safely (filter → confirm PID → kill)

**Use when** a `node.exe` is eating CPU or memory and you want a human to pick the exact process, or
an agent already knows which PID it wants. The recipe filters candidates, re-reads the live table to
confirm the PID is still the same image, asks for an explicit `YES`, then calls `winpulse kill` and
verifies the process is gone. `Read-Host` makes this interactive; for non-interactive agents, see the
note after the block.

```powershell
# --- Step 1: filter candidates (all processes, sorted by CPU) -----------------------------
$raw = winpulse list --json --sort cpu --limit 0
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

$candidates = @($doc.processes | Where-Object {
    $_.name -ieq 'node.exe' -and ($_.cpu_percent -ge 25 -or $_.memory_bytes -ge 500MB)
} | Sort-Object cpu_percent -Descending)

if ($candidates.Count -eq 0) {
    'No node.exe process is at or above 25% CPU or 500 MB right now.'
} else {
    $candidates | Select-Object -First 10 `
        @{n='PID';e={$_.pid}}, @{n='PPID';e={$_.ppid}}, @{n='CPU%';e={$_.cpu_percent}},
        @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}},
        @{n='Started';e={[DateTimeOffset]::FromUnixTimeSeconds([int64]$_.start_time).LocalDateTime.ToString('HH:mm:ss')}},
        @{n='Cmd';e={($_.cmdline -join ' ')}} | Format-Table -AutoSize -Wrap
}

# --- Step 2: enter the exact PID and re-check it against a fresh table --------------------
$entry = Read-Host 'Enter the PID to terminate (blank to abort)'
$targetPid = 0
if ($entry -match '^\d+$') { $targetPid = [int]$entry }

$target = $null
if ($targetPid -gt 0) {
    $snapRaw = winpulse list --json --limit 0
    if ($LASTEXITCODE -ne 0) { throw ($snapRaw | ConvertFrom-Json).error }
    $found = @(($snapRaw | ConvertFrom-Json).processes | Where-Object { $_.pid -eq $targetPid })
    if ($found.Count -eq 0) {
        Write-Warning "PID $targetPid is not running (any more)."
    } elseif ($found[0].name -ine 'node.exe') {
        Write-Warning "PID $targetPid is '$($found[0].name)', not node.exe. Refusing to continue."
    } else {
        $target = $found[0]
        $target | Select-Object pid, ppid, name, user, status, cpu_percent,
            @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}},
            @{n='Started';e={[DateTimeOffset]::FromUnixTimeSeconds([int64]$_.start_time).LocalDateTime.ToString('yyyy-MM-dd HH:mm:ss')}},
            @{n='Cmd';e={($_.cmdline -join ' ')}} | Format-List
    }
} else {
    'Aborted: no PID entered.'
}

# --- Step 3: confirm, kill through winpulse, verify ---------------------------------------
if ($target) {
    $answer = Read-Host "Type YES to terminate PID $($target.pid) ($($target.name))"
    if ($answer -ceq 'YES') {
        $killRaw = winpulse kill $target.pid --json
        $killCode = $LASTEXITCODE
        $killDoc = $killRaw | ConvertFrom-Json
        if ($killCode -ne 0) {
            $detail = @($killDoc.results | Where-Object { -not $_.ok } | ForEach-Object { "PID $($_.pid): $($_.error)" }) -join '; '
            Write-Warning "Kill failed (exit $killCode): $($killDoc.error) $detail"
        } else {
            "Killed PID $($killDoc.requested_pid): $($killDoc.killed) of $($killDoc.total) process(es)."
        }
        $afterRaw = winpulse list --json --limit 0
        $after = @(($afterRaw | ConvertFrom-Json).processes | Where-Object { $_.pid -eq $target.pid })
        if ($after.Count -eq 0) { "Verified: PID $($target.pid) is no longer listed." }
        else { "PID $($target.pid) is still listed ($($after[0].name)); check the warning above." }
    } else {
        'Aborted: kill not confirmed.'
    }
}
```

**Notes**

- For a non-interactive agent, replace the `Read-Host` lines with a parameter (`param([int]$TargetPid)`
  at the top of a `.ps1`) and keep the image-name check and the `kill --json` result check. For the
  fully hardened version with start-time pinning and subtree vetting, use `Stop-WinpulseProcess` from
  [Recipe 9](#recipe-9--guard-against-killing-critical-pids).
- `winpulse kill <pid>` ends only that process; children of the node process (workers, watchers) keep
  running. If you truly need the subtree, inspect `winpulse tree --json` first and use
  `winpulse kill <pid> --tree --json` deliberately.
- `refused: true` in the kill result means the critical-PID guard blocked the kill before touching
  anything. Report it; do not retry with `--force`.

---

## Recipe 2 — Top 10 memory hogs (plus memory by image name)

**Use when** memory is tight and you want the biggest processes, and then the biggest applications
once helper processes are grouped by image name. `winpulse` does the sorting and limiting.

```powershell
# Top 10 processes by memory (winpulse sorts, PowerShell formats)
$raw = winpulse list --json --sort mem --limit 10
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

"Top $($doc.count) of $($doc.matched) processes by memory · system memory $([math]::Round($doc.system.mem_percent, 1))% ($([math]::Round($doc.system.mem_used_bytes / 1GB, 1)) / $([math]::Round($doc.system.mem_total_bytes / 1GB, 1)) GiB used)"

$doc.processes | Select-Object `
    @{n='PID';e={$_.pid}},
    @{n='Name';e={$_.name}},
    @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}},
    @{n='RAM%';e={ if ($doc.system.mem_total_bytes -gt 0) { [math]::Round(100 * $_.memory_bytes / $doc.system.mem_total_bytes, 1) } else { 0 } }},
    @{n='CPU%';e={$_.cpu_percent}},
    @{n='User';e={ if ($_.user) { $_.user } else { '-' } }},
    @{n='Command';e={
        $cmd = ($_.cmdline -join ' ')
        if ($cmd.Length -gt 64) { $cmd.Substring(0, 61) + '...' } else { $cmd }
    }} | Format-Table -AutoSize -Wrap

# Memory by image name: which application is the real hog when it spawns 20 helpers?
$allRaw = winpulse list --json --limit 0
if ($LASTEXITCODE -ne 0) { throw ($allRaw | ConvertFrom-Json).error }
($allRaw | ConvertFrom-Json).processes |
    Group-Object name |
    ForEach-Object {
        [pscustomobject]@{
            Name     = $_.Name
            Count    = $_.Count
            TotalMiB = [math]::Round((($_.Group | Measure-Object memory_bytes -Sum).Sum) / 1MB, 1)
            PeakMiB  = [math]::Round((($_.Group | Measure-Object memory_bytes -Maximum).Maximum) / 1MB, 1)
        }
    } | Sort-Object TotalMiB -Descending | Select-Object -First 10 | Format-Table -AutoSize
```

**Notes**

- `RAM%` is the process working set as a share of total physical RAM; Windows may report
  `mem_used_bytes` slightly differently, so treat it as a guide, not an accounting figure.
- The grouped list is where browsers and Electron apps show their real cost: twenty `msedge.exe`
  or `chrome.exe` rows can add up to several gigabytes.
- Same top 10 for agents that already use `jq`:

```powershell
winpulse list --json --sort mem --limit 10 | jq -r '.processes[] | "\(.pid)\t\(.name)\t\((.memory_bytes / 1048576 * 10 | floor) / 10) MiB"'
```

---

## Recipe 3 — Processes started in the last 5 minutes

**Use when** something just appeared on the machine — a new agent, a leftover build step, a suspicious
listener — and you want everything younger than five minutes. `start_time` is Unix seconds.

```powershell
$windowSeconds = 300   # last 5 minutes
$raw = winpulse list --json --sort pid --limit 0
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

# Use the snapshot's own timestamp as "now" so clock skew between tools cannot hide or invent processes
$cutoff = [int64]$doc.ts - $windowSeconds
$recent = @($doc.processes | Where-Object { $_.start_time -ge $cutoff } | Sort-Object start_time -Descending)

"$($recent.Count) process(es) started in the last $windowSeconds s (snapshot ts $($doc.ts), cutoff $cutoff):"
$recent | Select-Object `
    @{n='Started';e={[DateTimeOffset]::FromUnixTimeSeconds([int64]$_.start_time).LocalDateTime.ToString('HH:mm:ss')}},
    @{n='AgeS';e={[int64]$doc.ts - [int64]$_.start_time}},
    @{n='PID';e={$_.pid}}, @{n='PPID';e={$_.ppid}}, @{n='Name';e={$_.name}},
    @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}}, @{n='User';e={$_.user}},
    @{n='Cmd';e={($_.cmdline -join ' ')}} | Format-Table -AutoSize -Wrap
```

**Notes**

- `start_time` of `0` (unknown) never matches, which is what you want.
- A snapshot only sees processes that are alive at that instant; short-lived children that already
  exited are only visible through the rewind buffer (`winpulse history --json`, Recipe 6) if they were
  being tracked. For continuous watching, run `winpulse watch --interval 2 --json` in the background.
- Agent variant: add `-and $_.name -match '^(node|python|pwsh|powershell|cargo|rustc)\.exe$'` to the
  `Where-Object` to see only toolchain processes that appeared while your agent was working.

---

## Recipe 4 — Listening-port and protected-PID anomalies

**Use when** you want a quick review of what is listening on this machine and whether anything is
wearing a protected process name. `winpulse` does not collect sockets, so this recipe joins
`winpulse list --json` with `Get-NetTCPConnection -State Listen` (built into Windows 8/10/11) on the
owning PID, then reports three things:

- **A — critical-name anomalies:** a process on winpulse's critical list that holds a listening socket
  where such a process normally does not (`smss.exe`, `csrss.exe`, `wininit.exe`, `winlogon.exe`,
  `dwm.exe`, `fontdrvhost.exe`, ...), or a critical-named `.exe` whose path is outside
  `%SystemRoot%\System32` (possible masquerading).
- **B — fresh listeners:** processes started in the last 15 minutes that hold any TCP listening socket.
- **C — exposed listeners:** non-system processes listening on something other than loopback
  (`0.0.0.0`, `::`, or a LAN address) — dev servers, databases, containers, remote-control tools.

```powershell
$raw = winpulse list --json --limit 0
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

# 1. TCP listeners grouped by owning PID
$listeners = @()
try { $listeners = @(Get-NetTCPConnection -State Listen -ErrorAction Stop) }
catch { Write-Warning "Could not read TCP listeners: $($_.Exception.Message)" }

$portsByPid = @{}
foreach ($conn in $listeners) {
    $owner = [int]$conn.OwningProcess
    if (-not $portsByPid.ContainsKey($owner)) { $portsByPid[$owner] = New-Object System.Collections.ArrayList }
    $addr = [string]$conn.LocalAddress
    $scope = 'exposed'
    if ($addr -eq '127.0.0.1' -or $addr -eq '::1' -or $addr -eq '0:0:0:0:0:0:0:1') { $scope = 'loopback' }
    [void]$portsByPid[$owner].Add([pscustomobject]@{ Address = $addr; Port = [int]$conn.LocalPort; Scope = $scope })
}

# 2. Same names as src/safety.rs, plus the critical listeners Windows normally has
$criticalNames = @('system','system idle process','registry','memory compression','secure system',
    'smss.exe','csrss.exe','wininit.exe','services.exe','lsass.exe','lsm.exe','winlogon.exe',
    'svchost.exe','dwm.exe','fontdrvhost.exe')
$expectedCriticalListeners = @('system','svchost.exe','lsass.exe','services.exe')
$system32 = [System.IO.Path]::GetFullPath((Join-Path $env:SystemRoot 'System32')) + '\'
$freshCutoff = [int64]$doc.ts - 900   # 15 minutes

$criticalFindings = @()
$freshListeners = @()
$exposedListeners = @()

foreach ($p in $doc.processes) {
    $name = ([string]$p.name).Trim().ToLowerInvariant()
    $isCritical = ($criticalNames -contains $name) -or ($p.pid -eq 0) -or ($p.pid -eq 4)
    $ports = @()
    if ($portsByPid.ContainsKey([int]$p.pid)) { $ports = @($portsByPid[[int]$p.pid]) }
    $portList = (($ports | Sort-Object Port -Unique | ForEach-Object { "$($_.Port)/$($_.Address)" }) -join ' ')
    $started = '-'
    if ([int64]$p.start_time -gt 0) { $started = [DateTimeOffset]::FromUnixTimeSeconds([int64]$p.start_time).LocalDateTime.ToString('HH:mm:ss') }
    $cmd = (($p.cmdline -join ' ') -replace '\s+', ' ')

    if ($isCritical) {
        $why = @()
        if ($ports.Count -gt 0 -and ($expectedCriticalListeners -notcontains $name)) { $why += 'unexpected critical listener' }
        if ($name.EndsWith('.exe') -and $p.exe -and -not ([string]$p.exe).StartsWith($system32, [System.StringComparison]::OrdinalIgnoreCase)) { $why += 'critical name outside System32' }
        if ($why.Count -gt 0) {
            $criticalFindings += [pscustomobject]@{ Why = ($why -join '; '); PID = $p.pid; Name = $p.name; Ports = $portList; Exe = $p.exe; Cmd = $cmd }
        }
    } elseif ($ports.Count -gt 0) {
        if ([int64]$p.start_time -ge $freshCutoff) {
            $freshListeners += [pscustomobject]@{ PID = $p.pid; Name = $p.name; Started = $started; Ports = $portList; Exe = $p.exe; Cmd = $cmd }
        }
        $exposed = @($ports | Where-Object { $_.Scope -eq 'exposed' } | Sort-Object Port -Unique)
        if ($exposed.Count -gt 0) {
            $exposedListeners += [pscustomobject]@{
                PID = $p.pid; Name = $p.name; Started = $started
                Exposed = (($exposed | ForEach-Object { "$($_.Port)@$($_.Address)" }) -join ' '); Exe = $p.exe
            }
        }
    }
}

'== A. Critical-name anomalies (any hit deserves a look) =='
if ($criticalFindings.Count -eq 0) { 'none' } else { $criticalFindings | Format-Table -AutoSize -Wrap }
'== B. Listeners held by processes started in the last 15 minutes =='
if ($freshListeners.Count -eq 0) { 'none' } else { $freshListeners | Format-Table -AutoSize -Wrap }
'== C. Non-system listeners reachable beyond loopback =='
if ($exposedListeners.Count -eq 0) { 'none' } else { $exposedListeners | Format-Table -AutoSize -Wrap }
```

**Notes**

- These are heuristics to review, not verdicts. Section C is routinely noisy on a developer machine
  (databases, Docker, local dev servers); look at it together with section B (what started recently).
- Section A's path check is skipped when `exe` is `null`. Without elevation Windows hides paths of
  other accounts' and elevated processes, so run this recipe from an elevated shell for full coverage.
- Names are not identity: a renamed copy of `lsass.exe` running outside `System32` is exactly what
  section A tries to catch, and only the path plus a signature check can tell you what the binary
  really is. winpulse reports the path; it does not verify signatures.
- `Get-NetTCPConnection` needs the `NetTCPIP` module (present on Windows 11). If it is unavailable,
  sections B and C are empty and A still runs.

---

## Recipe 5 — Snapshot before and after a build

**Use when** you want to know what a build or test run left behind, or how much memory it added. Take
a full snapshot with `winpulse top` before and after the build, then compare by PID. `top` also
records a rewind sample, so the before/after moments are queryable afterwards with
`winpulse history --state-dir ...`.

```powershell
# Isolated state directory: keeps these samples out of your interactive rewind buffer
$stateDir = Join-Path $env:TEMP 'winpulse-build-check'
$before = Join-Path $stateDir 'before.json'
$after  = Join-Path $stateDir 'after.json'
New-Item -ItemType Directory -Force -Path $stateDir | Out-Null

# 1. Snapshot before the build (all processes, sorted by memory)
$rawBefore = winpulse top --json --sort mem --limit 0 --state-dir $stateDir
if ($LASTEXITCODE -ne 0) { throw ($rawBefore | ConvertFrom-Json).error }
$rawBefore | Set-Content -Path $before -Encoding utf8

# 2. Run the build (replace with your own command)
cargo build --release
$buildExit = $LASTEXITCODE

# 3. Snapshot after the build
$rawAfter = winpulse top --json --sort mem --limit 0 --state-dir $stateDir
if ($LASTEXITCODE -ne 0) { throw ($rawAfter | ConvertFrom-Json).error }
$rawAfter | Set-Content -Path $after -Encoding utf8

# 4. Diff by PID; a reused PID (different start_time) counts as a new process
$b = Get-Content $before -Raw | ConvertFrom-Json
$a = Get-Content $after -Raw | ConvertFrom-Json
$beforeByPid = @{}
foreach ($p in $b.processes) { $beforeByPid[[int]$p.pid] = $p }

$new = @()
foreach ($p in $a.processes) {
    $old = $beforeByPid[[int]$p.pid]
    if (-not $old -or $old.start_time -ne $p.start_time) { $new += $p }
}
$afterByPid = @{}
foreach ($p in $a.processes) { $afterByPid[[int]$p.pid] = $p }
$gone = @($b.processes | Where-Object { -not $afterByPid.ContainsKey([int]$_.pid) })

$memBefore = ($b.processes | Measure-Object memory_bytes -Sum).Sum
$memAfter  = ($a.processes | Measure-Object memory_bytes -Sum).Sum
"Build exit code: $buildExit"
"Processes: $($b.total_processes) -> $($a.total_processes) (new $($new.Count), gone $($gone.Count))"
"Working-set sum: {0:N0} MiB -> {1:N0} MiB (delta {2:+0;-0;0} MiB)" -f ($memBefore / 1MB), ($memAfter / 1MB), (($memAfter - $memBefore) / 1MB)

'New processes still alive after the build:'
if ($new.Count -eq 0) { 'none' } else {
    $new | Sort-Object memory_bytes -Descending | Select-Object -First 15 `
        @{n='PID';e={$_.pid}}, @{n='Name';e={$_.name}},
        @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}},
        @{n='CPU%';e={$_.cpu_percent}}, @{n='Cmd';e={($_.cmdline -join ' ')}} | Format-Table -AutoSize -Wrap
}
if ($gone.Count -gt 0) {
    'Exited during the build: ' + (($gone | Select-Object -First 12 | ForEach-Object { "$($_.name) [$($_.pid)]" }) -join ', ')
}
```

**Notes**

- New processes that are still alive after the build are the interesting ones: a leaked test server,
  a watcher, a leftover compiler helper. Check the command line before deciding.
- `before.json` / `after.json` contain full command lines. Keep them in a private location and remove
  them when you are done: `Remove-Item $before, $after`.
- The before/after moments are recorded in the isolated history. Query them with
  `winpulse history --state-dir $stateDir --json` or `winpulse summary --since 10m --state-dir $stateDir --json`.
- If your build itself runs `winpulse` (or prints lots of JSON), this does not interfere: snapshots are
  taken outside the build step.

---

## Recipe 6 — History query: what spiked in the rewind buffer?

**Use when** the spike is already over. `winpulse history` reads the persisted rewind ring
(`history.jsonl`, up to 720 samples by default), and `winpulse summary` aggregates a time window. This
recipe prints the system sparklines and peaks, then a deep dive on the busiest tracked PID, then the
top processes by average CPU over the last five minutes.

```powershell
# (a) System timeline: sparklines + the CPU and memory peaks in the ring
$raw = winpulse history --json --last 60
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$h = $raw | ConvertFrom-Json

$from = [DateTimeOffset]::FromUnixTimeSeconds([int64]$h.from_ts).LocalDateTime.ToString('HH:mm:ss')
$to   = [DateTimeOffset]::FromUnixTimeSeconds([int64]$h.to_ts).LocalDateTime.ToString('HH:mm:ss')
"Rewind: $($h.count) samples, $from -> $to"
"CPU  $($h.sparkline_cpu)"
"MEM  $($h.sparkline_mem)"

$cpuPeak = $h.samples | Sort-Object cpu_percent -Descending | Select-Object -First 1
$memPeak = $h.samples | Sort-Object mem_used_bytes -Descending | Select-Object -First 1
"CPU peak {0:N1}% at {1}" -f $cpuPeak.cpu_percent, [DateTimeOffset]::FromUnixTimeSeconds([int64]$cpuPeak.ts).LocalDateTime.ToString('HH:mm:ss')
"MEM peak {0:N0} MiB used at {1}" -f ($memPeak.mem_used_bytes / 1MB), [DateTimeOffset]::FromUnixTimeSeconds([int64]$memPeak.ts).LocalDateTime.ToString('HH:mm:ss')

'Tracked processes in the CPU-peak sample:'
$cpuPeak.tracked | Sort-Object cpu_percent -Descending | Select-Object -First 5 `
    @{n='PID';e={$_.pid}}, @{n='Name';e={$_.name}}, @{n='CPU%';e={$_.cpu_percent}},
    @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}} | Format-Table -AutoSize

# (b) Deep dive on the busiest tracked PID from that sample
$watchPid = 0
$busiest = $cpuPeak.tracked | Sort-Object cpu_percent -Descending | Select-Object -First 1
if ($busiest) { $watchPid = [int]$busiest.pid }
if ($watchPid -gt 0) {
    $rawPid = winpulse history $watchPid --json --last 60
    if ($LASTEXITCODE -ne 0) {
        Write-Warning ($rawPid | ConvertFrom-Json).error
    } else {
        $p = $rawPid | ConvertFrom-Json
        "{0} (PID {1}): {2} samples · avg CPU {3:N1}% · peak CPU {4:N1}% · peak mem {5:N1} MiB" -f $p.name, $p.pid, $p.count, $p.avg_cpu_percent, $p.peak_cpu_percent, ($p.peak_memory_bytes / 1MB)
        "CPU  $($p.sparkline_cpu)"
        "MEM  $($p.sparkline_memory)"
    }
}

# (c) Top processes by average CPU over the last 5 minutes
$rawSum = winpulse summary --since 5m --top 5 --json
if ($LASTEXITCODE -ne 0) {
    Write-Warning ($rawSum | ConvertFrom-Json).error
} else {
    $s = $rawSum | ConvertFrom-Json
    "Last $($s.window_seconds)s ($($s.samples) samples): CPU avg {0:N1}% peak {1:N1}%, memory peak {2:N1}% | $($s.system.sparkline_cpu)" -f $s.system.cpu.avg, $s.system.cpu.peak, $s.system.memory.peak_percent
    $s.processes | Select-Object @{n='PID';e={$_.pid}}, @{n='Name';e={$_.name}}, @{n='Samples';e={$_.samples}},
        @{n='AvgCPU%';e={[math]::Round($_.avg_cpu_percent, 1)}}, @{n='PeakCPU%';e={$_.peak_cpu_percent}},
        @{n='PeakMemMiB';e={[math]::Round($_.peak_memory_bytes / 1MB, 1)}} | Format-Table -AutoSize
}
```

**Notes**

- Only **tracked** processes appear in history. `winpulse top` and `watch` track the top 10 by CPU
  plus the top 5 by memory on each tick (or the PIDs you pass to `watch --pid`), and the TUI tracks
  the process you have selected. That is why `history <pid>` can answer "PID 123 was not tracked":
  run `winpulse watch --once --pid 123 --json` (or `winpulse watch --pid 123`) first, or look for
  the process in a fresh `winpulse list --json`.
- `summary --since 5m` uses wall-clock time. If nothing has recorded samples recently, it fails with
  a message that includes how old the latest sample is; use a larger `--since` or record again.
- Use `--last 720` instead of `--last 60` if you want the whole ring (system scope) in the sparkline.
- History contains no command lines, only tracked PID, name, CPU and memory. It still reveals which
  programs you run; treat it as private data (`SECURITY.md`).

---

## Recipe 7 — Process tree of a service

**Use when** you need to see a Windows service's process and everything beneath it. Resolve the
service name to its PID, pull the full forest from `winpulse tree --json`, find that exact node, and
print its subtree with the pre-computed subtree totals.

```powershell
$serviceName = 'Spooler'   # any Windows service name, e.g. Spooler, WinDefend, sshd, postgresql-x64-16

$svc = Get-CimInstance Win32_Service -Filter "Name='$serviceName'"
if (-not $svc -or [int]$svc.ProcessId -eq 0) { throw "Service '$serviceName' is not running in its own process." }
$svcPid = [int]$svc.ProcessId

# Full forest: no --filter, so there are no substring surprises when looking up the PID
$raw = winpulse tree --json
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

function Find-TreeNode {
    param($Nodes, [int]$TargetPid)
    foreach ($n in @($Nodes)) {
        if ($null -eq $n) { continue }
        if ([int]$n.pid -eq $TargetPid) { return $n }
        if ($n.children) {
            $hit = Find-TreeNode -Nodes $n.children -TargetPid $TargetPid
            if ($hit) { return $hit }
        }
    }
    return $null
}

function Show-ProcTree {
    param($Node, [int]$Depth = 0)
    $marker = if ($Depth -eq 0) { '' } else { ('  ' * ($Depth - 1)) + '+- ' }
    '{0}{1} [{2}]  CPU {3}%  MEM {4:N1} MiB  {5}' -f $marker, $Node.name, $Node.pid, $Node.cpu_percent, ($Node.memory_bytes / 1MB), $Node.status
    foreach ($child in @($Node.children)) { if ($child) { Show-ProcTree -Node $child -Depth ($Depth + 1) } }
}

$node = Find-TreeNode -Nodes $doc.roots -TargetPid $svcPid
if (-not $node) { throw "PID $svcPid ($serviceName) was not in the tree snapshot; the service may have restarted - run again." }

"Service $serviceName -> PID $svcPid ($($node.name)) · subtree: $($node.subtree_process_count) process(es), CPU $($node.subtree_cpu_percent)%, MEM $([math]::Round($node.subtree_memory_bytes / 1MB, 1)) MiB"
Show-ProcTree -Node $node
```

**Notes**

- `--filter` on `tree` is a substring match across name, PID, user, exe, command line and status, and
  keeps matching rows plus their ancestors. `winpulse tree --filter spoolsv` is handy for a quick
  human look, but for scripts resolving by exact PID (as above) avoids false matches such as PID `12`
  matching `1234`.
- Services that share a host process (most `svchost.exe` services) show that host process and its
  children; the service-to-PID mapping is the closest a process tree can get.
- Protected services such as `WinDefend` can be inspected; that does not make them killable. The guard
  and Windows itself still refuse termination.

---

## Recipe 8 — Scheduled `watch --once --json` log with daily rotation

**Use when** you want a durable, append-only record of system and process trends that outlives the
rewind ring. Each run appends one JSON line (`watch --once --json` prints a single history sample),
files roll over by local date at midnight, and archives older than the retention window are deleted.

**Step 1 — save the worker script** as `%LOCALAPPDATA%\winpulse\watch-log.ps1`:

```powershell
# watch-log.ps1 — append one winpulse sample per run to a daily JSONL file and prune old files.
param(
    [string]$LogDir = (Join-Path $env:LOCALAPPDATA 'winpulse\watch-logs'),
    [string]$StateDir = '',          # '' -> <LogDir>\state, isolated from your interactive rewind buffer
    [int]$RetentionDays = 14,
    [string]$Winpulse = 'winpulse'   # or the full path to winpulse.exe for scheduled runs
)
$ErrorActionPreference = 'Stop'
if (-not $StateDir) { $StateDir = Join-Path $LogDir 'state' }
New-Item -ItemType Directory -Force -Path $LogDir, $StateDir | Out-Null

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)   # no BOM: the first line must start with '{'
$stamp = Get-Date
$logFile = Join-Path $LogDir ('winpulse-{0}.jsonl' -f $stamp.ToString('yyyyMMdd'))
$errorLog = Join-Path $LogDir 'watch-errors.log'

$raw = & $Winpulse --state-dir $StateDir watch --once --json
if ($LASTEXITCODE -ne 0) {
    $msg = (($raw | Out-String).Trim() -replace '\r?\n\s*', ' ')
    [System.IO.File]::AppendAllText($errorLog, ("{0} exit={1} {2}{3}" -f $stamp.ToString('s'), $LASTEXITCODE, $msg, [Environment]::NewLine), $utf8NoBom)
    throw "winpulse watch --once --json failed with exit code $LASTEXITCODE"
}

# Exactly one line per sample, even if a future build pretty-prints its JSON
$line = (($raw | Out-String).Trim() -replace '\r?\n\s*', ' ')
[System.IO.File]::AppendAllText($logFile, $line + [Environment]::NewLine, $utf8NoBom)

# Rotation: the date in the file name starts a new file at midnight; delete archives past retention
$cutoff = $stamp.AddDays(-$RetentionDays)
Get-ChildItem -Path $LogDir -Filter 'winpulse-*.jsonl' -File |
    Where-Object { $_.LastWriteTime -lt $cutoff } |
    Remove-Item -Force
```

**Step 2 — register the scheduled task** (current user, every 5 minutes, no admin required) and test
it once:

```powershell
$script = Join-Path $env:LOCALAPPDATA 'winpulse\watch-log.ps1'
# (the script from Step 1 must be saved at $script; pass -Winpulse 'C:\path\to\winpulse.exe' if winpulse is not on PATH)

$action   = New-ScheduledTaskAction -Execute 'powershell.exe' `
    -Argument "-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$script`""
$trigger  = New-ScheduledTaskTrigger -Once -At ((Get-Date).AddMinutes(1)) -RepetitionInterval (New-TimeSpan -Minutes 5)
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes 2)
Register-ScheduledTask -TaskName 'winpulse-watch-log' -Action $action -Trigger $trigger -Settings $settings `
    -Description 'Append a winpulse sample to a daily JSONL log every 5 minutes.'

# Run it now and read the newest line back
Start-ScheduledTask -TaskName 'winpulse-watch-log'
Start-Sleep -Seconds 6
$logDir = Join-Path $env:LOCALAPPDATA 'winpulse\watch-logs'
$latest = Get-ChildItem $logDir -Filter 'winpulse-*.jsonl' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($latest) {
    $sample = Get-Content $latest.FullName -Tail 1 | ConvertFrom-Json
    "Last sample: ts=$($sample.ts) cpu=$($sample.cpu_percent)% mem=$([math]::Round($sample.mem_used_bytes / 1GB, 1))GiB procs=$($sample.process_count) tracked=$($sample.tracked.Count)"
} else {
    'No log file yet: check Get-ScheduledTaskInfo -TaskName winpulse-watch-log and watch-errors.log.'
}
```

**Notes**

- Each line is the history-sample object: `ts`, `cpu_percent`, `mem_used_bytes`, `mem_total_bytes`,
  `process_count`, `tracked[]` (PID, name, CPU, memory). There are **no command lines** in the log;
  the tracked set defaults to the top 10 by CPU plus the top 5 by memory at each run.
- The script passes `--state-dir <LogDir>\state`, so five-minute scheduled samples do not flood your
  one-second interactive rewind buffer. Drop `--state-dir` if you want the scheduler to feed
  `winpulse history` / `summary` directly.
- On Windows 11, omitting `-RepetitionDuration` means the trigger repeats indefinitely. The task runs
  only while you are logged on (the default); `StartWhenAvailable` catches up after sleep.
- Remove the task with `Unregister-ScheduledTask -TaskName 'winpulse-watch-log' -Confirm:$false`.
  Change the cadence by re-running `Register-ScheduledTask ... -Force` with a different
  `-RepetitionInterval`.
- `schtasks.exe` equivalent for the registration step:

```powershell
schtasks /Create /SC MINUTE /MO 5 /TN "winpulse-watch-log" /TR "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$script`"" /F
```

---

## Recipe 9 — Guard against killing critical PIDs

**Use when** an agent or script is about to terminate processes. There are two layers: winpulse's
built-in guard, and your own wrapper. The built-in guard refuses kernel-critical PIDs (0, 4) and
system-critical names unless `--force` is passed; for a tree kill it checks every descendant and
refuses the whole operation if any target is protected, including winpulse itself. Your wrapper adds
an expected-name check, start-time pinning against PID reuse, a self-contained denylist, and a
guarantee that `--force` is never passed.

**See the built-in guard work** (safe on any machine):

```powershell
# 1. System (PID 4) must be refused before anything is touched
$raw = winpulse kill 4 --json
$code = $LASTEXITCODE
$doc = $raw | ConvertFrom-Json
"exit=$code ok=$($doc.ok) refused=$($doc.refused)`n$($doc.error)"
# Expected: exit=1 ok=False refused=True
# refusing to kill PID 4: PID 4 is the System process (kernel-critical); pass --force to override

# 2. Self-protection: a tree kill of this shell contains the winpulse child, so NOTHING is killed
$treeRaw = winpulse kill $PID --tree --json
$treeCode = $LASTEXITCODE
$treeDoc = $treeRaw | ConvertFrom-Json
"exit=$treeCode ok=$($treeDoc.ok) refused=$($treeDoc.refused)`n$($treeDoc.error)"
# Expected: exit=1 ok=False refused=True, error mentions "winpulse itself"
```

**The wrapper to copy into agent scripts:**

```powershell
function Stop-WinpulseProcess {
    <#
    Safely terminate one process (optionally its subtree) through winpulse's JSON CLI.
    Re-reads the live table, refuses critical or unexpected targets, never passes --force,
    and checks winpulse's JSON verdict as well as the exit code.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][int]$TargetPid,
        [Parameter(Mandatory)][string]$ExpectedName,   # image name, e.g. 'node.exe'
        [int64]$ExpectedStartTime = 0,                  # pin identity: pass start_time from the snapshot you decided on
        [switch]$Tree,
        [switch]$DryRun
    )

    # Mirrors and extends src/safety.rs. It is the minimum deny list, not your whole policy.
    $neverKillNames = @(
        'system','system idle process','registry','memory compression','secure system',
        'smss.exe','csrss.exe','wininit.exe','services.exe','lsass.exe','lsm.exe',
        'winlogon.exe','svchost.exe','dwm.exe','fontdrvhost.exe','winpulse.exe'
    )
    $expectedImage = ($ExpectedName -split '[\\/]')[-1].Trim().ToLowerInvariant()

    function Get-AllNodes {
        param($Nodes)
        foreach ($n in @($Nodes)) {
            if ($null -eq $n) { continue }
            $n
            if ($n.children) { Get-AllNodes -Nodes $n.children }
        }
    }

    function Assert-SafeNode {
        param($Node, [switch]$IsRoot)
        $name = ([string]$Node.name).Trim().ToLowerInvariant()
        if ($Node.pid -in @(0, 4) -or $name -in $neverKillNames) {
            throw "Refusing: PID $($Node.pid) ($($Node.name)) is critical and must not be killed."
        }
        if ($IsRoot) {
            if ($name -ne $expectedImage) {
                throw "Refusing: PID $TargetPid is '$($Node.name)', expected '$ExpectedName'."
            }
            if ($ExpectedStartTime -gt 0 -and [int64]$Node.start_time -ne $ExpectedStartTime) {
                throw "Refusing: PID $TargetPid is a different process now (start_time $($Node.start_time) != $ExpectedStartTime). The PID was reused."
            }
        }
    }

    # 1. Re-read the live table. Nothing is taken on trust from the caller or from an earlier snapshot.
    $listRaw = winpulse list --json --limit 0
    if ($LASTEXITCODE -ne 0) { throw "winpulse list failed: $(($listRaw | ConvertFrom-Json).error)" }
    $proc = @((($listRaw | ConvertFrom-Json).processes) | Where-Object { $_.pid -eq $TargetPid })
    if ($proc.Count -eq 0) { throw "PID $TargetPid is not running." }
    Assert-SafeNode -Node $proc[0] -IsRoot

    $plan = @($proc[0])
    if ($Tree) {
        # 2. Vet the whole subtree before anything is terminated.
        $treeRaw = winpulse tree --json
        if ($LASTEXITCODE -ne 0) { throw "winpulse tree failed: $(($treeRaw | ConvertFrom-Json).error)" }
        $allNodes = @(Get-AllNodes -Nodes (($treeRaw | ConvertFrom-Json).roots))
        $rootNode = @($allNodes | Where-Object { [int]$_.pid -eq $TargetPid })
        if ($rootNode.Count -eq 0) { throw "PID $TargetPid vanished before its tree could be inspected." }
        Assert-SafeNode -Node $rootNode[0] -IsRoot
        $plan = @(Get-AllNodes -Nodes @($rootNode[0]))
        foreach ($node in $plan) { Assert-SafeNode -Node $node }
    }

    $summary = (($plan | ForEach-Object { "$($_.name) [$($_.pid)]" }) -join ', ')
    if ($DryRun) {
        return [pscustomobject]@{ Action = 'dry-run'; Pid = $TargetPid; Tree = [bool]$Tree; TargetCount = $plan.Count; Targets = $summary }
    }

    # 3. Delegate to winpulse WITHOUT --force, then check both its JSON verdict and the exit code.
    $killRaw = if ($Tree) { winpulse kill $TargetPid --tree --json } else { winpulse kill $TargetPid --json }
    $killCode = $LASTEXITCODE
    $killDoc = $killRaw | ConvertFrom-Json
    if ($killDoc.refused) { throw "winpulse's critical-PID guard refused the kill: $($killDoc.error)" }
    if ($killCode -ne 0 -or -not $killDoc.ok) {
        $errors = @($killDoc.results | Where-Object { -not $_.ok } | ForEach-Object { "PID $($_.pid): $($_.error)" }) -join '; '
        throw "winpulse could not kill every target (exit $killCode): $errors $($killDoc.error)"
    }
    [pscustomobject]@{ Action = 'killed'; Pid = $TargetPid; Tree = [bool]$Tree; Killed = $killDoc.killed; Of = $killDoc.total; Targets = $summary }
}
```

**Using the wrapper:**

```powershell
# Capture identity at decision time: PID + image name + start_time from the same snapshot
$raw = winpulse list --json --sort mem --limit 0
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$cand = ($raw | ConvertFrom-Json).processes | Where-Object { $_.name -ieq 'node.exe' } | Select-Object -First 1

# Dry run: shows exactly what would be terminated and changes nothing
Stop-WinpulseProcess -TargetPid $cand.pid -ExpectedName 'node.exe' -ExpectedStartTime $cand.start_time -DryRun

# Real single-process kill: name and start_time must still match the live table
Stop-WinpulseProcess -TargetPid $cand.pid -ExpectedName 'node.exe' -ExpectedStartTime $cand.start_time

# Subtree kill: every descendant is vetted first; one protected node refuses the whole call
Stop-WinpulseProcess -TargetPid $cand.pid -ExpectedName 'node.exe' -ExpectedStartTime $cand.start_time -Tree
```

**Notes**

- **Never add `--force` to the wrapper or to any script.** `--force` bypasses the critical list and
  self-check; Windows may still deny the termination. A guard refusal is a signal that the target is
  wrong, not an obstacle to route around.
- The built-in guard protects a fixed list: PIDs 0 and 4, sixteen critical names, and winpulse itself.
  It does **not** protect `explorer.exe`, antivirus/EDR services, databases, `sshd`, hypervisors or
  anything else that is critical to your machine. Put your own policy in the wrapper (for example,
  tighten `-ExpectedName` or add names to `$neverKillNames`).
- Names can be spoofed and PIDs get reused. `-ExpectedStartTime` closes the reuse gap; the `exe` field
  is a better identity clue than the name, and a signature check is better still.
- `winpulse kill --tree` terminates descendants first and the root last. If some targets fail (for
  example an access-denied child), `ok` is `false`, `results[]` lists what succeeded and what did
  not, and the exit code is 1.

---

## Recipe 10 — CI or agent gate: fail on leaked build processes or a memory budget

**Use when** an agent or pipeline step should refuse to finish while forbidden helper processes are
still running, or when the machine's process working-set sum is over budget. Exit status is non-zero
on failure, and the last JSON line is a machine-readable verdict.

```powershell
$forbidden = @('node.exe', 'cargo.exe', 'rustc.exe', 'esbuild.exe')   # adjust to your toolchain
$maxTotalMemMB = 0   # memory budget in MiB; 0 disables the check (e.g. 4096 on an 8 GB runner)

$raw = winpulse list --json --limit 0
if ($LASTEXITCODE -ne 0) { throw ($raw | ConvertFrom-Json).error }
$doc = $raw | ConvertFrom-Json

$leaks = @($doc.processes | Where-Object { ([string]$_.name).ToLowerInvariant() -in $forbidden })
$totalMB = [math]::Round((($doc.processes | Measure-Object memory_bytes -Sum).Sum) / 1MB, 1)
$failures = @()

if ($leaks.Count -gt 0) {
    $failures += "$($leaks.Count) forbidden process(es) still running"
    $leaks | Sort-Object memory_bytes -Descending | Select-Object @{n='PID';e={$_.pid}}, @{n='Name';e={$_.name}},
        @{n='MemMiB';e={[math]::Round($_.memory_bytes / 1MB, 1)}},
        @{n='Started';e={[DateTimeOffset]::FromUnixTimeSeconds([int64]$_.start_time).LocalDateTime.ToString('HH:mm:ss')}},
        @{n='Cmd';e={($_.cmdline -join ' ')}} | Format-Table -AutoSize -Wrap
}
if ($maxTotalMemMB -gt 0 -and $totalMB -gt $maxTotalMemMB) {
    $failures += "process working-set sum $totalMB MiB exceeds the $maxTotalMemMB MiB budget"
}

if ($failures.Count -gt 0) {
    [pscustomobject]@{
        gate = 'fail'; reasons = @($failures); total_working_set_mib = $totalMB
        forbidden_running = @($leaks | ForEach-Object { "$($_.name) [$($_.pid)]" })
    } | ConvertTo-Json -Compress
    throw ('winpulse gate failed: ' + ($failures -join '; '))
}

[pscustomobject]@{ gate = 'pass'; total_working_set_mib = $totalMB; forbidden_running = @() } | ConvertTo-Json -Compress
```

**Notes**

- The image names in `$forbidden` are examples. Pick the toolchain your job controls (`python.exe`,
  `pwsh.exe`, `java.exe`, `msbuild.exe`, ...) and be aware that some names are shared with applications
  the user legitimately runs; a CI runner is a better place for strict lists than a developer laptop.
- Image names are compared after invariant lowercasing, so `NODE.EXE` matches `node.exe` regardless of the Windows display language or locale.
- The gate is read-only: it reports leaks, it does not kill them. Feed the listed PIDs to
  `Stop-WinpulseProcess` (Recipe 9) if the job should clean up after itself, and fail if cleanup
  cannot remove them.
- When the script is run non-interactively (`powershell -File gate.ps1`), the `throw` produces a
  non-zero exit code for the CI step. In an interactive shell it prints an error without closing the
  window.

---

## Related documents

- [`SECURITY.md`](../SECURITY.md) — killing, the critical-PID guard, admin privileges, and command-line
  privacy.
- [`extras/README.md`](README.md) — what else lives in `extras/`.
- [`extras/keybinding-cheatsheet.md`](keybinding-cheatsheet.md) — keys for driving the TUI by hand.
- `winpulse --help` and `winpulse <command> --help` — the authoritative flags for your build.
