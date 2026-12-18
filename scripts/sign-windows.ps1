# Windows code-signing hook, invoked by the Tauri bundler for every binary/installer:
#   signCommand = "powershell ... sign-windows.ps1 %1"   (tauri.release.conf.json)
#
# Signing is opt-in through environment variables (CI secrets). With none set, the file is
# left unsigned and the build succeeds (decision #11 in docs/SPEC.md).
#
#   Certificate in the Windows store (e.g. imported .pfx):
#     WINDOWS_CERT_THUMBPRINT   SHA-1 thumbprint
#     WINDOWS_TIMESTAMP_URL     optional, default http://timestamp.digicert.com
#   Azure Trusted Signing (requires `trusted-signing-cli` on PATH):
#     AZURE_TRUSTED_SIGNING_ENDPOINT, AZURE_TRUSTED_SIGNING_ACCOUNT,
#     AZURE_TRUSTED_SIGNING_PROFILE, plus AZURE_CLIENT_ID / AZURE_CLIENT_SECRET / AZURE_TENANT_ID
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'

if ($env:AZURE_TRUSTED_SIGNING_ACCOUNT) {
    Write-Host "Signing (Azure Trusted Signing): $File"
    & trusted-signing-cli -e $env:AZURE_TRUSTED_SIGNING_ENDPOINT -a $env:AZURE_TRUSTED_SIGNING_ACCOUNT `
        -c $env:AZURE_TRUSTED_SIGNING_PROFILE -d "Terracana World Builder" $File
    if ($LASTEXITCODE -ne 0) { throw "trusted-signing-cli failed ($LASTEXITCODE)" }
    exit 0
}

if ($env:WINDOWS_CERT_THUMBPRINT) {
    $ts = if ($env:WINDOWS_TIMESTAMP_URL) { $env:WINDOWS_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $signtool) { throw 'signtool.exe not found (install the Windows SDK)' }
    Write-Host "Signing (certificate $($env:WINDOWS_CERT_THUMBPRINT)): $File"
    & $signtool.FullName sign /sha1 $env:WINDOWS_CERT_THUMBPRINT /fd sha256 /tr $ts /td sha256 /d 'Terracana World Builder' $File
    if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
    exit 0
}

Write-Host "No signing credentials configured; leaving unsigned: $File"
exit 0
