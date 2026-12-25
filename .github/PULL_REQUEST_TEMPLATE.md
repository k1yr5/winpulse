## Summary

<!-- What does this PR change, and why? One or two sentences a reviewer can grasp without opening the diff. -->

## Related issue

<!-- e.g. "Closes #123". If there is no issue, say so and explain the motivation. -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Performance improvement
- [ ] Refactor (no behaviour change)
- [ ] Documentation or extras
- [ ] CI, build or tooling

## What changed

<!--
Walk through the non-obvious parts: new modules, data model or JSON schema changes,
TUI state or key handling, sampling logic, and any trade-offs you made.
-->

## How it was tested

<!--
Commands you ran (cargo test, cargo clippy --all-targets -- -D warnings, cargo fmt --check),
manual TUI checks, and the Windows version(s) you used. Mention both standard-user and
elevated runs if the change touches process access, command lines or killing.
-->

## Safety checklist

- [ ] Killing still goes through the critical-PID guard. I did not add a flag, environment variable or code path that bypasses it.
- [ ] Any kill path re-checks the target's identity (PID plus name, and start time where available) immediately before terminating, so PID reuse cannot redirect the kill.
- [ ] No test, doc example or script kills a real critical process or runs `kill` against a live system process.
- [ ] Process names, command lines and paths are sanitized before rendering, so untrusted text cannot inject terminal escape sequences.
- [ ] No secrets, tokens or real command lines from my machine appear in fixtures, screenshots, logs or test data.
- [ ] Changes to the rewind buffer or history storage do not widen what is collected, how long it is kept or who can read it without a note in SECURITY.md and CHANGELOG.md.

## Performance checklist

<!-- Skip this section if the change cannot affect sampling, rendering, startup or output size. -->

- [ ] I measured the effect on refresh latency, TUI idle CPU, startup, history memory, or JSON output size, and pasted before/after numbers below.
- [ ] Sampling changes do not hold a lock across slow OS calls and avoid per-sample allocation on the hot path.

Before / after:

```text
(before)
(after)
```

## Documentation

- [ ] User-visible changes are listed under `## [Unreleased]` in `CHANGELOG.md`.
- [ ] New flags, keys, JSON fields or environment variables are documented in `README.md` (and `extras/` where relevant).
- [ ] Screenshots or recordings are attached for visible TUI changes, with command lines redacted.

## Contributor checklist

- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass locally.
- [ ] New behaviour is covered by tests, or this PR explains why a test is not practical.
- [ ] I agree to follow this project's `CODE_OF_CONDUCT.md` and to license my contribution under the project's MIT license.
