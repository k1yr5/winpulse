#!/usr/bin/env python3
"""Record a few rewind samples with winpulse and print an agent-ready summary.

Standard library only (Python 3.8+). Works on Windows, macOS and Linux wherever
the winpulse binary runs.

Example:
    python examples/rewind-report.py --samples 3 --interval 0.5 --since 60s
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any, Dict, List


def find_binary(explicit: str | None) -> str:
    if explicit:
        return explicit
    env_bin = os.environ.get("WINPULSE_BIN")
    if env_bin:
        return env_bin
    on_path = shutil.which("winpulse")
    if on_path:
        return on_path
    root = Path(__file__).resolve().parent.parent
    candidates = [
        root / "target" / "release" / "winpulse.exe",
        root / "target" / "debug" / "winpulse.exe",
        root / "target" / "release" / "winpulse",
        root / "target" / "debug" / "winpulse",
    ]
    for candidate in candidates:
        if candidate.exists():
            return str(candidate)
    sys.exit("winpulse binary not found: pass --winpulse or set WINPULSE_BIN")


def run_json(binary: str, args: List[str]) -> Dict[str, Any]:
    proc = subprocess.run(
        [binary, *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr or proc.stdout or "winpulse failed\n")
        sys.exit(proc.returncode)
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    if not lines:
        sys.exit(f"winpulse returned no output for: {' '.join(args)}")
    return json.loads(lines[-1])


def human_bytes(value: float) -> str:
    value = float(value)
    units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"]
    idx = 0
    while value >= 1024.0 and idx < len(units) - 1:
        value /= 1024.0
        idx += 1
    if idx == 0:
        return f"{int(value)} B"
    return f"{value:.1f} {units[idx]}"


def pct(value: float) -> str:
    return f"{value:.1f}%"


def build_report(summary: Dict[str, Any], since: str) -> str:
    system = summary["system"]
    cpu = system["cpu"]
    mem = system["memory"]
    lines = [
        "# winpulse rewind report",
        "",
        f"- Window: `--since {since}` ({summary['window_seconds']}s, {summary['samples']} samples)",
        f"- CPU: avg {pct(cpu['avg'])}, min {pct(cpu['min'])}, peak {pct(cpu['peak'])}, last {pct(cpu['last'])}",
        f"- CPU sparkline: `{system['sparkline_cpu']}`",
        (
            f"- Memory: avg {pct(mem['avg_percent'])}, peak {pct(mem['peak_percent'])}, "
            f"peak used {human_bytes(mem['peak_used_bytes'])} / {human_bytes(mem['total_bytes'])}"
        ),
        f"- Memory sparkline: `{system['sparkline_mem']}`",
        (
            f"- Processes: avg {system['process_count']['avg']:.0f}, "
            f"peak {system['process_count']['peak']}"
        ),
        "",
        "## Top tracked processes by average CPU",
        "",
        "| PID | Name | Samples | Avg CPU | Peak CPU | Avg mem | Peak mem |",
        "| ---: | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for proc in summary.get("processes", []):
        lines.append(
            "| {pid} | {name} | {samples} | {avg} | {peak} | {avg_mem} | {peak_mem} |".format(
                pid=proc["pid"],
                name=proc["name"].replace("|", "\\|"),
                samples=proc["samples"],
                avg=pct(proc["avg_cpu_percent"]),
                peak=pct(proc["peak_cpu_percent"]),
                avg_mem=human_bytes(proc["avg_memory_bytes"]),
                peak_mem=human_bytes(proc["peak_memory_bytes"]),
            )
        )
    if not summary.get("processes"):
        lines.append("| — | No tracked processes in this window | — | — | — | — | — |")
    lines.append("")
    lines.append(
        "> Tracks the top 10 CPU and top 5 memory processes per tick. "
        "Use `winpulse watch --pid <PID>` to pin specific processes."
    )
    return "\n".join(lines)


def main() -> int:
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--winpulse", help="path to winpulse binary (or set WINPULSE_BIN)")
    parser.add_argument("--state-dir", help="history directory (default: %%LOCALAPPDATA%%\\winpulse)")
    parser.add_argument("--samples", type=int, default=3, help="watch --once samples to record first")
    parser.add_argument("--interval", type=float, default=0.5, help="seconds between recorded samples")
    parser.add_argument("--since", default="60s", help="window passed to winpulse summary")
    args = parser.parse_args()

    if args.samples < 1:
        parser.error("--samples must be at least 1")
    if args.interval < 0:
        parser.error("--interval must be >= 0")

    binary = find_binary(args.winpulse)
    state_args: List[str] = ["--state-dir", args.state_dir] if args.state_dir else []

    for index in range(args.samples):
        sample = run_json(binary, ["watch", "--once", "--json", *state_args])
        print(
            f"recorded sample {index + 1}/{args.samples}: "
            f"cpu {sample['cpu_percent']}%, {sample['process_count']} processes, "
            f"{len(sample.get('tracked', []))} tracked",
            file=sys.stderr,
        )
        if index + 1 < args.samples and args.interval > 0:
            time.sleep(args.interval)

    summary = run_json(binary, ["summary", "--since", args.since, "--json", *state_args])
    print(build_report(summary, args.since))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
