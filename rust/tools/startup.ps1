<#
.SYNOPSIS
  Startup time: from Start-Process until the process has a visible "Claude Status Bar" window.
  Each build is copied to its own temp folder; runs alternate between builds. Stops any running
  widget first and starts -Restore at the end. Appends one JSON line per run to -Out.

.EXAMPLE
  .\startup.ps1 -Builds @{ cs = 'C:\tmp\cs'; rust = 'C:\tmp\rust' } -Out startup.jsonl -Runs 5
#>
param(
    [Parameter(Mandatory)][System.Collections.IDictionary]$Builds,
    [Parameter(Mandatory)][string]$Out,
    [int]$Runs = 5,
    [string]$Restore = ""
)
$ErrorActionPreference = "Stop"
Add-Type -Name Win -Namespace Startup -MemberDefinition @'
delegate bool EnumProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
public static bool Shown(uint pid) {
    bool found = false;
    EnumWindows((h, l) => {
        uint p; GetWindowThreadProcessId(h, out p);
        if (p != pid || !IsWindowVisible(h)) return true;
        var s = new System.Text.StringBuilder(64); GetWindowText(h, s, 64);
        if (s.ToString() == "Claude Status Bar") { found = true; return false; }
        return true;
    }, IntPtr.Zero);
    return found;
}
'@

function Stop-Widget {
    Get-Process ClaudeStatusBar -ErrorAction SilentlyContinue | Stop-Process -Force
    while (Get-Process ClaudeStatusBar -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 100 }
}

$root = Join-Path ([IO.Path]::GetTempPath()) "csb-startup-$PID"
$names = @($Builds.Keys | Sort-Object)
foreach ($name in $names) { Copy-Item $Builds[$name] (Join-Path $root $name) -Recurse -Force -Container }
try {
    for ($run = 1; $run -le $Runs; $run++) {
        foreach ($name in $names) {
            Stop-Widget; Start-Sleep 2
            $exe = Join-Path $root "$name\ClaudeStatusBar.exe"
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $p = Start-Process $exe -PassThru
            while (-not [Startup.Win]::Shown([uint32]$p.Id)) {
                if ($clock.Elapsed.TotalSeconds -gt 20) { throw "$name showed no window in 20 s" }
                Start-Sleep -Milliseconds 5
            }
            $ms = [math]::Round($clock.Elapsed.TotalMilliseconds)
            $line = [ordered]@{ build = $name; run = $run; ms = $ms } | ConvertTo-Json -Compress
            [IO.File]::AppendAllText($Out, "$line`n"); $line
            Start-Sleep 3
        }
    }
}
finally {
    Stop-Widget
    if ($Restore) { Start-Process $Restore }
    Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
}
