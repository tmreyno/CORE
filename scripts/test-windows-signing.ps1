$ErrorActionPreference = 'Stop'
if (!$IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_EVENT_NAME -ne 'workflow_dispatch') {
    throw 'This test temporarily trusts a certificate. Run only via manual dispatch on a disposable GitHub-hosted Windows runner.'
}
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=CORE CI TEST ONLY' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$env:WINDOWS_CERTIFICATE_PASSWORD = [guid]::NewGuid().ToString()
$env:WINDOWS_CERTIFICATE_BASE64 = [Convert]::ToBase64String($cert.Export('Pfx', $env:WINDOWS_CERTIFICATE_PASSWORD))
$public = Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP\test.cer"
Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey
$root = Import-Certificate -FilePath $public.FullName -CertStoreLocation Cert:\LocalMachine\Root
try {
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [guid]::NewGuid().ToString()
  npx tauri signer generate --ci -p $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -w "$env:RUNNER_TEMP\update.key" > $null
  if ($LASTEXITCODE -ne 0) { throw 'Updater fixture generation failed' }
  $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content "$env:RUNNER_TEMP\update.key" -Raw).Trim()
  $config = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
  $config.plugins.updater.pubkey = (Get-Content "$env:RUNNER_TEMP\update.key.pub" -Raw).Trim()
  $config | ConvertTo-Json -Depth 30 | Set-Content src-tauri/tauri.conf.json -Encoding utf8NoBOM
  ./scripts/build-windows-signed.ps1
  if (!(Test-Path target/release/bundle/nsis/*.exe.sig)) { throw 'Missing updater signature' }
} finally {
  Remove-Item "Cert:\LocalMachine\Root\$($root.Thumbprint)"
}
