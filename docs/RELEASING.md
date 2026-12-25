# Releasing Liora

This runbook is the maintainer's practical, offline-first release process. It
replaces the tag-triggered "draft release" workflow that assumed signing secrets
in GitHub Actions: **release signing keys never leave the maintainer's
machine**, so publishable Windows and Android artifacts are always built,
signed and verified locally. CI is used for tests, Flutter analysis and Linux
packaging only.

## 1. Prerequisites

- Rust stable toolchain (edition 2024; MSVC on Windows), Flutter stable, JDK 21,
  Android SDK/NDK, Inno Setup 6 (`ISCC.exe`), Windows SDK `signtool.exe`, Node 22.
- Local signing material (kept outside the repository, git-ignored, backed up
  offline, never committed or uploaded):

  | File / location | Purpose |
  |---|---|
  | `E:\backup\signin\liora-release.jks` | Android release keystore (`liora-release`, RSA 3072, 30 yr) |
  | `E:\backup\signin\liora-windows-signing.pfx` | Windows Authenticode certificate + key (self-signed until a CA certificate is purchased) |
  | `E:\backup\signin\credentials.txt` | Keystore/certificate passwords (single source of truth) |
  | `android/android/key.properties` | Local, git-ignored Gradle signing config pointing at the keystore |

- Expected signing identities for v0.1.x:

  | Artifact | Signer |
  |---|---|
  | Android APK | `CN=Liora, O=Ayush Gupta, C=US`, SHA-256 `C4:FE:F4:DC:D2:15:06:65:60:B8:63:C3:A4:56:84:19:67:27:C8:4A:A3:B9:76:D1:5B:1B:4D:D6:86:15:94:70` |
  | Windows exe/installer | `CN=Liora (Ayush Gupta)`, thumbprint `600969C52D73F014A2682541006FECD5A7C1B2E6`, expires 2031-12-24 (self-signed: SmartScreen warns; this is disclosed in the release notes) |

## 2. Version bump and changelog

Update all of these together, then commit to `main`:

1. `android/pubspec.yaml` — `version: X.Y.Z+N` (`N` is the Android `versionCode`,
   must strictly increase for in-place updates).
2. `desktop/Cargo.toml` and the `liora-desktop` entry in `desktop/Cargo.lock`.
3. `desktop/installer/liora-setup.iss` — default `MyAppVersion`.
4. `CHANGELOG.md` — add a `## [X.Y.Z] - YYYY-MM-DD` section. This is the source
   of the in-app release notes (`ci/release-notes.mjs` extracts it).

Do not add a `version` file or release metadata to CI; the GitHub Release body
is the update metadata the apps read.

## 3. Tests

Run locally before building artifacts:

```powershell
cd core;  cargo test --workspace; cd ..
cd desktop; cargo test --release --locked -p liora-desktop; cd ..
cd android; flutter analyze --no-fatal-infos --no-fatal-warnings; flutter test; cd ..
```

## 4. Build and sign locally

### Android APK (release-signed)

Environment: `JAVA_HOME`, `ANDROID_HOME`, `GRADLE_USER_HOME`, `PUB_CACHE`, with
Flutter and JDK `bin` first on `PATH`. `android/android/key.properties` points
Gradle at the local keystore. Then:

```powershell
cd android
flutter build apk --release --no-pub
cd ..
```

Verify the signer, schemes and version before publishing:

```powershell
$apksigner = "$env:ANDROID_HOME\build-tools\37.0.0\apksigner.bat"
& $apksigner verify --verbose --print-certs android\build\app\outputs\flutter-apk\app-release.apk
& "$env:ANDROID_HOME\build-tools\37.0.0\aapt2.exe" dump badging android\build\app\outputs\flutter-apk\app-release.apk |
  Select-String "package:"
```

Expected: `Verified using v2 scheme (APK Signature Scheme v2): true`,
`Verified using v3 scheme (APK Signature Scheme v3): true`, signer `CN=Liora`,
and the version name/code from `pubspec.yaml`.

### Windows desktop exe + installer (Authenticode-signed, self-signed)

