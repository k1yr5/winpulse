# Security Policy

winpulse reads your process table and, when you ask it to, ends processes. That combination deserves a clear policy: what we protect, what we deliberately do not, and how to tell us when something is wrong.

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x (latest release) | Yes — security fixes land on `main` and in the next 0.1.x release |
| Older or unversioned builds | No — please reproduce on the latest release first |

winpulse targets Windows 11. Only the source in this repository and binaries published from it are covered by this policy.

## Reporting a vulnerability

**Do not open a public issue for a security problem.**

1. Go to the repository's **Security** tab and choose **Report a vulnerability** (GitHub private vulnerability reporting), or open <https://github.com/starforge-dev/winpulse/security/advisories/new> directly. The report is visible only to you and the maintainers.
2. Include: the winpulse version (`winpulse --version`) and how you built or obtained it; your Windows version and build; whether winpulse ran elevated; the exact steps or proof of concept; the impact you believe it has; and any suggested fix.
3. Redact real secrets and command lines from machines you do not own. A minimal reproduction with invented data is worth more than a full dump.

What to expect:

- We aim to acknowledge reports within 3 business days.
- We aim to give an initial assessment (confirmed, needs information, or out of scope) within 7 days.
- For confirmed issues we agree a fix and disclosure plan with you, defaulting to coordinated disclosure within 90 days of the report, sooner if a fix ships first.
- We credit reporters in the advisory and CHANGELOG unless you ask us not to.

If private reporting is unavailable to you, open a short public issue asking a maintainer for a private channel — with no vulnerability details in the issue. The same private channel is used for [Code of Conduct](CODE_OF_CONDUCT.md) reports; mark those clearly as such.

### Safe harbor

We consider good-faith security research on your own machines, or on machines you are explicitly authorized to test, to be authorized and welcome. Please do not access other people's data, do not pivot to other systems, do not run denial-of-service tests, and give us a reasonable chance to fix the issue before publishing. We will not pursue legal action against researchers who follow these rules.

## Scope

**In scope** — problems in winpulse itself, including its guard, command line, JSON output, TUI, history storage and docs:

- Killing a critical process, or winpulse itself, on a normal (non-`--force`) kill, including bypasses via name tricks (paths, casing, whitespace, Unicode lookalikes), `--tree` descendants, or argument parsing.
- Killing a different process than the one selected or confirmed (for example through PID reuse, stale names, or a gap between check and termination).
- A standard user killing a process that Windows would deny them (crossing the privilege boundary).
- Terminal escape injection or output corruption through process names, users, paths or command lines in the TUI or CLI output.
- Injection into command lines or arguments that winpulse constructs when it invokes the OS.
- History or state file leaks across users or unintended locations, or a state directory escape through a crafted `--state-dir` value.
- Crashes, panics, hangs or unbounded memory or disk growth triggered by crafted process metadata or history files (for example a corrupt `history.jsonl`).

**Out of scope**:

- An administrator passing `--force` to kill a critical process on their own machine. `--force` is a documented escape hatch, not a sandbox; it can crash or destabilize that machine.
- Not being able to kill an elevated or protected process while running as a standard user. That is Windows working as designed.
- Reading process information that Windows exposes only because you ran winpulse elevated.
- Attacks that already require code execution as the same user or as an administrator.
- Vulnerabilities in dependencies (`sysinfo`, `ratatui`, `crossterm`, `clap`) or in Windows itself. Report those upstream, and tell us if winpulse misuses them.
- Issues in examples, extras or docs that have no security impact.

## Killing processes

`winpulse kill` ends a process immediately. Windows has no portable "polite close" for arbitrary processes, so there is no undo and no save prompt: unsaved work in the target is lost, and children that are not part of a tree kill keep running.

Rules of the road:

- **Kill exact targets.** Identify a process by PID plus name (and command line where available), never by name pattern alone. Windows reuses PIDs, and one image name can belong to many unrelated processes.
- **Prefer the TUI confirmation for hand kills.** The prompt names what you are about to end before anything happens, and a tree kill includes the descendants and their combined footprint.
- **Scripts must be stricter than humans, not looser.** Re-read the process table, verify name and identity, and never pass `--force` from automation. The wrapper in `extras/agent-recipes.md` (recipe 9) is the pattern to copy.
- **Tree kills widen the blast radius.** Killing a shell's tree can include your editor, your agent or the terminal you are typing in. winpulse refuses to kill itself during a tree walk unless forced, but it cannot know which other processes you still need.
- **"Access denied" is an answer.** A standard user cannot terminate elevated or protected processes. winpulse reports the failure and changes nothing; do not retry with elevation unless ending that elevated process is genuinely what you want.

## Critical-PID guard

The guard lives in `src/safety.rs`. Without `--force`, winpulse refuses a kill when any of the following is true:

