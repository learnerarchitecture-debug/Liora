# Liora — System Architecture

| Field | Value |
|---|---|
| Document | `04_SYSTEM_ARCHITECTURE.md` |
| Status | Draft v1.0 |
| Date | 2026-12-19 |
| Related | `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md`, `07_TRANSFER_PERFORMANCE.md`, `08_STORAGE_AND_SORTING.md`, `09_DISCOVERY_AND_LAN_RADAR.md` |

---

## 1. Architecture at a Glance

Liora is a **local-only, two-party, native application family** built around one shared Rust core and one wire protocol.

```mermaid
flowchart LR
    subgraph PeerA["Peer A — e.g. Android"]
        AUI["Flutter UI (Dart)"] -->|flutter_rust_bridge async API| ACORE["liora-core (Rust)"]
        AKOT["Kotlin platform plugins<br/>FGS • MediaStore/SAF • Keystore • QR camera • permissions"] --- AUI
        ACORE --- AKOT
    end
    subgraph PeerB["Peer B — e.g. Windows or Linux"]
        DUI["liora-desktop UI (Rust, egui/eframe + wgpu)"] -->|direct Rust API + async channels| BCORE["liora-core (Rust)"]
        BOS["OS integration modules (Rust)<br/>DPAPI/TPM • tray • toasts • taskbar • firewall status"] --- DUI
        BCORE --- BOS
    end
    ACORE <== "LAN only: TLS 1.3 hybrid PQC over TCP<br/>control channel + parallel data channels<br/>mDNS/UDP discovery" ==> BCORE
```

**Non-negotiable architectural properties**

1. **No third party in the data path.** No cloud, relay, rendezvous, STUN/TURN, analytics, crash-reporting SDK, or remote config.
2. **One core, one protocol.** Android, Windows, and Linux run the same Rust protocol/transfer/crypto code. Platform code provides capabilities, never re-implements protocol logic.
3. **Windows is native Rust end to end.** `Liora.exe` contains the `egui`/`eframe` UI and links `liora-core` directly. No Flutter engine, WebView2, Electron, Node, or JVM on Windows. Linux reuses the same desktop crate.
4. **UI never touches secrets or raw bulk data.** Long-term keys, PAKE state, offer secrets, tickets, and file chunks stay inside `liora-core`; UIs receive sanitized view models, manifests, and progress snapshots.
5. **Content never enters app-private storage.** The core streams from sender-side source handles to receiver-side destination adapters (filesystem/MediaStore/SAF) via bounded buffers.
6. **Fail closed and stay small.** Unknown critical fields, unexpected states, failed verification, out-of-subnet peers, or missing permissions reject the operation; dependencies are minimized and audited.

---

## 2. Repository and Component Layout

```text
liora/
├─ core/                         # Rust workspace (edition 2024)
│  ├─ liora-core/                # facade: sessions, orchestration, state machines, view models
│  ├─ liora-proto/               # framing, control messages (prost), versioning, error codes, validation
│  ├─ liora-crypto/              # TLS config, QR/PAKE auth, exporter binding, identity sign/verify, zeroization
│  ├─ liora-transfer/            # manifest, part planner, sender/receiver engines, BLAKE3, credits, resume
│  ├─ liora-discovery/           # mDNS + UDP beacon, rotating IDs, visibility state
│  ├─ liora-radar/               # bounded subnet sweep, host classification, OUI database, safety guard
│  ├─ liora-storage/             # classification, filename sanitizer, destination planner, commit adapters trait
│  ├─ liora-platform/            # traits + OS implementations: KeyProtector, paths, power, capture guard, firewall
│  ├─ liora-ffi/                 # flutter_rust_bridge bindings for Android
│  └─ liora-cli/                 # developer/ops proof harness, later optional user CLI
├─ desktop/                      # Rust native desktop app (Windows + Linux), egui/eframe on wgpu
│  ├─ src/ui/                    # screens, widgets, design system, motion engine
│  ├─ src/platform/windows/      # DPAPI/TPM, tray, toast, taskbar, firewall/net profile, long path
│  └─ src/platform/linux/        # Secret Service/TPM, tray, libnotify, XDG, portal, single-instance
├─ android/                      # Flutter app + Kotlin plugin modules (camera, FGS, MediaStore/SAF, share)
├─ installer/windows/            # Inno Setup script, firewall rule, shell integration, signing hooks
├─ brand/                        # logo, icons, tokens, animated brand board
├─ docs/                         # this documentation set
└─ ci/                           # build, test, fuzz, SBOM, signing, release workflows
```

