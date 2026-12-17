# Handoff

Phase 2 is done and waits for the user at its checkpoint: continue to Phase 3 or stop.

- Branch `rust/native-widget`, base and baseline `7dd835a`. Local commits only.
- Read [MAP.md](MAP.md) and [DECISIONS.md](DECISIONS.md); all decisions so far are accepted.
- Load the `rust-anything` skill and its `whole-app.md` and `languages/csharp.md`.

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

## Not done

- The oracle's isolation (ADR-006) is untested. `cargo audit` is not installed.
- The prototype reads session files with its own small parser (`widget/src/state.rs`); Phase 3's
  logic crate replaces it. It is checked by eye at 100% scaling only.

Next: Phase 3, starting with the oracle printing its resolved data folder and writing nothing.
