# Liora — Product Requirements

| Field | Value |
|---|---|
| Document | `01_PRODUCT_REQUIREMENTS.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Depends on | `00-IMPLEMENTATION_PLAN.md` |

---

## 1. Product Vision

**Liora** is the private, nearby way to move files between your own devices and people next to you. Open the app, show or scan a code, choose files, and send — directly over the local network, encrypted end to end, with no account, cloud, relay, or internet connection required.

**Tagline:** *Yours alone. Nearby.*

**Developer and maintainer:** Ayush Gupta. **Official home:** the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora) is the only official source for source code, releases, and updates; the app never contacts it automatically in v1.0.

**Product positioning:** AirDrop-style simplicity with cross-platform reach (Android, Windows, Linux), an explicit 30-second one-time pairing ritual, auditable post-quantum-ready encryption, wire-speed large-file transfer, and a calm, modern interface.

### 1.1 Product principles

1. **Direct by default.** No third party is ever in the data path.
2. **Consent is visible.** Every receive requires a deliberate Accept; pairing codes live 30 seconds and work once.
3. **Nothing kept in the app.** Content goes straight to standard user folders, sorted by type.
4. **Speed is a feature.** The app must not be the bottleneck on the link.
5. **Security is legible.** The UI shows the protection status in plain language, without fake “military-grade” claims.
6. **Works offline, everywhere.** Every core flow works with no internet, no account, no cloud dependency.
7. **One protocol, native experiences.** Shared Rust core/protocol; Windows and Linux use a native Rust UI; Android uses Flutter.

---

## 2. Users and Jobs to Be Done

| Persona | Situation | Job to be done |
|---|---|---|
| **Mobile creator** | Shot 4K video on phone; needs it on Windows editing PC | Move 20–100 GB quickly and intact without a cable, cloud, or quality loss |
| **Privacy-conscious professional** | Legal/finance/health documents between phone and work PC on office Wi-Fi | Send confidentially, know exactly who received it, leave no app copy or cloud trail |
| **Home / family user** | Wants photos on the family PC or a movie on a phone | Scan a code, accept, find files in Pictures/Videos automatically |
| **IT / security-minded user** | Untrusted or isolated LAN; needs to see what else is on the network | Verify encryption, see all local hosts via LAN Radar, control trusted devices |
| **Offline field user** | Remote site or travel hotspot with no internet | Everything still works on a local hotspot or router without WAN |

### 2.1 Explicit non-users / anti-personas

- Users wanting cloud backup, link sharing over the internet, chat, or remote control.
- Attackers or users seeking to scan networks they do not own, intercept traffic, or test credentials. LAN Radar is intentionally not an offensive tool.

---

## 3. User Stories (Primary)

| ID | Story | Priority |
|---|---|---|
| US-01 | As a receiver, I open Receive and show a QR code and 8-character code that expire in 30 seconds. | P0 |
| US-02 | As a sender, I scan the receiver’s QR or type the code to establish an authenticated connection. | P0 |
| US-03 | As a receiver, when a sender connects I see the file list and total size before anything is written, and I tap Accept. | P0 |
| US-04 | As a sender, I select files/folders and send them to the paired receiver; I see speed, progress, and ETA. | P0 |
| US-05 | As a user, after a code expires or is used, I cannot reuse it; I must generate a new one. | P0 |
| US-06 | As a receiver, files land automatically in standard folders sorted into Images, Videos, Audio, Documents, Archives, Apps, and Other. | P0 |
| US-07 | As a user, I can send Android→Windows, Windows→Android, Android→Android, and Windows→Windows. | P0 |
| US-08 | As a user, everything works with only a LAN/hotspot and no internet. | P0 |
| US-09 | As a user, I open LAN Radar and see every reachable host on my current network, including devices not running Liora. | P0 |
| US-10 | As a security-minded user, I see the session protection (hybrid PQC, direct, verified) and can disconnect/revoke everything. | P0 |
| US-11 | As a returning user, I can optionally trust a device and reconnect without a new code, verified by stored keys. | P1 |
| US-12 | As a user on Windows, I get a native Rust app with tray, notifications, taskbar progress, and an offline installer. | P0 |
| US-13 | As a user on Linux, I get the same native Rust desktop app with AppImage/deb/rpm packages. | P0 (M5) |
| US-14 | As a user, I can pause, resume, cancel, and survive a brief Wi-Fi drop without restarting the whole transfer. | P0 |
| US-15 | As a user with low vision or motor impairments, I can navigate by keyboard/screen reader, with reduced motion and large text. | P0 baseline |

---

## 4. Requirement Traceability to the Original Brief

| Original requirement | Liora requirements | Primary docs | Milestone |
|---|---|---|---|
| 1. All shared data secure/encrypted, no third-party interference | FR-SEC-01…12, NFR-SEC-01…10 | 05, 06 | M1, M2, M4 |
| 2. Max/high-speed transfer for big files | FR-XFER-01…10, NFR-PERF-01…08 | 07 | M1, M2, M3 |
| 3. Stored in default folder, categorized by type (images, docs, etc.) | FR-STORE-01…10 | 08 | M2 |
| 4. Nothing stored in app; fully offline | FR-PRIV-01…07, FR-OFF-01…04 | 08, 14 | M2 |
| 5. Scan on same network, pairing codes, QR codes | FR-PAIR-01…11, FR-DISC-01…06 | 06, 09 | M1, M2 |
| 6. Pairing code expires in 30 s; once connected no other party can use it | FR-PAIR-04…08 | 06 | M1 |
| 7. More security features, automation, additional features | §7 feature catalog (summary), full in doc 10 | 10 | M3, M4, M8 |
| 8. Modern name, full branding, animation on every platform | BR-01…10 (doc 02), UX motion (doc 03), `brand/` assets | 02, 03 | M0, M2, M3 |
| 9. Same-platform sharing like AirDrop | FR-INTEROP-01…03 | 04, 06 | M2, M4 |
| 10. Modern UI on every platform | FR-UX-01…12, NFR-UX-01…08 | 03 | M3 |
| 11. Scans local network regardless of data storage | FR-RADAR-01…10 | 09 | M3 |
| Deliverable order: plan → APK + Windows installer → Linux | Milestones M0 → M2 → M4 → M5 | 00, 12 | — |
| Directive: Windows uses Rust | D-02: native Rust desktop app (`egui`/`eframe`); no Flutter/WebView on Windows | 00, 04 | M2, M4 |

---

## 5. Functional Requirements

Priority: **P0** = required for v1.0 (Android + Windows), **P1** = strongly desired in v1.x, **P2** = later. “M5” marks Linux parity.

### 5.1 Onboarding and identity

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-ONB-01 | First launch requires no account, email, phone number, or network connection. | P0 | Clean install reaches Home fully offline with zero sign-in fields. |
| FR-ONB-02 | Generate a random default alias (e.g., “Quiet Falcon 42”) from a bundled wordlist; user may rename it locally. Alias is not a stable device ID. | P0 | Two installs get unrelated aliases; editing is local-only. |
| FR-ONB-03 | Explain privacy model and permissions in plain language before requesting Android local-network, camera, notification, and optional biometric permissions; desktop explains Private-network firewall status. | P0 | Every runtime permission is requested in context with a “why” screen; denial leaves unrelated features usable. |
| FR-ONB-04 | Generate device identity keys on first run; store private keys only wrapped by an OS-protected key provider. | P0 | No plaintext private key on disk; identity persists across launches. |
| FR-ONB-05 | Onboarding can be completed in under 60 seconds and is skippable after the privacy summary. | P0 | Usability test. |

### 5.2 Pairing offers (QR and code)

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-PAIR-01 | User can create a single-use pairing offer by explicit action (“Show QR & code”) on either host role: receiver waiting for a sender, or sender inviting a receiver to scan. | P0 | Offer displays QR + 8-char code + 30.0 s countdown. |
| FR-PAIR-02 | Code alphabet is Crockford Base32 (excluding ambiguous characters), 8 characters shown as `XXXX-XXXX`, generated from a CSPRNG (≥40 bits). | P0 | Statistical test of generator; UI formatting; no dictionary words. |
| FR-PAIR-03 | QR encodes protocol version, role, offer ID, host local IP(s)/port, TLS cert fingerprint, 256-bit one-time secret, and capabilities; no file names or content. | P0 | Decoded QR schema test; size fits reliable QR version; secrets never logged. |
| FR-PAIR-04 | Offer hard-expires **30 seconds** after creation; expiry is enforced by the host with a monotonic clock, not by client time. | P0 | After 30 s, valid connections/claims are rejected with a uniform pre-auth error; tests with paused time and real devices. |
| FR-PAIR-05 | Offer is single-use and atomically consumed by the first valid claimant. Once consumed, no second party can join with that QR/code, including while the first session is still active or if it later drops. | P0 | 64-way concurrent claim test yields exactly one session; subsequent attempts fail; claimed offer disappears from discovery. |
| FR-PAIR-06 | Expired, claimed, revoked, or unknown offers return the same generic pre-authentication error; after authentication errors may be specific. | P0 | Protocol tests inspect identical error bytes/status. |
| FR-PAIR-07 | Maximum 5 wrong code attempts per offer; per-IP and global token-bucket rate limits; failures incur small delaying/backoff and lock the offer. | P0 | Attempt tests; brute-force simulation blocked; UI shows “Too many attempts — generate a new code.” |
| FR-PAIR-08 | Creating a new offer invalidates the previous open offer immediately. Leaving the app, locking the screen, screen capture, or app background invalidates live offers. | P0 | Lifecycle tests on Android and Windows. |
| FR-PAIR-09 | QR scanning happens on-device; camera frames are never stored or transmitted. Manual code entry is always available. | P0 | File-system/network audit shows no image or frame egress. |
| FR-PAIR-10 | After authentication, both sides show a human-readable verification phrase (e.g., “amber-fox-42”) and peer alias; optional “Trust this device” saves pinned keys. | P0 | Both screens show identical phrase; derived from TLS exporter + confirmed keys. |
| FR-PAIR-11 | Trusted-device reconnect requires stored key authentication and receiver Accept; “Trusted only” mode blocks first-time pairing offers unless disabled. | P1 | Unknown device cannot connect in Trusted-only mode; forgetting a device revokes access. |

### 5.3 Discovery and LAN Radar

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-DISC-01 | Discover Liora peers on the selected LAN interface via mDNS (`_liora._tcp.local.`) with UDP broadcast fallback; no WAN discovery. | P0 | Peers appear within 2 s on lab LAN without internet. |
| FR-DISC-02 | Discovery beacons contain only protocol version, rotating ephemeral discovery ID, alias, role, visibility, and capability flags. No pairing secrets, stable hardware IDs, or owner names. | P0 | TXT/packet capture audit. |
| FR-DISC-03 | Visibility modes: Hidden (no beacons), Available (advertises idle), Pairing (offer open), Transferring. Pairing requires an explicit offer. | P0 | Mode transitions reflected in packets. |
| FR-DISC-04 | Listener exists only while needed (offer open or receiving/trusted mode enabled); it closes and unregisters when idle/hidden. | P0 | Socket audit; no listening ports when Hidden and no active session. |
| FR-RADAR-01 | LAN Radar scans **all reachable hosts** on the selected local subnet and shows both “Liora” and “Other device” entries, including devices not running Liora and devices with no data to share. | P0 | Lab network with router, PCs, phones, printer, non-Liora device lists all reachable hosts. |
| FR-RADAR-02 | Radar is user-triggered when the screen opens; no background/automatic scanning on network change; Cancel stops promptly. | P0 | Packet capture after leaving Radar shows no scan traffic. |
| FR-RADAR-03 | Scope guard: only addresses inside the selected interface’s local subnet (RFC1918 / RFC4193 ULA / link-local); never public/WAN/loopback; host cap with confirmation for large subnets. | P0 | Out-of-scope packet count is zero; unit tests for CIDR guard. |
| FR-RADAR-04 | Methods limited to OS neighbor/ARP tables, ICMP echo where permitted, bounded TCP connect liveness probes, and passive/local mDNS/SSDP hints. No packet capture/promiscuous mode, no banners, no login attempts, no exploits, no data reads. | P0 | Code review + packet capture review; no credential/HTTP requests beyond connection setup; no payloads. |
| FR-RADAR-05 | Rate limits: bounded concurrency (default 32 probes), short timeouts, ≤5 s target for `/24` on desktop; user-visible scan progress. | P0 | Lab timing; CPU/network impact test. |
| FR-RADAR-06 | Show IP, MAC (where OS exposes it), vendor from bundled offline OUI database, sanitized hostname/name (mDNS/SSDP/local), inferred type, and badges: This device / Liora ready / Other device / Gateway. | P0 | No cloud lookups; names sanitized (control/bidi chars stripped). |
| FR-RADAR-07 | Radar data is in-memory for the current scan only; no scan history is persisted by default. | P0 | File-system check. |
| FR-RADAR-08 | Platform permissions handled: Android 17+ `ACCESS_LOCAL_NETWORK` runtime request, `NEARBY_WIFI_DEVICES`, multicast lock; Windows Private-profile/firewall diagnostics; Linux firewall hints. | P0 | Permission-denied and Public-profile states show actionable empty states. |
| FR-RADAR-09 | A safety notice states Radar only lists devices on the current network, reads no data, and must be used only on authorized networks. | P0 | Present before first scan. |
| FR-RADAR-10 | VPN/overlay interfaces are excluded from scanning by default; user may select a physical LAN interface explicitly. | P0 | Multi-interface tests. |

### 5.4 Sending and receiving

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-SEND-01 | Select multiple files and/or folders via native picker, drag-and-drop (desktop), and Android Share Sheet (“Share to Liora”). | P0 | Each entry path works on both platforms. |
| FR-SEND-02 | Queue shows file count, total bytes, category breakdown, and warnings for dangerous types before sending. | P0 | UI matches computed manifest. |
| FR-SEND-03 | Sender connects only via a valid offer (scan QR, enter code, or select a discovered peer with an open offer and provide code). No unauthenticated file metadata is sent. | P0 | Protocol tests. |
| FR-SEND-04 | Receiver sees manifest (aliases, file count, total size, per-category counts, dangerous-type notices) and must tap Accept before any file payload is sent. Decline sends no data and closes session. | P0 | No temp files exist before Accept; tests for Decline. |
| FR-SEND-05 | Folder transfers preserve relative directory structure safely; symlinks, device files, sockets, and special files are skipped with a summary count. | P0 | Path/symlink tests. |
| FR-SEND-06 | File size support is 64-bit; test files include single files >20 GB and folders >100 GB. Free-space preflight reserves `max(512 MiB, 5%)`. | P0 | Large-file lab runs. |
| FR-SEND-07 | Transfer supports pause, resume, cancel, and in-session reconnect after transient network drop within 10 minutes; resume skips verified parts. | P0 | Fault injection (Wi-Fi off 5–60 s, cable pull, IP unchanged) resumes; >10 min aborts. |
| FR-SEND-08 | Progress UI shows overall percent, bytes/total, current speed, smoothed speed, ETA, current file, per-file state, and a speed graph; updates ≤250 ms. | P0 | Instrumented UI. |
| FR-SEND-09 | Transfers continue with screen off/background on Android via a foreground service with progress notification and action buttons; Windows continues with window minimized/tray; optional keep-awake during active transfer. | P0 | Screen-off/background tests. |
| FR-SEND-10 | Completion screen shows success, file count/bytes, elapsed time, received destination(s), “Open folder/Show in Explorer/Files”, and “Send more”. No file content is previewed automatically. | P0 | UI test. |
| FR-SEND-11 | Multiple queued transfers run sequentially per receiver; parallel separate sessions to different receivers are not part of v1.0. | P0 | Behavior matches spec. |

### 5.5 Security and trust

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-SEC-01 | All control and file payload traffic after TCP connect uses TLS 1.3 with hybrid X25519MLKEM768 key exchange; no plaintext fallback. | P0 | Packet capture shows TLS 1.3 only; negotiated group asserted in tests and UI. |
| FR-SEC-02 | Session endpoints are authenticated by the QR secret or SPAKE2 code exchange bound to the TLS exporter, plus hybrid device identity signatures. | P0 | MITM proxy, relay, QR replay, and wrong-code tests fail. |
| FR-SEC-03 | Only sender transmits file data; receiver transmits control, consent, credits, and acks. Every control message is bound to the two authenticated peer identities. | P0 | Direction tests; third-party injection rejected. |
| FR-SEC-04 | Data channels are authorized by single-use session tickets issued by the receiver and pinned to the session’s ephemeral certificate. | P0 | Replayed/expired/cross-session tickets rejected. |
| FR-SEC-05 | Identity keys are hybrid Ed25519 + ML-DSA-65; private keys wrapped by OS provider (Android Keystore-wrapped, Windows DPAPI/TPM CNG, Linux Secret Service/TPM). | P0 | Disk inspection shows no plaintext keys. |
| FR-SEC-06 | Pairing QR/code screens are excluded from screenshots/screen recording where the OS supports it; no copy-to-clipboard for codes; no secrets in logs/notifications/recent-apps preview. | P0 | Capture attempts on Android/Windows blocked; log review. |
| FR-SEC-07 | Dangerous file types (executables, installers, scripts, macro-enabled docs, APK, LNK, etc.) trigger explicit warning and are never auto-opened or auto-installed. Windows received files get Mark-of-the-Web where supported. | P0 | Corpus tests. |
| FR-SEC-08 | Path traversal, absolute paths, drive letters, ADS colons, reserved device names, bidi/control characters, overlong/deep paths, and duplicate collisions are neutralized. | P0 | Hostile filename corpus blocked/sanitized. |
| FR-SEC-09 | Manifest and frame limits enforced: ≤10,000 entries, ≤64 KiB control message, filename ≤255 UTF-8 bytes, depth ≤32, frame payload ≤1 MiB, declared sizes consistent with disk reservation. | P0 | Fuzz + boundary tests. |
| FR-SEC-10 | “Disconnect & revoke all” immediately closes sockets, invalidates all open offers/tickets, clears in-memory secrets, and returns to idle. | P0 | State and packet tests. |
| FR-SEC-11 | App lock (biometric/PIN where available) guards app open and Accept when enabled; Android Accept buttons ignore touches obscured by overlays. | P0 (optional feature, enabled by user) | UI tests. |
| FR-SEC-12 | Untrusted manifest fields (names, MIME, hostnames in Radar) are validated, sanitized, and never rendered as HTML/links. | P0 | Injection corpus. |

### 5.6 Storage and categorization

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-STORE-01 | Received files are saved directly to public/default folders with a `Liora` subfolder; no content stays in app-private storage. | P0 | Files appear in documented paths; app-private dir contains no content. |
| FR-STORE-02 | Auto-category by sniffed content type (magic bytes) first, validated extension second: Images, Videos, Audio, Documents, Archives & Disk Images, Apps & Installers, Other. Sender-declared MIME is advisory only. | P0 | Corpus test maps types correctly; renamed `.exe` still detected as executable category and flagged. |
| FR-STORE-03 | Default mapping matches the table in `08_STORAGE_AND_SORTING.md`: e.g., Android Images→`Pictures/Liora`, Videos→`Movies/Liora`, Audio→`Music/Liora`, Documents→`Download/Liora/Documents` (or `Documents/Liora` via optional SAF link); Windows Known Folders (`Pictures\Liora`, `Videos\Liora`, `Music\Liora`, `Documents\Liora`, `Downloads\Liora\{Archives,Apps,Other}`). | P0 | Matrix test on both OSes. |
| FR-STORE-04 | Optional “Single folder” mode lets the user pick one root; Liora creates `Images/`, `Videos/`, `Audio/`, `Documents/`, `Archives/`, `Apps/`, `Other/` inside it (SAF tree on Android). | P1 | SAF and desktop tests. |
| FR-STORE-05 | Never silently overwrite: collisions auto-rename `name (1).ext` case-insensitively per filesystem; overwrite only with explicit consent (optional). | P0 | Collision tests on NTFS, ext4, Android FUSE. |
| FR-STORE-06 | Files are written to temporary/pending storage and published atomically only after BLAKE3 verification passes. Failed/cancelled/expired transfers are removed. | P0 | Kill/cancel/corruption tests; no partial file at final path. |
| FR-STORE-07 | Setting “Ask where to save each time” is offered (default off). Category destinations are viewable/changeable in Settings. | P1 | UI test. |
| FR-STORE-08 | Media categories trigger OS media indexing on Android; received non-media files do not require broad storage permissions. | P0 | Scoped-storage compliance test. |
| FR-STORE-09 | Orphan cleanup: on launch and via Settings (“Clean incomplete transfers”), remove Liora-owned temp/pending items older than 24 h (configurable 1–168 h). | P0 | Seeded temp files removed; non-Liora files untouched. |
| FR-STORE-10 | App-private persistence is limited to: wrapped identity keys, settings, optional trusted-device public keys/aliases, optional UI preferences. No file content, previews, thumbnails, filenames/history persisted by default. | P0 | App data directory audit. |

### 5.7 Privacy and offline operation

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-PRIV-01 | No telemetry, analytics, ads, crash-reporting SDKs, account system, or remote logging. | P0 | Dependency/SBOM and packet capture audit. |
| FR-PRIV-02 | No automatic WAN egress in product code. Android declares only permissions needed for LAN/QR/notifications/biometrics/update-install; no WebView. The only WAN traffic is the foreground-launch update check and explicit Settings check (GitHub Releases API) plus the download the user confirms; every LAN feature works with WAN blocked. | P0 | CI network test with WAN blocked shows all LAN features working; egress audit. |
| FR-PRIV-03 | Logs are off by default in release. Optional diagnostic log is local, redacted (no names/codes/keys/paths), user-exported only, and capped in size. | P0 | Log inspection. |
| FR-PRIV-04 | In-app transfer history and security activity are session-memory only by default; clearing the app removes all settings/trust. | P0 | Relaunch clears history. |
| FR-PRIV-05 | At-rest delivered files are plain files in user folders, protected by OS full-disk encryption if enabled; the app clearly documents this boundary. | P0 | Documentation + About screen. |
| FR-OFF-01 | Send, receive, QR pairing, code pairing, transfer, sorting, Radar, and settings all work with WAN disconnected. | P0 | Airplane-mode + Wi-Fi / isolated router tests. |
| FR-OFF-02 | No internet DNS dependency: mDNS/local literals only; no CDN fonts/icons; all assets bundled. | P0 | Isolated LAN test. |
| FR-OFF-03 | Captive portals / guest networks with client isolation produce clear diagnostics rather than silent failures. | P0 | Guest-network test. |
| FR-OFF-04 | The app makes one foreground update check when it opens (an "Update available" card may appear on Home), plus an explicit, user-initiated check in Settings; there are no background/periodic checks and no auto-update. Official releases and updates are published only in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). The app contacts only that repository's Releases API, and downloads/opens an installer or APK only after **Download & install**. | P0 | Code audit; no background network activity. |

### 5.8 Interoperability and platform

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-INTEROP-01 | Same protocol and feature set for Android↔Android, Android↔Windows, Windows↔Windows; Linux joins in M5. Platform-specific transport tricks that break interoperability are not used. | P0 | Full pairwise interop matrix in CI/manual lab. |
| FR-INTEROP-02 | Protocol version negotiation: v1 peers reject unknown major versions cleanly; optional capability flags ignore unknown optional features. | P0 | Version-mismatch tests. |
| FR-INTEROP-03 | Android Share Sheet target, Windows drag-and-drop/context-menu “Send with Liora”, Linux desktop file association and optional CLI. | P0 (CLI P1) | Platform tests. |
| FR-DESK-01 | Windows and Linux UI is the native Rust desktop app (`egui`/`eframe` on `wgpu`). No Flutter, Electron, Tauri/WebView, or JavaScript runtime on Windows. | P0 | Binary/dependency inspection. |
| FR-DESK-02 | Desktop window supports resize, minimum 960×640, DPI scaling 100–200%, keyboard-only navigation, multi-monitor, custom title bar with standard window controls. | P0 | Manual/automation checks. |
| FR-DESK-03 | Tray icon reflects idle/active/failed state; closing window with active transfer minimizes to tray after warning; Quit cancels after confirmation. | P0 | UI tests. |
| FR-DESK-04 | Windows toast notifications support Open folder and Accept/Decline where OS permits; taskbar progress reflects overall transfer. | P0 | Windows 10/11 tests. |
| FR-DESK-05 | Linux packages: AppImage, `.deb`, `.rpm`; XDG dirs; Wayland + X11; no root daemon. | P0 (M5) | Install tests on three distros. |

### 5.9 Modern UI, brand, accessibility

| ID | Requirement | Priority | Acceptance |
|---|---|---|---|
| FR-UX-01 | Liora brand system applied consistently on Android, Windows, Linux: colors, typography, logo, iconography, motion, tone of voice. | P0 | Design QA checklist. |
| FR-UX-02 | Light, dark, and system-follow themes with WCAG 2.2 AA contrast for text/controls. | P0 | Contrast audit + automated checks. |
| FR-UX-03 | Signature animations: splash/logo intro, pairing countdown ring, QR scan line, transfer beam/progress, success ripple, radar sweep; all run at 60 fps target on reference devices. | P0 | Screen recordings + frame profiling. |
| FR-UX-04 | Reduced-motion mode (system + in-app) replaces travel/loop animations with ≤120 ms crossfades; no essential info conveyed only by animation. | P0 | Reduced-motion audit. |
| FR-UX-05 | Accessibility: semantic labels, screen-reader order, 48dp touch targets on Android, visible focus rings and full keyboard operation on desktop, large-text support, no color-only states. | P0 | TalkBack + Narrator smoke, keyboard-only run, text scaling 200%. |
| FR-UX-06 | Pairing sheet: large QR, large spaced code, animated 30 s ring, explicit “Expired” state that blurs/invalidates code, “New code” action; never autoresends an expired code. | P0 | UI + real-time tests. |
| FR-UX-07 | Every error/empty/loading state has plain-language guidance and a recovery action; no dead ends. | P0 | UI state catalog review. |
| FR-UX-08 | Localization-ready strings (ICU), no hard-coded visible text, locale-aware number/byte/date formatting; English ships first. | P0 | Pseudo-locale build. |

---

## 6. Non-Functional Requirements

### 6.1 Security and privacy

| ID | Requirement | Target |
|---|---|---|
| NFR-SEC-01 | Cryptography uses vetted libraries only; no custom primitives or protocols. | rustls + aws-lc-rs, OS providers, vetted PAKE crate; audit sign-off |
| NFR-SEC-02 | Post-quantum hybrid confidentiality for every session. | X25519MLKEM768 mandatory; no classical-only fallback in v1 |
| NFR-SEC-03 | Device identity signatures are hybrid PQC. | Ed25519 + ML-DSA-65 |
| NFR-SEC-04 | Secret hygiene | Zeroization; no secret in swap/core dump where mitigations exist; no logging |
| NFR-SEC-05 | Memory safety | Rust core with `#![forbid(unsafe_code)]`; desktop UI crate uses safe Rust except reviewed OS-binding modules |
| NFR-SEC-06 | Attack surface | No WebView, no JS runtime, no analytics SDK, no remote content, minimal dependencies |
| NFR-SEC-07 | Vulnerability handling | `cargo audit`/`cargo deny` in CI, dependency pinning, SBOM per release, coordinated disclosure in ≤3 business days |
| NFR-SEC-08 | Independent review | External security review before v1.0 public release; critical/high findings closed |
| NFR-SEC-09 | Pairing resistance | Codes unguessable online within 30 s (≤5 attempts), offers single-use, replay-proof, MITM-proof |
| NFR-SEC-10 | Supply chain | Signed releases verified by SHA-256 + code signatures (APK v2/v3+, Authenticode, Linux signature) and published SBOM |

