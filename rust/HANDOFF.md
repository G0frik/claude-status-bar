# Handoff

Phase 5 is measured except scenario a (idle), and [COMPARISON.md](COMPARISON.md) is written. Waiting for
the user: run `rust\tools\idle.ps1` with Claude Code closed, read the report, decide about pushing.

## Phase 5 result

- Runs: `results/phase5.jsonl` (b working, c load; idle is appended there), `phase5-leak.jsonl`,
  `phase5-startup.jsonl`. `tools/summary.ps1` prints medians and ranges.
- The C# baseline exe is kept in `rust/target/baseline-cs/` (ignored by git); `idle.ps1` uses it.
- After the idle run: add its table to COMPARISON.md and check the recommendation still holds.

Phase 4 is done and accepted by the user, with ADR-015 to 017, the 150% display and the sound.

- Branch `rust/native-widget`, base and baseline `7dd835a`. Local commits only.
- Read [MAP.md](MAP.md), [DECISIONS.md](DECISIONS.md) and
  [CHECKLIST.md](CHECKLIST.md) (the result of each item).

## Phase 4 result

- 26 cargo tests, fmt, clippy with `-D warnings`, and `tools/verify-offline.ps1` pass.
  `cargo audit` is not installed, so it was not run.
- `rust/tools/check-ui.ps1`: usage, panel (6 and 14 rows), menu, open pass. notify showed up to 3
  aligned notifications but failed on focus, because the user was switching windows; sampled
  directly, the widget was never the foreground process. opentab was not run: open.log shows the
  link was launched, the tab's title was not checked.
- The original `tools/check-ui.ps1 -Target panel` fails on the C# widget too, as expected (ADR-009).
- 40 panel openings: GDI objects, handles and memory level.

Not checked: a top or side taskbar, a
fullscreen app, Windows refusing the foreground, Windows 11.

## Testing without the real ~/.claude

The Rust app takes its home folder from `USERPROFILE`, so a run with that set to a temp folder is
isolated. The C# app ignores it and always uses the real one. Stop the installed widget first (one
instance per user) and start `dist/ClaudeStatusBar.exe` again afterwards. That one is the *online*
build: use the baseline build for comparisons.

## Earlier results

- Phase 3: 121 of 121 recorded cases match on the port, 0 fallbacks; random fixtures compared
  180,615 results, 0 differ. No unit was bridged, so `gate` was not run. `app record` lists 36
  obligations with no recorded case; waiving or binding them is the user's decision.
- Phase 2: every run is in [results/phase2.jsonl](results/phase2.jsonl). Medians, one working
  session: C# 1.201% of one core, 141.3 MB private; prototype 0.763%, 6.0 MB. The prototype had only
  the icon, label and timer, so compare the full widget again in Phase 5.

## Rebuild the measured builds

- C#: `git archive 7dd835a` into a folder outside the repo, then the publish command in `build.ps1`
  (offline, not self-contained).
- Rust: `cargo build --release` in `rust/`.
- `rust/tools/compare.ps1` stops the installed widget; pass `-Restore` to start it again.

Next: the idle run, then the user's decision on the recommendation and on pushing the branch.
