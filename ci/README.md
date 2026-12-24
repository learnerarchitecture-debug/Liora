# Liora CI & release tooling

Workflows live in `.github/workflows/`:

- `ci.yml` — every push to `main` and every pull request:
  - **desktop-linux**: Linux desktop build + tests on `ubuntu-22.04` and a
    `.deb`/`.rpm` packaging smoke test via
    `desktop/installer/linux/build-linux-packages.sh`.
  - **rust-core**: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`,
    `cargo test --workspace` (in `core/`).
  - **desktop**: `cargo test --release --locked -p liora-desktop` and a release
    exe build on `windows-latest` (also verifies the embedded icon resource).
  - **android**: `flutter pub get`, `flutter analyze`, `flutter test`.
- `release.yml` — tag push `v*` only. Builds the Android native libraries +
  release APK, the Windows desktop exe and Inno Setup installer, runs the test
  suites, optionally Authenticode-signs the exe/installer, generates
  `liora-sbom.cdx.json`, `SHA256SUMS` and release notes, then creates a
  **draft** GitHub Release. A maintainer reviews artifacts/signatures and
  publishes the draft manually. Signing secrets are scoped to this workflow.
  A separate `linux-package` job on `ubuntu-22.04` builds the Linux x86_64
  release binary and packages it via `desktop/installer/linux/build-linux-packages.sh`
  (AppImage + `.deb` + `.rpm`, using an extracted `appimagetool`), uploading
  them for the Windows release job to attach to the draft release. See
  `desktop/installer/linux/README.md` (Linux packages are unsigned).

Scripts (run locally too, Node 20+):

| Script | Purpose |
|--------|---------|
| `node ci/generate-sbom.mjs [out] [version]` | CycloneDX 1.5 SBOM from `core/Cargo.lock`, `desktop/Cargo.lock`, `android/pubspec.lock` (offline, deterministic order). |
| `node ci/checksums.mjs [dir]` | Writes sorted `SHA256SUMS` (`<hex>  <name>`) for release assets in `dir`. |
| `node ci/release-notes.mjs <version> [out]` | Extracts the matching `CHANGELOG.md` section for the release body. |
| `ci/sign-windows.ps1 -Files <paths>` | Authenticode sign (SHA-256 + RFC 3161 timestamp) and verify with `signtool.exe`. |

Signing secrets expected by `release.yml` (repository → Settings → Secrets):

- Android: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
  `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`. Without them the release job
  warns and falls back to the debug key — **not** a publishable final build.
  Locally, use `android/android/key.properties` (git-ignored) or the matching
  `LIORA_KEYSTORE_*` environment variables with the same keys.
- Windows: `LIORA_WINDOWS_CERT_PFX_BASE64` + `LIORA_WINDOWS_PFX_PASSWORD`, or
  `LIORA_WINDOWS_CERT_THUMBPRINT` for a certificate already in the runner's
  store. Without them the draft release artifacts are unsigned and the job
  warns.

Notes:

- The local Gradle wrapper URL in
  `android/android/gradle/wrapper/gradle-wrapper.properties` points at a
  developer-machine file; `release.yml` rewrites it to the official
  `https://services.gradle.org/distributions/gradle-9.5.0-bin.zip` before
  Gradle runs. Keep this rewrite in any future workflow that invokes Gradle.
- `android/tool/build_native.ps1` is portable: it only adds `E:\devtools`
  paths when they exist and honors `ANDROID_HOME`/`ANDROID_NDK_HOME`/
  `ANDROID_NDK_VERSION` (set by CI).
