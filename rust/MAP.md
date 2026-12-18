# Map

Goal: a native Rust version of the widget, compared with the C# one on CPU and memory.
Rules: all code under `rust/`; `src/`, `hooks/` and existing tests unchanged; local commits only, no
push or PR until the user says so; never the real `~/.claude` in tests; only measured numbers.

- Decisions: [DECISIONS.md](DECISIONS.md). Features and their status: [CHECKLIST.md](CHECKLIST.md).
- Where things stand: [HANDOFF.md](HANDOFF.md).

## Phases

| Phase | State |
|---|---|
| 1 Plan | done |
| 2 Prototype, measured against the baseline | done |
| 3 Logic crate, verified by replay | done |
| 4 Full widget | done |
| 5 Comparison and report | done; see [COMPARISON.md](COMPARISON.md) |

## Layout

| Path | What |
|---|---|
| `rust/core` | logic crate: no `unsafe`, no Windows API, no dependencies; clock, process and window data passed in |
| `rust/locale` | weekdays, times and the decimal point in the user's language, from Windows |
| `rust/widget` | the app, `ClaudeStatusBar.exe`; `unsafe` only in its Win32, drawing and sound modules |
| `rust/app` | test CLI with the oracle's commands (rust-anything's front door), never shipped |
| `rust/oracle` | C# console app linking the original non-WPF files; `fuzz.mjs` compares it with the port |
| `rust/oracle-wpf` | the same for private helpers of the WPF windows |
| `rust/app-cases` | recorded cases |
| `rust/tools` | measuring scripts (`compare`, `idle`, `startup`, `summary`); `check-ui.ps1`, a fixed copy of the one in `tools/` |

## Logic units

All in `rust/core/src`, matched by replay.

| Module | C# source |
|---|---|
| `json`, `text`, `files`, `date` | .NET's own rules, `SharedFile.cs` |
| `state` | `StateStore.cs` |
| `settings` | `Settings.cs` |
| `usage` | `UsageStore.cs`, `UsageFile.cs`, `UsageUpdater.cs` |
| `sessions` | `Sessions.cs` |
| `transitions` | `SessionTransitions.cs` |
| `windows` | `SessionWindows.cs` (pure part) |
| `chat_tab` | `ChatTabLink.cs`, `ChatTabOpener.cs` (pure parts) |
| `ui` | toast layout; usage text, bars and dots of `OverlayWindow.xaml.cs`; text of `ToastWindow.cs` |

## Widget modules

In `rust/widget/src`. `unsafe` only in the ones marked *.

| Module | What |
|---|---|
| `main`, `app` | start, dispatch; the tick, animation, input and settings |
| `logic` | positioning, monitor choice, verb, exit timer; no Windows |
| `pill`, `panel`, `tip`, `toast` | what each window shows, its hit areas and drawing |
| `layer`* | layered windows: input, timers, fades, message loop |
| `gfx`* | Direct2D and DirectWrite on a bitmap |
| `os`* | monitors, tray, processes, windows, foreground, time |
| `menu`*, `sound`* | native menu; chime through MCI |
| `opener`, `log` | chat tab; usage.log, open.log, debug errors |

## rust-anything findings

- `analyze`: 23 units, 18 ready, 5 caution, 0 blocked. It counts 0 UI files, so it does not see
  that `OverlayWindow`, `SessionsPanel`, `ToastWindow`, `IconRenderer`, `OverlayManager` and `App`
  need WPF. Those are rewritten, not ported.
- Most exports cannot cross its C# bridge (delegates, interfaces): 7 of 9 in `SessionWindows.cs`, 4
  of 5 in `ChatTabOpener.cs`. Recording the whole oracle is the
  proof instead; no unit was bridged, so `gate` was never run.

- `app wire` only takes bridged units, so `rust/app/src/units` is written by hand. Running `wire`
  would overwrite its `mod.rs`.

## Out of scope

The installer, and any change to the hooks.

The online build (`UsageFetcher.cs`) was ported after Phase 5: the `online` cargo feature, with
the schedule in `core/src/usage.rs` and the request in `widget/src/net.rs` (WinHTTP).
