# Windows installer signing

CORE uses two separate verification mechanisms. Authenticode identifies the Windows publisher. The Tauri updater validates the downloaded installer against the key embedded in CORE. Keep their keys separate.

## Release configuration

This signing path requires an issuer-approved, password-protected PFX with a code-signing private key and a chain trusted by Windows. If your provider requires a hardware token or a hosted signing service, use its signing integration. Do not export a protected key or use a test certificate for distribution.

Configure GitHub Actions repository secrets under Settings → Secrets and variables → Actions. Never commit certificate material or include it in a workflow log.

| Setting | Type | Value |
|---|---|---|
| `WINDOWS_CERTIFICATE_BASE64` | Secret | Base64 of the complete PFX file |
| `WINDOWS_CERTIFICATE_PASSWORD` | Secret | Password for the PFX |
| `REQUIRE_AUTHENTICODE` | Variable | Set to `true` to block unsigned releases if the secrets are missing |

If either secret is configured, missing credentials, import errors, invalid signatures and missing timestamps fail the build. If neither secret is set and signing is not required, the release workflow warns and retains the existing updater-only signing behavior.

The build imports the certificate on the Windows runner, sets Tauri's signing thumbprint and SHA-256 RFC 3161 timestamp options, then checks the app executable, MSI and NSIS installer before upload. Tauri generates the updater signature after Authenticode signing. Do not modify the EXE afterward.

## Rehearse signing without a publisher certificate

In Actions → Tests → Run workflow, enable “Exercise Windows signing with a disposable test certificate”. The Windows job generates a temporary updater key and trusts a one-day test certificate only on that hosted runner. It checks both installer signatures, the executable from each installer and the presence of the updater signature. It does not publish these files. Never install the test certificate on a user machine.

## Verify a release

Download both installers to a clean Windows machine without any test root certificates. Run the following in the download directory and confirm the expected publisher, valid status and timestamp on each file.

```powershell
Get-ChildItem -File -Path *.msi, *-setup.exe |
    Get-AuthenticodeSignature |
    Select-Object Path, Status, @{Name='Publisher';Expression={$_.SignerCertificate.Subject}},
        @{Name='Timestamp';Expression={$_.TimeStamperCertificate.Subject}}
```

A disposable CI certificate can test the packaging path but cannot establish public trust. A valid signature also does not guarantee any specific SmartScreen reputation.
