# Contributing to winpulse

Thanks for helping make a task manager that remembers what happened. Bug reports, docs fixes, tests, and focused PRs are all welcome.

By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md). For security issues, follow [SECURITY.md](SECURITY.md) instead of opening a public issue.

## Development setup

- **Rust 1.74+** (edition 2021, stable toolchain).
- **Windows 11** is the primary target. The crate also builds and runs its test suite on Linux and macOS via `sysinfo`; please keep it that way.
- No admin rights, no service, no network access, and no telemetry are needed for development.

```powershell
git clone https://github.com/starforge-dev/winpulse.git
cd winpulse
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\winpulse.exe list --limit 5 --json
.\target\release\winpulse.exe            # interactive TUI
```

`cargo run --example library_usage` tours the data layer without touching the OS. `examples/rewind-report.py` and `examples/triage.ps1` exercise the JSON CLI.

## Project shape

| Area | Files | Notes |
| --- | --- | --- |
| Pure data layer | `src/model.rs`, `src/tree.rs`, `src/sort.rs`, `src/filter.rs`, `src/aggregate.rs`, `src/ring.rs`, `src/history.rs`, `src/summary.rs`, `src/sparkline.rs`, `src/format.rs`, `src/json.rs`, `src/safety.rs` | No OS calls; unit-testable and deterministic. Most contributions belong here. |
| OS adapter + persistence | `src/collector.rs`, `src/store.rs` | Only `collector.rs` talks to `sysinfo`/the OS. `store.rs` handles `history.jsonl`. |
| Interfaces | `src/cli.rs`, `src/commands.rs`, `src/render.rs`, `src/tui.rs`, `src/main.rs` | Keep text and JSON output consistent with the schemas documented in the README. |
| Tests | `#[cfg(test)]` modules, `tests/cli.rs` | Integration tests run the compiled binary against throwaway `--state-dir` directories. |

## Ground rules

1. **Keep the dependency footprint small.** Direct runtime dependencies are currently `sysinfo`, `ratatui`, `crossterm`, and `clap` — four crates. Open an issue before proposing another; prefer the standard library or the hand-rolled helpers in `src/json.rs` and `src/format.rs`.
2. **No `unsafe` and no OS-specific shortcuts** unless there is no reasonable alternative and it is discussed in an issue first. The data layer must stay platform-independent.
3. **Stability and determinism.** Sorting must use a total order ending in PID. Tree building must tolerate orphans, missing parents, reused PIDs, duplicate PIDs, and cycles. JSON field names and object order are part of the agent contract; add fields rather than renaming or removing them.
4. **Safety invariants are non-negotiable:**
   - `kill` refuses PID 0, PID 4, the critical-name list in `src/safety.rs`, and winpulse itself unless `--force` is passed.
   - `kill --tree` guards **every** target before terminating anything, then kills leaves first and the root last.
   - The TUI never exposes `--force`; critical processes are refused before the confirmation dialog opens.
   - Integration tests must never terminate a real process. Test guards and refusals instead.
5. **Errors and exit codes.** Machine-readable commands exit `0` on success and `1` on errors/refusals. With `--json`, failures are still valid JSON on stdout with an `"error"` field. Diagnostics that are not part of the payload go to stderr.
6. **The display filter ignores winpulse's own command line.** `winpulse list --filter chrome` must not return winpulse merely because `chrome` appears in its argv. Use `filter::matches_filter_for_display` / `sorted_filtered_for_display` / `ProcessTree::flatten_filtered_for_display` for anything user-facing; keep the pure matchers for library callers.
7. **History is a bounded ring.** Every write must keep at most `--keep` samples, create the state directory on demand, and replace `history.jsonl` atomically. Reading must skip blank/malformed lines instead of failing.

## Tests and docs checklist for a PR

- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes (on Windows; Linux/macOS if you can).
- [ ] New data-layer behavior has unit tests; new commands or JSON shapes have an integration test in `tests/cli.rs`.
- [ ] TUI changes keep the `TestBackend` snapshot tests passing and update the keybinding table in the README.
- [ ] README / `--help` updated for new flags, output columns, or JSON fields. Do not edit files under `docs/`, `assets/`, or `extras/` unless the change is specifically about that asset.
- [ ] No new `TODO`/`unimplemented!()`/stub commands.

## Commit and PR style

- Small, focused commits. A conventional prefix such as `feat:`, `fix:`, `docs:`, `test:`, or `refactor:` is appreciated but not required.
- Explain **why** in the PR description, paste the command you ran, and include a terminal capture for visible TUI changes.
- Keep pull requests mergeable against `main`; CI runs fmt + clippy + tests on `windows-latest` and `ubuntu-latest`, plus a locked release build.

## Good places to help

Check the roadmap in the README. Useful standalone contributions include: more deterministic tree/JSON edge-case tests, `history` compaction and locking improvements, per-process disk/network metrics behind additive flags, replay/timeline exploration, Scoop/WinGet packaging, and accessibility or theme presets for the TUI.

## License

By contributing, you agree that your contributions are licensed under the MIT License in [LICENSE](LICENSE).
