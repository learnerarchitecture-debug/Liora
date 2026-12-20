# Liora — Implementation Plan

| Field | Value |
|---|---|
| Document | `00-IMPLEMENTATION_PLAN.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Product | Liora |
| Working tagline | *Yours alone. Nearby.* |
| Target platforms | Android, Windows (first release); Linux (next release) |
| Repository home | `liora/` (isolated from the existing workspace projects) |

> **What this document is.** The master execution plan for building Liora. Read it first; the remaining documents in `liora/docs/` are the detailed specifications referenced here.
>
> **What this document is not.** It is not the app yet. No APK, installer, or production code has been built at this stage. This plan is the gate before Phase 1.

---

## 1. Executive Summary

Liora is an offline-first, account-free, peer-to-peer file transfer product for Android, Windows, and Linux. Two nearby devices on the same local network pair using a QR code or an 8-character one-time code, establish a mutually authenticated post-quantum-hybrid encrypted channel, and transfer files directly from sender to receiver. No cloud, relay, account, analytics, or third-party server sits in the path.

The build order requested by the product owner is preserved exactly:

1. **Implementation plan and specifications** — this document set.
2. **Android APK and Windows installer** — internal alpha first, then signed v1.0 release.
3. **Linux packages** — AppImage, `.deb`, and `.rpm`, released after Windows parity.
4. **Hardening and release** — security verification, performance proof, signing, and supply-chain evidence.

### 1.1 Recommended stack (one-line version)

**Rust `liora-core` shared by every platform** + **native Rust desktop UI (`egui`/`eframe` on `wgpu`) for Windows, reused for Linux** + **Flutter Android UI** calling the same Rust core over `flutter_rust_bridge`. Windows has no Flutter, WebView, Electron, or JavaScript runtime: the Windows application and its UI are native Rust.

> **Directive applied:** “for Windows use Rust.” The Windows app is compiled from Rust (UI + core) directly into `Liora.exe`; Android keeps Flutter for its mature camera/share-sheet/accessibility ecosystem, backed by the same Rust core. Linux reuses the Rust desktop application.

### 1.2 Product promises we will measure

| Promise | Engineering definition |
|---|---|
| Private by architecture | Only local/private/link-local network paths. No WAN egress in product code. No accounts, telemetry, ads, or cloud SDKs. |
| Encrypted end to end | TLS 1.3 with hybrid **X25519MLKEM768** key exchange; all pairing, metadata, and file data inside the channel; hybrid device signatures. |
| One sender, one receiver | A pairing offer is single-use and expires in **30.0 s**; first valid claim consumes it atomically; no third device can join with that code. |
| Wire-speed | At least **85–90% of an `iperf3` TCP baseline** on the same link and hardware; see §7 and `07_TRANSFER_PERFORMANCE.md`. |
| Nothing kept in the app | File content never enters app-private storage. Received files go directly to OS-standard folders, auto-sorted by category. App-private state is limited to keys, settings, and optional trusted-device entries. |
| Fully offline | Every core flow works on a LAN with no internet connection, no router DNS, and no captive portal login. |
| Cross-platform | Android ↔ Windows, Android ↔ Android, Windows ↔ Windows, and later Linux in every combination. |

---

## 2. Requirement Interpretation and Locked Decisions

These decisions are the baseline for all other documents. Changing one requires an ADR update (see `13_RISKS_AND_DECISIONS.md`).

| ID | Decision | Rationale |
|---|---|---|
| D-01 | **Working brand: Liora** — pronounced *lee-OR-ah* (/liˈɔːrə/), from Hebrew *or* (light): “my light.” Tagline: **“Yours alone. Nearby.”** | Short, warm, ownable-sounding; “my light” maps to a private beam between two people. Subject to trademark/domain clearance in Phase 0 (task P0-02). |
| D-02 | **Rust 2024 core (`liora-core`) + native Rust desktop UI (`egui`/`eframe` 0.38+ on `wgpu`) for Windows and Linux + Flutter 3.50+ for Android only** | Product owner directive: Windows uses Rust. A pure-Rust desktop app avoids WebView/Electron attack surface, links the core directly (no FFI overhead), and reuses one desktop codebase for Windows and Linux. `egui`/`eframe` gives AccessKit accessibility by default and custom GPU-drawn brand motion; `wgpu` uses DX12 on Windows. Android keeps Flutter for camera, share sheet, and mobile accessibility, bridged to the same Rust core. |
| D-03 | **TLS 1.3 over TCP with parallel data channels** (rustls 0.23+ with `aws-lc-rs`, hybrid X25519MLKEM768) — no custom cryptography | Audited TLS implementation; PQC-hybrid key exchange is available today; TCP is firewall- and Wi-Fi-friendly. QUIC is evaluated post-1.0, not required for v1. |
| D-04 | **Pairing = single-use Offer**, QR (256-bit secret) or 8-character code (40-bit, SPAKE2 RFC 9382), both with a hard 30 s TTL enforced by the host via a monotonic clock | Meets the 30-second expiry and exclusivity requirement while resisting offline guessing of short codes. |
| D-05 | **All file traffic is sender → receiver only** per session; receiver must explicitly accept the manifest | Matches “sender to receiver only”; least privilege; receiver consent is non-negotiable. |
| D-06 | **“Nothing stored in app” = no user content in app storage.** Keys/settings/optional trusted-device entries are the only app-private persistence. Transfer history and filenames are session-memory only | Balances the requirement with the unavoidable need to keep cryptographic identity keys. |
| D-07 | **Received files land in OS public/default folders**, auto-sorted by content type. Android uses MediaStore + SAF (no broad storage permission) | Requirement 3 plus modern scoped-storage compliance. Exact mapping in `08_STORAGE_AND_SORTING.md`. |
| D-08 | **LAN Radar lists all reachable hosts on the chosen local subnet**, regardless of whether they run Liora or hold files. It is consent-based, rate-limited, passive-friendly, and never reads data or tests credentials | Satisfies requirement 11 without turning the app into an offensive security tool. |
| D-09 | **First-time connection always requires a live QR/code offer.** Optional trusted-device reconnection is a post-pairing convenience and never weakens first-contact authentication | Simplicity and safety. |
| D-10 | **Updates are delivered through the project's public GitHub repository** (https://github.com/learnerarchitecture-debug/Liora). The app remains fully offline and performs no background update check or telemetry in v1.0; any update check is explicit and contacts only that repository | Keeps the offline, no-third-party dependency while providing a transparent public release channel. Release and verification details are in `12_BUILD_RELEASE_AND_SIGNING.md`. |
| D-11 | **Android 10+ (API 29+), target API 37; Windows 10 22H2+ / 11 x64; Linux x86_64 Ubuntu 22.04+/24.04 LTS, Debian 12+, Fedora 40+** | Covers current devices; target API 37 includes Android 17 `ACCESS_LOCAL_NETWORK`; avoids legacy storage complexity. |
| D-12 | **English first**, localization-ready from day one; Hindi is the first additional locale after v1.0 | ICU message formatting, no hard-coded strings, RTL-safe layouts from the start. |
| D-13 | **Developer and maintainer: Ayush Gupta.** Official source and update home: the public GitHub repository (https://github.com/learnerarchitecture-debug/Liora) | Product owner directive. Releases, issue tracking, and updates are anchored to that repository; no mirror is authoritative. |

### 2.1 Interpretation notes for ambiguous requirements

| User requirement | How Liora interprets it | Where specified |
|---|---|---|
| “Nothing should be stored in app, fully offline works” | No account/cloud/telemetry; no file content, previews, thumbnails, or transfer history in app-private storage. Temporary partial files live beside the final destination (or as Android pending MediaStore entries) and are removed on completion/cancel/expiry. | `08_STORAGE_AND_SORTING.md`, `14_PRIVACY_SECURITY_AND_USER_GUIDE.md` |
| “Stored in its default folder and categorized by type” | OS-standard public folders (Pictures, Movies, Music, Documents, Downloads) with a `Liora` subfolder, or a user-chosen single root with category subfolders. See the exact per-OS table. | `08_STORAGE_AND_SORTING.md` |
| “Scans local network whether it is storing data or not” | LAN Radar shows every reachable device on the local subnet, including devices that do not run Liora and devices with no files to share. It does not inspect or read their data. | `09_DISCOVERY_AND_LAN_RADAR.md` |
| “Pairing code expires in 30 sec and if connected no other party can connect via that code” | 30 s host-side TTL for both QR and code offers; atomic first-claim consumption; no reconnection with the same code; live offers are revoked on background/lock; each offer maps to exactly one two-party session. | `06_PROTOCOL_SPECIFICATION.md` |
| “Max speed” | Wire-speed: minimal overhead versus `iperf3`, parallel TLS/TCP streams, large credit windows, 4 MiB parts, no compression/re-encoding, 64-bit sizes. Physical link and storage speed remain hard limits. | `07_TRANSFER_PERFORMANCE.md` |

---

## 3. Scope

### 3.1 In scope for v1.0 (Android + Windows)

- First-run setup with no account; optional device alias; minimal permissions explained in context.
- Send: share-sheet entry (Android), drag-and-drop and file/folder picker (Windows), multi-file queue, folders, large files (tested to 100 GB+ with 64-bit offsets).
- Receive: **Show QR & Code** sheet with 30 s countdown, single-use offer, accept/decline manifest with size/type/warnings, background progress.
- Sender-hosted pairing variant (“Let the receiver scan my QR/code”) so either side can host an offer.
- Pairing via QR scan (on-device camera on Android; manual code on Windows when no webcam, optional webcam scan where available) and 8-character code entry.
- Encrypted direct transfer with hybrid PQC TLS 1.3, per-part BLAKE3 verification, whole-file root verification, pause/resume/cancel, in-session reconnect after transient network drops (10-minute grace).
- Auto-classification and saving into default folders.
- LAN Radar for all hosts plus Liora-ready peers.
- Trusted devices (optional, local only) with revocation and “Trusted only” mode.
- Security Center, app lock (biometric/PIN), pairing screen capture shield, “Disconnect & revoke all”.
- Adaptive modern UI with Liora brand motion, light/dark themes, reduced-motion mode, accessibility, English UI.
- Signed release artifacts: Android APK (and AAB if Play distribution is chosen); Windows Setup `.exe` installer (and optional portable zip).

> **Priority gating note:** items in this list that `01_PRODUCT_REQUIREMENTS.md` §7 and `10_AUTOMATION_AND_FEATURES.md` mark **P1** (for example app lock, trusted-device reconnect, and Trusted-only mode) may ship in v1.0 only after all P0 gates pass; otherwise they are deferred to v1.x with the feature off or hidden. P0 items are mandatory for the v1.0 Android + Windows release. See the gating rule in doc 10 §5.

### 3.2 In scope for v1.0 Linux (after Android + Windows)

- Functional parity on Linux desktop: send/receive/pairing, trusted devices, Radar, settings, tray/notifications, portal-native file picking, XDG default directories.
- Packages: AppImage, `.deb`, `.rpm`; x86_64; tested on Ubuntu 24.04 LTS (Wayland and X11), Debian 12, Fedora 40+.
- Secret storage via Secret Service (libsecret) or TPM 2.0 when available, with safe fallback; no root daemon.

### 3.3 Out of scope for v1.0

- Cloud storage, relay, NAT traversal, internet transfers, accounts, sync, or backup.
- iOS, macOS, Android TV, browsers, or AirDrop protocol interoperability.
- Automatic updates, telemetry, crash reporting SDKs, ads, subscriptions.
- Wi-Fi Direct / BLE / NFC transport; USB transport.
- Chat, clipboard sync, or multi-recipient broadcast.
- Offensive network testing, packet capture, credential checks, or traffic interception in LAN Radar.
- Encrypting files at rest after delivery. Transport is E2EE; delivered files rely on OS full-disk encryption (Android FBE, BitLocker, LUKS) if the user wants at-rest protection.
- Advanced automation such as watch folders and scheduled receives (specified in `10_AUTOMATION_AND_FEATURES.md` as v1.1 candidates).

### 3.4 Assumptions

- Devices share a reachable LAN (same Wi-Fi/hotspot/switch/VLAN) without AP/client isolation blocking peer traffic.
- At least one side can display a QR or code and the other can scan or type it. Windows without a camera uses code entry or displays QR for an Android device to scan.
- Users have permission to use the network they are on. LAN Radar must only be used on networks the user owns or is authorized to assess.
- Code-signing identities and store accounts are supplied by the product owner before public release. Development builds can be signed with project test keys.

---

## 4. Delivery Strategy

### 4.1 Vertical slices, security first

We build the Rust core and protocol proof before the polished UI, because every product promise depends on pairing, encryption, exclusivity, and throughput being correct. The UI is developed against a stable core API and a deterministic fake core for screenshots and tests. LAN Radar is built in parallel once discovery primitives exist, but is not allowed to delay the first APK + Windows installer milestone.

### 4.2 Artifact sequence

| Milestone | What is shipped | Audience | Quality gate |
|---|---|---|---|
| **M0 — Plan approved** | This document set, brand board, ADRs, cleared working name | Product owner | Sign-off on scope, brand, and Phase 0 decisions |
| **M1 — Core proof** | Rust core + two-process CLI on Windows and one Android device; loopback/LAN transfer harness | Engineering | Crypto + exclusivity + 10 GB integrity tests pass |
| **M2 — Alpha installables** | First **Android APK** + first **Windows installer** with the complete send/receive/pair/transfer loop | Internal testers (5–15 devices) | Cross-platform transfer of 5 GB folder succeeds; 30 s expiry and single-use proven on device |
| **M3 — Feature-complete beta** | Radar, Trusted Devices, Security Center, settings, automatic sorting, accessibility pass, performance tuning | Wider beta testers | All P0 requirements pass acceptance tests; throughput targets on reference lab |
| **M4 — v1.0 Android + Windows** | Signed release APK + signed Windows Setup; SBOM, checksums, release notes, privacy/security docs | Public release | Security verification complete; external review findings resolved |
| **M5 — Linux v1.0** | AppImage, `.deb`, `.rpm` + signing/checksums; parity matrix complete | Public release | Interop matrix across all three OSes; packaging QA on 3 distros |

### 4.3 Proposed schedule (small cross-functional team)

Baseline team: 3 Rust engineers (2 core/protocol + 1 Rust desktop UI/integrations), 1 Flutter/Android engineer, 1 product/interaction designer (part-time), 1 QA/security engineer (part-time), plus external security review near M4. Calendar weeks from Phase 0 kickoff. Android Kotlin plugin work and desktop Windows-specific integration work are shared between the Flutter engineer and the Rust desktop engineer during their overlap.

| Phase | Weeks | Primary outcome |
|---|---|---|
| Phase 0 — Foundations and approvals | 1 | Toolchains, repo scaffold, ADRs, brand clearance started, UX flows validated |
| Phase 1 — Secure core and pairing proof | 1–4 | Identity, offers, QR/SPAKE2 pairing, TLS 1.3 hybrid channel, framing, exclusivity, CLI proof |
| Phase 2 — Transfer engine and storage | 4–7 | Parallel-stream engine, verification, resume, auto-sort, default-folder commits, discovery |
| Phase 3 — Android app | 6–10 | Full Android UI, QR scanner, foreground service, share sheet, permissions, brand motion |
| Phase 4 — Rust desktop app (Windows) | 7–12 | Native Rust `egui`/`eframe` UI, tray/taskbar/notifications, firewall rule, installer, DPAPI/TPM protection |
| Phase 5 — LAN Radar | 9–12 | All-host scan engine and UI on Android + Windows with safety guardrails |
| Phase 6 — Hardening and v1.0 release | 12–16 | Fuzzing, fault injection, performance proof, external review, signing, release (M4) |
| Phase 7 — Linux v1.0 | 15–19 | Linux runner, XDG storage, packaging, interop, release (M5) |
| Phase 8 — Post-1.0 roadmap | 20+ | v1.1 automation/features, Linux hardening, optional CLI, QUIC evaluation |

**M2 alpha installables target: end of Week 11–12.** M4 Android+Windows v1.0: end of Week 16. M5 Linux v1.0: end of Week 19.

**Solo-developer reality check:** with one full-time engineer, the same scope is realistically **28–36 weeks** to M5, plus external security review. The plan is sequenced so the build order still holds, and M2 can be reached in roughly Week 14–16 solo.

### 4.4 Workstreams

| Workstream | Owner | Outputs |
|---|---|---|
| Core protocol & crypto | Rust engineer A | `liora-core` identity, offers, TLS, PAKE, framing, tickets, state machine |
| Transfer, storage, discovery, radar | Rust engineer B | engine, BLAKE3 verification, storage writer, mDNS/UDP, OS host tables, radar |
| Android UI & platform plugins | Flutter/Android engineer + Kotlin | screens, QR scanner, foreground service, MediaStore/SAF, share intent, haptics |
| Rust desktop UI & platform integrations | Rust desktop engineer | `egui`/`eframe` app shared by Windows and Linux, brand motion, tray, notifications, taskbar progress, native dialogs, Windows services, Linux desktop integration |
| Brand, UX, docs | Designer (part-time) | design system, motion specs, copy, accessibility, store assets |
| Quality & security | QA/security (part-time) + external reviewer | test plan, fuzzing, fault injection, benchmark lab, pentest coordination, SBOM |

---

## 5. Phase Details and Exit Criteria

### Phase 0 — Foundations and approvals (Week 1)

**Tasks**
- P0-01 Finalize product decisions: distribution channels (sideload/Play for Android; direct installer/Microsoft Store for Windows), license, signing ownership, supported locales.
- P0-02 Start trademark and domain clearance for **Liora** (software classes 9 and 42; `.app` / `.io` / `getliora.com` availability). Confirm or execute fallback brand plan before public store listings; internal codename remains usable during development.
- P0-03 Provision toolchains: Rust stable (MSVC toolchain; edition 2024), Visual Studio 2022 Build Tools with MSVC + Windows SDK (linker and native build dependencies for `eframe`/`wgpu`/`aws-lc-rs`; no C++ app code planned), Inno Setup 6, Flutter 3.50.x, Dart, Android SDK API 37 + build-tools + NDK, JDK 17/21. Linux CI runners (Ubuntu 24.04) for the Rust desktop build and packaging later.
- P0-04 Create repo structure: `core/` (Rust workspace: `liora-core`, `liora-cli`), `desktop/` (Rust `egui`/`eframe` app for Windows and Linux), `android/` (Flutter app + Kotlin plugins), `brand/`, `docs/`, `installer/windows/`, `ci/`. Set up CI with format, lint, test, dependency audit, SBOM generation.
- P0-05 Write ADRs for the open technical choices (PAKE library/group, CBOR vs protobuf final, `egui`/`eframe` version pin and desktop theming approach, Windows storage crypto source, QR decoder crate, desktop animation approach, installer tool). Defaults are already specified in the docs; ADRs confirm exact crates/versions.
- P0-06 Build a test lab inventory: 2–3 Android phones (one mid-range, one flagship, one older API 29/30), 2 Windows PCs (one with Wi-Fi 6, one with 1 GbE), a Wi-Fi 6 router with a guest/client-isolation network, a Linux machine or VM, and a 10 GbE/NVMe benchmark rig if available.

**Exit criteria:** docs approved; CI green on empty scaffold; toolchains and device lab ready; brand clearance underway; signing plan agreed.

### Phase 1 — Secure core and pairing proof (Weeks 1–4)

**Build**
- Device identity: hybrid Ed25519 + ML-DSA-65 keypair, wrapped by the OS-protected key provider; OS-specific providers behind a `KeyProtector` trait (dev file provider for tests only).
- Offer manager: 256-bit QR secret; 8-character code (`Crockford Base32`, 40 bits); TTL 30 s; max 5 attempts per offer; per-IP and global rate limits; atomic state machine `Open → Claimed → Consumed | Expired | Revoked`; monotonic deadlines; zeroization.
- TLS 1.3 listener/client with rustls + `aws-lc-rs`: X25519MLKEM768 required, ALPN `liora-ctrl/1` and `liora-data/1`, self-signed ephemeral certs, channel binding via TLS exporter, QR key confirmation and SPAKE2 code flow, hybrid identity signatures over the transcript.
- Framing and control envelope; error taxonomy; local-only peer validation (same-subnet/private address checks).
- `liora-cli` proof harness and deterministic tests, including paused-time TTL tests and concurrent claim races.

**Exit criteria**
- Automated tests prove: offer expires at 30 s (±1 tick); first claim wins; 64 concurrent valid claims yield exactly one session; a consumed/expired code never yields a session; wrong-code rate limits lock after 5 attempts; QR replay and MITM proxy fail; hybrid group is negotiated and asserted in tests.
- Protocol fuzz targets compile and run on framing/manifest/QR parsers; no panics on malformed inputs.
- Crypto spike confirms maintained SPAKE2 implementation against RFC 9382 test vectors; ADR signed off. If no acceptable library exists, manual-code pairing is reduced to QR-only or uses a vetted alternative approved by security review — never a home-grown PAKE.

### Phase 2 — Transfer engine, storage, discovery (Weeks 4–7)

**Build**
- Manifest exchange, receiver consent gate, storage preflight (free space, name sanitization, category mapping, dangerous-file warnings).
- Sender engine: 4 MiB parts, BLAKE3 per-part + file root, 4 data channels (auto 2–8), 64-bit offsets, credit window 8 parts/stream, large I/O buffers, bounded queues, backpressure.
- Receiver engine: pending temp writes, per-part and root verification, atomic publish/rename, MediaStore `IS_PENDING` flow, SAF variant, cleanup and orphan sweep.
- Pause/resume/cancel; in-session reconnect with 10-minute resume grace and one-time data tickets; network-loss behavior.
- Discovery: mDNS `_liora._tcp.local.` plus broadcast fallback; rotating ephemeral discovery ID; no secrets in TXT records.
- CLI end-to-end tests: 2 processes on loopback and across two lab machines; 10 GB and 100 GB runs; kill/restart/cleanup tests.

**Exit criteria**
- 20 GB folder transfer completes with matching BLAKE3 roots; corrupted part rejected; path-traversal corpus blocked; zero bytes of file content in app-private directories (verified by before/after filesystem audit).
- Throughput on 1 GbE ≥ 110 MB/s and app overhead ≤ 10% vs `iperf3` on the reference lab (final numbers confirmed in Phase 6).
- Temp files always cleaned on cancel/crash-next-launch; pending MediaStore entries unpublished on failure.

### Phase 3 — Android app (Weeks 6–10)

**Build**
- Flutter feature UI: onboarding, Home, Send, Receive, pairing sheet, QR scanner, manifest accept, transfer progress, completion, Trusted Devices, Security Center, Settings, Radar shell.
- Kotlin plugins: `ACCESS_LOCAL_NETWORK` runtime request (API 37), `NEARBY_WIFI_DEVICES`, multicast lock, foreground service type `dataSync` with progress notification and graceful pause at the 6-hour background limit, share-sheet intent, MediaStore/SAF adapters, Keystore-wrapped identity key, biometric app lock, `FLAG_SECURE` on pairing screens, `setFilterTouchesWhenObscured` on accept actions.
- Brand motion with reduced-motion support; dark/light themes; accessibility semantics; haptic patterns.
- QR scanning on-device (no photo saved; no Google Play Services dependency required — `zxing-cpp` or equivalent via Rust/native).
- Internal signed APK from CI (`Liora-<version>-alpha.apk`), installed on physical devices.

**Exit criteria:** Android-to-Android and Android-to-Windows (against CLI/desktop build) send/receive/pair flows pass; app works in airplane mode with Wi-Fi only and no internet; permissions each requested in context; background transfer survives screen-off; ANR/crash-free smoke run.

### Phase 4 — Rust desktop app (Windows) and installer (Weeks 7–12)

**Build**
- Native Rust desktop shell in `desktop/` using `egui`/`eframe` 0.38+ on `wgpu` (DX12 on Windows): left rail navigation, responsive window, custom-drawn title bar, GPU-rendered Liora brand motion, shared with Linux from the start. No Flutter, WebView2, Electron, or JavaScript runtime on Windows.
- `liora-core` is linked directly as a Rust library (no FFI boundary for core logic); the UI never owns keys or raw file buffers. Long-running core tasks run on Tokio and communicate with the UI through bounded channels and immutable snapshots.
- Windows integrations via the `windows` crate and focused desktop crates: system tray (`tray-icon`), Windows toast notifications with Accept/Decline/Open folder, taskbar progress (`ITaskbarList3`), native file/folder dialogs (`rfd`), drag-and-drop (egui), single-instance activation, optional Explorer “Send with Liora” context-menu entry, launch-at-login off by default.
- Windows credential protection: DPAPI (per-user) and TPM-backed CNG key where available; fallback documented. Pairing screens set `WDA_EXCLUDEFROMCAPTURE` where supported; Accept buttons remain unresponsive while obscured by another window.
- Known Folder storage, long-path-safe I/O, Mark-of-the-Web on received files where applicable, dangerous-type warnings, Explorer reveal / open folder.
- Windows Firewall rule scoped to `Liora.exe` and **Private profile only**, added by the installer (with user consent) plus in-app status/diagnostics.
- Inno Setup 6 installer (offline, per-machine Program Files, uninstaller, optional launch-at-login off by default) producing `Liora-Setup-<version>-x64.exe`; unsigned CI alpha first, Authenticode-signed release later. Optional portable ZIP.
- Windows webcam QR scan is optional (`nokhwa` + on-device QR decoder); code entry and displaying QR are mandatory.
- Accessibility baseline through `egui`/`eframe` AccessKit (enabled by default) with keyboard navigation and focus order verified against Windows UI Automation/Narrator.

**Exit criteria:** clean Windows 10 22H2 and Windows 11 VMs install, pair, transfer 10 GB, uninstall without residue outside app data; Windows ↔ Android parity; AccessKit tree exposes every control with an accessible name; first **M2 alpha APK + Windows installer** published internally.

### Phase 5 — LAN Radar (Weeks 9–12)

**Build**
- Rust scanner engine with per-OS host tables: Windows `GetIpNetTable2` + ICMP + local mDNS/SSDP hints; Linux netlink/ARP + ICMP + mDNS/SSDP; Android NsdManager/multicast + bounded TCP liveness probes (no ARP access).
- Scope guard: only local subnet of the selected interface, private/link-local ranges, max host cap, user-triggered, rate-limited, no WAN, no packet capture, no credentials, no exploits.
- Radar UI (radial sweep + list), Liora/Other badges, sanitized labels, offline OUI vendor database, “Why can’t I see devices?” diagnostics.
- Android 17 local-network permission handling; Windows Network Profile (Private vs Public) checks; AP-isolation hints.

**Exit criteria:** test LAN with router, Windows PCs, Android phones, printer, and a non-Liora device lists all reachable hosts with correct badges; no scan runs automatically on network change; scan on a `/24` completes within 5 s; emergency-stop/cancel works; no out-of-subnet packets observed in packet capture.

### Phase 6 — Hardening, verification, v1.0 Android + Windows (Weeks 12–16)

**Build & verify**
- Full test plan execution (`11_TEST_AND_SECURITY_VERIFICATION.md`): unit, integration, property, fuzz, fault injection, performance, interoperability, accessibility, localization smoke, battery/thermal.
- External security review / penetration test of protocol and apps; resolve findings; publish summary in release notes.
- Supply chain: pinned dependencies, `cargo-deny`, `cargo-vet` where feasible, CodeQL/Semgrep, secret scanning, SBOM (CycloneDX), checksums, signed release artifacts, reproducible-build checks for Rust core.
- UX polish, copy review, accessibility audit, error-state QA, perf profiling on target devices.
- Release docs: README, quick start, privacy policy, security policy, FAQ, troubleshooting, changelog.

**Exit criteria (v1.0 gate)**
- Every P0 requirement in `01_PRODUCT_REQUIREMENTS.md` passes acceptance.
- All critical/high security findings closed; no open high-severity dependency advisories without documented acceptance.
- Throughput targets and 30 s exclusivity proven in lab and recorded.
- Signed APK and signed Windows installer verified on clean machines; SHA-256 checksums and signatures published with SBOM.
- **M4 v1.0 Android + Windows released.**

### Phase 7 — Linux v1.0 (Weeks 15–19)

**Build**
- Reuse the Rust `desktop/` `egui`/`eframe` application (no separate Linux UI stack); add Linux-specific modules behind `#[cfg(target_os = "linux")]` and feature-gated dependencies.
- Desktop integration: StatusNotifier/AppIndicator tray (`ksni` or `tray-icon`), `notify-rust` notifications, XDG desktop portal file pickers (`ashpd`) and drag-and-drop, XDG user directories, Wayland + X11 (winit backend), single-instance activation over D-Bus.
- Secret storage: Secret Service via libsecret (`secret-service`/`keyring`) or TPM 2.0 via tpm2-tss when available; fallback file with `0600` permissions and explicit warning.
- Packaging: AppImage, `.deb`, `.rpm`; desktop entry, hicolor icons, MIME handler for `liora://` deep links, optional `liora-cli` binary (built from the same workspace); CI builds on Ubuntu 24.04. No root daemon, no automatic firewall changes; provide ufw/firewalld guidance and in-app diagnostics.
- Interop and performance test pass across Android, Windows, and Linux.

