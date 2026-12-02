# One dictation of 16 s while another program keeps every CPU busy (or none does), for each
# way of running the worker: how long the live model took and when the final text came.
# usage: busy.ps1 [-Wav <wav>] [-Extra "<worker args>"] [-Polish]
param([string]$Wav = "audio\es-0-0.wav", [string]$Extra = "", [switch]$Polish)
$bench = $PSScriptRoot
$root = Split-Path (Split-Path $bench)
$rows = @(
    @{ hog = 0;  flag = "";               threads = 0 },
    @{ hog = 0;  flag = "";               threads = 4 },
    @{ hog = 0;  flag = "";               threads = 2 },
    @{ hog = 0;  flag = "";               threads = 1 },
    @{ hog = 32; flag = "";               threads = 0 },
    @{ hog = 32; flag = "";               threads = 4 },
    @{ hog = 32; flag = "";               threads = 2 },
    @{ hog = 32; flag = "";               threads = 1 },
    @{ hog = 32; flag = "--above-normal"; threads = 0 },
    @{ hog = 32; flag = "--above-normal"; threads = 4 },
    @{ hog = 32; flag = "--above-normal"; threads = 2 },
    @{ hog = 32; flag = "--high";         threads = 0 }
)
foreach ($r in $rows) {
    $hog = $null
    if ($r.hog -gt 0) {
        $hog = Start-Process python -ArgumentList "-I", "$bench\hog.py", "$($r.hog)", "600" -WindowStyle Hidden -PassThru
        Start-Sleep -Seconds 2
    }
    $a = $Extra
    if ($r.threads -gt 0) { $a = "$a --threads $($r.threads)" }
    $argv = @("-I", "$bench\e2e.py", "$root\target\debug\tiro-engine.exe", "$bench\home", "$root\runtime", "$bench\$Wav", "--dictations", "1", "--args", $a.Trim())
    if (-not $Polish) { $argv += "--no-polish" }
    if ($r.flag) { $argv += $r.flag }
    $out = python @argv
    $line = ($out | Where-Object { $_ -match "^dictation" }) -replace "dictation 1 \(cold\), ", ""
    $feed = (Select-String -Path "$bench\home\e2e.log" -Pattern "DBG .*stop taken; (.*)" | ForEach-Object { $_.Matches[0].Groups[1].Value }) -join " | "
    "hog={0,-2} {1,-14} threads={2} :: {3} :: {4}" -f $r.hog, $r.flag, $r.threads, $line, $feed
    if ($hog) {
        Get-CimInstance Win32_Process -Filter "ParentProcessId=$($hog.Id)" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Stop-Process -Id $hog.Id -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
    }
}