### 6.2 Performance and capacity

| ID | Requirement | Target |
|---|---|---|
| NFR-PERF-01 | Throughput vs `iperf3` baseline | ≥ 85–90% of TCP baseline on same link/hardware; overhead ≤10% |
| NFR-PERF-02 | 1 GbE floor | ≥ 110 MB/s |
| NFR-PERF-03 | 2.5 GbE floor (NVMe, reference lab) | ≥ 250 MB/s |
| NFR-PERF-04 | Wi-Fi 6 floor (2×2, 160 MHz, clean channel) | ≥ 60 MB/s and ≥ 85% of baseline |
| NFR-PERF-05 | Maximum file/folder size | 64-bit offsets; validated 100 GB+ folder; no 4 GB cap |
| NFR-PERF-06 | UI responsiveness | No UI thread blocking on file I/O/crypto; progress updates ≤250 ms; 60 fps UI |
| NFR-PERF-07 | Resource use | Idle CPU <1%; active CPU ideally ≤1 core per side at 1 GbE; memory <150 MB desktop / <120 MB Android typical |
| NFR-PERF-08 | App size | Android universal APK ≤55 MB, per-ABI ≤35 MB; Windows installer ≤90 MB (guidelines, reported in CI) |

### 6.3 Reliability and compatibility