**Exit criteria:** packages install and run on Ubuntu 24.04 (Wayland + X11), Debian 12, Fedora 40+; all OS-pair combinations pass the interop matrix; AccessKit/AT-SPI works on at least one screen reader smoke test; signed artifacts + checksums + SBOM published.

### Phase 8 — Post-1.0 (v1.1+)

Prioritized from `10_AUTOMATION_AND_FEATURES.md`: resume across app restarts, trusted-auto-accept rules, folder drop zones, optional CLI on Windows/Linux, Linux Flatpak, additional locales, QUIC transport evaluation, optional USB/NFC out of scope until validated, enterprise policy templates.

---

## 6. Work Breakdown Structure

| Epic | Scope | Primary docs | Phase |
|---|---|---|---|
| E-01 Brand & UX foundation | Brand assets, tokens, components, motion, accessibility | 02, 03 | 0, 3–5 |
| E-02 Crypto identity & trust | Device keys, OS wrapping, trusted devices, revocation | 05 | 1, 4, 7 |
| E-03 Offer & pairing | QR, code, SPAKE2, TTL, single-use, rate limits, channel binding | 05, 06 | 1 |
| E-04 Secure transport & protocol | TLS 1.3, ALPN channels, tickets, framing, control messages | 04, 06 | 1 |
| E-05 Transfer engine | Streaming, parallel streams, credits, BLAKE3, pause/resume/cancel | 07 | 2 |
| E-06 Storage & auto-sort | Classification, path safety, default folders, MediaStore/SAF, atomic commit | 08 | 2–4, 7 |
| E-07 Discovery | mDNS/UDP, rotating aliases, visibility modes | 09 | 2 |
| E-08 LAN Radar | Host discovery per OS, safety limits, UI | 09 | 5 |
| E-09 Android app | UI, plugins, permissions, FGS, share sheet, QR scanner | 03, 12 | 3 |
| E-10 Rust desktop app (Windows) | `egui`/`eframe` UI, brand motion, tray, notifications, taskbar progress, installer, firewall, DPAPI/TPM | 02, 03, 12 | 4 |
| E-11 Rust desktop app (Linux) | Linux integration modules, Secret Service/TPM, packaging, CLI, AccessKit/AT-SPI | 03, 12 | 7 |
| E-12 Trusted devices & automation | Local trust store, rules, feature catalog | 05, 10 | 4–6, 8 |
| E-13 Quality & security | Tests, fuzzing, benchmarks, audits, SBOM | 11, 12 | 1–7 |
| E-14 Docs & release | User docs, policies, store assets, release notes | 12, 14 | 6–7 |

