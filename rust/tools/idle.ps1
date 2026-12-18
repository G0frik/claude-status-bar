<#
.SYNOPSIS
  Phase 5, scenario a: both widgets with one idle session, Claude Code closed.

.DESCRIPTION
  Close every Claude Code window first. The script refuses to start while a claude process runs.
  It writes one synthetic idle session (sessions.d\phase5-idle, pid 0, so neither app removes it),
  runs compare.ps1 3 times per app, 120 s each, alternating, appends the runs to
  rust\results\phase5.jsonl, removes the session again and starts the installed widget.
  Takes about 14 minutes. Do not use the computer meanwhile.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File rust\tools\idle.ps1
#>
param(
    [string]$CsExe = "$PSScriptRoot\..\target\baseline-cs\ClaudeStatusBar.exe",
    [string]$RustExe = "$PSScriptRoot\..\target\release\ClaudeStatusBar.exe",
    [string]$Restore = "$PSScriptRoot\..\..\dist\ClaudeStatusBar.exe"
)
$ErrorActionPreference = "Stop"

$claude = @(Get-Process claude -ErrorAction SilentlyContinue)
if ($claude.Count) { throw "Close Claude Code first: $($claude.Count) claude process(es) still running." }
foreach ($exe in $CsExe, $RustExe) { if (-not (Test-Path $exe)) { throw "Missing build: $exe (see rust\HANDOFF.md)" } }

$dir = "$env:USERPROFILE\.claude\statusbar\sessions.d"
New-Item -ItemType Directory -Force $dir | Out-Null
$others = Get-ChildItem $dir -File | Where-Object Name -ne "phase5-idle"
if ($others) { Write-Host "Other session files (dead ones are removed by the widget): $($others.Name -join ', ')" }

# Each build alone in its own folder, so compare.ps1 copies only the exe.
$stage = Join-Path ([IO.Path]::GetTempPath()) "csb-idle-$PID"
foreach ($pair in @(@("cs", $CsExe), @("rust", $RustExe))) {
    New-Item -ItemType Directory -Force "$stage\$($pair[0])" | Out-Null
    Copy-Item $pair[1] "$stage\$($pair[0])\ClaudeStatusBar.exe"
}

$session = "$dir\phase5-idle"
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$entry = @{ state = "idle"; label = ""; project = "idle-test"; sessionId = "phase5-idle"; transcript = ""; startedAt = 0; ts = $now; pid = 0 }
[IO.File]::WriteAllText($session, ($entry | ConvertTo-Json -Compress))
try {
    & "$PSScriptRoot\compare.ps1" -Builds @{ cs = "$stage\cs"; rust = "$stage\rust" } -Scenario idle -Runs 3 `
        -Out "$PSScriptRoot\..\results\phase5.jsonl" -Restore (Resolve-Path $Restore)
}
finally {
    Remove-Item $session -ErrorAction SilentlyContinue
    Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host "Done. The 6 idle runs are at the end of rust\results\phase5.jsonl."
