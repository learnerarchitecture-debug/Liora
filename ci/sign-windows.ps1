# Authenticode-signs one or more Windows PE files (exe/installer) with SHA-256
# + RFC 3161 timestamping, then verifies each signature.
#
# Certificate sources (first match wins):
#   1. LIORA_WINDOWS_CERT_THUMBPRINT : SHA-1 thumbprint of a cert in the
#      current user's certificate store (CI: imported from a secret PFX first).
#   2. LIORA_WINDOWS_PFX_PATH + LIORA_WINDOWS_PFX_PASSWORD : a .pfx file.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File ci\sign-windows.ps1 -Files dist\Liora-Setup-0.1.0.exe
#
# Optional: SIGNTOOL_EXE overrides signtool discovery; TIMESTAMP_URL overrides
# the timestamp authority (default DigiCert).

param(
    [Parameter(Mandatory = $true)][string[]]$Files,
    [string]$TimestampUrl = $(if ($env:LIORA_TIMESTAMP_URL) { $env:LIORA_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' })
)

$ErrorActionPreference = 'Stop'

$thumbprint = $env:LIORA_WINDOWS_CERT_THUMBPRINT
$pfxPath = $env:LIORA_WINDOWS_PFX_PATH
$pfxPassword = $env:LIORA_WINDOWS_PFX_PASSWORD
if (-not $thumbprint -and -not $pfxPath) {
    Write-Error "No Windows signing certificate configured (set LIORA_WINDOWS_CERT_THUMBPRINT or LIORA_WINDOWS_PFX_PATH/LIORA_WINDOWS_PFX_PASSWORD). Refusing to sign."
    exit 2
}

function Find-SignTool {
    if ($env:SIGNTOOL_EXE -and (Test-Path $env:SIGNTOOL_EXE)) { return $env:SIGNTOOL_EXE }
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin") | Where-Object { Test-Path $_ }
    foreach ($kit in $kits) {
        $found = Get-ChildItem $kit -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

$signtool = Find-SignTool
if (-not $signtool) { Write-Error 'signtool.exe not found (install the Windows SDK or set SIGNTOOL_EXE).'; exit 2 }

foreach ($file in $Files) {
    if (-not (Test-Path $file)) { Write-Error "File not found: $file"; exit 1 }
    $resolved = (Resolve-Path $file).Path
    $signArgs = @('sign', '/fd', 'SHA256', '/tr', $TimestampUrl, '/td', 'SHA256')
    if ($thumbprint) {
        $signArgs += @('/sha1', $thumbprint)
    } else {
        $signArgs += @('/f', $pfxPath, '/p', $pfxPassword)
    }
    $signArgs += $resolved
    & $signtool @signArgs
    if ($LASTEXITCODE -ne 0) { Write-Error "Signing failed for $resolved (exit $LASTEXITCODE)"; exit 1 }
    & $signtool verify /pa /all $resolved
    if ($LASTEXITCODE -ne 0) {
        # A project/self-signed certificate cannot pass the public trust-chain
        # policy check. Accept it only when the file carries a timestamped,
        # cryptographically valid signature whose signer certificate is
        # genuinely self-signed (Subject == Issuer); everything else fails.
        $sig = Get-AuthenticodeSignature -FilePath $resolved
        $cert = $sig.SignerCertificate
        $selfSigned = ($null -ne $cert) -and ($cert.Subject -eq $cert.Issuer)
        $timestamped = ($null -ne $sig.TimeStamperCertificate)
        if ($selfSigned -and $timestamped -and $sig.Status -eq 'UnknownError') {
            Write-Warning "Signed with self-signed certificate (expected; SmartScreen warns until a CA certificate is used): $resolved"
        } else {
            Write-Error "Signature verification failed for $resolved (exit $LASTEXITCODE, status $($sig.Status))"
            exit 1
        }
    }
    Write-Host "Signed and verified: $resolved"
}