---

## 7. Performance and Quality Targets

| Metric | Target | Verification |
|---|---|---|
| 1 GbE throughput | ≥ 110 MB/s (≥ 88% of line rate); ≥ 90% of `iperf3` baseline | Lab benchmark, 20 GB transfer |
| 2.5 GbE throughput | ≥ 250 MB/s with NVMe on both ends, 4–8 streams | Lab benchmark |
| 10 GbE stretch | ≥ 1.0 GB/s with 8 streams and NVMe | Lab benchmark, report honestly |
| Wi-Fi 6 (2×2, 160 MHz, clean channel) | ≥ 85% of `iperf3` baseline; absolute floor 60 MB/s | Device lab |
| Android internal storage | ≥ 80% of `iperf3` baseline where CPU/storage allow | Phone lab |
| High-RTT/high-BDP Wi-Fi | ≥ 85% of TCP baseline; parallel streams engaged | `tc netem` / shaped AP |
| Desktop UI capability | AccessKit exposes all controls; 60+ fps; IME/input, DPI scaling, and Narrator smoke tests pass | `egui` desktop QA in Phase 4/6 |
| CPU during 1 GbE transfer | ≤ 1 full core per side on reference i5/modern phone | Profiler |
| Pairing latency | ≤ 3 s from scan/enter to mutually authenticated session on LAN | Instrumented runs |
| Offer TTL accuracy | 30.0 s ± 0.25 s; zero post-expiry successes | Deterministic tests + device tests |
| Idle CPU / memory | < 1% idle CPU; < 150 MB RSS desktop, < 120 MB mobile | Profiler |
| UI frame rate | 60 fps minimum on mid-range Android; 120 Hz-capable on desktop | DevTools frame profiling |
| App size (guide) | Android APK ≤ 55 MB universal / ≤ 35 MB per ABI; Windows installer ≤ 90 MB | CI artifact report |
| Reliability | No crash across full acceptance run; 99.9% part integrity | Test suite |

