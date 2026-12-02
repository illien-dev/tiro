# Runs the worker end to end again and again until a dictation's final text is late, with
# the load sampled beside it. usage: watch.ps1 <runs> [worker args]
param([int]$Runs = 20, [string]$WorkerArgs = "--quality best")
$bench = $PSScriptRoot
$root = Split-Path (Split-Path $bench)
$sampler = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList "-NoProfile", "-File", "$bench\load.ps1", "-Out", "$bench\out\load.tsv", "-Seconds", "3000"
$t0 = Get-Date
try {
    foreach ($i in 1..$Runs) {
        $at = [int]((Get-Date) - $t0).TotalSeconds
        $lines = python -I "$bench\e2e.py" "$root\target\debug\tiro-engine.exe" "$bench\home" "$root\runtime" "$bench\audio\es-0-0.wav" --dictations 4 --no-polish --args $WorkerArgs
        $late = $lines | Where-Object { $_ -match "final text (\d+\.\d+) s" -and [double]$Matches[1] -gt 3 }
        "run $i at $at s: " + (($lines | Where-Object { $_ -match "^dictation" } | ForEach-Object { if ($_ -match "final text (\d+\.\d+) s") { $Matches[1] } }) -join " ")
        if ($late -or ($lines -match "timed out")) {
            Copy-Item "$bench\home\e2e.log" "$bench\out\stall.log" -Force
            "LATE in run $i (began at $at s)"
            break
        }
    }
} finally {
    Stop-Process -Id $sampler.Id -Force -ErrorAction SilentlyContinue
}
