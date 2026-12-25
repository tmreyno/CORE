# Tauri signs the application and both installers before creating the updater signature.
$ErrorActionPreference = 'Stop'
$work = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null
$pfx = Join-Path $work 'signing.pfx'
$config = Join-Path $work 'signing.json'
$imported = @()
try {
    if (!$env:WINDOWS_CERTIFICATE_BASE64 -or !$env:WINDOWS_CERTIFICATE_PASSWORD) {
        throw 'Both WINDOWS_CERTIFICATE_BASE64 and WINDOWS_CERTIFICATE_PASSWORD are required for Authenticode.'
    }
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE_BASE64))
    $password = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
    Remove-Item Env:WINDOWS_CERTIFICATE_BASE64, Env:WINDOWS_CERTIFICATE_PASSWORD
    $imported = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation Cert:\CurrentUser\My -Password $password)
    Remove-Item $pfx
    $signers = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
        $_.HasPrivateKey -and $_.NotBefore -le (Get-Date) -and $_.NotAfter -gt (Get-Date) -and
        $_.Thumbprint -in $imported.Thumbprint
    })
    if ($signers.Count -ne 1) { throw 'Expected one current code-signing certificate with a private key.' }
    $thumbprint = $signers[0].Thumbprint
    @{ bundle = @{ windows = @{
        certificateThumbprint = $thumbprint
        digestAlgorithm = 'sha256'
        timestampUrl = 'http://timestamp.digicert.com'
        tsp = $true
    }}} | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8NoBOM $config

    npm run tauri -- build --config $config
    if ($LASTEXITCODE -ne 0) { throw 'Windows packaging failed.' }
    $files = @('target/release/core-ffx.exe', 'target/release/bundle/msi/*.msi', 'target/release/bundle/nsis/*-setup.exe')
    foreach ($pattern in $files) {
        $items = @(Get-Item $pattern)
        if (!$items.Count) { throw "No build output for $pattern" }
        foreach ($item in $items) {
            $signature = Get-AuthenticodeSignature -LiteralPath $item.FullName
            if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $thumbprint -or !$signature.TimeStamperCertificate) {
                throw "Invalid signer, trust or timestamp on $($item.Name): $($signature.StatusMessage)"
            }
            Write-Host "Verified Authenticode and timestamp on $($item.Name) from $($signature.SignerCertificate.Subject)"
        }
    }
} finally {
    foreach ($cert in $imported) {
        if ($cert.HasPrivateKey) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
    }
    Remove-Item $work -Recurse -Force
}