| ID | Requirement | Target |
|---|---|---|
| NFR-REL-01 | Integrity | Every part verified; whole-file BLAKE3 root verified before publish; corruption always detected |
| NFR-REL-02 | Crash safety | No partial final files; temp/pending artifacts cleaned; identity/settings survive crashes |
| NFR-REL-03 | Resume | Transient drops resume within 10-minute session grace without re-pairing; app-restart resume is P2 (v1.1) |
| NFR-REL-04 | OS support | Android 10–17+ (API 29+, target 37); Windows 10 22H2 & 11 x64; Linux Ubuntu 22.04+/24.04, Debian 12+, Fedora 40+ x86_64 (M5) |
| NFR-REL-05 | No elevated privileges | No root/admin daemon at runtime; Windows installer requires elevation only for Program Files/firewall rule; Linux runs unprivileged |

### 6.4 Usability

| ID | Requirement | Target |
|---|---|---|
| NFR-UX-01 | First transfer | A new user can complete a phone→PC transfer in ≤90 s without documentation |
| NFR-UX-02 | Pairing latency | ≤3 s scan/enter → authenticated session on LAN |
| NFR-UX-03 | Language | Plain, calm, jargon-light copy; security terms explained inline |
| NFR-UX-04 | Accessibility | WCAG 2.2 AA; TalkBack and Narrator smoke pass; full keyboard access on desktop |
| NFR-UX-05 | Error recovery | Every failure explains what happened and offers a next action |

