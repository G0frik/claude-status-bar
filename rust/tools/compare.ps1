<#
.SYNOPSIS
  Measures two or more ClaudeStatusBar.exe builds, one at a time, alternating between them.

.DESCRIPTION
  Copies each build's folder to its own temp folder, starts it, checks that the running process is
  that copy, waits -WarmUp seconds, then samples for -Seconds. CPU is a percentage of ONE core
  (tools/measure.ps1 divides by all cores), from the process's cycle counter: processor time is
  charged per 15.6 ms clock tick, so it misses most of a short burst that a timer starts. It is
  still reported, as tickCpuPct. Cycles become time through a rate measured at the start.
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
Add-Type -Name Gui -Namespace Compare -MemberDefinition @'
[DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr hProcess, uint flags);
[DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryProcessCycleTime(IntPtr h, out ulong cycles);
[DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr h, out ulong cycles);
[DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
public static ulong Cycles(IntPtr process) {
    ulong c; if (!QueryProcessCycleTime(process, out c)) throw new System.ComponentModel.Win32Exception(); return c;
}
// Cycles per second of a busy thread; the best of several tries is the least interrupted one.
public static double Rate() {
    double best = 0;
    for (int i = 0; i < 10; i++) {
        ulong a, b; var t = System.Diagnostics.Stopwatch.StartNew();
        QueryThreadCycleTime(GetCurrentThread(), out a);
        while (t.ElapsedMilliseconds < 100) { }
        QueryThreadCycleTime(GetCurrentThread(), out b);
        best = Math.Max(best, (b - a) / t.Elapsed.TotalSeconds);
    }
    return best;
}
'@

$rate = [Compare.Gui]::Rate()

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
            $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalSeconds; $cycles = [Compare.Gui]::Cycles($p.Handle)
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
            $cycles = [Compare.Gui]::Cycles($p.Handle) - $cycles
            $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalSeconds - $cpu
            $result = [ordered]@{
                scenario = $Scenario; build = $name; run = $run; seconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
                cpuPctOneCore = [math]::Round($cycles / $rate / $clock.Elapsed.TotalSeconds * 100, 3)
                tickCpuPct = [math]::Round($cpu / $clock.Elapsed.TotalSeconds * 100, 3); ghz = [math]::Round($rate / 1e9, 3)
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
