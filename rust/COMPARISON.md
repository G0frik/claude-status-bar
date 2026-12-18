# C# widget vs Rust widget

Measured on 2026-12-18 on one Windows 10 Pro 19045 machine, 3.49 GHz (cycle rate measured by the
script). Every run is in [results/phase5.jsonl](results/phase5.jsonl),
[results/phase5-leak.jsonl](results/phase5-leak.jsonl) and
[results/phase5-startup.jsonl](results/phase5-startup.jsonl).

## Short answer

The Rust widget used less CPU in all three scenarios: 0.084% vs 0.203% of one core idle, 0.97% vs
1.71% with one working session, and 3.33% vs 5.45% under load. It also used 9 to 18 times less
private memory, for example 6.5 MB vs 114 MB with one working session. Startup took 45 ms
against 306 ms. In every metric, the worst Rust run beat the best C# run, so the differences are
well outside the noise. The idle scenario has only 2 Rust runs instead of 3.

## Setup

- **C#**: offline release build of the baseline commit `7dd835a` (`build.ps1`'s publish command
  with `Offline=true`, framework-dependent single file). It is not the installed
  `dist\ClaudeStatusBar.exe`, which is the online build.
- **Rust**: `cargo build --release` at `2179d49`, the `rust/target/release/ClaudeStatusBar.exe`.
- Each build ran alone, copied to its own temp folder. `tools/compare.ps1` checked that the only
  `ClaudeStatusBar` process was that copy, waited 15 s, then sampled for 120 s. The builds
  alternated: C#, Rust, C#, Rust, C#, Rust.
- CPU is a percentage of one core, from the process cycle counter (ADR-011). Memory, handles, GDI
  and USER objects are medians of samples taken every 2 s.
- Both apps read the same real `~/.claude` and the same `win-settings.json`: crab style, timer,
  usage bars, chime, notifications on, monitor `DISPLAY1` only, 100% scaling.
- Sessions the apps saw besides the scenario's own: one idle and two finished sessions from other
  Claude Code windows. Those were not working; the scenario script recorded their states. The
  "working" session was this Claude Code session, held in the `tool` state for each whole run.
- The installed widget was stopped for the measurements and started again after each set.

## Results

Median of 3 runs, range in brackets.

### b) One working session

| | C# | Rust |
|---|---|---|
| CPU, % of one core | 1.714 (1.712–1.746) | 0.973 (0.971–0.976) |
| Private MB | 114.4 (113.7–115.0) | 6.5 (6.5–6.7) |
| Working set MB | 148.7 (147.9–148.9) | 16.1 (16.1–16.6) |
| Handles | 1455 | 176 |
| GDI objects | 18 | 4 |
| USER objects | 26 | 7 |

### c) Plus `tools/simulate-sessions.js --sessions 6 --seconds 160`

A new simulator started with each run and ran past its end. Over all 6 runs: 0 hook failures, 0
dropped writes, 0 leftover sessions, 2,112 to 2,274 hook events per run.

| | C# | Rust |
|---|---|---|
| CPU, % of one core | 5.445 (5.432–5.619) | 3.332 (3.259–3.339) |
| Private MB | 128.2 (127.7–128.2) | 14.1 (13.4–14.6) |
| Working set MB | 181.6 (167.9–181.7) | 27.6 (27.6–28.0) |
| Handles | 1992.5 (1991–1994) | 388 (386–388) |
| GDI objects | 33 | 12 |
| USER objects | 47 (47–48) | 13 |

### a) Idle

Run by `rust\tools\idle.ps1` with every Claude Code window closed and one synthetic idle session
as the only session file. **5 of 6 runs finished**: all 3 C# runs and Rust runs 1 and 2. The
sixth run (Rust run 3) was cut off when the run was stopped early; the script still removed the
session and restarted the installed widget. Rust's figures are the median of 2 runs.

| | C# (3 runs) | Rust (2 runs) |
|---|---|---|
| CPU, % of one core | 0.203 (0.200–0.203) | 0.084 (0.083–0.084) |
| Private MB | 58.9 (58.8–59.0) | 5.5 |
| Working set MB | 112.0 (104.3–112.1) | 16.1 (16.0–16.1) |
| Handles | 1435 | 175 |
| GDI objects | 18 | 4 |
| USER objects | 25 | 6 |

### Within noise?

No. In every row above the Rust range and the C# range do not overlap. The C# working-session CPU
was 1.201% in Phase 2 with fewer session files present (2 instead of 4), so the absolute numbers
depend on what is in `sessions.d`. Both apps saw the same files in each run.

### 30 minutes under load (Rust only)

One `simulate-sessions.js --sessions 6 --seconds 1800` run: 11 sessions, 23,422 hook events, 0
failures. Sampled every 30 s:

| | at 60 s | at 15 min | at 30 min | 30 s after the last session ended |
|---|---|---|---|---|
| Private MB | 12.5 | 17.1 | 17.6 | 17.0 |
| Working set MB | 26.3 | 30.6 | 31.1 | 30.5 |
| Handles | 384 | 386 | 386 | 322 |
| GDI / USER | 12 / 12 | 12 / 12 | 12 / 12 | 12 / 8 |
| Threads | 20 | 18 | 18 | 9 |