---

## 7. Feature Suggestions Summary (detail in doc 10)

### 7.1 Modern security features (recommended, prioritized)

| Feature | Priority | Threat addressed |
|---|---|---|
| Hybrid post-quantum key exchange (X25519MLKEM768) | P0 | Harvest-now-decrypt-later |
| Hybrid device identity (Ed25519 + ML-DSA-65) | P0 | Long-term identity forgery in PQC transition |
| Single-use 30 s offers + SPAKE2 code exchange + rate limits | P0 | Online/offline code guessing, replay, race conditions |
| TLS 1.3 exporter channel binding | P0 | MITM / relay of TLS or PAKE |
| Per-part BLAKE3 + file root verification | P0 | Corruption, truncation, tampered resume |
| One-time data-channel tickets bound to session | P0 | Rogue data streams, ticket replay |
| Strict same-subnet peer validation, no UPnP/NAT-PMP/STUN | P0 | WAN exposure, relay abuse |
| Pairing screen capture shield + no clipboard + no lock-screen preview | P0 | Shoulder-surfing via screen capture, clipboard sniffers |
| Tapjacking protection (obscured-touch filtering) on Android Accept | P0 | Overlay/tapjacking attacks |
| File-type sniffing, dangerous-type warnings, Mark-of-the-Web | P0 | Malware delivery, extension spoofing |
| Path/name sanitizer (traversal, ADS, reserved names, bidi) | P0 | Path traversal, UI spoofing, overwrite attacks |
| OS-hardware-backed key wrapping (Keystore StrongBox, DPAPI/TPM, Secret Service/TPM) | P0 | Key theft from disk |
| “Disconnect & revoke all” kill switch | P0 | Active session abuse, lost/borrowed device |
| Trusted devices with key pinning + revocation + Trusted-only mode | P1 | Unknown-device social engineering |
| Optional biometric/PIN app lock | P1 | Unattended device access |
| Local redacted diagnostics only, logs off by default | P0 | Sensitive metadata leakage |
| Bounded parsers, fuzzing, memory-safe core | P0 | Memory-safety and parser DoS exploits |
| Reproducible builds, SBOM, signed releases | P0 | Supply-chain compromise |
| Unknown optional capability flags; versioned crypto suites | P0 | Downgrade/agility |
| Security activity feed (in-memory), failed-attempt visibility | P1 | User awareness of LAN probing |

