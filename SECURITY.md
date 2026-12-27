# Security Policy

Liora is a private, account-free LAN file transfer app. It has no cloud
service, no telemetry, no background update checks, and no remote code
execution. Security reports are taken seriously.

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.1.x   | Yes (pre-release test builds) |

## Reporting a vulnerability

Please **do not** open a public issue for a security problem.

Use GitHub's private vulnerability reporting on the repository
(`https://github.com/learnerarchitecture-debug/Liora/security/advisories/new`)
or open a minimal issue asking for a private contact channel without details.

Include: affected version/platform, reproduction steps, impact, and any proof
of concept. We aim to acknowledge within 72 hours and provide a remediation
plan within 14 days. Please allow up to 90 days of coordinated disclosure
before publishing details.

## Security design summary

- **Transport**: direct device-to-device TLS 1.3 with mandatory hybrid key
  exchange (X25519MLKEM768), inside the local network only (`liora/1`).
- **Identity**: hybrid Ed25519 + ML-DSA-65 signatures.
- **Pairing**: SPAKE2 (RFC 9382) or one-time 8-character code / QR link;
  offers are single-use and expire after 30 seconds. A short confirmable phrase
  must match on both devices.
- **Capture shield**: pairing QR/code screens block screenshots and screen
  recording (`FLAG_SECURE` on Android, `WDA_EXCLUDEFROMCAPTURE` on Windows)
  while one-time pairing material is visible.
- **Network policy**: Android disallows cleartext traffic app-wide via
  `network_security_config.xml`; the desktop installer optionally adds an
  inbound Windows Firewall rule scoped to the installed executable.
- **Updates**: one *foreground* check to GitHub when the app opens (plus the
  explicit Settings → Updates action); no background or periodic checks. The
  only network destination is
  `https://api.github.com/repos/learnerarchitecture-debug/Liora/releases/latest`
  and its HTTPS asset redirects. Downloads are **fail-closed**: the release
  asset must publish a `sha256:` digest and the downloaded bytes must match it
  before anything is saved or launched. Installing always takes a user tap
  (Android installer / Windows installer).
- **Signing**: release APKs are signed with the project's Android release key
  (APK Signature Scheme v2+v3); Windows exe/installer Authenticode signing is
  done locally with `ci/sign-windows.ps1`. The current Windows certificate is
  **self-signed** (not publicly trusted, so SmartScreen warns on first run; a
  CA-issued certificate is still pending). Signing keys stay offline with the
  maintainer and are never stored in CI or the repository. Verify downloaded
  artifacts against `SHA256SUMS`, the release notes' certificate fingerprints,
  and the SBOM on each GitHub Release.
- **No secrets in the repo**: keystores, `key.properties`, PFX files and
  passwords are git-ignored and kept offline (`docs/RELEASING.md`). CI has no
  signing secrets and produces only unsigned Linux packages.

## Scope

Out of scope: attacks requiring a rooted/jailbroken device or admin/root on the
host, social engineering outside the pairing phrase check, and vulnerabilities
in third-party dependencies without a Liora-specific exploit path (still
welcome to report).

## Release verification

Each published release provides `SHA256SUMS` and a CycloneDX SBOM
(`liora-sbom.cdx.json`). Verify a download with `sha256sum -c SHA256SUMS`
(Linux) or `Get-FileHash` (Windows PowerShell).
