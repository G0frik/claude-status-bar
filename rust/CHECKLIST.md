# Feature checklist

Read from the C# source at `7dd835a`. Sizes are DIPs. Status: `open`, `pass`, `fail`, `skipped`.
"Check" says how Phase 4 proves it: `replay` (recorded oracle cases), `test` (cargo test), `ui`
(tools/check-ui.ps1), `eye` (the user looks). Checked 2026-12-17 at 100% scaling on Windows 10; items marked `eye` were
compared with screenshots of the C# widget and still need the user's own look.

## Pill (`OverlayWindow.xaml`, `OverlayWindow.xaml.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| P1 | Window 320 wide, as tall as the taskbar band, per-pixel alpha, topmost, tool window (not in Alt-Tab); the unused strip is click-through | ui, eye | pass |
| P2 | Pill right-aligned, sized to content; padding 9/12, radius 7, 1 border, 3 margin top and bottom; `#59262626` on `#22FFFFFF` | eye | pass |
| P3 | Columns: icon 18 + 8 gap, label 135, timer 46, dots (6 margin), usage bars (6 margin) | eye | pass |
| P4 | Label 12, default UI font, `#F0F0F0`, ellipsis; timer 12 Consolas, right-aligned, `#C0C0C0` | eye | pass |
| P5 | Polls every 400 ms; re-asserts topmost each poll unless a popup is open, and again when the last popup closes | ui | pass |

## Icon (`IconRenderer.cs`, `Frames.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| I1 | Spark: 8 masks tinted `#D97757` at 9 fps. Crab: full-colour sprites at 12.5 fps. Fitted into 18x18, high-quality scaling | eye | pass; colours and motion need your eye |
| I2 | Resting: tinted logo (spark) or crab frame 0. `Code` style loads and shows as spark | replay, eye | pass |
| I3 | 9 px dot: amber `#F2BA2E` for permission, blue `#5BA4E6` for background tasks | eye | pass |
| I4 | Animation timer runs only while working; stops at rest; restarts at the new rate on a style change | test | pass: 55 million cycles a second working, 6 at rest; restart on a style change by reading only |

## Label and timer

| # | Item | Check | Status |
|---|---|---|---|
| L1 | Thinking: random verb + "…", new one every 4 s. Tool: label or "Working…". Permission, background, "Claude" at rest | test, eye | pass |
| L2 | Timer `42s`, `3m 12s`, `1h 05m`; hidden at rest, on permission, or when turned off | replay | pass |
| L3 | "Can't find its window" replaces the label for 2.5 s | eye | pass |

## Usage bars (`UsageStore.cs`, `UsageFile.cs`, `UsageUpdater.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| U1 | Two 4x18 bars, 3 gap, filled from the bottom, at least 2 high above 0%, accent colour from 80% | test, eye | pass |
| U2 | Hidden with no data or when turned off; a window past its reset reads as empty | replay | pass |
| U3 | Tooltip above after 300 ms: percent, reset time; weekday on the weekly line, in the Windows locale | test, ui | pass |
| U4 | `.claude.json` read every 15 s when changed, only `cachedUsageUtilization`; newer values written atomically to usage.json | replay | pass |

## Sessions (`Sessions.cs`, `SessionsPanel.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| S1 | Store: caching, order, staleness 15 min, leftovers 12 h, interruption, dead processes removed, unused sessions hidden, state.json fallback | replay | pass |
| S2 | Focus, names, project order, status and time texts | replay | pass |
| S3 | Dots for 2+ sessions: 6 px in 10x18 hit boxes, at most 5, else 4 and "+N"; focused one ringed, hovered one 8 px and ringed | test, eye | pass |
| S4 | Working dots pulse 1 to 0.55 over 900 ms and back, in step, capped at 10 fps, only while a session works | test, eye | pass; motion needs your eye |
| S5 | Panel: opens after 250 ms, closes 300 ms after leaving, fades; 440 wide, 24 px rows, 12 visible then scrolls, project dividers, 6 above the pill, right-aligned | ui, eye | pass with rust/tools/check-ui.ps1; the original script fails on C# as well |
| S6 | Row and dot highlight each other; order fixed while open; times advance; a row click opens the session | ui, eye | pass |

## Notifications and sound (`SessionTransitions.cs`, `ToastWindow.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| N1 | Transitions, policy (20 s minimum for a finished turn), stacking layout | replay | pass |
| N2 | 52 high, as wide as the pill (220 minimum), at most 3, one per session, follow the pill, 150 ms fade, never take focus | ui, eye | pass; the script's focus check was disturbed by the user's own window switches, so focus was sampled directly: never taken |
| N3 | Finished closes after 6 s, paused under the mouse; permission stays until resolved; × on hover; click opens the session | eye | pass |
| N4 | None while Windows reports the user busy or the session's window is in front | test | pass for the window in front; a fullscreen app was not tried |
| N5 | Chime at 70% volume on a finished turn, off by default; extracted to `%TEMP%\ClaudeStatusBar.completion.mp3` | eye (ear) | plays without an error; **your ear** |

## Menu and settings (`OverlayWindow.xaml`, `Settings.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| M1 | Right-click opens it above the pill: same items, order, checks, disabled items, submenus, "Version 0.6.0 · offline" | ui, eye | pass; native look (ADR-008), keyboard and mouse |
| M2 | Every choice saved to win-settings.json in the same format and applied to all windows; the two apps read each other's file | replay | pass for the file and one live toggle; other choices by test |
| M3 | "Show on" lists displays with size; never leaves none selected | test, eye | pass |

## Windows integration (`Native.cs`, `SessionWindows.cs`, `ChatTab*.cs`, `OverlayManager.cs`, `App.xaml.cs`)

| # | Item | Check | Status |
|---|---|---|---|
| W1 | Primary monitor: 8 left of the tray (220 from the edge if not found). Others: 120 from the edge. Hidden with a side or missing taskbar; top taskbar supported | test, eye | pass at the bottom of both monitors; top and side taskbar by test only |
| W2 | One window per selected monitor; only the first notifies, chimes, logs and quits | eye | pass on two monitors |
| W3 | Per-monitor-v2 DPI: right at 100% and 150%, and after a change while running | eye | **open**: needs a real 150% display (layout seen in a simulated 150% build) |
| W4 | Left-click opens the session's window (editor, terminal, classic console), restores it if minimised, flashes it if refused | replay, ui | pass: VS Code, classic console, minimised, refused not provoked |
| W5 | Then its chat tab: panel sessions only, window in front within 500 ms, `/open` route present, once per 2 s, scrubbed environment, no shell | replay, ui | pass: link launched for this session; repeat and skips by replay |
| W6 | usage.log and open.log beside the exe, 512 KB cap, same lines; errors to hooks.log only with CLAUDE_STATUSBAR_DEBUG=1 | replay, test | pass; hooks.log format by test |
| W7 | Single instance: mutex `ClaudeStatusBar.SingleInstance` | test | pass |
| W8 | Quits 30 s after the last session file goes, checked from 8 s after launch, only if it saw a session | test | pass |
| W9 | Offline: no network crates or imports, no credentials file name; product name passes verify-offline.ps1 | test | pass |