### 7.2 Automation (local rules only, no cloud)

| Feature | Priority | Notes |
|---|---|---|
| Auto-sort into category folders | P0 | Requirement 3 |
| Auto-clean orphan temp/pending files | P0 | 24 h default, configurable |
| Auto-pause/resume on network drop within grace period | P0 | 10-minute grace |
| Auto-revoke offers on background/lock/screen-off | P0 | 30 s TTL still absolute |
| Auto-disable discoverability on metered/VPN/public network | P1 | Uses OS network flags; no location |
| Auto-accept rules for trusted devices (per category/size/time window; off by default) | P1 | e.g., “auto-accept photos from My Pixel under 2 GB for 1 hour” |
| Wait-for-files mode from a trusted device (“Ready to receive from…”); auto-disconnect after idle | P1 | No code needed after pinned trust |
| Auto-cleanup of session history on exit | P0 | History memory-only |
| Launch at login (desktop, opt-in) | P1 | Off by default |
| Folder Drop Zone (desktop): new files in a chosen folder auto-send to a trusted device | P2 | Opt-in, explicit folder, local allowlist |
| Scheduled/queued sends + auto-retry | P2 | Only while both devices online; requires trust |
| Auto-open destination folder after completion (opt-in) | P1 | Never auto-open dangerous types |
| Auto-enable keep-awake during transfers | P0 (on by default, user can disable) | OS power-inhibit APIs |

