<#
.SYNOPSIS
  Measures two or more ClaudeStatusBar.exe builds, one at a time, alternating between them.

.DESCRIPTION
  Copies each build's folder to its own temp folder, starts it, checks that the running process is
  that copy, waits -WarmUp seconds, then samples for -Seconds. CPU is the process's total processor
  time over the whole span as a percentage of ONE core (tools/measure.ps1 divides by all cores).
  Memory, handles, GDI and USER objects are medians of samples taken every 2 s.
  Appends one JSON object per run to -Out.

  Only one widget can run, so this stops any running one first and starts the installed one
  (-Restore) again at the end.

.EXAMPLE
  .\compare.ps1 -Builds @{ cs = 'C:\tmp\cs'; rust = 'C:\tmp\rust' } -Scenario working -Out runs.jsonl
#>
param(
    [Parameter(Mandatory)][System.Collections.IDictionary]$Builds,
    [Parameter(Mandatory)][string]$Scenario,
    [Parameter(Mandatory)][string]$Out,
    [int]$Runs = 1,
    [int]$Seconds = 120,
    [int]$WarmUp = 15,
    [string]$Restore = ""
)

$ErrorActionPreference = "Stop"
Add-Type -Name Gui -Namespace Compare -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr hProcess, uint flags);'

function Stop-Widget {
    Get-Process ClaudeStatusBar -ErrorAction SilentlyContinue | Stop-Process -Force
    while (Get-Process ClaudeStatusBar -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 100 }
}

function Get-Median($values) {
    $sorted = @($values | Sort-Object); $n = $sorted.Count
    if ($n % 2) { $sorted[($n - 1) / 2] } else { ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2 }
}

# What the hooks say the sessions are doing, so a run can be checked against its scenario.
function Get-States {
    Get-ChildItem "$env:USERPROFILE\.claude\statusbar\sessions.d" -File -ErrorAction SilentlyContinue | ForEach-Object {
        try { (Get-Content $_.FullName -Raw | ConvertFrom-Json).state } catch { }
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) "csb-compare-$PID"
$names = @($Builds.Keys | Sort-Object)
foreach ($name in $names) { Copy-Item $Builds[$name] (Join-Path $root $name) -Recurse -Force -Container }

try {
    for ($run = 1; $run -le $Runs; $run++) {
        foreach ($name in $names) {
            Stop-Widget
            $exe = Join-Path $root "$name\ClaudeStatusBar.exe"
            $p = Start-Process $exe -PassThru
            Start-Sleep -Seconds $WarmUp
            $running = @(Get-Process ClaudeStatusBar -ErrorAction SilentlyContinue)
            if ($running.Count -ne 1 -or $running[0].Id -ne $p.Id -or $running[0].Path -ne $exe) {
                throw "expected only $exe to be running, found: $($running.Path -join ', ')"
            }
            $samples = @(); $states = @()
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalSeconds
            while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
                Start-Sleep -Seconds 2
                if ($p.HasExited) { throw "$name exited during the run" }
                $p.Refresh()
                $samples += [pscustomobject]@{
                    private = $p.PrivateMemorySize64 / 1MB; working = $p.WorkingSet64 / 1MB; handles = $p.HandleCount
                    gdi = [Compare.Gui]::GetGuiResources($p.Handle, 0); user = [Compare.Gui]::GetGuiResources($p.Handle, 1)
                }
                $states += Get-States
            }
            $cpu = $p.TotalProcessorTime.TotalSeconds - $cpu
            $result = [ordered]@{
                scenario = $Scenario; build = $name; run = $run; seconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
                cpuPctOneCore = [math]::Round($cpu / $clock.Elapsed.TotalSeconds * 100, 3)
                privateMB = [math]::Round((Get-Median $samples.private), 1); workingMB = [math]::Round((Get-Median $samples.working), 1)
                handles = Get-Median $samples.handles; gdi = Get-Median $samples.gdi; user = Get-Median $samples.user
                states = (($states | Group-Object | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join " ")
            }
            $line = $result | ConvertTo-Json -Compress
            [IO.File]::AppendAllText($Out, "$line`n")
            $line
        }
    }
}
finally {
    Stop-Widget
    if ($Restore) { Start-Process $Restore }
    Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
}
