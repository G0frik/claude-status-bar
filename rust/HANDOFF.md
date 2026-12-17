# Handoff

Phase 3 is done and waits for the user at its checkpoint: continue to Phase 4 or stop.

- Branch `rust/native-widget`, base and baseline `7dd835a`. Local commits only.
- Read [MAP.md](MAP.md) and [DECISIONS.md](DECISIONS.md); all decisions so far are accepted.
- Load the `rust-anything` skill and its `whole-app.md` and `languages/csharp.md`.

## Phase 3 result

- Recorded cases: 121 of 121 match on the port, 0 fallbacks, no accepted differences.
- Random fixtures (seeds 20261217 and 777): 180,615 results compared, 0 differ. An earlier run found
  one difference, property names holding a lone surrogate; fixed, with a test.
- 10 cargo tests. No unit was bridged, so `gate` was not run. `app record` lists 36 obligations with
  no recorded case, because it can't link the oracle's commands to C# exports; waiving or binding
  them is the user's decision.

Not verified against the original, so for Phase 4 to write and test:

- live process and window lookups, `HasExited`, bringing a window forward, starting the editor
- the log files (`CappedLog`), the exit timer (`CheckLifecycle`), positioning, verb choice
- dates in a usage response that aren't ISO 8601 (the port reads them as unknown)
- `ui-describe-*` hold for this machine's time zone and Windows version

The prototype now uses the logic crate but has not been run since. It doesn't remove files of ended
sessions yet: that needs the live process lookup.

## Phase 2 result

One working session, crab, one window each, 3 alternating runs of 120 s, medians. Every run is in
[results/phase2.jsonl](results/phase2.jsonl) (`run` is always 1: each pair was its own call).

| | C# | Prototype |
|---|---|---|
| CPU, % of one core | 1.201 (1.168 to 1.209) | 0.763 (0.751 to 0.767) |
| Private MB | 141.3 | 6.0 |
| Working set MB | 174.1 | 15.3 |
| Handles / GDI / USER | 1968 / 22 / 26 | 159 / 4 / 6 |

The prototype has only the icon, label and timer, so this is the likely floor, not a comparison of
equal apps. The C# window was on the second monitor (`DISPLAY2` in the settings), the prototype on
the primary one.

## Rebuild the measured builds

- C#: `git archive 7dd835a` into a folder outside the repo, then the publish command in `build.ps1`
  (offline, not self-contained). All 181 C# tests passed on that copy.
- Rust: `cargo build --release` in `rust/`.
- `rust/tools/compare.ps1` stops the installed widget; pass `-Restore` to start it again.

`cargo audit` is not installed. The prototype was checked by eye at 100% scaling only.

Next: Phase 4, the full widget on top of `rust/core` (see CHECKLIST.md).
