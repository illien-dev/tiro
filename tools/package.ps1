# Builds Tiro for Windows and packs it: target\package\Tiro (the files), Tiro-<version>.zip and,
# with Inno Setup 6 installed, Tiro-<version>-setup.exe.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    & cargo build --release -p tiro -p tiro-engine
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    if (-not (Test-Path (Join-Path $repo 'runtime\transcribe\transcribe.dll'))) {
        & (Join-Path $PSScriptRoot 'fetch-runtimes.ps1')
    }
    $version = (Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $out = Join-Path $repo 'target\package'
    $dir = Join-Path $out 'Tiro'
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item (Join-Path $repo 'target\release\tiro.exe') (Join-Path $dir 'Tiro.exe')
    Copy-Item (Join-Path $repo 'target\release\tiro-engine.exe') $dir
    Copy-Item (Join-Path $repo 'crates\tiro\assets\tiro.ico') $dir
    Copy-Item (Join-Path $repo 'runtime') (Join-Path $dir 'runtime') -Recurse
    Copy-Item (Join-Path $repo 'LICENSE'), (Join-Path $repo 'NOTICE.md') $dir
    $zip = Join-Path $out "Tiro-$version.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    # Windows' own tar (bsdtar) writes the zip: Compress-Archive refuses the runtimes' pre-1980 dates.
    & (Join-Path $env:SystemRoot 'System32\tar.exe') -a -cf $zip -C $out Tiro
    if ($LASTEXITCODE -ne 0) { throw 'zip failed' }
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($iscc) {
        $env:TIRO_VERSION = $version
        & $iscc /Q (Join-Path $PSScriptRoot 'tiro.iss')
        if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
        Write-Host "installer: $out\Tiro-$version-setup.exe"
    } else {
        Write-Host 'Inno Setup 6 not found: only the zip was made (winget install JRSoftware.InnoSetup).'
    }
    Write-Host "zip: $zip"
}
finally { Pop-Location }