Detailed methods, baseline methodology, and tuning knobs are in `07_TRANSFER_PERFORMANCE.md`.

---

## 8. Quality Gates and Definition of Done

A work item is done only when:

- Code is formatted, lint-clean, reviewed by a second engineer, and merged through CI.
- Unit tests cover new logic; security-relevant changes include negative tests; protocol changes update the spec and test vectors.
- No plaintext file content, file names, pairing codes, or keys appear in logs, analytics, crash output, or notifications beyond the minimum required UI.
- `unsafe` Rust is forbidden in `liora-core` unless explicitly approved by ADR and reviewed (`#![forbid(unsafe_code)]` in core crates); FFI boundary code is isolated and reviewed.
- Dependency additions are license-checked and recorded in the SBOM; cryptography crates require security review.
- UI changes include light/dark, reduced-motion, large-font, and keyboard/screen-reader checks where applicable.
- Feature flags and protocol versioning rules are respected (no silent breaking changes within protocol v1).
- Documentation is updated in the same change when behavior or user-visible text changes.

**Security gates by milestone**

| Gate | Requirement |
|---|---|
| G1 — Core proof (M1) | Threat model reviewed; exclusivity tests pass; crypto library choices recorded; no custom crypto |
| G2 — Alpha installables (M2) | No plaintext metadata outside authenticated channel after pairing; QR/code screens capture-protected; all file writes path-safe; permission prompts contextual |
| G3 — Beta (M3) | Fuzzers running in CI; dependency audit clean or accepted; performance within 10% of target; accessibility baseline |
| G4 — v1.0 (M4) | External security review; signed artifacts; SBOM + checksums; privacy/security docs published; incident/response contacts documented |
| G5 — Linux (M5) | Packaging QA across 3 distros; Secret Service/TPM fallback tested; no root daemon |