- The PID is `0` (System Idle Process) or `4` (System, the Windows kernel).
- The process name — compared case-insensitively after stripping any directory prefix — is on the system-critical list: `System`, `System Idle Process`, `Registry`, `Memory Compression`, `Secure System`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `lsm.exe`, `winlogon.exe`, `svchost.exe`, `dwm.exe`, `fontdrvhost.exe`.
- The target is the running `winpulse` process itself. This also stops `kill <shell-pid> --tree` from terminating the tool in the middle of its own tree walk.
- For a tree kill, the same check applies to every descendant: one protected node refuses the whole operation.

A refusal states the reason and does not touch the process. `--force` bypasses the critical list and the self-check; Windows can still deny the termination.

What the guard is and is not:

- It is a **safety rail against mistyped or misdirected kills**, not a proof of identity. Image names can be spoofed by malware or changed by users, and the list is deliberately short. It does not protect `explorer.exe`, antivirus or EDR services, databases, SSH servers, domain controllers, hypervisors or anything else that is critical to *your* machine. Put your own allow and deny logic in the calling script (recipe 9).
- `--force` is intentionally available for lab machines and recovery scenarios. Being able to force a kill as an administrator on your own machine is not a vulnerability; the harm is in a script or habit that reaches for `--force` when the guard refuses. Treat a refusal as "you are probably targeting the wrong thing."
- The guard is not a substitute for privilege separation. As a standard user the OS still blocks winpulse from touching processes you do not own, and running winpulse elevated gives both the operator and the guard more power, not less.

If you find a way to make a non-forced kill terminate a protected PID or name, winpulse itself, or an unintended process, that is a security bug: report it privately.

## Administrator privileges

- **Default to a standard user.** Elevation does not make winpulse safer. It makes the visible process table larger, reveals command lines and owners for other accounts and services, and lets a mistaken kill reach system-wide processes.
- **What changes when elevated:** winpulse can usually read executable paths, users and full command lines for more processes, and can terminate processes owned by other accounts or by services that a standard user cannot touch. The critical-PID guard still applies to normal kills.
- **What does not change:** the guard, the confirmation flow and the JSON schema. Protected processes and some antivirus/EDR services are still defended by Windows, and a forced kill can still crash the machine.
- **UAC belongs to Windows.** winpulse never asks for or stores credentials. Launch it normally and elevate a specific terminal session only when a task genuinely requires it, then return to unelevated use.
- **Elevated history is more sensitive.** Samples recorded during an elevated session can describe services and processes that are invisible to your normal account. Hold them to the same standards as the section below.

## History file privacy and command lines

### What the rewind buffer stores

`history.jsonl` (by default `%LOCALAPPDATA%\winpulse\history.jsonl`, relocatable with `--state-dir`) holds one JSON object per sample. Each sample contains the timestamp (`ts`), system CPU percent, system memory used and total, process count, and a `tracked` list. Each tracked entry has only `pid`, `name`, `cpu_percent` and `memory_bytes`. By default the tracked set is the top 10 processes by CPU plus the top 5 by memory on each tick. The rewind ring keeps at most 720 samples (about 12 minutes at the default one-second interval); when it is full the oldest sample is evicted and the file is rewritten atomically.

That file does **not** contain command lines or executable paths. It still reveals which programs you run, when, and how much CPU and memory they use — including security tools, games or internal software you would rather not advertise. Treat it as private user data. It sits in your profile with your profile's permissions, is not encrypted by winpulse, and can be read by anything running as you, by administrators, and by backup or sync tools that copy your profile. Choose `--state-dir` deliberately, do not point it at a shared or cloud-synced folder if that matters to you, and delete `history.jsonl` to clear recorded history.

### Where command lines — and secrets — appear

Live output is richer than the persisted buffer. `winpulse list --json`, `winpulse tree --json`, `winpulse watch --once --json` and the TUI detail view include process **command lines** (`cmdline`, as an array of arguments). Command lines routinely contain secrets:

- API keys and tokens passed as flags (`--token`, `--api-key`) or embedded in URLs
- passwords and connection strings (`--password`, `postgres://user:pass@host/db`)
- signed URLs, session identifiers, prompt text or code fragments handled by agents and build tools

Anyone you share that output with — an issue thread, a chat message, a log aggregator, a CI artifact, a screenshot — can read those secrets. The persisted rewind file is the safer artifact, but it is still not something to attach wholesale to a public issue.

Practical rules:

- Redact before sharing. Replace command-line arguments, user names and hostnames; the issue templates remind you for a reason.
- If you route `watch --once --json` into a log file (recipe 8 in `extras/agent-recipes.md`), that log contains full command lines. Store it where you keep other sensitive logs, restrict its ACLs and rotate it aggressively. If you only need trend data, prefer `winpulse history --json` or `history.jsonl`, which carry no command lines.
- Avoid sharing screenshots of the detail pane or command-line column without checking what is visible.
- If a secret did leak into an issue or log, rotate the secret. Deleting the post is not enough.

## Disclosure and fixes

Confirmed vulnerabilities are fixed on `main` and in the next 0.1.x release. Advisories are published through GitHub's security advisory feature, and the CHANGELOG credits reporters who wish to be named. Please give us the agreed disclosure window before publishing details.
