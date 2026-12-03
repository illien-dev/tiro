# Signs Windows files with Azure Artifact Signing (formerly Trusted Signing), so that Windows
# SmartScreen and antivirus programs such as Kaspersky know who published Tiro and stop asking
# the owner, each time the engine opens the microphone, whether to allow it.
# Called by tools\package.ps1 for Tiro.exe and tiro-engine.exe, and by Inno Setup (SignTool
# in tools\tiro.iss) for the installer and its uninstaller.
# Reads WINDOWS_SIGN_ENDPOINT, WINDOWS_SIGN_ACCOUNT and WINDOWS_SIGN_PROFILE, and signs in as the
# app registration in AZURE_TENANT_ID, AZURE_CLIENT_ID and AZURE_CLIENT_SECRET.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Files)
$ErrorActionPreference = 'Stop'
$tools = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\sign-tools'
New-Item -ItemType Directory -Force $tools | Out-Null
function Find-Tool([string]$Package, [string]$Name) {
    $found = Get-ChildItem $tools -Recurse -Filter $Name -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
    if (-not $found) {
        & nuget install $Package -x -OutputDirectory $tools -NonInteractive | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "nuget install $Package failed" }
        $found = Get-ChildItem $tools -Recurse -Filter $Name | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
    }
    if (-not $found) { throw "$Name not found in $Package" }
    $found.FullName
}
$signtool = Find-Tool 'Microsoft.Windows.SDK.BuildTools' 'signtool.exe'
$dlib = Find-Tool 'Microsoft.ArtifactSigning.Client' 'Azure.CodeSigning.Dlib.dll'
$metadata = Join-Path $tools 'metadata.json'
@{
    Endpoint = $env:WINDOWS_SIGN_ENDPOINT
    CodeSigningAccountName = $env:WINDOWS_SIGN_ACCOUNT
    CertificateProfileName = $env:WINDOWS_SIGN_PROFILE
    ExcludeCredentials = @('ManagedIdentityCredential', 'WorkloadIdentityCredential', 'SharedTokenCacheCredential', 'VisualStudioCredential', 'VisualStudioCodeCredential', 'AzureCliCredential', 'AzurePowerShellCredential', 'AzureDeveloperCliCredential', 'InteractiveBrowserCredential')
} | ConvertTo-Json | Set-Content -Encoding ascii $metadata
& $signtool sign /fd SHA256 /tr 'http://timestamp.acs.microsoft.com' /td SHA256 /dlib $dlib /dmdf $metadata $Files
if ($LASTEXITCODE -ne 0) { throw 'signtool sign failed' }