---

## 9. Budget, Accounts, and Operational Needs

| Item | Needed by | Notes |
|---|---|---|
| Android release keystore + Play Console (optional) | M2 internal signing; M4 release | Sideload APK requires only release signing key; Play adds AAB, data-safety declaration, local-network permission declaration (Play policy effective Oct 2026) |
| Windows code-signing certificate or Azure Trusted Signing | M4 | Expected ~US$200–500/year depending on certificate type/account; avoid unsigned public installers |
| Domain and trademark clearance for Liora | M4 public listing | Legal search and registration budget varies by jurisdiction; fallback brand if blocked |
| GitHub/Actions or equivalent CI runners | Phase 0 | Linux packaging uses Linux runners; macOS not needed |
| Test devices and Wi-Fi 6 router, 2.5/10 GbE lab if available | Phase 0 | At minimum: 3 Android devices, 2 Windows PCs, 1 Linux target, 1 router that supports client isolation for negative tests |
| External security review | M4 | Scope: protocol design, Rust core, Android/Windows apps, LAN Radar safety; budget 1–3 weeks of reviewer time |

---

## 10. Key Risks (Top 9)

Full register in `13_RISKS_AND_DECISIONS.md`.

| Risk | Impact | Mitigation |
|---|---|---|
| Android 17 local-network permission and OEM background killers break discovery/transfer | High | Target API 37; declare `ACCESS_LOCAL_NETWORK`; contextual permission flow; foreground service + graceful pause/resume; test on OEM devices |
| Android 15+ 6-hour `dataSync` FGS limit interrupts very long background transfers | Medium | Foreground UI resets window; pause and prompt resume when limit hit; test large slow-link transfer |
| Performance below wire-speed on high-BDP/high-bandwidth links | Medium | Parallel TLS/TCP streams, large credit windows, IO_URING/overlapped I/O evaluation, benchmark early in Phase 2 |
| `egui` immediate-mode UI gaps (IME, complex text, screen-reader semantics, polish vs Flutter) | Medium | AccessKit enabled by default; semantic widgets built and tested with Windows UI Automation/Narrator; custom-painted controls include labels/roles; two-week UX spike at start of Phase 4; fallback is Slint (royalty-free desktop license) behind the same UI-agnostic core API, not a rewrite of core |
| PAKE library gap or immature PQC tooling | High | Crypto spike in Phase 1 with RFC 9382 vectors; rustls 0.23+ hybrid already mainstream; QR-only fallback for manual code if library unacceptable |
| “Liora” trademark/domain conflict | Medium | Clearance in Phase 0; internal codename usable during development; rename via single token file before public release if needed |
| Windows firewall/private-network friction causes “can’t find device” | High | Installer adds Private-profile program rule; in-app diagnostics; clear guidance; test on clean Windows VMs with Public/Private profiles |
| LAN Radar is abused or seen as port scanner | High | Strict local-subnet scope, user-triggered, rate-limited, no banner grabbing/credentials/exploits, safety notice, security review |
| Scope creep delays first installables | Medium | M2 alpha gate at Week 11–12; Radar and automation cannot block the core send/receive loop |