### 7.3 Additional product features

| Feature | Priority |
|---|---|
| Trusted devices & quick reconnect | P1 |
| Sender-hosted QR/code offers (either side can display) | P0 |
| Pause/resume/cancel, in-session reconnect, multi-file queue | P0 |
| Speed graph, ETA, background progress notifications | P0 |
| LAN Radar with all-host listing and Liora badges | P0 |
| Security Center + verification phrase | P0 |
| CLI companion on Windows/Linux (send/receive/QR in terminal) | P1 |
| Folder transfer preserving structure | P0 |
| Multiple languages (English, Hindi first) | P1 |
| Optional single-folder storage mode | P1 |
| In-app FAQ / how pairing works | P1 |
| Text/link snippet sharing | P2 |
| iOS/macOS support | P2 (not requested for v1; protocol is portable) |

---

## 8. Success Metrics and Acceptance

| Area | Metric | Release target |
|---|---|---|
| Security | Critical/High open findings at release | 0 |
| Security | MITM/QR-replay/offer-race tests passing | 100% |
| Privacy | WAN packets from app during acceptance run | 0 |
| Privacy | Content bytes in app-private storage | 0 |
| Pairing | TTL accuracy / post-expiry success | 30.0 s ±0.25 s / 0 |
| Exclusivity | Second claimant success on consumed/active offer | 0 |
| Performance | `iperf3` overhead | ≤10% on lab reference; floors met |
| Reliability | Integrity mismatches accepted | 0 |
| Interop | Pairwise OS matrix (Android, Windows; +Linux M5) | 100% pass |
| Usability | First-time transfer without help | ≥90% of 8 testers in ≤90 s |
| Accessibility | TalkBack/Narrator smoke + keyboard-only flow | Pass |
| Offline | Full send/receive/pair/Radar with WAN blocked | Pass |
| Stability | Crash-free acceptance runs | 100% |

Acceptance details and test methods are in `11_TEST_AND_SECURITY_VERIFICATION.md`.

---

## 9. Key Product Decisions Pending / Assumptions

See `00-IMPLEMENTATION_PLAN.md` §11 for owner decisions (brand clearance, distribution, license, signing ownership, locales, external review budget, Windows ARM64 timing).

*End of `01_PRODUCT_REQUIREMENTS.md`.*
