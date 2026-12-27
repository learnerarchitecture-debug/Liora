# Liora — Build, Release, and Signing

| Field | Value |
|---|---|
| Document | `12_BUILD_RELEASE_AND_SIGNING.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-20 |
| Related | `00-IMPLEMENTATION_PLAN.md`, `04_SYSTEM_ARCHITECTURE.md`, `05_SECURITY_ARCHITECTURE.md`, `11_TEST_AND_SECURITY_VERIFICATION.md` |

---

## 1. Release Principles

- **One official channel:** all official releases, release notes, checksums, SBOMs, and security advisories are published only in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). The developer and maintainer is **Ayush Gupta**. No mirror, store listing, or third-party download site is authoritative (doc 00 D-10, D-13).
- **Offline by default, foreground-only update checks:** the shipped app performs no background update check, no auto-update, and no telemetry, and has no WAN network path except update checks. The app sends one HTTPS GET for the latest release metadata to the public repository's GitHub Releases API when it opens in the foreground (showing an "Update available" card on Home when a newer release exists), and again only when the user presses **Check for updates** in Settings; a download starts only after an explicit tap (**Download & install**). Users may also download signed artifacts from the public repository and verify them manually (doc 01 FR-OFF-04, doc 14).
- **Signed and verifiable:** every public artifact is signed and accompanied by SHA-256 checksums, an SBOM, and provenance evidence. Unsigned builds are internal only and never published as releases.
- **Protected signing:** build jobs have no signing keys; signing happens only in a protected, reviewer-gated release environment. Pull-request and fork builds never receive signing keys.
- **Fail closed:** if any quality gate, signing check, checksum, SBOM step, or external review sign-off is missing, the release is blocked.
- **Honest reproducibility:** locked dependencies and pinned toolchains are required; bit-identical output is verified where practical (Rust core/CLI). Signed Windows/Android artifacts include unavoidable signing timestamps and certificate metadata, so those are compared with normalized content manifests and attestations rather than claimed bit-identical.

---

## 2. Toolchains, Dependencies, and Versions

Versions below are the baseline for Phase 0; exact patch versions are pinned in the repository (`rust-toolchain.toml`, Flutter version file, Gradle wrapper, `Cargo.lock`, `pubspec.lock`, npm lockfile for brand tools) and recorded in the SBOM and build logs. Provisioning is Phase 0 task P0-03.

| Area | Tool / version baseline | Notes |
|---|---|---|
| Core language | Rust stable, **edition 2024** (`rustc`/`cargo` pinned via `rust-toolchain.toml`) | `#![forbid(unsafe_code)]` in core crates; `Cargo.lock` committed and `--locked` builds |
| Desktop UI | Rust `egui`/`eframe` **0.38+** on `wgpu`; Windows `windows` crate; Linux X11/Wayland + portals | `desktop/` crate; Windows uses DX12 via `wgpu`, Linux Vulkan/GL fallback |
| Windows native build | Visual Studio 2022 Build Tools (MSVC v143 + Windows 10/11 SDK), CMake/Ninja only if required by native dependencies | Needed for linker and `aws-lc-rs`/native build deps; no C++ app code planned |
| Windows installer | Inno Setup **6** (`ISCC`) | `installer/windows/` script; produces `Liora-Setup-<version>-x64.exe` |
| Android UI | Flutter **3.50.x** (stable, pinned) + Dart; Material 3 | `android/` project; `flutter_rust_bridge` 2.x |
| Android build | Android SDK **API 37** (platform + build-tools), NDK (pinned LTS), OpenJDK **17 or 21** (pinned), Gradle wrapper, `cargo-ndk`, Rust Android targets (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` as applicable) | Target/compile SDK 37; min SDK 29 (Android 10); APK Signature Scheme v2/v3+ |
| Linux (M5) | Ubuntu 24.04 build runner; Linux x86_64 targets; packaging tools (`linuxdeploy`/AppImage tooling, `dpkg-buildpackage`/`nfpm`/`fpm`, `rpmbuild`) | XDG, Secret Service/TPM2, no root daemon; packages `.deb`, `.rpm`, `.AppImage` |
| Brand tools | Node.js 22 LTS + Edge/Chromium headless for brand export; `brand/tools/opentype.min.js` (MIT) and bundled OFL fonts | Plain Node scripts for reproducibility (`build-brand.cjs`, `export-assets.cjs`) |
| Supply chain | `cargo-deny`, `cargo-audit`, `cargo-cyclonedx`, Gradle dependency verification/locking, CycloneDX for Flutter/Android, artifact attestation (SLSA-style provenance) | Version-pinned CLI tools installed in CI |

**Non-negotiable version rules:**

- Protocol major `liora/1` is independent of app SemVer; an app release never changes wire behavior without a protocol document update and ADR.
- Adopting/upgrading a crypto or network crate requires an ADR update, source review, advisory check, and SBOM refresh.
- Adding a runtime network dependency that can reach WAN (general-purpose HTTP client, analytics, update SDK, WebView) is prohibited by design and blocked by the dependency allowlist test. The explicit update check is the single narrow exception: desktop reuses the existing rustls stack plus the public root store, and Android uses the platform `HttpClient`; both may contact only `api.github.com` / the release asset URLs it redirects to, and only after the user taps the update action.

---

## 3. Repository Layout and Build Entry Points

Repository layout follows doc 04 §2:

```text
liora/
├─ core/          # Rust workspace: liora-core, -proto, -crypto, -transfer, -discovery,
│                 # -radar, -storage, -platform, -ffi, -cli
├─ desktop/       # Rust egui/eframe app (Windows + Linux)
├─ android/       # Flutter app + Kotlin plugin modules
├─ installer/windows/  # Inno Setup script, firewall rule, shell integration
├─ brand/         # brand assets, board, export/build tools
├─ docs/          # documents 00–14 and README index
└─ ci/            # build, test, fuzz, SBOM, signing, release workflow definitions/scripts
```

Expected build entry points (implemented during Phases 0–4; names fixed here for CI and release scripts):

| Target | Command / script (target) | Principal outputs |
|---|---|---|
| Core + CLI proof | `cargo build --release --locked -p liora-cli` (plus desktop target) | `liora-cli`, test binaries |
| Windows desktop | `cargo build --release --locked -p liora-desktop` in `core/` workspace/desktop crate | `Liora.exe`, PDBs (symbols stored, not published unless needed) |
| Android Rust libs | `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o android/android/app/src/main/jniLibs build --release --locked -p liora-ffi` | `libliora_ffi.so` per ABI |
| Android APK | `flutter build apk --release` (split per ABI + universal; target via Gradle) | Per-ABI + universal APKs; optional AAB only if Play distribution is later approved |
| Windows installer | `ISCC installer/windows/liora.iss` after signed `Liora.exe` is staged | `Liora-Setup-<version>-x64.exe` (+ optional portable zip) |
| Linux packages (M5) | `cargo build --release --locked`, AppImage tooling, `nfpm`/`dpkg`/`rpmbuild` scripts in `ci/` | `.AppImage`, `.deb`, `.rpm` |
| Brand exports | `node brand/tools/build-brand.cjs` and `node brand/tools/export-assets.cjs` | SVGs, tokens, rendered PNG/ICO/Android layers |

Exact scripts are allowed to evolve during implementation; once a release workflow references a command, the command and artifact names are versioned and tested in CI.

---

## 4. Artifact Naming and Versioning

### 4.1 Versioning

- App releases use **Semantic Versioning** `MAJOR.MINOR.PATCH` with pre-release suffixes `-alpha.N`, `-beta.N`, `-rc.N`.
- Android `versionCode` is a monotonically increasing integer derived from SemVer (documented formula in the Gradle build; never reused or decreased).
- Protocol version (`liora/1`) and discovery schema (`v=1`, `proto=1`) are tracked separately and change only via protocol/ADR updates.
- Tags: `v<MAJOR>.<MINOR>.<PATCH>[-pre]` (e.g., `v1.0.0`, `v1.1.0-beta.1`).

### 4.2 Artifact names

| Platform | Artifact | Notes |
|---|---|---|
| Android | `Liora-<version>-universal.apk` | Convenience build containing all supported ABIs |
| Android | `Liora-<version>-arm64-v8a.apk`, `Liora-<version>-armeabi-v7a.apk`, `Liora-<version>-x86_64.apk` | Per-ABI builds (preferred for size); published for supported ABIs |
| Android (optional AAB) | `Liora-<version>.aab` | Only if Google Play distribution is later approved (stores deferred in v1.0) |
| Windows x64 | `Liora-Setup-<version>-x64.exe` | Inno Setup installer; required for public release |
| Windows portable (optional) | `Liora-<version>-x64-portable.zip` | Same signed `Liora.exe`; no installer/firewall rule; clearly labeled |
| Windows ARM64 (follow-up) | `Liora-Setup-<version>-arm64.exe` | Only when ARM64 target timing is decided (doc 00 §11) |
| Linux x86_64 (M5) | `Liora-<version>-x86_64.AppImage`, `liora_<version>_amd64.deb`, `liora-<version>-1.x86_64.rpm` | AppImage portable; deb/rpm integrate desktop entry/icons |
| Release metadata | `SHA256SUMS`, `SHA256SUMS.sig` (or `.minisig`), `Liora-<version>-sbom.cdx.json` (and per-ecosystem SBOMs), `provenance.json`/attestations | Published with every release (pre-releases included) |

Internal/alpha builds use the same scheme with pre-release versions (for example `Liora-0.2.0-alpha.1-universal.apk`, `Liora-Setup-0.2.0-alpha.1-x64.exe`). Public release notes list only artifacts that passed the release checklist in §9.

---

## 5. CI/CD Pipeline (GitHub Actions)

Hosted on the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). If an equivalent CI is used for private development, the same jobs and gates apply before anything is published to the public repository.

### 5.1 Workflow triggers and permissions

- **Pull requests / merge queue:** run format, lint, unit/integration tests, fuzz corpus replay, dependency/license/advisory checks, SBOM generation check, unsigned build smoke. `permissions: contents: read`; no secrets; no signing.
- **Push to main:** same as PR plus artifact upload for internal testing; never auto-publishes a public release.
- **Tag `v*` in protected release environment:** full matrix build → tests → SBOM → sign → verify → draft GitHub Release → manual approval → publish.
- **Scheduled (nightly):** extended fuzzing, dependency/advisory scan, benchmark smoke where runners permit.
- Third-party actions are **pinned to full commit SHAs**; Dependabot/Renovate or manual updates go through review. Workflows use least-privilege `GITHUB_TOKEN`; release secrets exist only in the protected `release` environment with required reviewers; environments restrict branches/tags.

### 5.2 Job graph

```text
PR / main:
  lint-format ─┬─ rust-tests ── android-tests ── build-unsigned (Windows, Android, Linux)
               ├─ deny-audit-license ── dependency-allowlist ── sbom-check
               └─ fuzz-smoke + sanitizer-corpus + brand-check

Release tag (protected environment, manual approval):
  verify-tests ── build-release (Windows, Android, Linux)
                    ├─> sbom (CycloneDX, per target)
                    ├─> sign-android (APK v2/v3+)
                    ├─> sign-windows (Authenticode + timestamp, exe + installer)
                    └─> sign-linux (GPG/minisign checksums/packages)
                               │
                               ▼
                    verify-signatures + smoke-install on clean VMs
                               │
                               ▼
                    checksums + attestations + release notes + draft GitHub Release
                               │
                               ▼ (required reviewer approval)
                    publish GitHub Release (pre-release or latest)
```

### 5.3 Required CI checks (blocking)

| Check | Tooling / rule |
|---|---|
| Rust format/lint | `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings` |
| Rust tests | Unit + integration + protocol vectors; release-profile run for acceptance; no ignored security tests without linked issue/approval |
| Android/Dart checks | `dart format --set-exit-if-changed`, `flutter analyze`, widget/unit tests, Android lint/unit tests, Gradle dependency verification |
| Fuzz smoke | Build all 8 targets; replay corpora; fail on crash/panic; nightly extended runs recorded |
| Dependency policy | `cargo deny check` (licenses, advisories, bans, sources), `cargo audit`/OSV, Gradle dependency verification, license report check |
| Network allowlist | Test/fixture asserting shipping dependency graph contains no HTTP/analytics/crash/update/WebView crates/SDKs |
| SBOM | `cargo-cyclonedx`, Flutter/Android Dependency-Track/CycloneDX tooling; SBOM generated and attached for every release artifact |
| Signing verification | `apksigner verify --verbose --print-certs`, `signtool verify /pa /all`, Linux signature verification, checksum re-computation |
| Reproducibility checks | Rebuild core/CLI and compare hashes; normalized manifest comparison for signed artifacts; record any variance with reason |
| Provenance | GitHub artifact attestations (`actions/attest-build-provenance` or equivalent pinned action) generated in the release environment |

### 5.4 Runner and secret hygiene

- Build runners are GitHub-hosted (or ephemeral self-hosted) and never retain signing keys. Signing steps run in a separate job/environment with reviewer approval and short-lived credentials or HSM/KMS/Key Vault-backed keys where available.
- No private key, keystore password, or token is ever written to logs, artifacts, caches, or repository files. Secrets are masked and injected only into the signing step.
- Pull-request workflows from forks do not run in the protected environment and receive no secrets; caches are scoped and not shared with release jobs.
- Release artifacts are immutable once published; corrections are new versions, never silent replacement of assets (except yanking with an advisory, §8.6).

---

## 6. Build and Packaging Details

### 6.1 Rust core and CLI

- Build with `--release --locked`, pinned toolchain, `RUSTFLAGS`/LTO settings recorded in CI. Strip symbols only if crash triage plan retains private symbol files (never publish symbols containing sensitive strings; release logs carry no PII).
- Linux CI builds desktop + CLI with the same features as Windows except OS-specific modules behind `cfg(target_os)`.
- Android builds Rust static/shared libraries via `cargo-ndk` for supported ABIs; Flutter packages them with `flutter_rust_bridge` bindings generated in a reproducible step checked in CI (`flutter_rust_bridge_codegen generate` diff check).

### 6.2 Windows desktop app and installer

- `Liora.exe` is a single native Rust GUI binary (no WebView/Electron/Tauri/JS runtime) with embedded icons/manifest. DPI awareness and long-path manifest entries are set; Authenticode-sign both `Liora.exe` and `Liora-Setup-<version>-x64.exe`.
- Inno Setup installer (`installer/windows/liora.iss`):
  - Per-machine or per-user install (Program Files requires elevation); Start Menu shortcut, optional desktop shortcut, uninstall entry, optional “Send with Liora” context-menu entry, file association only for `.liora`? No file association is required in v1 (offers use QR/code; no custom file type). Keep shell integration to context-menu send and app shortcut.
  - Optional firewall rule section (checked by user): program-scoped to `Liora.exe`, inbound, **Private profile only**, remote scope local subnet (doc 05 §8.2). The installer explains what the rule does; it does not change the network profile or open Public-profile ports.
  - Uninstaller removes shortcuts/integration/firewall rule and leaves app data unless the user explicitly opts to remove settings/trust; delivered files in user folders are never touched.
  - Installer and installed binaries are signed; verify `signtool verify /pa /all` including RFC 3161 timestamp.
- Optional portable ZIP contains the same signed `Liora.exe` and legal notices; no registry firewall changes; user grants firewall permission via OS prompt if needed.

### 6.3 Android APK

- `minSdk 29`, `targetSdk/compileSdk 37`; manifest declares only the permissions in doc 05 §8.1 (INTERNET, network/Wi-Fi state, CHANGE_WIFI_MULTICAST_STATE, NEARBY_WIFI_DEVICES with `neverForLocation` on API 33–36, ACCESS_LOCAL_NETWORK API 37, FOREGROUND_SERVICE + FOREGROUND_SERVICE_DATA_SYNC, POST_NOTIFICATIONS, CAMERA, USE_BIOMETRIC, WAKE_LOCK). Explicitly no location, storage, contacts, microphone, `MANAGE_EXTERNAL_STORAGE`, `REQUEST_INSTALL_PACKAGES`, `QUERY_ALL_PACKAGES`.
- `android:allowBackup="false"`, `android:fullBackupContent="false"`, `dataExtractionRules` excluding all domains; no exported components except launcher/Share Sheet receivers and deep links with strict input validation; no WebView; network security config disallows cleartext traffic at the platform level as defense-in-depth (raw sockets are used only by the Rust core under its own TLS 1.3/scope rules).
- Release build signed with APK Signature Scheme **v2 + v3** (and v4 if supported and useful; v1 disabled). `apksigner verify --verbose --print-certs` must confirm the release certificate and schemes before upload.
- ProGuard/R8 rules preserve Rust/JNI/FRB bindings; mapping file archived privately for crash triage, not published.
- Native libraries: stripped release `.so` per ABI; 16 KB page-size compatibility verified for Android 15+ devices where required.

### 6.4 Linux packages (M5)

- **AppImage:** portable x86_64 bundle with desktop file, icons from brand exports, bundled libraries per policy; runs unprivileged; no FUSE requirement beyond AppImage runtime norms.
- **.deb / .rpm:** install binary under `/usr/bin/liora` (or `/opt/liora` with symlink), desktop entry, hicolor icons, AppStream/metainfo, man page for CLI, license/notices; uninstall leaves user config/data in `$XDG_CONFIG_HOME`/`$XDG_DATA_HOME` unless removed by user. Post-install scripts are minimal and never open firewall ports automatically; firewall guidance is shown in-app.
- Package metadata version matches SemVer tag; checksums and signatures published with release.

### 6.5 Brand assets in builds

- Android launcher layers come from `brand/exports/android/` (`ic_launcher_foreground-432.png`, `ic_launcher_background-432.png`, `ic_launcher_monochrome-432.png`, `ic_launcher-playstore-512.png`); adaptive icon XML references the correct mipmap densities; monochrome layer has alpha/RGB verified.
- Windows `Liora.exe`/installer icons come from `brand/exports/windows/liora.ico` (multi-size 16–256); Linux hicolor PNGs from `brand/exports/linux/hicolor/`.
- Fonts (Sora, Manrope, Noto fallback if added) are bundled with OFL license texts; brand tooling notice (`opentype.js` MIT) is included in notices where applicable; no runtime font downloads.

---

## 7. Signing, Key Custody, and Verification

Signing key custody ownership is a product-owner decision required before M2/M4 (doc 00 §11 item 4). Regardless of owner, the following controls are mandatory.

### 7.1 Android signing

- **Key type:** release keystore/key (RSA 4096 or EC P-256) held in a hardware security module/cloud KMS/Android developer HSM or offline encrypted vault; CI signing uses short-lived access or a signing service, never a plaintext keystore committed or stored in ordinary CI secrets.
- **Schemes:** APK Signature Scheme v2 + v3 required (v1 disabled). If Google Play is used later, enroll in Play App Signing and keep the upload key under the same controls; rotation via v3.1 lineage is documented if ever needed.
- **Certificate fingerprint:** SHA-256 of the signing certificate published in release notes and in-app About screen; users can verify with `apksigner verify --print-certs`.
- **Backup/continuity:** at least two custodians or an escrow procedure appropriate to ownership; documented recovery test without exposing the key; if the key is lost, users must uninstall/reinstall and lose app data (delivered files remain), so continuity is critical for updates.

### 7.2 Windows Authenticode

- **Certificate:** Authenticode code-signing certificate (OV/EV or **Azure Trusted Signing** where eligible) issued to the owning entity; private key in HSM/cloud KMS or hardware token; never exportable in plaintext.
- **What is signed:** `Liora.exe`, `Liora-Setup-<version>-x64.exe`, and any distributed portable executables/uninstaller. SHA-256 digest with RFC 3161 timestamp from a trusted timestamp authority so signatures remain valid after certificate expiry.
- **Verification:** `signtool verify /pa /all` on a clean Windows VM; check signer identity and timestamp; SmartScreen reputation is built over time and cannot be guaranteed for early releases—release notes explain how to verify the signature manually.
- **Rotation:** renew before expiry; dual-sign/overlap where needed; new certificate fingerprint published in release notes.

### 7.3 Linux release signing

- **Packages/checksums:** ASCII-armored GPG key (or minisign key) dedicated to release signing; private key offline/HSM, passphrase-protected, held by custodian(s); public key fingerprint published in the repository `SECURITY.md`/README and release notes.
- **What is signed:** `SHA256SUMS` (covers every release artifact), and `.deb`/`.rpm`/AppImage artifacts where practical. Users verify `SHA256SUMS` signature before checking artifacts. Package metadata repositories are not hosted in v1.0; direct downloads from GitHub Releases only.

### 7.4 Key custody, rotation, and compromise response

| Control | Requirement |
|---|---|
| Separation of duties | Build jobs cannot sign; release environment requires reviewer approval; signing credentials scoped to signing jobs only |
| Access | Least privilege; multi-factor auth on GitHub/release environment; hardware-backed keys or KMS/HSM; no plaintext key in repo, CI logs, artifacts, or chat |
| Audit | Signing events and release approvals logged; access list reviewed at each release |
| Rotation | Android upload key per store guidance if Play used; Windows cert renewed before expiry; Linux release key rotated on schedule (e.g., yearly or on custodian change) with old key retained only for verifying old releases |
| Compromise procedure | **Stop distribution**, publish a security advisory naming affected versions/artifact SHA-256 hashes, revoke/rotate compromised keys, remove/yank affected assets (mark release as not for use), rebuild and sign patched artifacts from a clean environment, publish updated verification fingerprints, notify users via repository advisory and in-app release notes of the next manual update |
| Loss procedure | If a signing key is unavailable, follow continuity/escrow plan; if unrecoverable, publish migration instructions (Android uninstall/reinstall; Windows new signer identity) and update fingerprints |

Release signing private keys are never used for day-to-day development builds.

---

## 8. Release Process

### 8.1 Roles

- **Developer and maintainer:** Ayush Gupta — overall release owner, maintains repository, coordinates review and publishes releases.
- **Release manager / approver:** product owner or delegate; approves release environment deployments and public publication.
- **Security reviewer(s):** triage findings, verify remediation; external reviewer report required before G4.
- **Build/signing custodian:** holds/releases signing credentials according to §7 (owner to be assigned).

### 8.2 Version and content freeze

1. Create release branch/tag candidate; update version in Rust/Flutter/Android/installer metadata; update `CHANGELOG.md`/release notes draft.
2. Confirm supported platform matrix and translations (English v1.0; Hindi when shipped P1) are included; no untranslated placeholders.
3. Freeze feature scope: only blocker/security fixes after RC unless re-approved.

### 8.3 Verification gates

1. CI green on the release commit: all required checks in §5.3.
2. Full acceptance run evidence per doc 11: G1–G4 (and G5 for Linux); performance W1–W6 report; accessibility; WAN-blocked privacy run; Radar packet-capture evidence; external review sign-off with zero open Critical/High.
3. SBOM generated for every shipping artifact/ecosystem; license notices bundled (including OFL fonts and brand tool MIT notice in notices as applicable).
4. Manual clean-environment smoke tests:
   - Android: fresh install of universal + each ABI APK on API 29/33/35+/37 devices/emulators; share sheet; offline pairing/transfer; background/FGS.
   - Windows: fresh Windows 10 22H2 and 11 install from signed Setup; firewall Private rule; Public profile diagnostics; uninstall/reinstall; optional portable zip.
   - Linux (M5): AppImage + deb + rpm install/run/uninstall on Ubuntu 24.04, Debian 12, Fedora 40.

### 8.4 Sign, verify, and publish

1. Release job builds artifacts from the tagged commit in the protected environment; generates SBOMs/checksums.
2. Sign `Liora.exe` → build/sign Setup → sign Android APKs → sign Linux artifacts/`SHA256SUMS`.
3. Verify every signature and re-compute SHA-256; generate provenance attestations.
4. Draft GitHub Release: tag, title `Liora <version>`, release notes (highlights, fixes, security notes, known issues, checksums, signing fingerprints, manual verification instructions, official-source statement, system requirements), artifacts, `SHA256SUMS` + signature, SBOM, provenance.
5. Required reviewer approves publication. Mark pre-release versions as “pre-release” on GitHub; v1.0.0+ as latest.
6. Post-publication check: download each asset from the public URL and verify checksum/signature; confirm About screen version/build commit matches tag; update release index/README if needed.

### 8.5 Release notes requirements

- Version, date, supported platforms/architectures, minimum OS versions.
- Summary of new features/fixes/security changes; known limitations/residual risks.
- Artifact list with SHA-256 checksums and signing certificate/key fingerprints (or pointer to `SHA256SUMS` + signature).
- Explicit update policy reminder: no in-app updater; download only from this repository; manual verification steps (doc 14).
- License/credits and privacy/security policy links (repository docs).

### 8.6 Rollback / yank and advisory

If a released artifact is defective or compromised: mark the GitHub Release as withdrawn/pre-release or remove assets per policy, publish a security advisory/release note with affected versions and hashes, bump to a patched version, and follow the compromise procedure in §7.4. Users are told to uninstall/stop using affected builds and install the verified patched build manually.

---

## 9. Release Checklist (per public release)

- [ ] Version bumped consistently (Cargo workspace, Flutter/pubspec, Gradle versionName/versionCode, installer, About screen build commit).
- [ ] CI required checks green; no ignored/failing security tests; fuzz targets have required cumulative runtime.
- [ ] Doc 11 gate evidence attached for G1–G4 (G5 for Linux); performance report includes `iperf3` + storage baselines and honest results.
- [ ] External security review complete; zero open Critical/High; Medium/Low triaged or accepted in writing.
- [ ] Privacy/offline acceptance run passed: WAN packets 0; app-private content bytes 0; logs off; Android backup excluded.
- [ ] SBOM generated (Rust, Dart/Flutter, Android/Kotlin, native deps) and attached.
- [ ] Artifacts built from tagged commit with locked dependencies; provenance attestations generated.
- [ ] Windows exe/installer Authenticode-signed + timestamped and verified; Android APKs v2/v3+ signed and `apksigner` verified; Linux checksums/artifacts signed and verified.
- [ ] `SHA256SUMS` (+ signature) attached; release notes list checksums/fingerprints/known issues/manual update instructions.
- [ ] Clean-VM/device install + smoke test passed for every published artifact; uninstall/reinstall tested.
- [ ] Privacy policy, security policy, user guide/About content updated; contacts/repository URL/signing fingerprints filled (no placeholders in a public release).
- [ ] License/notices bundled; brand asset exports current; OFL/MIT notices included.
- [ ] Protected environment approval recorded; release published only on the official public GitHub repository.

---

## 10. Operational Budget and Accounts

From doc 00 §9; needed before the listed milestones:

| Item | Needed by | Notes / status |
|---|---|---|
| Android release keystore + optional Play Console | M2 internal signing; M4 public release | Sideload APK needs only release signing key; Play (if later approved) adds AAB, data-safety form, local-network permission declaration |
| Windows code-signing certificate or Azure Trusted Signing | M4 | Expected ~US$200–500/year depending on type/account; avoid unsigned public installers; ownership pending doc 00 §11 |
| Domain and trademark clearance for “Liora” | M4 public listing | Legal search/registration budget varies; fallback brand if blocked (doc 02 §8, doc 13) |
| GitHub organization/repository + Actions minutes/runners | Phase 0 | Public repo: https://github.com/learnerarchitecture-debug/Liora; Linux packaging uses Ubuntu runners; no macOS required |
| Test devices + Wi-Fi 6 router; 2.5/10 GbE lab if available | Phase 0 | Min: 3 Android devices (incl. API 29/33+ and API 37 target), 2 Windows PCs, 1 Linux target, router supporting client isolation |
| External security review | M4 | Scope per doc 11 §13; budget 1–3 weeks reviewer time (pending product-owner approval) |
| Timestamp authority / KMS/HSM signing service | M4 signing | Included with Azure Trusted Signing or certificate/HSM provider; document in release runbook |

---

## 11. Open Dependencies

The following are pending product-owner decisions/inputs and block public release, not Phase 0 engineering (see doc 00 §11, doc 13):

- The public GitHub repository is https://github.com/learnerarchitecture-debug/Liora (provided). The security contact mailbox and final signing fingerprints must still be published before the first public release; placeholders for those are not acceptable in a public release.
- Code-signing ownership/custodians and signing service/HSM choice.
- License model for Liora source/binaries (until decided, no license file is assumed; third-party OFL/MIT notices still apply).
- Store distribution beyond direct downloads (stores deferred in v1.0).
- External security review budget/vendor and Windows ARM64 timing.

---

*End of `12_BUILD_RELEASE_AND_SIGNING.md`.*
