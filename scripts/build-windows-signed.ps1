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
    function Assert-CoreSignature([System.IO.FileInfo]$File) {
        $signature = Get-AuthenticodeSignature -LiteralPath $File.FullName
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $thumbprint -or !$signature.TimeStamperCertificate) {
            throw "Invalid signer, trust or timestamp on $($File.FullName): $($signature.StatusMessage)"
        }
        Write-Host "Verified Authenticode and timestamp on $($File.FullName) from $($signature.SignerCertificate.Subject)"
    }

    # Tauri restores the unsigned Cargo executable after bundling. Inspect what ships.
    $msi = @(Get-Item target/release/bundle/msi/*.msi)
    $nsis = @(Get-Item target/release/bundle/nsis/*-setup.exe)
    if ($msi.Count -ne 1 -or $nsis.Count -ne 1) { throw 'Expected one MSI and one NSIS installer.' }
    Assert-CoreSignature $msi[0]
    Assert-CoreSignature $nsis[0]

    $msiDir = Join-Path $work 'MSI'
    $nsisDir = Join-Path $work 'NSIS'
    $process = Start-Process msiexec.exe -ArgumentList "/a `"$($msi[0].FullName)`" /qn TARGETDIR=`"$msiDir`"" -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "MSI extraction failed: $($process.ExitCode)" }
    $process = Start-Process $nsis[0].FullName -ArgumentList "/S /D=$nsisDir" -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "NSIS installation failed: $($process.ExitCode)" }
    foreach ($directory in @($msiDir, $nsisDir)) {
        $apps = @(Get-ChildItem $directory -Filter core-ffx.exe -File -Recurse)
        if ($apps.Count -ne 1) { throw "Expected one application in $directory" }
        Assert-CoreSignature $apps[0]
    }
} finally {
    foreach ($cert in $imported) {
        if ($cert.HasPrivateKey) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
    }
    Remove-Item $work -Recurse -Force
}
