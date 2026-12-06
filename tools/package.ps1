# Builds Tiro for Windows and packs it: target\package\Tiro (the files), Tiro-<version>.zip and,
# with Inno Setup 6 installed, Tiro-<version>-setup.exe: Tiro's own installer, Tiro.exe built
# again with the Inno Setup installer inside it (crates\tiro\src\installer.rs). With
# WINDOWS_SIGN_ACCOUNT set, Tiro.exe, tiro-engine.exe, both installers and the uninstaller are
# signed (tools\sign.ps1).
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
    & cargo build --release -p tiro --bin tiro
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    # The engine, with the standard library built for size with it: a sixth less of the file,
    # and the same speed (measured: the bands and a transcription). `-Z` is taken by the pinned
    # toolchain with RUSTC_BOOTSTRAP. Tiro itself is not built so: it draws slower with it.
    $engine = 'target\x86_64-pc-windows-msvc\release\tiro-engine.exe'
    $env:RUSTC_BOOTSTRAP = '1'
    try {
        & cargo build --release -p tiro-engine --bin tiro-engine --target x86_64-pc-windows-msvc -Z build-std=std,panic_abort -Z build-std-features=optimize_for_size
        if ($LASTEXITCODE -ne 0) { throw 'cargo build of the engine failed' }
    }
    finally { Remove-Item Env:RUSTC_BOOTSTRAP }
    & (Join-Path $PSScriptRoot 'fetch-runtimes.ps1')
    $version = (Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $out = Join-Path $repo 'target\package'
    $dir = Join-Path $out 'Tiro'
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item (Join-Path $repo 'target\release\tiro.exe') (Join-Path $dir 'Tiro.exe')
    Copy-Item (Join-Path $repo $engine) $dir
    Copy-Item (Join-Path $repo 'crates\tiro\assets\tiro.ico') $dir
    Copy-Item (Join-Path $repo 'runtime') (Join-Path $dir 'runtime') -Recurse
    Copy-Item (Join-Path $repo 'LICENSE'), (Join-Path $repo 'NOTICE.md') $dir
    $sign = Join-Path $PSScriptRoot 'sign.ps1'
    $signing = [bool]$env:WINDOWS_SIGN_ACCOUNT
    if ($signing) { & $sign (Join-Path $dir 'Tiro.exe') (Join-Path $dir 'tiro-engine.exe') }
    $zip = Join-Path $out "Tiro-$version.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    # Windows' own tar (bsdtar) writes the zip: Compress-Archive refuses the runtimes' pre-1980 dates.
    & (Join-Path $env:SystemRoot 'System32\tar.exe') -a -cf $zip -C $out Tiro
    if ($LASTEXITCODE -ne 0) { throw 'zip failed' }
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($iscc) {
        $env:TIRO_VERSION = $version
        # Inno Setup signs the installer and the uninstaller it writes through the "tiro" tool.
        $isccArgs = if ($signing) { @('/DSign', ('/Stiro=powershell -NoProfile -ExecutionPolicy Bypass -File $q' + $sign + '$q $f')) } else { @() }
        & $iscc /Q @isccArgs (Join-Path $PSScriptRoot 'tiro.iss')
        if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
        # Tiro's own installer: Tiro.exe with the Inno Setup one inside, and what it installs
        # measured for its windows.
        $files = Get-ChildItem $dir -Recurse -File
        $env:TIRO_SETUP_PAYLOAD = Join-Path $out "Tiro-$version-inno.exe"
        $env:TIRO_SETUP_FILES = "$($files.Count)"
        $env:TIRO_SETUP_BYTES = "$(($files | Measure-Object Length -Sum).Sum)"
        try {
            & cargo build --release -p tiro --bin tiro
            if ($LASTEXITCODE -ne 0) { throw 'cargo build of the installer failed' }
        }
        finally { Remove-Item Env:TIRO_SETUP_PAYLOAD, Env:TIRO_SETUP_FILES, Env:TIRO_SETUP_BYTES }
        $setup = Join-Path $out "Tiro-$version-setup.exe"
        Copy-Item (Join-Path $repo 'target\release\tiro.exe') $setup -Force
        # target\release\tiro.exe is Tiro again, not its installer.
        & cargo build --release -p tiro --bin tiro
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
        if ($signing) { & $sign $setup }
        Write-Host "installer: $setup"
    } else {
        Write-Host 'Inno Setup 6 not found: only the zip was made (winget install JRSoftware.InnoSetup).'
    }
    Write-Host "zip: $zip"
}
finally { Pop-Location }