---

## 11. Decisions Requested From the Product Owner

These do not block starting Phase 0 engineering, but are needed before the listed milestones:

| # | Decision | Needed by | Recommended default |
|---|---|---|---|
| 1 | Approve working brand **Liora** and tagline, and authorize trademark/domain clearance | Phase 0–1 | Approve; clear before public release |
| 2 | Distribution channels beyond direct downloads (Google Play, Microsoft Store) | Phase 0 | Direct APK + direct signed Setup `.exe` for v1.0; stores deferred to a later release |
| 3 | License model (proprietary vs. open source such as GPL-3.0, Apache-2.0, or MPL-2.0) | Before public release | Decide in Phase 0; docs currently assume no license file yet |
| 4 | Code-signing ownership: who holds the Android keystore and Windows signing certificate? | M2/M4 | Product owner organization holds; CI uses secret vault/HSM |
| 5 | First locales after English | Phase 3 | Hindi as first additional locale |
| 6 | External security review budget | Phase 6 | Approve independent review before v1.0 public release |
| 7 | Target Windows architectures for v1.0 | Phase 4 | x64 first; ARM64 follow-up |

---

## 12. Immediate Next Steps After Approval

1. Product owner signs off on this plan and the seven decisions above.
2. Phase 0 begins: provision toolchains and CI, create repo scaffold, start trademark/domain clearance, confirm ADRs.
3. Phase 1 begins: build and test the Rust core pairing/transport proof before UI polish.
4. First installables (M2) are produced at Week 11–12: `Liora-<version>-alpha.apk` and `Liora-Setup-<version>-x64.exe`.
5. v1.0 Android + Windows at Week 16; Linux v1.0 at Week 19.

---

*End of `00-IMPLEMENTATION_PLAN.md`. Start here; then read `01_PRODUCT_REQUIREMENTS.md` through `14_PRIVACY_SECURITY_AND_USER_GUIDE.md`.*
