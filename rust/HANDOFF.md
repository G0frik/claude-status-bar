# Handoff

Phase 1 is done and waits for the user at its checkpoint. No Rust code yet.

- Branch `rust/native-widget`, base and baseline `7dd835a`.
- Read [MAP.md](MAP.md), then the `proposed` entries in [DECISIONS.md](DECISIONS.md): they need answers.
- Load the `rust-anything` skill and its `whole-app.md` and `languages/csharp.md`.

Checked: cargo 1.100.1 builds and runs a program using the `windows` crate 0.101 with Direct2D and
DirectWrite; `rust-anything doctor` passes; .NET SDK 9.0.318.

Not checked: the baseline has not been built, the C# tests have not been run, the oracle's isolation
(ADR-006) is untested, and `cargo audit` is not installed.

Next: after approval, Phase 2 (build the baseline copy, write the minimal pill, measure both).
