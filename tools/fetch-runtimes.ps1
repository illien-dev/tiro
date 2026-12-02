# Fetches the pinned speech and polish runtimes into runtime\ (transcribe\ and llama\), next
# to which tiro-engine.exe expects them. Re-running reuses the downloads in target\runtime-cache,
# and does nothing when runtime\ already holds these pins (runtime\pins says which it holds).
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $repo 'target\runtime-cache'
$out = Join-Path $repo 'runtime'
New-Item -ItemType Directory -Force $cache | Out-Null

function Get-Pinned($url, $sha256) {
    $file = Join-Path $cache (Split-Path -Leaf $url)
    $ok = (Test-Path $file) -and ((Get-FileHash -Algorithm SHA256 $file).Hash -eq $sha256.ToUpper())
    if (-not $ok) {
        Write-Host "downloading $url"
        & curl.exe -L --fail --silent --show-error -o $file $url
        if ($LASTEXITCODE -ne 0) { throw "the download of $url failed" }
        $got = (Get-FileHash -Algorithm SHA256 $file).Hash
        if ($got -ne $sha256.ToUpper()) { Remove-Item -Force $file; throw "SHA-256 mismatch for $url" }
    }
    $file
}

$tSha = '1a6e671b2cbf12020772583b14aad0ee0b23b8264cd5fec376fee1112eb028ae'
$lSha = '393b013180eaaf0c0ca731cad62a6338c7d671e759eeb3e8b6acdd8705d42d3c'
$pins = Join-Path $out 'pins'
if ((Test-Path $pins) -and ((Get-Content $pins -Raw).Trim() -eq "$tSha $lSha")) {
    Write-Host "runtimes in $out, as pinned"
    return
}
$tTar = Get-Pinned 'https://github.com/handy-computer/transcribe.cpp/releases/download/v0.5.2/transcribe-native-0.5.2-windows-x86_64-cpu-vulkan.tar.gz' $tSha
$lZip = Get-Pinned 'https://github.com/ggml-org/llama.cpp/releases/download/b12904/llama-b12904-bin-win-vulkan-x64.zip' $lSha

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
$t = Join-Path $out 'transcribe'; $l = Join-Path $out 'llama'
New-Item -ItemType Directory -Force $t, $l | Out-Null

# transcribe.cpp: the library and its ggml with the CPU and Vulkan backends, and the licences.
$u = Join-Path $cache 'transcribe'
if (Test-Path $u) { Remove-Item -Recurse -Force $u }
New-Item -ItemType Directory -Force $u | Out-Null
# Windows' own tar (bsdtar): a GNU tar earlier on PATH reads "C:" as a remote host.
& (Join-Path $env:SystemRoot 'System32\tar.exe') -xzf $tTar -C $u
if ($LASTEXITCODE -ne 0) { throw 'the transcribe archive could not be unpacked' }
$src = (Get-ChildItem $u -Recurse -Filter transcribe.dll | Select-Object -First 1).Directory.FullName
Copy-Item (Join-Path $src 'transcribe.dll') $t
Get-ChildItem $src -Filter 'ggml*.dll' | Copy-Item -Destination $t
Copy-Item (Join-Path $src 'licenses') (Join-Path $t 'licenses') -Recurse

# llama.cpp: llama-server.exe and what it imports, CPU and Vulkan backends, the licences.
$u = Join-Path $cache 'llama'
if (Test-Path $u) { Remove-Item -Recurse -Force $u }
Expand-Archive -Path $lZip -DestinationPath $u
$src = (Get-ChildItem $u -Recurse -Filter llama-server.exe | Select-Object -First 1).Directory.FullName
foreach ($n in @('llama-server.exe', 'llama-server-impl.dll', 'llama.dll', 'llama-common.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll', 'libomp.dll', 'LICENSE-LLVM-OpenMP')) {
    Copy-Item (Join-Path $src $n) $l
}
Get-ChildItem $src -Filter 'ggml-cpu-*.dll' | Copy-Item -Destination $l
Copy-Item (Join-Path $PSScriptRoot 'licenses\llama.cpp-LICENSE') (Join-Path $l 'LICENSE')
Set-Content -Path $pins -Value "$tSha $lSha" -Encoding ascii
Write-Host "runtimes in $out"
