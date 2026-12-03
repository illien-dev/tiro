# Signs Windows files with Azure Artifact Signing (formerly Trusted Signing), so that Windows
# SmartScreen and antivirus programs such as Kaspersky see a verified publisher instead of a
# program nobody signed.
# Called by tools\package.ps1 for Tiro.exe and tiro-engine.exe, and by Inno Setup (SignTool
# in tools\tiro.iss) for the installer and its uninstaller.
# Reads WINDOWS_SIGN_ENDPOINT, WINDOWS_SIGN_ACCOUNT and WINDOWS_SIGN_PROFILE, and signs in as the
# app registration in AZURE_TENANT_ID, AZURE_CLIENT_ID and AZURE_CLIENT_SECRET.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Files)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$tools = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\sign-tools'
New-Item -ItemType Directory -Force $tools | Out-Null

# Pinned: a newer signing library may need a newer .NET than the one installed below.
$nuget = (Get-Command nuget -ErrorAction SilentlyContinue).Source
if (-not $nuget) {
    $nuget = Join-Path $tools 'nuget.exe'
    if (-not (Test-Path $nuget)) { Invoke-WebRequest 'https://dist.nuget.org/win-x86-commandline/latest/nuget.exe' -OutFile $nuget }
}
function Find-Tool([string]$Package, [string]$Version, [string]$Name) {
    $dir = Join-Path $tools "$Package.$Version"
    if (-not (Test-Path $dir)) {
        & $nuget install $Package -Version $Version -OutputDirectory $tools -NonInteractive | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "nuget install $Package $Version failed" }
    }
    $found = Get-ChildItem $dir -Recurse -Filter $Name | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
    if (-not $found) { throw "$Name not found in $Package $Version" }
    $found.FullName
}
$signtool = Find-Tool 'Microsoft.Windows.SDK.BuildTools' '10.0.28000.3231' 'signtool.exe'
$dlib = Find-Tool 'Microsoft.ArtifactSigning.Client' '1.0.151' 'Azure.CodeSigning.Dlib.dll'

# The signing library runs on .NET 10 (its runtimeconfig.json); without it SignTool stops with
# exit code 3 and no message. It is installed next to the tools when the machine lacks it.
$runtimes = if (Get-Command dotnet -ErrorAction SilentlyContinue) { & dotnet --list-runtimes } else { @() }
if (-not ($runtimes -match '^Microsoft\.NETCore\.App 10\.')) {
    $dotnet = Join-Path $tools 'dotnet'
    if (-not (Test-Path (Join-Path $dotnet 'dotnet.exe'))) {
        $install = Join-Path $tools 'dotnet-install.ps1'
        Invoke-WebRequest 'https://dot.net/v1/dotnet-install.ps1' -OutFile $install
        & $install -Runtime dotnet -Channel 10.0 -InstallDir $dotnet -NoPath | Out-Null
    }
    $env:DOTNET_ROOT = $dotnet
    $env:DOTNET_ROOT_X64 = $dotnet
}

$metadata = Join-Path $tools 'metadata.json'
@{
    Endpoint = $env:WINDOWS_SIGN_ENDPOINT
    CodeSigningAccountName = $env:WINDOWS_SIGN_ACCOUNT
    CertificateProfileName = $env:WINDOWS_SIGN_PROFILE
    ExcludeCredentials = @('ManagedIdentityCredential', 'WorkloadIdentityCredential', 'SharedTokenCacheCredential', 'VisualStudioCredential', 'VisualStudioCodeCredential', 'AzureCliCredential', 'AzurePowerShellCredential', 'AzureDeveloperCliCredential', 'InteractiveBrowserCredential')
} | ConvertTo-Json | Set-Content -Encoding ascii $metadata
& $signtool sign /fd SHA256 /tr 'http://timestamp.acs.microsoft.com' /td SHA256 /dlib $dlib /dmdf $metadata $Files
if ($LASTEXITCODE -ne 0) { throw 'signtool sign failed' }
