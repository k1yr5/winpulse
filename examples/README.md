# winpulse examples

Small, copy-pasteable scripts that drive winpulse from an agent, a terminal, or a schedule.

| File | What it shows |
| --- | --- |
| [`library_usage.rs`](library_usage.rs) | Using the data layer as a Rust library: tree, subtree totals, sparkline, JSON, kill order, critical guard. Run with `cargo run --example library_usage`. |
| [`triage.ps1`](triage.ps1) | One-shot CPU triage for PowerShell 5.1/7: snapshots `winpulse list --json` and emits a compact JSON report of hot processes. Never kills anything. |
| [`rewind-report.py`](rewind-report.py) | Python 3 standard-library script: records a few `watch --once` samples, then asks `summary --json` for a Markdown rewind report. |

Real captured CLI output lives in the README (`list --json`, `history`, `summary`); the JSON schemas are
documented there too, and [`../extras/agent-recipes.md`](../extras/agent-recipes.md) has ten PowerShell
recipes built on the same fields.

## Quick runs

```powershell
# Rust data-layer tour (no OS calls)
cargo run --example library_usage

# PowerShell triage: processes at or above 25% CPU, as JSON
.\examples\triage.ps1 -CpuThreshold 25

# Python rewind report: record 3 samples into a throwaway state dir, then summarize
python examples\rewind-report.py --samples 3 --interval 0.5 --state-dir "$env:TEMP\winpulse-demo"
```

More recipes live in [`../extras/agent-recipes.md`](../extras/agent-recipes.md).
