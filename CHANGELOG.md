# Changelog

All notable changes to Liora are documented here. Versions follow SemVer.

## [1.4.0] - 2027-01-01

### What's new

- **Android app shortcuts (long-press the Liora icon):** quick deep-links to
  **Send files**, **Receive files**, **LAN Radar**, and **Trusted devices** —
  each opens Liora straight to that screen.
- **Android Quick Settings tile:** a "Liora" tile in the shade opens the app, so
  it is one tap away (handy while a transfer is running) without hunting for the
  icon.

### Security

- Both are **additive and fail-safe**. A normal launch is completely untouched:
  the deep-link action is only ever set by a shortcut/tile and is consumed once;
  a missing, malformed, or unknown action simply opens the app normally. The
  tile is bound only to the system (`BIND_QUICK_SETTINGS_TILE`). Nothing new is
  transmitted and no new runtime permission is required.

### Notes

- Android versionName 1.4.0 / versionCode 15; desktop 1.4.0. Desktop and Linux
  artifacts are functionally unchanged from 1.3.0 (this increment is Android).
- **Please test on-device:** shortcut/tile deep-link behavior needs a real phone
  + launcher to verify end-to-end and cannot be exercised from a build machine.
  If a shortcut or the tile misbehaves, report it and it will be fixed.
- **Deferred (with reasons):** the safe "send-prompt queue." Reliable
  device-targeted scheduling is constrained by the privacy-preserving rotating
  discovery IDs (peers can't be matched to a specific trusted device without
  undoing that anti-tracking property); a safe prompt-based design is proposed
  separately.

## [1.3.0] - 2027-01-01

The first increment of the automation phase (desktop).

### What's new

- **Post-transfer command (desktop, opt-in):** Settings → Behaviour has a new
  "Run a command after each transfer" field. When set, Liora runs it through the
  system shell once each time a transfer completes (send or receive), with
  `LIORA_DOWNLOAD_ROOT` available in the command's environment. It complements
  the existing "Open the download folder when a receive completes" option.

### Security

