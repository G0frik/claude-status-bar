# Decisions

A changed decision gets a new ADR that supersedes the old one.

## ADR-001: Base and baseline
Status: accepted (2026-12-17)
Context: PR #10 was still open on 2026-12-17, so the fallback base applies.
Decision: `rust/native-widget` starts at `7dd835a21aa43b7b4cb6d593497aa35235f18692`
(origin/perf/animation-render-loop). The offline C# build of that commit is the baseline.
Consequences: the numbers compare against the version with the render loop already fixed. The
baseline must be built from a copy of that commit outside the repo, not taken from `dist/`.

## ADR-002: CPU rendering into layered windows
Status: accepted (2026-12-17)
Context: the widget is a few small windows with per-pixel alpha. A Direct3D device loads the GPU
driver into the process.
Decision: Direct2D's software target and DirectWrite draw into a bitmap, shown with
UpdateLayeredWindow. Draw only when the content differs. Win32 timers: 400 ms poll, plus animation
and pulse timers that exist only while needed.
Consequences: fully transparent pixels are click-through, as in the WPF window. Text is grayscale
antialiased; its match with WPF is checked by eye.

## ADR-003: Crates
Status: accepted (2026-12-17)
Decision: widget: `windows` only. Logic: `serde_json` and `regex`. Build time: `embed-resource` for
the icon-less version info and manifest. PNG decoding through WIC, sound through MCI, both in
Windows. The logic crate has no `unsafe` and no `windows` dependency.
Consequences: `rust-anything app front-door` may add `clap` to the test CLI. It is not in the widget.

## ADR-004: Keep .NET's JSON and number behaviour
Status: accepted (2026-12-17)
Context: serde_json and System.Text.Json differ on numbers beyond f64, lone surrogates, depth,
escaping, and `31` against `31.0` when writing.
Decision: match .NET wherever the widget reads or writes a file; record cases for each difference.
Anything that cannot match is shown to the user, never edited out of the recording.

## ADR-005: Keep the app running after a handler fails
Status: accepted (2026-12-17)
Context: the C# app swallows UI-thread exceptions and logs them only in debug mode. A Rust panic
must not cross a window procedure.
Decision: catch unwinds at the window-procedure boundary and log them the same way.

## ADR-006: Keep the oracle out of the real ~/.claude
Status: accepted (2026-12-17)
Context: `Settings.Path` and `StateStore.Dir` are fixed to the Windows user profile, and touching
`Settings` loads the real file. Linking the files unchanged is not enough.
Decision: the oracle defines its own `ClaudeStatusBar.Environment`, which C# name lookup should
prefer over `System.Environment` in the linked files, and which returns the fixture folder or
throws. The first step only prints the resolved path; nothing is written until it is the fixture's.
Consequences: not tested yet.

## ADR-007: Logic inside the WPF window class
Status: accepted (2026-12-17)
Context: usage texts, bar heights, dot selection, verb choice, positioning and the exit timer live
in `OverlayWindow.xaml.cs`, which the non-WPF oracle cannot link.
Decision: a second oracle that enables WPF and calls the private static helpers by reflection.
What it cannot reach that way gets cargo tests and is reported as not verified against the original.

## ADR-008: Menu appearance
Status: accepted (2026-12-17)
Decision: the native Win32 menu with the same items, order, checks and texts. It will not look
exactly like WPF's menu. Alternative: draw our own to match.

## ADR-009: check-ui.ps1 -Target panel
Status: accepted (2026-12-17)
Context: the script takes the widest window as the widget. The widget is 320 wide and the sessions
panel 440, so with the panel open the two are swapped. By reading, this fails for the C# app too.
Decision: run it on the C# baseline first. If it fails there, fix it in a copy under `rust/tools/`.

## ADR-010: Measuring
Status: accepted (2026-12-17)
Context: one mutex allows one instance, so the installed widget must be stopped. `measure.ps1`
divides CPU by all logical cores (20 here) and rounds to 0.01, which is 0.2% of one core.
Decision: stop the installed widget for each measuring session and start it again afterwards. Use a
new script in `rust/tools/` that reports % of one core from total processor time.

## ADR-011: CPU time from the cycle counter
Status: accepted (2026-12-17), refines ADR-010
Context: Windows charges processor time per 15.6 ms clock tick. Both apps wake on a timer and work
for under a millisecond, so ticks miss most of it: in a 20 s trial the prototype showed 0% by ticks
and 0.76% by cycles. The first three pairs of Phase 2 were measured by ticks and discarded.
Decision: `rust/tools/compare.ps1` uses QueryProcessCycleTime with a rate calibrated at the start,
and keeps the tick figure as `tickCpuPct`.
Consequences: `tools/measure.ps1` and the figures in PR #10 use ticks, so they are not comparable
with these and probably read low. Work done for the app by other processes (dwm.exe composing the
layered windows) is in neither.

## ADR-012: Timer rate
Status: accepted (2026-12-17)
Context: the crab is set to 12.5 fps, but Windows timers round 80 ms up to 93.75 ms. Both apps were
seen changing the icon 9.0 to 9.1 times a second; 17 of the 20 frame steps change the picture, so
both really run at about 10.7 fps.
Decision: keep the plain Win32 timer, which matches the C# app. No high-resolution timer.

## ADR-013: No crates in the logic
Status: accepted (2026-12-17), replaces the crates named for the logic in ADR-003
Context: serde_json refuses a whole file over one lone surrogate, which the original reads past
unless it needs that string; usage.json is compared by how its numbers were written; numbers and
escapes come out differently. The patterns in `ChatTabLink.cs` are three fixed shapes.
Decision: `rust/core` has its own strict JSON reader and writer and plain string matching instead
of serde_json and regex, and no dependencies.
Consequences: about 350 more lines to keep, checked by replay and `rust/oracle/fuzz.mjs`.

## ADR-014: Weekday names from ICU
Status: accepted (2026-12-17)
Context: .NET takes weekday names from Windows' ICU library ("пт"); GetDateFormatEx gives "Пт".
Decision: `rust/locale` loads icu.dll from the system folder, reads the seven names once and lets it
go. Without that library (Windows before 10 1903) the older names are used. Times and the decimal
point come from GetTimeFormatEx and GetLocaleInfoEx, which matched.

## ADR-015: One state for all monitors
Status: proposed (2026-12-17)
Context: the C# app gives each monitor's window its own stores, timers and verb.
Decision: one state and one timer, shown on every window. Files are read once, and both windows show
the same verb. A change under "Show on" makes new windows but keeps the state.

## ADR-016: The widget never takes focus
Status: proposed (2026-12-17)
Context: the C# window is activated when it starts and when it is clicked.
Decision: WS_EX_NOACTIVATE on every window. The menu still takes the foreground, or it would not
close on a click elsewhere.

## ADR-017: Static C runtime
Status: proposed (2026-12-17)
Context: the exe needed vcruntime140.dll, which a clean Windows does not have.
Decision: link it in (`rust/.cargo/config.toml`), for about 100 KB more.