**Dependency direction:** `liora-core` → (`liora-proto`, `liora-crypto`, `liora-transfer`, `liora-discovery`, `liora-radar`, `liora-storage`, `liora-platform`). No crate depends on UI crates. `desktop` and `liora-ffi` depend on `liora-core`; platform-specific crates use `cfg(target_os = "…")`. The Android Kotlin layer owns only OS capabilities (MediaStore/SAF, FGS, camera, permissions, Keystore wrapping, share intents) and delegates protocol/classification decisions to core.

---

## 3. Technology Decisions

| Concern | Choice | Why / notes |
|---|---|---|
| Core language | Rust stable, edition 2024, `#![forbid(unsafe_code)]` in core crates | Memory safety for parsers/network/file handling; single native binary; direct reuse on Android via FFI |
| Async runtime | Tokio (multi-threaded on desktop, tuned worker threads on Android) | Mature networking, timers, cancellation, bounded channels |
| Windows/Linux UI | `egui`/`eframe` 0.38+ with `wgpu` backend (DX12 on Windows; Vulkan/GL fallback on Linux); AccessKit enabled | Pure Rust, GPU-accelerated custom motion, no WebView/JS, one desktop UI for Windows + Linux; immediate-mode custom painting suits beam/radar/ring animation |
| Android UI | Flutter 3.50+ (Dart), Material 3 primitives heavily themed; Impeller | Best-in-class camera/QR, share sheet, accessibility, haptics, background lifecycle; fast iteration |
| Android ↔ Rust | `flutter_rust_bridge` 2.x, async commands + streams; Rust built with `cargo-ndk` | Type-safe bindings; keeps UI isolated from secrets/chunks; drop-in Rust static libs per ABI |
| Cryptography | `rustls` 0.23+ with `aws-lc-rs` provider (TLS 1.3, X25519MLKEM768, AES-256-GCM/ChaCha20-Poly1305); `aws-lc-rs`/`ed25519-dalek` + ML-DSA (FIPS 204) for device identity; SPAKE2 per RFC 9382; `blake3`; `zeroize`; `sha2`/`hmac` | Vetted libraries, PQC hybrid ready, hardware-accelerated AEAD; exact crates/versions frozen by ADR-0002/0005 |
| Control encoding | Protocol Buffers v3 (`prost`) with strict bounds; raw binary for data frames; max control message 64 KiB | Explicit schema, versioning, wide tooling, easy bounds checks |
| Discovery | `mdns-sd`/`hickory` mDNS + UDP broadcast fallback; OS `NsdManager` hints on Android | Zero-config on LAN; no WAN DNS |
| QR generation/decoding | `qrcode`-family Rust crate for render; `zxing-cpp`/`rqrr` (via Rust/native) or platform camera binding for decode | On-device only; no Play Services dependency required |
| Desktop OS APIs | `windows` crate (DPAPI, CNG/TPM, ITaskbarList3, WTS, firewall/network profile reads, SetWindowDisplayAffinity); `tray-icon`; `rfd`; `notify-rust`/Windows toast crate; `single-instance`; `ashpd` (Linux portals) | Native behavior without external runtime |
| Android OS APIs | Kotlin: Keystore wrapping, MediaStore/SAF, Foreground Service, NsdManager/WifiManager multicast, CameraX or Camera2, BiometricPrompt, Share intents | Scoped storage + API 37 local-network permission compliance |
| Storage | No database for content. Desktop: `serde_json` settings + key files with restrictive ACL; Android: SharedPreferences/DataStore + Keystore-wrapped key file | Minimal persistence, easy audit, no content history |
| Installers / packaging | Windows: Inno Setup 6 EXE + optional portable ZIP; Android: Gradle release APK (+ AAB if Play); Linux: AppImage/.deb/.rpm | Matches requested deliverables |
| CI / supply chain | GitHub Actions (or equivalent) on Windows + Ubuntu; cargo fmt/clippy/deny/audit, tests, fuzz smoke, SBOM (CycloneDX), signing in protected environment | Reproducible, signed, auditable releases |
| Official source / updates | Public GitHub repository (https://github.com/learnerarchitecture-debug/Liora); developer and maintainer: Ayush Gupta. The app has no update checker or publisher network path in v1.0; users download signed releases explicitly | Single official release channel; offline by design (D-10, D-13) |

**Crates are pinned** in `Cargo.lock`; adding a dependency requires the Definition of Done checklist (license, maintenance, advisory check, security review for crypto/network crates). Versions above are the intended baseline as of December 2026 and are re-verified in Phase 0.

---

## 4. Runtime Architecture

### 4.1 Desktop process model (Windows and Linux)

- **Single process** `Liora.exe` (Linux `liora`): no service, no daemon, no elevated runtime component, no background helper.
- **Main thread:** `eframe`/`winit` event loop, `egui` UI, `wgpu` rendering. All UI state is a lightweight view model; it never holds private keys or file buffers.
- **Tokio runtime:** dedicated multi-thread runtime created at startup. `liora-core` runs sessions, discovery, radar, timers, storage commits. Communication with UI uses bounded `tokio::sync::mpsc`/`watch` channels; UI polls a cheap state snapshot per frame. High-frequency progress is coalesced to ≤250 ms updates.
- **Tray/background:** When minimized or closed to tray during an active transfer, the event loop stays alive; an idle app closed to tray is not kept running by default. Tray events are forwarded to the core via the same channels.
- **No hidden listeners:** TCP listener and mDNS/UDP sockets are opened only when an offer is open, a transfer session is active, or a user-enabled trusted-receive mode is active. Otherwise sockets are closed.
- **Startup:** parse local settings (no secrets in logs) → initialize OS key provider → load device identity → initialize UI immediately → start discovery only if needed. UI interactive target ≤600 ms cold start.

### 4.2 Android process model

- **One app process** hosting the Flutter engine (`FlutterActivity`/`FlutterFragmentActivity`) and the Rust core static library.
- **Foreground Service** (`dataSync`) owned by the Kotlin plugin while a transfer is active, with persistent progress notification and Pause/Resume/Cancel actions. The core runs in-process; the service keeps the process alive and holds Wi-Fi/wake locks only while actively transferring. Android 15+ 6-hour cumulative background limit is handled by pausing gracefully and prompting foreground resume.
- **No background discovery** when the app is backgrounded, except an explicitly enabled trusted-receive wait mode (P1) while visible in a foreground service. Offers are always revoked on background/lock.
- **Flutter isolates:** UI runs on the main isolate; `flutter_rust_bridge` executes Rust calls on worker threads and streams progress events; UI never blocks on I/O or crypto.
- **Camera/QR:** CameraX preview in Kotlin or a maintained Flutter camera plugin; frames decoded on-device; no image files written.
- **Storage:** core emits a destination plan; Kotlin adapter commits via MediaStore (`IS_PENDING`) or SAF; Android 10+ scoped storage, no broad storage permissions.

### 4.3 Threading and concurrency model

| Context | Responsibility |
|---|---|
| Tokio I/O tasks | TLS accept/connect, frame read/write, timers, discovery/radar sockets |
| Session actor | Owns per-session state machine, offer/TTL logic, manifest, credits, tickets, resume; all transitions serialized through one `mpsc` mailbox |
| Transfer workers | Bounded pool reading file parts and writing to data channels; receiver commit workers; no unbounded queues |
| Storage workers | Hashing, verification, destination temp writes/publish; separate blocking pool (`spawn_blocking`) so disk latency never stalls TLS tasks |
| Radar workers | Semaphore-bounded probes (default 32) + cancellation token; results via bounded channel |
| UI bridge | Coalesced `SessionEvent`/snapshots every ≤250 ms; user intents sent as commands |

- **Cancellation:** every session/transfer/scan holds a `CancellationToken`; Cancel/Disconnect triggers immediate cancellation, socket shutdown, temp cleanup, and zeroization.
- **Backpressure:** bounded channels everywhere; credit window prevents sender from overwhelming receiver or memory; UI drops intermediate progress frames.
- **Panics:** release profile `panic = "abort"` in core binaries; FFI catches unwind at boundary only for non-security-critical errors; no `unwrap` on network/file input (clippy lints deny `unwrap_used` in core).

---

## 5. Core Subsystems

### 5.1 Identity and trust (`liora-crypto` + `liora-platform`)

- First-run generation: 128-bit random `device_instance_id` (for local diagnostics only), long-term hybrid identity keypair: Ed25519 signing key + ML-DSA-65 signing key. Device public key bundle is the identity (`IdentityPublicKey`). Display alias is separate and editable.
- `KeyProtector` trait wraps/unwraps the private key bundle:
  - **Android:** random AES-256-GCM KEK generated in Android Keystore (StrongBox when available), encrypts key bundle file in app-private storage; user-auth not required for background transfer identity unless app lock enabled; Keystore key non-exportable. If StrongBox unavailable, TEE-backed Keystore; fallback documented.
  - **Windows:** DPAPI (`CryptProtectData`, CurrentUser) wrapping a random 256-bit key, optionally hardware-bound to TPM via CNG Platform Crypto Provider (`NCryptCreatePersistedKey` with `NCRYPT_PLATFORM_CRYPTO_PROVIDER` when available). Prefer TPM-backed non-exportable key that wraps/encrypts the identity bundle; DPAPI fallback.
  - **Linux:** Secret Service item (libsecret) storing a random wrapping key, optionally TPM 2.0 sealed blob; fallback local file with `0600` permissions inside a `0700` config directory plus explicit warning in Security Center.
- `IdentityPublicKey` includes suite IDs and creation timestamp; rotation creates a new identity and removes trust relations (v1.0 no rotation UX; “Reset identity” clears trust/settings/key material after confirmation).
- Trusted-device store: public key bundles + alias + verification phrase + first-trusted date, stored in app-private settings (integrity protected; not secret). Forgetting removes entry and closes any active trusted session with that peer.
- **No TOFU for first contact:** ephemeral session authentication comes from QR/PAKE; persistent trust is opt-in only after successful pairing.

### 5.2 Offer and pairing (`liora-core`)

- `OfferManager` per device holds at most **one open offer**. State machine: `Idle → Open → Claiming → Claimed → Consumed` / `Expired` / `Revoked`.
- Fields: `offer_id` (128-bit random), `role` (host is receiver or sender), `secret` (256-bit QR) or `code` (8 Crockford chars, 40-bit) + `code_verifier`, `created_mono`, `expires_mono = created_mono + 30s`, `attempts`, `claimed_by`, TLS ephemeral cert/key material.
- A background Tokio timer and every state read compare `now_mono() >= expires_mono`; expiry is authoritative even if UI timers are throttled.
- Claim path: reserve attempt slot (bounded concurrency) → authenticate (QR HMAC/exporter or SPAKE2+exporter) → verify identity signature → atomic CAS `Open → Claimed` → consume/zeroize offer secret/code → emit `OfferClaimed` event to UI/discovery → begin session. A failed CAS for a valid secret means another claimant won; loser gets uniform `OFFER_UNAVAILABLE`.
- Rate limits: per-offer 5 attempts; per-IP token bucket (e.g., 10 handshakes/min); global limiter; violations increment local security activity and trigger backoff. Pre-auth failures are indistinguishable to the remote peer.
- Offers are revoked on: user cancel, new offer creation, app background/lock (Android), pairing screen dismissal, network interface change/disconnect, Trusted-only enabled. Revocation zeroizes secret material.

### 5.3 Secure transport (`liora-crypto` + `liora-proto`)

- `rustls` server/client with TLS 1.3 only. Supported groups: `X25519MLKEM768` (mandatory); suites: TLS_AES_256_GCM_SHA384 and TLS_CHACHA20_POLY1305_SHA256; TLS 1.2 disabled. No session resumption tickets at TLS layer (fresh ephemeral handshakes; app-level 10-minute resume token only within live session).
- Ephemeral self-signed certificate per offer/session (P-256 or Ed25519; ADR-0002 pins choice), key held in memory only. Peers do not trust the certificate by CA; they authenticate the channel via QR secret/PAKE bound to TLS exporter + hybrid identity signatures. Data channels pin the session certificate SPKI hash learned on control channel.
- ALPN `liora-ctrl/1` for control, `liora-data/1` for data. Both share the same listening TCP port (default 43871, or ephemeral advertised in QR/mDNS) on the chosen LAN interface address(es).
- Peer address guard: accepted only if remote IP lies in the same local subnet(s) as an enabled LAN interface and is not loopback/public; QR/mDNS-advertised endpoints validated against local interface subnets before dialing (SSRF/local-scope guard).
- Framing (`liora-proto`): `u32be length` + body; first byte message kind; control frames protobuf `Envelope{protocol_version, seq, kind, payload, signature?}`; data frames fixed header. Length caps enforced before allocation (64 KiB control, 1 MiB + header data payload).
- Sequence numbers + explicit state checks reject out-of-order/duplicate control messages; every post-auth control message validated against session epoch.

### 5.4 Session orchestration (`liora-core`)

- `Session` actor owns: `session_id` (128-bit random), role (`Sender`/`Receiver`), peer identity, ephemeral cert pin, verification phrase (derived from exporter), phase (`Authenticating → Verifying → AwaitingManifest → AwaitingConsent → Transferring → Verifying → Completed | Declined | Cancelled | Failed | Paused/Reconnecting`), capabilities, transfer engine handle.
- **Exclusivity:** one session per offer; session accepts only one peer identity. Second connections with same offer are rejected/closed before session creation. Receiver grants data tickets only to the authenticated sender of the accepted session; sender accepts only tickets signed/issued by the authenticated receiver.
- **Consent gate:** sender never sends file payload before receiver's `ManifestDecision{accept:true}`. Receiver preflights destination (space, permissions, names, dangerous types) before sending Accept; if preflight fails, Accept disabled and only Decline/Close offered.
- **Resume (in-session):** both sides derive/retain a 256-bit resume token bound to `session_id` in memory; if all data channels drop and control disconnects within 10 min, receiver keeps destination pending/temp alive and sender reconnects using resume token over a fresh TLS handshake with same session endpoint; missing/rejected token fails closed. Resume tokens are single-use and rotate each reconnect. App restart discards tokens → partial temp cleanup (v1.0).
- **Disconnect & revoke all:** cancels session token, closes listeners/sockets, revokes offers/tickets, clears in-memory session keys/activity reset optionally kept.

### 5.5 Discovery (`liora-discovery`)

- Advertises only when appropriate; service `_liora._tcp.local.` TXT: `v=1`, `proto=1`, `id=<rotating 96-bit>`, `name=<alias>`, `role=available|pairing|sending|receiving`, `offer=0|1`, `caps=<hex flags>`. No secrets, no device serials, no static MAC.
- Rotating discovery ID regenerated every 10 minutes and on visibility toggle to reduce tracking.
- UDP broadcast fallback on port 43872 (subnet broadcast + 255.255.255.255 where allowed) for networks where multicast is filtered; request/response unicast only, rate-limited, no amplification (response ≤ request size class).
- Listener/responder only while discoverable/offering; closing state stops sockets and clears mDNS cache entries.

### 5.6 Transfer engine (`liora-transfer`)

- Detailed in `07_TRANSFER_PERFORMANCE.md`. Summary: sender reads 4 MiB parts via platform file handle, BLAKE3 per part, streams frames over 2–8 TLS/TCP data channels authorized by single-use tickets; receiver preallocates pending temp, verifies each part, tracks credits/acks, computes root hash, commits atomically, replies acks/credits on control channel.
- 64-bit offsets; deterministic part boundaries (last part smaller); zero-byte files handled without data frames.
- Never compresses, transcodes, or modifies file bytes. Sender paths are read-only; receiver never opens received files with their associated applications.

### 5.7 Storage subsystem (`liora-storage` + platform adapters)

- Pipeline: manifest entry → content type sniff (magic bytes) + extension cross-check → category → sanitized relative path/naming → destination resolver → preflight (space, permissions, collision rename) → pending temp write → verify → atomic publish → optional filesystem metadata (MOTW on Windows, media scan on Android).
- `StorageAdapter` per platform:
  - **Windows/Linux:** descriptor-relative or validated absolute-path writes under Known Folders/XDG; temp file `.liora-part-<random>` in destination directory or hidden staging sibling; atomic rename within same volume; collision re-check at publish; cleanup on failure; long-path-safe APIs (`\\?\` internally on Windows / `dunce`-style handling); skip symlink traversal at destination directories (canonicalize root at start; create dirs safely).
  - **Android:** MediaStore inserts with `IS_PENDING=1` for images/video/audio/downloads, finalize by clearing pending flag; SAF `DocumentsContract` documents for user-chosen roots (Documents or single-folder mode), temp child document then rename/copy-commit; delete pending/temp on failure. No `MANAGE_EXTERNAL_STORAGE`.
- Classification rules and destination table in `08_STORAGE_AND_SORTING.md`.
- Cleanup service: sweeps only Liora-owned temp/pending artifacts older than threshold; never touches other files.

### 5.8 LAN Radar (`liora-radar`)

- Detailed in `09_DISCOVERY_AND_LAN_RADAR.md`. Rust engine: interface/subnet enumeration → scope guard (private/ULA/link-local, user-selected physical interface, host cap) → bounded probes via per-OS host provider + cross-platform mDNS/SSDP probes → normalization/classification → in-memory host list → UI events. No external network calls, no service payloads, no credential attempts.

### 5.9 Platform capability traits (`liora-platform`)

| Trait | Android | Windows | Linux |
|---|---|---|---|
| `KeyProtector` | Android Keystore-wrapped KEK | TPM CNG or DPAPI | Secret Service or TPM2, file fallback |
| `StorageAdapter` | MediaStore + SAF (Kotlin via FFI callback) | Known Folders + Win32 file APIs | XDG dirs + POSIX APIs |
| `NetworkProvider` | ConnectivityManager/WifiManager/link properties; NsdManager hints | `windows` IP Helper APIs, WLAN/NetworkList | netlink/rtnetlink, NetworkManager hints optional |
| `DiscoveryTransport` | mDNS via Rust + NsdManager hints; multicast lock | Rust mDNS/UDP + Windows Firewall considerations | Rust mDNS/UDP |
| `CaptureGuard` | `FLAG_SECURE`, obscured-touch filtering | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` (best-effort) | Best-effort; note Wayland portal limits |
| `PowerInhibitor` | WifiLock + partial WakeLock + FGS while active | `SetThreadExecutionState(ES_CONTINUOUS\|ES_SYSTEM_REQUIRED)` while active | D-Bus/logind inhibitor or portal |
| `Notifier` | Android notification channels + FGS actions | Windows toast (`windows`/toast crate) + tray | libnotify + StatusNotifier tray |
| `HostInfo` / `OuiLookup` | Bundled offline OUI table (core) | Bundled offline OUI table (core) | Bundled offline OUI table (core) |
| `Clock` | `std::time::Instant` monotonic + wall clock for display | `QueryPerformanceCounter` via Instant | `CLOCK_MONOTONIC` via Instant |

---

## 6. Data Flows

### 6.1 First-time receive-hosted transfer (happy path)

```mermaid
sequenceDiagram
    participant RU as Receiver UI
    participant RC as Receiver Core
    participant SC as Sender Core
    participant SU as Sender UI
    RU->>RC: CreateOffer(receive)
    RC->>RC: Generate offer_id, 256-bit QR secret, 8-char code, cert; expires=now+30s
    RU-->>SU: User scans QR / types code (out of band, physical proximity)
    SU->>SC: Connect(offer)
    SC->>RC: TCP + TLS 1.3 (X25519MLKEM768), ALPN liora-ctrl/1
    SC->>RC: QR HMAC over TLS exporter (or SPAKE2 + confirmation)
    RC->>RC: Verify; CAS Open→Claimed; zeroize offer secret/code
    SC->>RC: Hybrid identity sig + pubkeys; RC replies same
    RC-->>RU: OfferClaimed / Verify phrase
    SC-->>SU: Verified / Verify phrase
    SU->>SC: Manifest(entries, sizes, types, client root placeholder)
    SC->>RC: ManifestOffer (only after verification)
    RC-->>RU: Manifest + preflight + danger warnings
    RU->>RC: Accept (+ trust toggle)
    RC->>SC: ManifestDecision(accept), data tickets
    SC->>RC: Open N data channels (TLS, ALPN liora-data/1, pinned cert, ticket)
    loop Files / parts
        SC->>RC: DATA frames (4 MiB parts, part_hash, offsets)
        RC->>RC: Verify part; write pending
        RC->>SC: CreditUpdate / PartAck (control)
    end
    SC->>RC: FileComplete(root), all files done
    RC->>RC: Verify root, atomic publish, clear IS_PENDING
    RC->>SC: FileVerified / SessionComplete
    RU->>RU: Deliver animation, open folder
```

### 6.2 Code-based pairing

1. Sender opens TLS connection to host endpoint from discovery/code UI (host discovered via mDNS or entered manually; endpoint must still be local-subnet).
2. Inside TLS (unverified cert), both run SPAKE2 using the 8-character code as shared secret with identities `liora-code-v1|offer_id|sender|receiver` and transcript including the TLS exporter value (channel binding).
3. Each verifies PAKE confirmation tag in constant time. Host then atomically claims the offer (CAS). If PAKE succeeded but CAS fails, session is refused (only one winner).
4. Both exchange hybrid identity signatures over the combined transcript and display the verification phrase. Only then may control messages (manifest/tickets) flow.
5. QR flow differs only in step 2: 256-bit QR secret HMAC keyed authentication instead of PAKE.

### 6.3 Data-session teardown

- Normal: `SessionComplete` → close data channels → close control → zeroize keys/tickets/resume token → clear per-session activity and buffers (the in-memory session list keeps only the summary) → close listener if no other session.
- User cancel: local transition to Cancelled → send `Cancel` best-effort → close sockets → delete temp/pending → zeroize.
- Network drop: detect socket error → Paused/Reconnecting, start 10-minute timer, keep temp/pending; resume path in §5.4; on timeout → cleanup + Failed/Stopped.
- Security failure: immediate close, wipe session secrets, remove partial temp, log security event (in-memory), user-facing “Connection stopped for your safety.”

---

## 7. Persistence Model (Minimal by Design)

| Data | Where | Lifetime | Contains user content? |
|---|---|---|---|
| Identity key bundle (Ed25519 + ML-DSA-65 private keys) | App-private file wrapped by OS `KeyProtector` | Until app data cleared / identity reset | No |
| Settings (alias, theme, visibility, destinations, reduce motion, app lock pref, thresholds) | App-private settings file (Desktop JSON; Android DataStore) | Persistent | No (destination paths only) |
| Trusted-device entries (public keys, alias, phrase, dates) | App-private settings/trust file | Persistent until forgotten | No |
| Wrapped-key metadata / provider info | App-private | Persistent | No |
| Transfer queue/history/activity | In-memory only | Session (until app exits) | Metadata only, never persisted |
| Offers, codes, tickets, session keys, resume tokens | In-memory, zeroized on drop | ≤30 s / session / 10 min | No |
| Partial received files | Destination volume as Liora-owned temp / Android pending MediaStore item | Transfer duration; orphan cleanup after 24 h default | Yes, transient; removed on failure/cancel/expiry |
| Delivered files | User's OS default/category folders | User-controlled | Yes (plain user files, protected by OS FDE if enabled) |
| Diagnostic logs | Disabled by default; if enabled by user, local app-private file, redacted, capped (e.g., 2 MB) | Until cleared | No file names, contents, codes, keys, or IP addresses; only component/error codes and timings | 
| Crash dumps | OS-level (Android system / Windows Error Reporting); no third-party crash SDK; app does not upload | OS policy | Not controlled by app |

**Encryption at rest of app-private settings:** sensitive identity material is wrapped; non-secret settings may be plain JSON with OS user-profile ACLs (Android app sandbox, Windows `%LOCALAPPDATA%` per-user ACL, Linux `0700` config dir). If app lock is enabled, settings containing trusted aliases can optionally be encrypted with a key derived from the OS keystore protector (not a user PIN-derived key, to avoid lockout/data loss); document clearly that app lock gates UI access, while OS user authentication protects the account.

---

## 8. Security Boundaries and Trust Zones

| Zone | Contents | Trust |
|---|---|---|
| Untrusted network | LAN frames before TLS; any peer attempting connections | Untrusted; only bounded TLS handshake/rate-limited parsing exposed before auth |
| Authenticated session channel | Control/data frames inside TLS after QR/PAKE + identity verification | Trusted only for the paired two identities; all fields re-validated |
| Core process memory | Keys, PAKE state, tickets, plaintext chunks in bounded buffers | Trusted; zeroized where feasible; no swap/core-dump guarantees beyond OS controls |
| App-private storage | Wrapped keys, settings, trust entries | Limited trust; keys unusable without OS keystore/DPAPI/TPM/Secret Service |
| User filesystem destinations | Received files in public folders | Outside app trust boundary; OS permissions/FDE protect at rest; other apps can read as normal user files |
| UI layer | Sanitized view models, manifests, paths, progress | Trusted for display/consent, but never receives long-term keys or bulk plaintext |

**Threats explicitly delegated to the OS:** compromised user account/malware with user-level access, rooted/jailbroken device, keyloggers, malicious OS updates, physical coercion, hardware side channels. Details in `05_SECURITY_ARCHITECTURE.md`.

---

## 9. Network and Ports

| Purpose | Protocol / Port | Notes |
|---|---|---|
| Control + data channels | TCP 43871 (default; ephemeral fallback) | TLS 1.3; ALPN distinguishes `liora-ctrl/1` / `liora-data/1`; bind/advertise LAN interface address(es) |
| Service discovery | mDNS UDP 5353 (`_liora._tcp.local.`) | Standard mDNS; no unicast WAN DNS |
| Discovery fallback | UDP 43872 | Broadcast request/subnet; unicast reply; rate-limited |
| LAN Radar | Ephemeral local sockets / ICMP / mDNS / SSDP | No fixed inbound service; bounded probes only |
| WAN / internet | **None** | No HTTP(S) client in product code paths; no STUN/TURN/relay/UPnP/NAT-PMP |

Windows Firewall installer rule (Private profile only, program-scoped to `Liora.exe`) permits inbound control/data/discovery. If Windows classifies the network as Public, Liora does not override it; it explains the issue and offers a settings link.

---

## 10. Failure Handling Summary

| Failure | Detection | Behavior |
|---|---|---|
| Offer expired | Monotonic deadline / timer | Offer revoked; QR/code zeroized; generic pre-auth rejection |
| Offer claimed twice concurrently | Atomic CAS | One session; losers closed with uniform error; no secret leak |
| Wrong code | PAKE confirmation mismatch | Attempt counted; after 5 lock; same generic invalid response |
| MITM/relay | QR/PAKE channel-binding + identity signature failure | Abort before manifest; security event; no data/metadata exchanged beyond key material |
| Peer not in local subnet | Remote/local address validation | Connection refused; no retry outside scope |
| Data channel ticket replay | Hash match, single-use, TTL, session binding | Reject and close; security event; active session unaffected or flagged per policy |
| Network drop | Socket error/timeout | Reconnecting grace 10 min; resume missing parts; cleanup after timeout |
| Corrupt part | BLAKE3 part mismatch | Drop connection or request part retransmit if protocol allows; receiver marks failed; final root failure rejects/removes file |
| Disk full during transfer | Preflight + write error | Stop, keep/cleanup temp per policy; no partial final file; both sides notified |
| App killed/crash | Next launch orphan sweep; OS temp state | Pending/temp files cleaned after threshold; no final partials |
| Android background limit hit | FGS timeout callback | Graceful pause; notification; resume when foregrounded |
| Network isolated (AP isolation) | Scan/discovery yields no peers; diagnostics | Guidance card; no relay fallback |
| Version mismatch | TLS/protocol envelope check | Clean “needs update” error; no partial compatibility |

---

## 11. Extensibility and Forward Compatibility

- **Protocol versioning:** `liora/1` major version in QR/ALPN/envelope. Unknown critical fields/capabilities reject; unknown optional capabilities ignored. Crypto suite IDs allow adding ML-KEM-1024 or other PQC suites later without breaking v1.
- **QUIC evaluation (post-1.0):** If QUIC shows measurable gain without weakening firewall reliability, it becomes an alternate transport under the same pairing/session/protocol semantics, advertised via capability flag; TCP remains fallback for v1 peers.
- **iOS/macOS:** Core is portable Rust; UI/OS adapters would be new, protocol unchanged.
- **CLI:** `liora-cli` can expose send/receive/QR for headless Linux/Windows power users using the same core.
- **Plugin-free design:** No dynamic plugins/extensions in v1.0.

---

## 12. Architecture Decisions (see doc 13 for full ADR log)

| ADR | Decision |
|---|---|
| ADR-0001 | Rust core shared across platforms; Android Flutter UI via FFI |
| ADR-0002 | Native Rust desktop UI (`egui`/`eframe` + `wgpu`) for Windows and Linux; no web/Flutter on desktop |
| ADR-0003 | TCP + TLS 1.3 with parallel data channels (QUIC deferred) |
| ADR-0004 | QR secret + SPAKE2 code pairing, single-use 30 s offers, TLS exporter channel binding |
| ADR-0005 | Hybrid PQC: X25519MLKEM768 KEX; Ed25519 + ML-DSA-65 identity signatures |
| ADR-0006 | Content-free app persistence; direct writes to public category folders via adapters |
| ADR-0007 | User-triggered, scope-guarded LAN Radar with no credential/payload probing |

---

*End of `04_SYSTEM_ARCHITECTURE.md`.*
