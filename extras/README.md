# winpulse extras

Companion material that is not compiled into `winpulse.exe`. The binary (`winpulse --help`) and
`src/tui.rs` stay the source of truth; these files are here to be copied, read, and adapted.

## What lives here

| File | What it is |
| --- | --- |
| [`agent-recipes.md`](agent-recipes.md) | Ten copy-paste PowerShell recipes built on `winpulse ... --json`: kill a runaway process, top memory consumers, recently started processes, listeners and protected PIDs, before/after a build, history queries, process trees, a scheduled `watch --once` log, critical-PID guards, and a CI/agent gate. Opens with the CLI surface and JSON shapes the recipes use. |
| [`keybinding-cheatsheet.md`](keybinding-cheatsheet.md) | TUI reference for the current release: startup flags, every Normal-mode key, and the prompts for search and kill. Proposed keys that are not bound yet are listed separately. |
| [`themes/`](themes/) | Palette previews for the planned v0.2 config-file themes: [`midnight.json`](themes/midnight.json), [`high-contrast.json`](themes/high-contrast.json), and [`nord.json`](themes/nord.json). |

## Theme files

Each theme is a flat JSON object of hex colours:

```json
{
  "name": "Nord",
  "bg": "#2E3440",
  "fg": "#ECEFF4",
  "accent": "#88C0D0",
  "cpu": "#81A1C1",
  "mem": "#A3BE8C",
  "warn": "#EBCB8B",
  "crit": "#BF616A",
  "muted": "#7B88A1"
}
```

Themes are previews only in this release: a config file that loads them is on the roadmap in the
main [README](../README.md). Until then `winpulse` uses its built-in colours.

## See also

- [Main README](../README.md) - install, commands, and the 30-second quickstart.
- [`SECURITY.md`](../SECURITY.md) - what the critical-PID guard refuses to kill, and why.
- [`docs/SHOWCASE.md`](../docs/SHOWCASE.md) and [`docs/FAQ.md`](../docs/FAQ.md) - worked examples and answers.