```powershell
cd desktop
cargo build --release --offline -p liora-desktop
cd ..
& 'C:\Users\techn\AppData\Local\Programs\Inno Setup 6\ISCC.exe' /DMyAppVersion=X.Y.Z desktop\installer\liora-setup.iss
pwsh -NoProfile -File ci\sign-windows.ps1 -Files desktop\target\release\liora-desktop.exe
pwsh -NoProfile -File ci\sign-windows.ps1 -Files dist\Liora-Setup-X.Y.Z.exe
Get-AuthenticodeSignature desktop\target\release\liora-desktop.exe, dist\Liora-Setup-X.Y.Z.exe | Format-List
```

`Get-AuthenticodeSignature` reports `Status: UnknownError` for a self-signed
certificate; confirm `SignerCertificate.Subject` is `CN=Liora (Ayush Gupta)` and
the thumbprint matches. `signtool verify /pa /all` returning a trust-chain error
is expected until a CA-issued certificate is bought.

### Linux packages (CI)

Push the tag (`git push origin vX.Y.Z`). The tag workflow
`.github/workflows/release.yml` now only runs the Linux packaging job
(`ci` + Linux desktop tests + `build-linux-packages.sh`) and uploads the
`.AppImage`, `.deb` and `.rpm` as workflow artifacts. Download them with
`gh run download <run-id> -n liora-linux-x86_64 -D <dir>` and attach them to
the GitHub Release after publishing. CI never signs Windows/Android artifacts.

## 5. Stage assets and publish the GitHub Release

```powershell
$v = 'X.Y.Z'
$stage = "dist\v$v"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item android\build\app\outputs\flutter-apk\app-release.apk "$stage\Liora-$v-universal.apk"
Copy-Item dist\Liora-Setup-$v.exe "$stage\Liora-Setup-$v.exe"
# Optional: copy Linux CI artifacts (Liora-$v-x86_64.AppImage, liora_${v}_amd64.deb, liora-$v-1.x86_64.rpm)
node ci\generate-sbom.mjs "$stage\liora-sbom.cdx.json" $v
node ci\checksums.mjs $stage
node ci\release-notes.mjs $v "$stage\release-notes.md"
```

Review the hashes, then publish (never leave a draft as the only release; the
updater reads `/releases/latest`, which ignores drafts and pre-releases):

```powershell
gh release create "v$v" `
  "$stage\Liora-$v-universal.apk" `
  "$stage\Liora-Setup-$v.exe" `
  "$stage\liora-sbom.cdx.json" `
  "$stage\SHA256SUMS" `
  --title "Liora $v" --notes-file "$stage\release-notes.md"
```

If Linux assets are produced by CI after the release exists, attach them and
regenerate `SHA256SUMS` to cover every published asset:

```powershell
gh release upload "v$v" <linux files> --clobber
# Stage the full asset set, re-run ci\checksums.mjs, then:
gh release upload "v$v" "$stage\SHA256SUMS" --clobber
```

## 6. Verify the published release

```powershell
$rel = gh release view "v$v" --json tagName,isDraft,isPrerelease,assets | ConvertFrom-Json
$rel.isDraft; $rel.isPrerelease
$rel.assets | Format-Table name, size, digest
Invoke-WebRequest https://api.github.com/repos/learnerarchitecture-debug/Liora/releases/latest -UseBasicParsing |
  Select-Object -ExpandProperty StatusCode   # expect 200
```

- Every GitHub asset `digest` starts with `sha256:` and matches the local
  `Get-FileHash -Algorithm SHA256` output and `SHA256SUMS`.
- `releases/latest` returns the new tag (it is not a draft/prerelease).
- Deliverables for local testing go to the user's `Downloads` folder, never the
  Desktop.

## 7. v0.1.x release history notes

- **v0.1.1** initially shipped Android + Windows + SBOM + checksums; the Linux
  artifacts built by CI run `51602883627` were attached to the same release and
  `SHA256SUMS` was regenerated to cover all seven assets.
- **v0.1.2** adds the Android signature-mismatch pre-check, refreshed README
  and this runbook, CI fixes (`kotlin.incremental=false`, Linux-only tag
  workflow), and large-transfer speed work in the Rust core.