Handles (366 to 390), GDI (12 to 16), USER (12 to 17) and threads stayed level for the whole run. Private memory rose in the first 10
minutes and stayed between 17.1 and 18.2 MB for the last 15. No leak was seen in 30 minutes. A
slower leak would need a longer run to show.

### Startup, size and code

| | C# | Rust |
|---|---|---|
| Start to visible widget window, median of 5 (range) | 306 ms (303–359) | 45 ms (35–111) |
| Exe size | 399,038 bytes | 783,872 bytes |
| Also needs | .NET 9 Desktop Runtime (installed here: 74.0 MB NETCore.App + 94.0 MB WindowsDesktop.App) | nothing (static C runtime, ADR-017) |
| Lines of code (non-blank) | 3,148 in the offline build (23 `.cs` + 2 `.xaml` minus `UsageFetcher.cs`) | 5,852 (`widget` 3,338 + `core` 2,315 + `locale` 199), tests included |
| Dependencies | 0 NuGet packages | 17 crates from crates.io: 13 `windows-*` crates plus `proc-macro2`, `quote`, `syn` and `unicode-ident`, which only build the `windows` macros |

Startup was measured warm: both exes were already in the file cache. A cold start was not
measured. The Rust line count includes its unit tests and code WPF provides in C#: drawing, layout,
the scroll bar, fades and the message loop.

## Missing features and behaviour differences

- **Not ported**: the online build's usage fetch (`UsageFetcher.cs`, "Fetch usage online"). The
  installed widget is the online build, so switching would drop that menu item.
- Native Windows menu instead of the WPF-styled one: same items, order, checks and text (ADR-008).
- One shared state for every monitor: files are read once and all monitors show the same verb. In
  C#, each monitor's window keeps its own state (ADR-015).
- The widget never takes focus; the C# window is activated on start and on click. The menu still
  takes the foreground while open (ADR-016).
- Text is drawn by Direct2D in grayscale; WPF's text was matched by eye and screenshots, not pixel
  for pixel (ADR-002).
- The home folder comes from `USERPROFILE`; C# uses the Windows profile folder. Same result unless
  `USERPROFILE` is changed.
- Kept from C# on purpose: the per-process title cache is never pruned (one small entry per Claude
  Code process), and both apps reuse `%TEMP%\ClaudeStatusBar.completion.mp3` if it exists.

All 39 items in [CHECKLIST.md](CHECKLIST.md) pass. Not checked live: a top or side taskbar, a
fullscreen app, Windows refusing the foreground, Windows 11, and the chat tab's title after the
link opens.

## Security review

Reviewed for this report: the trust boundaries the Rust app adds or changes.

- **Memory safety**: `unsafe` only in 5 modules (`gfx`, `layer`, `menu`, `os`, `sound`). The crate
  denies `unsafe` elsewhere and clippy denies an `unsafe` block without a `SAFETY` comment.
- **No network**: no network code or crate; `tools/verify-offline.ps1` passes. C#'s offline build
  is the same; its online build is not compared.
- **Starting the editor**: same checks as C#, verified by replay: the session id must be a GUID
  before any link is built, the link is one argument after `--`, no shell, and session variables
  such as `ELECTRON_RUN_AS_NODE` are removed. Rust's `Command` quotes the arguments.
- **Panics**: caught at the window procedure and logged only with `CLAUDE_STATUSBAR_DEBUG=1`, as
  C# does with exceptions (ADR-005).
- **No DLL beside the exe**: the C runtime is linked in, so no `vcruntime140.dll` is looked up
  (ADR-017).

No change was needed. Not reviewed: the DLL search order for system DLLs loaded later (MCI, WIC),
and `cargo audit`, which is not installed.

## What rust-anything did not verify

- The logic crate (`core`, `locale`) matched 121 of 121 recorded cases, with 0 fallbacks, and
  180,615 random fixture results. No unit was bridged, so `gate` never ran (MAP.md).
- `app record` lists 36 obligations without a recorded case. Waiving or binding them is your
  decision; it has not been made.
- The windows, drawing, input, menu, sound and timers (`rust/widget`) are a rewrite. rust-anything
  did not check them. They were checked against CHECKLIST.md by tests, `rust/tools/check-ui.ps1`,
  screenshots and by eye.

## Recommendation

**Keep Rust as an experiment for now, and plan to switch.** The measured gains are large and
outside the noise. They are 59% less CPU idle, 43% less with one working session, 39% less
under load, 9 to 18 times less private memory, a 7 times faster start and no .NET runtime. Two
things block a switch today:

1. Your installed build fetches usage online, and the Rust app does not.
2. A top or side taskbar, fullscreen apps and Windows 11 were not checked live.

Switch once those two are settled and the Rust widget has run as your daily widget for a few
days.
