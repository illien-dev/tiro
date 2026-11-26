# Builds Tiro and puts it in a fixed folder with a "Tiro (dev)" Start menu shortcut, so the
# same entry opens the latest build after every change. Stops only Tiro's own processes.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Programs\Tiro-dev'

# Stop the running copy: Tiro, its engine and the llama-server under its folder, nothing else.
Get-Process -Name Tiro, tiro-engine, llama-server -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($dest, [StringComparison]::OrdinalIgnoreCase) } |
    Stop-Process -Force
Start-Sleep -Milliseconds 500

Push-Location $repo
try {
    & cargo build --release -p tiro -p tiro-engine
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    if (-not (Test-Path (Join-Path $repo 'runtime\transcribe\transcribe.dll'))) { & (Join-Path $PSScriptRoot 'fetch-runtimes.ps1') }
}
finally { Pop-Location }

New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item (Join-Path $repo 'target\release\tiro.exe') (Join-Path $dest 'Tiro.exe') -Force
Copy-Item (Join-Path $repo 'target\release\tiro-engine.exe') $dest -Force
Copy-Item (Join-Path $repo 'crates\tiro\assets\tiro.ico') $dest -Force
if (-not (Test-Path (Join-Path $dest 'runtime'))) { Copy-Item (Join-Path $repo 'runtime') (Join-Path $dest 'runtime') -Recurse }

$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Tiro (dev).lnk'
if (-not (Test-Path $lnk)) {
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
    $s.TargetPath = Join-Path $dest 'Tiro.exe'
    $s.WorkingDirectory = $dest
    $s.IconLocation = Join-Path $dest 'tiro.ico'
    $s.Save()
}
Start-Process (Join-Path $dest 'Tiro.exe')
Write-Host "Tiro (dev): $dest\Tiro.exe"
