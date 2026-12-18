# Medians and spread (min to max) per scenario and build of a compare.ps1 results file.
param([string]$In = "$PSScriptRoot\..\results\phase5.jsonl")
function Get-Median($values) {
    $sorted = @($values | Sort-Object); $n = $sorted.Count
    if ($n % 2) { $sorted[($n - 1) / 2] } else { ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2 }
}
Get-Content $In | ForEach-Object { $_ | ConvertFrom-Json } | Group-Object scenario, build | ForEach-Object {
    $r = $_.Group
    $row = [ordered]@{ scenario = $r[0].scenario; build = $r[0].build; runs = $r.Count }
    foreach ($k in "cpuPctOneCore", "privateMB", "workingMB", "handles", "gdi", "user") {
        $v = $r.$k; $m = $v | Measure-Object -Minimum -Maximum
        $row[$k] = "{0} ({1}-{2})" -f (Get-Median $v), $m.Minimum, $m.Maximum
    }
    [pscustomobject]$row
} | Format-Table -AutoSize | Out-String -Width 220
