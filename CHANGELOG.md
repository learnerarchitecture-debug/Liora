# Changelog

All notable changes to Liora are documented here. Versions follow SemVer.

## [0.1.0] - 2026-12-23

Release-readiness pass (Tier 1 integrity/security + Tier 2 features + icon fixes).

### Added — release integrity & security

- **Fail-closed update verification** on Windows and Android: downloaded
  installers/APKs must match the `sha256:` digest GitHub publishes for the
  release asset; missing or malformed digests disable automatic download and
  mismatches discard the file before it is saved/launched.
- **Android release signing scaffold**: v2+v3 signing config driven by
  git-ignored `android/key.properties` or `LIORA_KEYSTORE_*` environment
  variables, with a loud warning when falling back to the debug key.
- **Windows Authenticode signing script** (`ci/sign-windows.ps1`) with SHA-256
  digest + RFC 3161 timestamping and signature verification, wired into the
  release workflow.
- **CI and release automation**: `.github/workflows/ci.yml` (Rust fmt/clippy/
  tests, desktop build, Flutter analyze/tests) and `.github/workflows/release.yml`
  (tag-driven Android APK + Windows installer, optional signing, CycloneDX SBOM,
  `SHA256SUMS`, release notes, draft GitHub Release for manual approval).
- **Capture shield**: pairing QR/code screens block screenshots and screen
  recording (`FLAG_SECURE` on Android, `WDA_EXCLUDEFROMCAPTURE` on Windows).
- **Android network security config**: cleartext traffic disabled app-wide.
- **Trust docs**: root `SECURITY.md` and this `CHANGELOG.md`.

### Added — features

- **Folder sending**: choose a folder directly on Windows (`Choose folder…`,
  or drag-and-drop a folder) and Android (`Choose folder`, copied recursively
  from Storage Access Framework), or share a folder with Liora; folder
  structure and empty subfolders arrive intact, with folders shown as one
  removable row in the send list.
- **Android Share Sheet**: share files from other apps to Liora; they are
  copied into the private outbox and queued on the Send screen automatically.
- **Android foreground transfer service + notification**: an active pairing or
  transfer keeps a low-priority progress notification and survives screen-off
  backgrounding; polling continues while a session is active.
- **Auto-open download folder** after a received transfer completes (desktop,
  off by default).
- **Launch at login** (desktop, off by default; Windows Run key / Linux XDG
  autostart).
- **Security section** in desktop Settings summarizing capture shield, verified
  updates and local-only sessions.

### Fixed

- **Windows / installer icon was half-shown or cropped**: the brand exporter
  rendered small sizes with headless Chromium's minimum window width, cropping
  the artwork at 256px and below. All Windows icon sizes are now area-resampled
  (premultiplied alpha) from the 512px render; `icon-*.png`, `liora.ico`,
  Linux hicolor icons and `desktop/installer/liora.ico` were regenerated.
- **Desktop shortcut icon missing**: `liora-desktop.exe` now embeds its Win32
  icon + version resource via `desktop/build.rs` (`rc.exe`), and the installer
  also bundles `liora.ico` for Start Menu/desktop/uninstall shortcuts.

### Verification

- Rust core + desktop test suites, Flutter analyze/test, release APK and
  Windows installer rebuilt and checksummed locally.
- Android runtime flows requiring a physical device (Share Sheet, foreground
  notification permission, QR camera) remain device-verification items.

### Known limitations / next up

- Trusted devices list, trusted reconnect (`mode=TRUSTED`), full Security
  Center, single-folder storage mode, light/system theme, localization and
  Linux packaging are not part of this release.
- Real Android release keystore and Windows code-signing certificate are
  owner-supplied secrets; builds without them deliberately warn (debug-signed
  APK / unsigned exe) and should not be published as final.