- The post-transfer command is strictly **opt-in** (empty means it never runs),
  runs on your own PC under your own account, and is clearly labeled ("only add
  commands you trust"). It is stored locally in `ui_prefs.json` and never sent
  anywhere. It is a detached, non-blocking spawn, so it can never freeze the UI.

### Notes

- Android versionName 1.3.0 / versionCode 14; desktop 1.3.0. Android and Linux
  artifacts are functionally unchanged from 1.2.0 (this increment is desktop).
- **Deferred to a later release (with reasons):** Android Quick Settings tile /
  shortcuts and scheduled/queued sending. The Android surface needs on-device
  verification that isn't possible from a build machine, and scheduled/queued
  sending is constrained by the privacy-preserving rotating discovery IDs —
  peers deliberately can't be matched to a specific trusted device without
  undoing that anti-tracking property. A safe plan for both is proposed
  separately.

## [1.2.0] - 2027-01-01

### What's new

- **Per-device auto-accept (opt-in):** each trusted device now has an
  **Auto-accept files** toggle on the Trusted screen (Android + desktop). When
  on, that device's incoming transfers are accepted without the per-transfer
  Approve tap. It is **off by default** — the normal review-and-accept gate is
  unchanged unless you explicitly opt a specific device in.
- **Radar quick-connect:** the LAN Radar's "Liora devices nearby" list now has a
  **Send** action (Android + desktop) that jumps straight to the send flow for
  that device, so you no longer have to find it elsewhere first.

### Security

- **Auto-accept is granular, opt-in, and never skips validation.** Even with it
  on, the manifest is still fully validated and the arrival-time
  dangerous-content gate still runs — only the manual Approve tap is skipped,
  and only for the device you opted in. The global default remains "approve
  every transfer" (this is the per-device form of auto-accept).
- **The trust store is untouched.** Auto-accept choices live in `settings.json`
  (keyed by device id), *not* in the integrity-tagged trust store, so existing
  `trust.json` files are never invalidated and no device ever has to re-pair.
  Forgetting a device also clears its auto-accept entry, and only devices
  already on the trusted list can be opted in (an unknown id is rejected).

### Notes

- Android versionName 1.2.0 / versionCode 13; desktop 1.2.0.

## [1.1.2] - 2027-01-01

### What's new

- **Author & copyright in the About screen:** the About section (Android
  Settings → About, and desktop Settings → About) now shows **Author: Ayush
  Gupta** and **© 2026 Ayush Gupta**, so the author is visible in-app on every
  platform — matching the Windows executable's Company/Copyright metadata and
  the installer's Publisher.

### Notes

- Android versionName 1.1.2 / versionCode 12; desktop 1.1.2. The Android
  signing certificate already carries the author (`O=Ayush Gupta`); the app
  name/label stays "Liora" (the brand). Windows executable metadata is
  unchanged from 1.1.1.

## [1.1.1] - 2027-01-01

### What's new

- **Publisher / copyright metadata on Windows:** the executable's version
  resource now carries the author and copyright — File Properties → Details
  shows **Company: Ayush Gupta**, **Copyright: "Copyright (c) 2026 Ayush
  Gupta"**, and the correct product version. The installer's Publisher
  (Add/Remove Programs) was already "Ayush Gupta"; this completes the
  executable's own metadata.

### Security

- **Version resource no longer drifts:** `desktop/build.rs` now generates the
  Windows version resource from the crate version at build time, so the
  embedded FileVersion/ProductVersion always match the release (it was
  hard-coded and had gone stale at 0.1.0). No change to the signing model —
  artifacts remain Authenticode-signed with the project's **self-signed**
  certificate, so Windows still shows "Unknown publisher" in the UAC/SmartScreen
  prompt until a CA-issued certificate is purchased. The author name is embedded
  in the certificate subject (`CN=Liora (Ayush Gupta)`), the file Company, and
  the installer Publisher.

### Notes

- Android versionName 1.1.1 / versionCode 11; desktop 1.1.1. Android and Linux
  artifacts are functionally identical to 1.1.0 (this release corrects the
  Windows executable's embedded metadata).

## [1.1.0] - 2026-12-31

### What's new

- **"As shared" storage layout (Android + desktop):** a new save-layout option
  that recreates the sender's folders and file names exactly as they were
  shared — no category sorting. A shared `Trip/raw/a.jpg` arrives as
  `Download/Liora/Trip/raw/a.jpg` (Android) or `<root>/Trip/raw/a.jpg`
  (desktop). It sits alongside the existing Category-folders and Single-folder
  layouts (Settings → Storage).
- **Multiple folder selection + merged file & folder picking (Android):** the
  folder picker now selects several folders at once via the system multi-select,
  and files and folders combine into one single send. Desktop already combined
  picks; the wording now makes the merge explicit.
- **Radar shows device names + IPs:** LAN Radar now lists nearby Liora devices
  with their advertised name, IP address and port, and labels reachable hosts
  that run Liora with their name (desktop gains a "Device" column). The names
  come from the same LAN broadcasts Liora already uses for discovery — nothing
  new is collected.

### Security

- **`as_shared` cannot escape the receive folder:** the sender's relative path
  is sanitized engine-side (rejects `..`, absolute paths, NUL and empty
  components, sanitizes Windows reserved names, enforces length bounds) before
  it is joined to the root, and the Android public-Downloads import re-validates
  it again. A hostile manifest can never write outside the chosen folder.
- **The dangerous-content arrival gate is unchanged** and still runs before any
  file is published — in every layout, including `as_shared`.
- **Multi-folder picker** persists only read access to the folders you choose;
  symlinks and special files are skipped when copying a folder tree.
- Internal audit of the 1.0.x changes (save-location persistence, transfer wake
  locks, always-receive) found no regressions; path handling and the trust store
  remain fail-closed.

### Notes

- Android versionName 1.1.0 / versionCode 10; desktop 1.1.0.

## [1.0.2] - 2026-12-28

Adds an opt-in "always receive from trusted devices" mode so trusted sharing
is smooth without giving up the approval gate.

### Added

- **Always-receive trusted mode (Android + desktop):** a new toggle on the
  Trusted screen keeps the trusted-receive listener armed indefinitely instead
  of the 5-minute window. While on, trusted devices on the same network can
  connect anytime Liora is open, and the listener re-arms itself after each
  session, a network change, or a foreground resume — no re-arming taps. The
  mode is persisted across restarts. The one-off "Arm for 5 minutes" action
  remains for users who prefer the timed window.

### Security

- **Manifest approval is unchanged.** Even in always-receive mode, every
  transfer still requires the receiver to review and Accept the file list
  before anything is written. Always-receive removes the re-arming step, not
  the approval gate.
- Always-receive **fails closed** with an empty or corrupt trusted-device list
  (no listener is armed). It **pauses automatically when the app leaves the
  foreground** (the Android background-listener invariant) and re-arms on
  resume, and it re-binds safely when the local network changes.
- A trusted device is still cryptographically authenticated against the stored
  hybrid identity before any session starts.

### Notes

- Android versionName 1.0.2 / versionCode 9; desktop 1.0.2.

## [1.0.1] - 2026-12-27

Bug-fix release: your chosen save location now survives restarts, and
Android transfers keep the CPU and Wi-Fi radio awake so screen-off power
saving can no longer throttle them.

### Fixed

- **Save location persisted across restarts:** changing the receiver root
  (desktop Settings → Storage) is now written to `settings.json` and restored
  when the app opens. A stale or unavailable root (e.g. an unmounted drive)
  falls back to the platform default. The Android "write straight to
  Downloads" mode still forces `Download/Liora` regardless of any persisted
  root.
- **Android transfer wake locks:** the foreground transfer service now holds
  a partial CPU wake lock and a Wi-Fi radio lock while a session is active,
  so doze / screen-off power saving can no longer throttle or stall in-flight
  LAN transfers. Both are released the moment the session ends (with a 6-hour
  hard safety cap against leaks).

### Notes

- **Speed investigation:** the Beam engine's hot path was audited — it is
  already fully parallelized (8 concurrent streams, reusable buffers,
  zero-copy framing, positional writes, credit-based sliding window).
  Remaining speed variability comes from Wi-Fi rate adaptation, phone
  thermals, and — on Android's default receive mode — the
  staging → Downloads import copy competing for flash I/O. The opt-in
  direct-to-Downloads mode removes that second copy; it remains pending
  on-device verification.
- Android versionName 1.0.1 / versionCode 8; desktop 1.0.1.

## [1.0.0] - 2026-12-27

The stable, feature-complete release. The transfer engine is now named
**Beam** — Liora's direct, private, end-to-end-encrypted LAN stack (wire
protocol `liora/1` is unchanged; v0.1.x peers interoperate with 1.0.0).

### Added

- **Beam engine naming:** the Rust core stack is branded **Beam** across the
  README, docs, in-app Security/About screens and release notes. The wire
  protocol identifier stays `liora/1`.
- **Launch-time update check + Home "Update available" card (Android &
  desktop):** opening the app makes one *foreground* request to the official
  GitHub Releases API. If a newer release exists, the Home screen shows a card
  with the new version, release title and notes. One tap (**Download &
  install**) downloads the asset, verifies it against GitHub's published
  SHA-256 digest (fail-closed) and opens the installer — Android's package
  installer on phones, the Inno Setup installer on Windows. A dismiss ("Later")
  hides the card for that version. Failed checks are silent; nothing is ever
  downloaded or installed without a tap, and there are no background or
  periodic checks. Desktop keeps its explicit **Settings → Updates → Check for
  updates** action as well.

### Changed

- **Privacy wording updated to match actual behavior:** README, SECURITY and
  the docs now describe the single foreground launch check honestly ("checks
  once when the app opens in the foreground; no background/periodic checks, no
  telemetry"). In-app copy (Settings → Updates, Security Center) updated to
  match.
- Android versionName 1.0.0 / versionCode 7; desktop 1.0.0.

### Security

- **Data-leakage audit (internal, pre-release):** no analytics, crash-reporting
  or telemetry SDKs anywhere (Flutter, Kotlin or Rust); no Rust HTTP/WAN
  egress — all Rust sockets are LAN peers or local discovery; the only outbound
  connections are the HTTPS update checks to `api.github.com` and its asset
  redirects (Dart on Android, Rust/rustls+webpki-roots TLS 1.3 on desktop,
  https-only with `Liora/<version>` User-Agent, no cookies or identifiers);
  discovery adverts rotate their id every 24 h and carry only alias/role/port/
  LAN IPs; cleartext is disabled app-wide; `allowBackup=false` plus complete
  cloud-backup and device-transfer exclusions in `data_extraction_rules.xml`
  (device-transfer exclusions extended to database/sharedpref/external for
  defense-in-depth); the five debug-only error logs are now gated behind
  `kDebugMode`, so release builds log nothing at all.

### Caveats (unchanged, disclosed)

- The Windows code-signing certificate is still **self-signed** (not publicly
  trusted), so SmartScreen warns on first run; a CA-issued certificate is
  pending. The Android APK is signed with the project release key (v2+v3).
- No independent external security review has been performed yet.
- The v0.1.5 opt-in "Write straight to Downloads" mode remains pending
  on-device verification.

## [0.1.5] - 2026-12-26

Adds an opt-in way to receive very large files on Android without a staging
copy. The default behavior is unchanged.

### Added

- **Opt-in "write straight to Downloads" receive mode (Android):** a new
  Settings → Storage toggle. When enabled — and the user grants the Android 11+
  "All files access" permission — received files are written directly into the
  public `Download/Liora/<category>/` folder instead of being staged in private
  app storage and then copied to Downloads. This removes the second copy, so a
  large receive needs roughly half the free space (one copy instead of two).
  Turning the option on without the permission opens the system page to grant
  it; the toggle declines while a transfer is active and applies by restarting
  the engine.

### Notes

- This mode is strictly opt-in and additive. With it off (the default), Liora
  keeps using the scoped MediaStore import exactly as before.
- It relies on `MANAGE_EXTERNAL_STORAGE` ("All files access"), a broad,
  privacy-sensitive permission that is only ever granted by the user in system
  settings. It is declared in the manifest but unused unless the option is
  enabled.
- The direct write path goes through Android's shared-storage (FUSE) layer, so
  throughput can differ from the private-staging path; it trades a little I/O
  speed for the space savings.
- **Pending on-device verification:** the All-Files-Access direct-write path
  could not be exercised on a physical phone during development. It is opt-in
  and clearly labeled; please test it (enable, grant, receive, confirm the file
  lands in `Download/Liora`) and report anything unexpected.
- Android versionName 0.1.5 / versionCode 6; desktop 0.1.5. Windows artifacts
  remain Authenticode-signed with the self-signed project certificate.

## [0.1.4] - 2026-12-26

Follow-up to the 0.1.3 backlog: network-change resilience and reclaiming the
Android receive staging space. Additive; `liora/1` wire format unchanged.

### Added

- **Network-change re-advertisement**: when the device's local LAN addresses
  change (Wi-Fi switch, DHCP renewal, interface flap), the engine notices on its
  next state tick and re-advertises, so peers can find it again at the new
  address. This complements the existing in-session resume, which already
  reconnects a dropped transfer within its grace window — together they make a
  mid-session network change far less likely to end the transfer. Applies to
  Android and desktop.
- **Android receive staging cleanup**: once a received file is successfully
  published to public Downloads, its app-private staging copy is deleted, so a
  large receive no longer keeps two full copies on disk. Only paths inside the
  app's private data directory are ever removed (defensive guard), and a
  cleanup failure never fails the import.

### Notes

- The Android transfer-time copy (engine staging → Downloads) still happens;
  removing it entirely would mean rearchitecting the Android receive path to
  stream received parts straight into MediaStore, which needs on-device
  verification. The 0.1.4 change removes the *permanent* second copy.
- Automatic reconnect of an already-dropped transfer remains bounded by the
  existing resume grace window; 0.1.4 improves discoverability after the local
  network changes rather than extending that window.
- Android versionName 0.1.4 / versionCode 5; desktop 0.1.4. Windows artifacts
  remain Authenticode-signed with the self-signed project certificate.

## [0.1.3] - 2026-12-25

Large-transfer quality-of-life features from the post-0.1.2 backlog. All are
additive and keep the `liora/1` wire format unchanged, so 0.1.x peers
interoperate.

### Added

- **Disk-space preflight**: before a receiver accepts a manifest, the engine
  probes free space on the destination filesystem (`statvfs` /
  `GetDiskFreeSpaceExW`) and refuses the transfer when it plainly cannot fit,
  with an actionable message. The review screen shows the available space; the
  check fails open when free space cannot be read, so a transfer is never
  blocked by a missing probe.
- **Sender bandwidth limiter**: a token-bucket cap on send throughput, set from
  Settings → Transfer speed (Android) or Settings → Transfer speed (desktop).
  `0` means unlimited. It applies live to an in-progress transfer and is
  persisted in `settings.json`.
- **Peer identity fingerprint**: the session screen now shows a short
  fingerprint of the peer's hybrid public identity next to the verification
  phrase, so a user can confirm out-of-band that they are paired with the
  expected device. (Trusted-device matching already pins the full identity; this
  makes it visible.)
- **Crash-safe metadata writes**: the trust store, `settings.json`, and desktop
  UI preferences are now written via a shared temp-file + `fsync` + atomic
  rename helper, so a power cut can never leave a truncated or zero-length
  state file behind.

### Changed

- `liora-storage` gained a small, safe FFI surface (`disk::free_space`,
  `atomic_write_bytes`) — the only FFI in the workspace; every other crate keeps
  `#![forbid(unsafe_code)]`.

### Notes

- Still pending (deliberately deferred because they need on-device verification
  or rework of the Android storage path): automatic reconnect after a local
  network change, and removing the Android receive stage→Downloads copy. The
  transfer progress view already reports bytes, percent, speed, ETA and the
  current file.
- Android versionName 0.1.3 / versionCode 4; desktop 0.1.3. Windows artifacts
  remain Authenticode-signed with the self-signed project certificate (SmartScreen
  warns until a CA certificate is purchased).

## [0.1.2] - 2026-12-25

Update-flow polish, large-transfer speed work, and release/CI housekeeping.

### Added

- **Android signature-mismatch pre-check**: before opening the package
  installer, Liora compares the downloaded APK's signing certificate with the
  installed app. If the update was signed with a different key (for example an
  old debug-signed build), Settings -> Updates explains that the old app must be
  uninstalled once instead of failing inside Android's installer.
- **Outbox cleanup**: removing a pick from the send list (or clearing the
  selection) deletes its cached copy from `cacheDir/liora_outbox`; partial
  failed copies are removed immediately, and orphaned outbox files left by a
  previous app process are swept on the next launch. This prevents tens of GB
  of cached copies from leaking.
- `docs/RELEASING.md`: maintainer runbook for offline signing, manual GitHub
  Release publishing, and verification.
- `launchApkInstaller` outcome `signatureMismatch` (Dart API).

### Changed - large-transfer throughput (30 GB-class files)

- Sender now uses a sliding-window credit pipeline (refills a slot as soon as
  any `PartAck` arrives) instead of draining a batch barrier every
  `initial_credits` parts.
- Zero-copy DATA framing: the 61-byte prefix and the 4 MiB payload are written
  straight to TLS instead of copying into a second 4 MiB frame buffer.
- Per-stream reusable payload buffer and cached source file handles (one open
  per file instead of one per 4 MiB part).
- Larger rustls connection buffer (1 MiB) on data/control TLS connections.
- Receiver reuses one receive buffer per stream and writes parts with
  positional I/O (`write_all_at`/`seek_write`) outside the shared file lock, so
  concurrent streams on the same file no longer serialize their 4 MiB writes.
- Protocol version and wire format are unchanged (`liora/1`, compatible with
  0.1.1 peers).

### Fixed

- Android `cacheFiles`/`cacheDirectory` no longer leave partial files/folders
  in the outbox when a copy fails.
- CI: tag workflow `.github/workflows/release.yml` is now Linux-packaging-only
  and uploads its artifacts; Windows and Android artifacts are built, signed
  and published locally by the maintainer because release signing keys never
  leave the offline machine. `kotlin.incremental=false` avoids the Kotlin
  incremental-cache failure seen on CI Android builds.
- README release/update/status text refreshed to match published v0.1.x
  releases and the self-signed Windows certificate disclosure.

### Notes

- Android versionName 0.1.2 / versionCode 3; desktop 0.1.2.
- Windows installer/exe remain Authenticode-signed with the self-signed project
  certificate (`CN=Liora (Ayush Gupta)`); SmartScreen still warns until a
  CA-issued certificate is purchased.
- Devices still on the debug-signed 0.1.0 must uninstall it once; 0.1.1 and
  0.1.2 share the release key and update in place.

## [0.1.1] - 2026-12-24

Signed release build — the first published with the project's own signing keys,
and the version bump that lets the in-app GitHub updater deliver 0.1.0 → 0.1.1.

### Added

- **Release signing**: the Android APK is signed with the `liora-release`
  keystore (replacing the debug-key fallback); the Windows exe/installer are
  Authenticode-signed with the project code-signing certificate.
- Version bump to 0.1.1 to exercise the end-to-end update flow.

### Notes

- Android devices running the earlier **debug-signed** 0.1.0 must uninstall it
  before installing this release-key build (Android blocks signature-mismatch
  upgrades). After that one time, in-place updates work normally.
- The Windows certificate is self-signed for now, so other PCs show it as
  untrusted (a one-time SmartScreen prompt). Public trust requires a CA
  code-signing certificate.

## [0.1.0] - 2026-12-24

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

### Added — Tier 2 features (trusted devices, resume, Security Center, storage, theming, Linux)

- **Trusted devices & trusted reconnect (`mode=TRUSTED`)**: explicit opt-in
  "Trust this device" after QR/code pairing pins the peer's Ed25519 + ML-DSA-65
  identity in a local trust store (`trust.json`) protected by an HMAC-SHA-256
  tag with a separate random key (`trust.key`). Tampered stores, a missing key
  with existing entries, or corrupt JSON fail closed (entries dropped, warning
  surfaced, trusted receive refuses to arm until a device is re-paired).
  Trusted reconnect performs a hybrid `IdentityAuth` handshake with ledger
  `TRUSTED_RECONNECT` capability, generic uniform failure for unknown peers,
  and offers a Trusted devices screen on desktop and Android (forget, paired
  date, fingerprint, phrase).
- **Trusted receive & Trusted-only mode**: arm a 5-minute "Trusted receive"
  window (`arm_trusted_receive`) so an already-trusted device can send without
  scanning; the advert switches to `role=receiving`, `offer=false`. Auto-disarms
  on expiry, app background (`set_foreground{active:false}`), network IP
  change, user Stop, opening a pairing offer, app quit/arming again, forgetting
  the device, disconnect-all, or a successful TRUSTED auth. Trusted-only mode
  blocks new QR/code `start_offer`/`join_qr`/`join_code` with a clear message
  and revokes an open offer when enabled.
- **In-session reconnect/resume (doc 06 §10)**: control-connection loss enters
  a Reconnecting state with an absolute 10-minute grace deadline. The receiver
  keeps pending files, rotates single-use `ResumeGrant` tokens, bumps the
  epoch, retires old tickets/streams and accepts `ResumeAuth` over a pinned
  `liora-ctrl/1` TLS connection on the data listener; the sender verifies
  `ResumeAck`, restores from `TransferState` and reopens data channels for
  missing parts. UIs show reconnect progress/countdown and a restored banner;
  activity notes the resume. Unit + end-to-end loopback tests cover MAC/token/
  epoch/grace validation and a real control drop that resumes to completion.
- **Security Center**: desktop (Ctrl+7) and Android screens showing protocol/
  cipher suite, trusted-device count and warnings, this device's identity
  fingerprint, trusted-only and storage layout, the in-memory-only notice, and
  a capped newest-first in-memory security activity feed (no file names/paths,
  never persisted, cleared on restart).
- **Single-folder storage layout**: choose category folders (default) or a
  single destination root (`set_storage`, persisted in `settings.json`) with a
  save-folder picker on desktop; both layouts publish under
  `<root>/<Category>/...` with no extra Liora nesting in single-folder mode.
- **Appearance themes & reduced motion**: System / Light / Dark theme modes
  persisted on both platforms (Android fully applies light/dark palettes and
  system chrome; desktop applies the resolved theme to egui chrome, with
  individual screens still using the dark brand palette constants in places),
  plus a Reduce motion preference (Android disables animations; desktop stores
  and applies motion preference plumbing).
- **Localization readiness**: Flutter ARB scaffolding (`flutter_localizations`,
  `intl`, `l10n.yaml`, `app_en.arb`, generated bindings), locale-aware
  timestamps, Home screen strings and localized Material delegates. Remaining
  hard-coded strings and the Hindi plan are documented in
  `docs/LOCALIZATION.md`; desktop stays English-only with an in-app note.
- **Linux packaging (M5 scaffold)**: `desktop/installer/linux/` contains a
  `.desktop` entry, AppStream metadata, `.deb` control and `.rpm` spec
  templates, icons from the brand export, and
  `build-linux-packages.sh` (deb/rpm/AppImage). CI gains a Linux desktop test
  + packaging smoke job and the release workflow adds a `linux-package` job
  uploading AppImage/deb/rpm artifacts into the draft release. These Linux
  artifacts are built on Linux CI, not on the Windows dev machine.

### Added — transfer speed & progress UI

- **Parallel chunked transfer (torrent-style)**: the sender now uses the data
  channel credits the receiver already grants (`initial_credits`, doc 06 §7.4)
  to keep up to 8 parts in flight per stream instead of one, across the 8
  parallel data streams. Large files saturate the LAN link instead of waiting
  for a per-part acknowledge round-trip; retry, resume and per-part hash
  verification are unchanged (the loopback suite covers multi-part and
  resume-after-drop transfers).
- **Steady speed meter**: transfer speed is now an exponential moving average
  (~0.8 s) rather than a raw per-200 ms delta, so it no longer oscillates
  between 0 and a spike as 4 MiB parts are acknowledged.
- **Elapsed time & ETA**: both the Android and desktop transfer screens now
  show elapsed time and an estimated time remaining (`ProgressView` gained
  additive `elapsed_ms` / `eta_ms` fields).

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

- Rust core workspace tests pass offline (`liora-core`: 15 unit + 12 loopback
  tests, including trusted receive/reconnect, tampered trust store, single
  folder storage, trusted-only blocking and resume after a real control
  connection drop; other workspace crates green). Desktop tests pass (21,
  including UI prefs/theme tests). Flutter tests pass (14) and analyze has no
  errors/warnings (only pre-existing/Flutter deprecation infos).
- Release-mode Android APK and Windows desktop exe + Inno Setup installer
  rebuilt (`--release`), SBOM/checksums/release notes regenerated, artifacts
  copied to `dist/` and the owner's Desktop.
- Signing state for this local build: the APK is release-mode but uses the
  debug signing key because no Android release keystore/`key.properties` or
  `LIORA_KEYSTORE_*` secrets are configured; the desktop exe and installer are
  Authenticode-unsigned because no Windows certificate is configured. These are
  local release-mode artifacts, not owner-signed public releases.
- Linux packages and CI workflows could not be executed in this Windows-only
  environment; they are verified only by syntax/template review.
- Android runtime flows requiring a physical device (Share Sheet, foreground
  notification permission, QR camera) remain device-verification items.

### Known limitations / next up

- **Deferred P1 items (doc 10 §3.3/§3.4)** not in this release: trusted
  auto-accept rules (per category/size/time-window), network-safety automation
  rules, in-app help/FAQ, optional terminal CLI, per-category custom
  destinations, and a completed Hindi translation. Android has the English ARB
  catalog and localization infrastructure; most non-Home screens still contain
  inline English strings (tracked in `docs/LOCALIZATION.md`).
- **Theme coverage:** Android light/dark/system is complete; desktop theme
  switching currently restyles egui chrome while many screen widgets still
  draw with the dark palette constants and need a follow-up palette pass.
- **Localization coverage:** English ships in v1.0; Hindi is marked "coming
  after v1.0" in Settings. Desktop has no string catalog yet.
- **Linux:** packaging templates, build script and CI jobs are committed, but
  packages were not built or runtime-tested locally (Windows-only environment);
  they require the Linux CI runner or a Linux host. Linux packages are unsigned.
- **Real Android release keystore and Windows code-signing certificate** are
  owner-supplied secrets; release-mode builds without them deliberately warn
  and fall back to debug-key signing (APK) or unsigned exe/installer, and
  should not be published as final until the owner provides signing secrets.
- Published GitHub Releases and local runtime verification on physical devices
  (QR camera, Share Sheet, foreground service notifications, installer UAC/
  firewall flow, cross-device trusted reconnect/resume) remain outstanding.
