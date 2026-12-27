<div align="center">

<img src="brand/exports/png/liora-mark-512.png" alt="Liora — the Seal and the Spark" width="132"/>

# Liora

**Yours alone. Nearby.**

*Private, direct file transfer for Android, Windows & Linux*

[![Status](https://img.shields.io/badge/status-Beam%20engine%20%2B%20apps%20built%20%C2%B7%20tests%20green%20%C2%B7%20signed%20v1.0.0-6E5BFF?style=for-the-badge)](docs/00-IMPLEMENTATION_PLAN.md)
[![Offline](https://img.shields.io/badge/100%25%20offline-zero%20telemetry%20%C2%B7%20no%20cloud-0B1020?style=for-the-badge&labelColor=0B1020)](#-privacy-by-architecture)
[![Security](https://img.shields.io/badge/TLS%201.3%20%2B%20hybrid%20PQC-X25519MLKEM768-5B8CFF?style=for-the-badge)](docs/05_SECURITY_ARCHITECTURE.md)
[![Platforms](https://img.shields.io/badge/platforms-Android%20%C2%B7%20Windows%20%C2%B7%20Linux-3DF5C5?style=for-the-badge&labelColor=0B1020)](#-platform-support)
[![Docs](https://img.shields.io/badge/docs-15%20specification%20documents-6E5BFF?style=for-the-badge)](docs/README.md)
[![Developer](https://img.shields.io/badge/developer-Ayush%20Gupta-5B8CFF?style=for-the-badge)](#-credits--license)

</div>

---

> **Liora** *(lee-OR-ah, /liˈɔːrə/)* — from Hebrew *or* (אוֹר, light): **“my light.”**
> Two nearby devices, one private beam: files travel directly over your local network, end to end encrypted, with **no account, no cloud, and no internet requirement**.

> **Project status:** the v1.0 specification set, brand pack, the **Beam** secure core engine (Rust), and both app UIs are implemented, including the Tier 2 feature set (trusted devices/reconnect, trusted receive, in-session resume, Security Center, single-folder storage, light/system themes, localization scaffolding and Linux packaging). The Rust core passes its full test suite - including end-to-end loopback transfers, trusted reconnect and resume after a dropped control connection over the real `liora/1` protocol. v1.0.0 is the stable, feature-complete release. Signed **v1.0.0** builds are published on GitHub Releases: the Android APK is signed with the project release key (v2+v3 schemes) and the Windows exe/installer are Authenticode-signed with a **self-signed** project certificate (not yet publicly trusted, so SmartScreen warns on first run; a CA-issued certificate is still pending). An independent external security review remains outstanding and is disclosed in the release notes. "Liora" is a working name pending trademark/domain clearance.

---

## 🔦 What is Liora?

Liora is a peer-to-peer file transfer app. Tap **Receive** on one device, scan a QR code (or type an 8-character code) from the other, approve the file list, and the files fly straight across your Wi-Fi or Ethernet — encrypted with TLS 1.3 and post-quantum-hybrid key exchange. The transfer engine is **Beam** — Liora's direct, private, end-to-end-encrypted LAN stack (wire protocol `liora/1`); there is no server and no cloud in the path.

| ✅ What Liora **is** | ❌ What Liora **is not** |
|---|---|
| Direct sender → receiver LAN transfer | Cloud drive, sync, or backup |
| Encrypted end to end between your two devices | Internet transfer or remote access |
| Account-free, offline, no telemetry | Chat app, clipboard sync, or social sharing |
| Files saved to your normal public folders, auto-sorted | A file manager, antivirus, or file executor |
| One-time pairing codes that expire in 30 seconds | Multi-recipient broadcast |

---

## ✨ Feature tour

### 🔗 Pairing — fast, single-use, unguessable

- **30-second single-use offers** — every QR code and 8-character code expires after 30 s and can be claimed by exactly **one** device. Late or replayed claims fail uniformly; strangers get no oracle.
- **Two ways in:** scan the QR (256-bit secret) or type the code (`XXXX-XXXX`, Crockford Base32, protected by **SPAKE2 / RFC 9382** so recorded transcripts can't be brute-forced offline).
- **Either side can host:** receiver-hosted (default) or “let the receiver scan my QR/code.”
- **Verification phrase** (`word-word-NN`) shown on both screens — compare it to defeat rogue access points and man-in-the-middle relays.
- **Capture shield:** pairing screens are protected from screenshots/screen recording where the OS allows (Android `FLAG_SECURE`, Windows `WDA_EXCLUDEFROMCAPTURE`); codes never touch the clipboard, notifications, or lock screen.
- **Trusted devices (optional):** after pairing you may pin a device's hybrid public keys for code-free reconnect later (**P1** feature, including a 5-minute armed “Trusted receive” window and a Trusted-only mode). First contact always requires a live QR/code offer.

### ⚡ Transfer — built for wire speed and huge files

- **Direct TCP + TLS 1.3** with **2–8 parallel data channels**, credit-based flow control, and per-part **BLAKE3** integrity (per-part hash + two-level whole-file root).
- **64-bit everything:** single files beyond 20 GB, lab-verified 100 GB transfers, folder transfers with relative structure preserved.
- **4 MiB parts** with up-to-3 transmission attempts; corruption fails the file cleanly, never silently.
- **Pause / resume / cancel** from either side; in-flight parts drain safely.
- **Network-drop resilience:** an absolute **10-minute reconnect grace** with rotated single-use resume tokens and fresh data tickets — resume from missing parts, not from zero.
- **Progress you can read:** percent, bytes, smoothed speed, ETA, current file, per-file state, live graph; Android keeps working with the screen off via a foreground notification.

### 🗂 Storage — sorted by what files *actually are*

- Received files are **auto-categorized by verified content** (magic bytes first, extension as cross-check), never by name alone.
- Saved to your **normal public folders** under a `Liora` subfolder — `Pictures\Liora`, `Videos\Liora`, `Music\Liora`, `Documents\Liora`, `Downloads\Liora\{Archives,Apps,Other}` on Windows; MediaStore collections (`Pictures/Liora`, `Movies/Liora`, `Music/Liora`, `Download/Liora/…`) on Android; XDG user dirs on Linux.
- **Atomic publish** after full verification: a file is either complete-and-verified or not there. Collisions rename (`photo (1).jpg`) — **never overwrite**.
- **Nothing user-owned lives in app-private storage:** no content, previews, thumbnails, filenames, or transfer history. Only wrapped identity keys, settings, optional trust entries, and (off by default) redacted diagnostics.
- Incomplete/pending temp files are swept automatically (default: older than 24 h, adjustable 1–168 h) and only Liora-owned patterns are ever touched.
- Windows **Mark-of-the-Web** is applied on NTFS so SmartScreen/Protected View work; Android uses scoped storage only (MediaStore + optional SAF — no broad storage permission, ever).

### 🛡 Safety — dangerous files can't sneak through

- **Dangerous-type warnings** at manifest review: executables, installers, scripts, macro/active documents, disk images, and active content (HTML/SVG) require an explicit **second confirmation** (“Accept anyway”).
- **Arrival-time content gate:** if a file looked benign by name/hints but its bytes turn out to be dangerous (head sniff at first bytes, container refinement at completion), the receiver **blocks it before publishing** — session fails with `2015 DANGEROUS_CONTENT_DETECTED`, pending files are deleted, and the UI explains exactly what happened.
- **Liora never opens, executes, installs, or extracts** anything you receive. Auto-open of the destination folder (P1, off by default) is suppressed for any flagged session.
- Path/name sanitization kills traversal (`../`), drive/UNC prefixes, ADS colons, reserved device names, bidi/control spoofing, and oversize components; symlinks and special files are skipped, never followed.
- Sender-declared type info is **advisory only** — the receiver's own sniff decides.

### 📡 LAN Radar — see your network, don't touch it

- Lists **every reachable host** on your chosen local subnet — including devices that don't run Liora and devices with no files to share.
- **“Look, don't touch.”** Bounded, user-triggered probes only (OS neighbor table, one ICMP echo where permitted, one TCP liveness connect to a fixed port set, passive mDNS/SSDP hints). **No packet capture, no banners, no share/logins/credentials, no data reads, no exploits.**
- Scope-guarded to the selected private subnet (RFC 1918/ULA/link-local); large subnets require confirmation and cap at 1,024 addresses; `/24` scans finish in ≤5 s on reference hardware.
- Results live **in memory only** — no history, no export, no logs of hosts. Vendor names come from a bundled offline OUI table; every host-provided label is sanitized.

### 🔒 Privacy by architecture

- **Zero WAN code paths:** no HTTP client, no DNS beyond LAN discovery, no STUN/TURN, no UPnP/NAT-PMP, no cloud, no remote config, no WebView, no third-party SDKs. The app works with the internet physically blocked — verified by acceptance runs that count WAN packets (target: **0**).
- **No telemetry, no analytics, no crash-reporting SDK, no ads, and no background network activity.** On Android, opening the app makes a single *foreground* request to the official GitHub Releases API to check whether a newer release exists (shown as a home-screen badge); Liora never checks in the background and uploads nothing. Downloading and installing always take your tap, and the download is SHA-256 verified (fail-closed). On desktop, the same single foreground check runs when the app opens (an "Update available" card appears on Home); **Settings → Updates → Check for updates** remains available too. Everything else works fully offline.
- Pairing secrets, session keys, tickets, and resume tokens live only in memory and are **zeroized** at expiry/claim/revoke.
- Android app data is **excluded from cloud backup**; optional redacted local diagnostics (2 MB cap, event codes only) are off by default and never auto-uploaded.

### 🧪 Security engineering

- **Hybrid post-quantum transport:** TLS 1.3 only, mandatory **X25519MLKEM768** key exchange (no classical-only fallback), AES-256-GCM / ChaCha20-Poly1305, no resumption/0-RTT, ALPN `liora-ctrl/1` + `liora-data/1`, SPKI-pinned ephemeral certificates, TLS exporter channel binding.
- **Hybrid device identity:** Ed25519 + **ML-DSA-65** (FIPS 204) signatures over a hand-encoded, ambiguity-free transcript `T` that binds nonces, exporter, certificate hashes, capabilities, and both identity bundles.
- Single-use data-channel tickets bound to the session epoch; uniform pre-auth failure semantics (no offer-existence oracle); rate limits, attempt lockouts, and monotonic-clock TTLs.
- 8 cargo-fuzz targets, committed protocol test vectors **TV-01–TV-10**, threat matrix **T-01–T-26**, and an **independent external security review gate** (zero open Critical/High) before v1.0 ships.
- Signed releases (APK v2/v3+, Authenticode + timestamp, Linux signatures) with SHA-256 checksums, CycloneDX SBOMs, and provenance attestations.

### 🎛 Automation (P1 — all off by default, all locally stored)

**Implemented:** trusted-device reconnect (hybrid identity verification, no QR/code needed), wait-for-files / armed Trusted receive (5-minute window, auto-disarms on background, network change, Stop, offer open, forget or disconnect), trusted-only mode, auto-open destination folder (never for flagged sessions), launch at login, single-folder storage mode, light/system/dark themes, and the Security Center with in-memory activity. **Deferred to the next P1 pass (not in this release):** auto-accept rules for trusted devices, network-safety automation rules, in-app help/FAQ, optional terminal CLI, per-category custom destinations, and the Hindi translation (Android ARB localization scaffolding and English UI are ready; see [`docs/LOCALIZATION.md`](docs/LOCALIZATION.md)). Automation never bypasses the receiver's Accept gate or the arrival-time content gate.

### ♿ Accessibility & polish

Material 3 on Android, custom GPU-drawn UI on desktop (brand motion with reduced-motion fallbacks) · light/dark/system themes · WCAG 2.2 AA contrast · TalkBack/Narrator/Orca + AccessKit · full keyboard operation · 200% text · RTL-ready layouts · English at launch, Hindi first additional locale.

---

## 📱 Platform support

| Platform | Versions | App technology | Packaging (planned) |
|---|---|---|---|
| 🤖 **Android** | Android 10 (API 29) → Android 17+ (target API 37) | Flutter 3.50+ UI + shared Rust core (`flutter_rust_bridge`) | Signed per-ABI + universal APKs (v2/v3+) |
| 🪟 **Windows** | Windows 10 22H2+ / Windows 11, x64 | Native Rust `egui`/`eframe` on `wgpu` — no Electron, no WebView, no JS runtime | Authenticode-signed `Liora-Setup-<version>.exe` |
| 🐧 **Linux** *(M5; packaging built by the Linux CI job; runtime verification pending)* | Ubuntu 22.04+/24.04, Debian 12+, Fedora 40+, x86_64 | Same native Rust desktop app | AppImage, `.deb`, `.rpm` via `desktop/installer/linux/build-linux-packages.sh` and CI |

Both devices must share a reachable LAN (same Wi-Fi/hotspot/switch). Guest networks and AP/client isolation block device-to-device traffic — a phone hotspot usually works.

---

## 📚 Documentation

The complete v1.0 specification set lives in [`docs/`](docs/README.md) — start with the [document index](docs/README.md) or [doc 00, the implementation plan](docs/00-IMPLEMENTATION_PLAN.md):

| # | Document | What it owns |
|---|---|---|
| 00 | [Implementation Plan](docs/00-IMPLEMENTATION_PLAN.md) | Scope, locked decisions, phases, quality gates, budget |
| 01 | [Product Requirements](docs/01_PRODUCT_REQUIREMENTS.md) | FR/NFR tables, priorities, success metrics |
| 02 | [Brand Identity & Motion](docs/02_BRAND_IDENTITY_AND_MOTION.md) | “The Seal and the Spark,” palette, motion system |
| 03 | [UX & UI Specification](docs/03_UX_UI_SPECIFICATION.md) | Flows A–F, screens, copy, accessibility |
| 04 | [System Architecture](docs/04_SYSTEM_ARCHITECTURE.md) | Repo layout, crates, traits, ports, ADRs |
| 05 | [Security Architecture](docs/05_SECURITY_ARCHITECTURE.md) | Crypto design, threat matrix T-01–T-26 |
| 06 | [Protocol Specification](docs/06_PROTOCOL_SPECIFICATION.md) | Normative `liora/1` wire contract, test vectors |
| 07 | [Transfer Engine & Performance](docs/07_TRANSFER_PERFORMANCE.md) | Part engine, flow control, benchmarks W1–W6 |
| 08 | [Storage, Classification & Sorting](docs/08_STORAGE_AND_SORTING.md) | Destinations, sanitizer, dangerous-content gate |
| 09 | [Discovery & LAN Radar](docs/09_DISCOVERY_AND_LAN_RADAR.md) | mDNS/UDP advertising, Radar scope guard |
| 10 | [Automation & Features](docs/10_AUTOMATION_AND_FEATURES.md) | P0/P1/P2 catalogue, gating rules |
| 11 | [Test & Security Verification](docs/11_TEST_AND_SECURITY_VERIFICATION.md) | Gates, test matrix, fuzzing, external review |
| 12 | [Build, Release & Signing](docs/12_BUILD_RELEASE_AND_SIGNING.md) | CI/CD, signing, key custody, release checklist |
| 13 | [Risks & Decisions](docs/13_RISKS_AND_DECISIONS.md) | ADRs, risk register R-01–R-30, open decisions |
| 14 | [Privacy, Security & User Guide](docs/14_PRIVACY_SECURITY_AND_USER_GUIDE.md) | User guide, privacy policy, security policy |

---

## 🎨 Brand

The identity pack is complete and lives in [`brand/`](brand/README.md): the **“The Seal and the Spark”** mark (two facing arcs in the Beam gradient around a four-point spark), the lowercase **liora** wordmark with a spark replacing the i-dot, the tagline **“Yours alone. Nearby.”**, design tokens (`brand/tokens.json`), bundled OFL fonts (Sora, Manrope, JetBrains Mono), and reproducible export tooling for Android adaptive icons, the Windows `.ico`, and Linux hicolor sizes.

Open [`brand/brand-board.html`](brand/brand-board.html) in any browser for the offline animated brand board (logo construction, palette, typography, and the eight motion signatures — with System/Full/Reduced motion modes).

---

## 🔨 Building from source

> **Status:** the **Beam** secure core engine, the C-ABI FFI bridge, and both app UIs are implemented. Maintainer-signed **v1.0.0** release artifacts (Android APK + Windows installer, with SBOM and SHA256SUMS) are published on GitHub Releases; building from source also produces release-mode artifacts. Release signing keys live offline with the maintainer, not in CI; see [`docs/RELEASING.md`](docs/RELEASING.md). CI runs tests, Flutter analyze, and builds Linux packages on tags. An independent external security review remains outstanding.

Planned layout (see [doc 04 §2](docs/04_SYSTEM_ARCHITECTURE.md)):

```text
liora/
├─ core/            # Rust workspace: liora-core, -proto, -crypto, -transfer,
│                   # -discovery, -radar, -storage, -platform, -ffi, -cli
├─ desktop/         # Native Rust desktop app (Windows + Linux), egui/eframe on wgpu
├─ android/         # Flutter app + Kotlin platform plugins
├─ installer/windows/  # Inno Setup script + optional firewall rule
├─ brand/           # Identity pack, brand board, export tools
├─ tools/           # Reproducible code generators (word list, …)
├─ docs/            # This documentation set
└─ ci/              # Checksums, SBOM, release notes, Windows signing helpers
```

Toolchain baseline (pinned per [doc 12 §2](docs/12_BUILD_RELEASE_AND_SIGNING.md)): Rust stable (edition 2024, MSVC on Windows), Flutter 3.50.x stable + Dart, Android SDK API 37 + NDK r30, OpenJDK 21, VS 2022 Build Tools, CMake, Inno Setup 6, Node 22 (brand tooling).

```powershell
# 1) Core workspace — full test suite (incl. end-to-end loopback, trusted and resume tests)
cd core
cargo test --workspace
cd ..

# 2) Android — build the Rust FFI native libs, then the APK.
#    build_native.ps1 cross-compiles liora-ffi (arm64-v8a + x86_64) into jniLibs.
pwsh android/tool/build_native.ps1
cd android
flutter pub get
flutter build apk --release   # -> build/app/outputs/flutter-apk/app-release.apk
cd ..

# 3) Windows desktop — release exe, then the Inno Setup installer
cd desktop
cargo build --release -p liora-desktop   # -> target/release/liora-desktop.exe
iscc installer/liora-setup.iss            # -> ../dist/Liora-Setup-1.0.0.exe
cd ..

# 4) Linux (on a Linux host) — release binary + .deb/.rpm/AppImage
cd desktop && cargo build --release --locked -p liora-desktop && cd ..
bash desktop/installer/linux/build-linux-packages.sh 1.0.0 amd64 dist
```

Localization notes (Android ARB setup, remaining hard-coded strings, how to add Hindi): [`docs/LOCALIZATION.md`](docs/LOCALIZATION.md). Linux packaging details: [`desktop/installer/linux/README.md`](desktop/installer/linux/README.md).

Quality gates G1–G5 (core proof → alpha installables → beta → v1.0 → Linux) and the Definition of Done are defined in [doc 11](docs/11_TEST_AND_SECURITY_VERIFICATION.md); every public release passes them.

### Testing on a real LAN

- Put both devices on the same Wi-Fi network or phone hotspot. Guest Wi-Fi / AP isolation blocks device-to-device traffic.
- On Windows, allow Liora through Windows Defender Firewall when prompted (the installer also offers to add an inbound `Liora` rule for `liora-desktop.exe`; accept the UAC prompt if you want that done automatically).
- On Android, grant camera access for QR scanning; the scanner's "Enter code instead" fallback always works with the 8-character code.
- Start the Windows app from the Start menu (installed copy) rather than a portable/dev build if discovery is blocked by firewall policy.
- Set `LIORA_DEBUG=1` before launching the Windows app to print protocol tracing to stderr.

---

## 🔄 Updates & official source

- **Official channel — and the only one:** the project's public GitHub repository, <https://github.com/learnerarchitecture-debug/Liora>. No mirror, store listing, or third-party download site is authoritative.
- Liora never updates silently and never checks in the background. On Android, opening the app makes one *foreground* request to GitHub (`api.github.com/repos/learnerarchitecture-debug/Liora/releases/latest`) to see if a newer release exists; if so, a home-screen badge shows the version and release title. Updating takes a tap — **Download & install** — the APK is SHA-256 verified before Android's installer opens, and you confirm the install on-device. Desktop behaves the same: the launch check surfaces an "Update available" card on Home, and **Settings → Updates → Check for updates** is still available. No accounts, identifiers, cookies, or telemetry are involved.
  - **Windows:** downloads the release's `Liora-Setup-*.exe` asset to the temp folder and launches the installer. The project certificate is self-signed for now, so Windows SmartScreen shows an "Unknown publisher" prompt (Verify anyway); a CA-trusted certificate is planned.
  - **Android:** downloads the release's `.apk` asset into the app cache and hands it to Android's package installer. Android asks you to allow "install unknown apps" for Liora the first time; the APK must be signed with the same key as the installed copy. Liora compares the downloaded APK's signing certificate with the installed app before opening the installer and explains when an old debug-signed build must be uninstalled once.
- You can still update manually: download the signed artifact from this repository's Releases, verify the SHA-256 checksum and signature against the release notes (commands in [doc 14 §4.4](docs/14_PRIVACY_SECURITY_AND_USER_GUIDE.md)), then install it yourself.

### Publishing a release the updater can find

Publish a **GitHub Release** (not a draft; pre-releases are skipped because the updater reads `/releases/latest`) with a SemVer tag such as `v0.2.0` and attach:

- `Liora-Setup-<version>-x64.exe` (or any `Liora-Setup-*.exe`)
- `Liora-<version>-universal.apk` (or any `*.apk`; a universal APK is preferred, otherwise an arm64 build)

The release body is shown in-app as the update notes. Both apps resolve the latest published release; drafts and pre-releases are ignored. Maintainer steps (including offline signing) are in [`docs/RELEASING.md`](docs/RELEASING.md). Every release ships `SHA256SUMS`, a CycloneDX SBOM, and has its signing-certificate fingerprints documented in the release notes.

## 🛡 Reporting security issues

Use **GitHub private vulnerability reporting / Security Advisories** on this repository (a dedicated security mailbox is not yet appointed). Please don't put exploit details in public issues. Acknowledgement target: 3 business days; coordinated disclosure: 90 days. Full policy, safe harbor, and scope: [doc 14 §4](docs/14_PRIVACY_SECURITY_AND_USER_GUIDE.md).

## 🗺 Roadmap

| Milestone | Deliverable |
|---|---|
| M0–M1 | Specs ✅ · brand ✅ · scaffold ✅ · secure core + pairing proof (crypto crates, test vectors TV-01–TV-10) |
| M2 | Internal alpha: first Android APK + Windows installer (signed v0.1.x pre-releases published; send/receive loop verified end to end) |
| M3 | Beta: fuzzing in CI, performance evidence (W1–W6), accessibility baseline, LAN Radar |
| M4 | **v1.0 Android + Windows:** external security review clean, CA-trusted Windows certificate, SBOM + checksums published here |
| M5 | **Linux:** AppImage / `.deb` / `.rpm`, three-OS interop matrix |

Open product-owner decisions (brand clearance, store channels, project license, signing ownership, locales, review budget, ARM64 timing) are tracked in [doc 13 §5](docs/13_RISKS_AND_DECISIONS.md).

## 👤 Credits & license

- **Developer & maintainer:** Ayush Gupta · **Copyright © 2026 Ayush Gupta**
- Brand identity, name, and artwork: working assets pending trademark/domain clearance; all rights reserved until clearance and an explicit license decision.
- **Project license for source/binaries: not yet selected** (open decision, doc 00 §11 item 3) — until a license is published in this repository, no license is granted for Liora's own code beyond applicable law.
- Bundled fonts (Sora, Manrope, JetBrains Mono): SIL Open Font License 1.1 (`brand/fonts/OFL-*.txt`). Brand tooling: `opentype.js`, MIT (`brand/tools/LICENSE-opentype.txt`). App dependencies and licenses: recorded in the release SBOM and the in-app About → Licenses screen.

<div align="center">

**Yours alone. Nearby.** 🔦

</div>
