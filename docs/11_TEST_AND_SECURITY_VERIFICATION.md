# Liora — Test and Security Verification Plan

| Field | Value |
|---|---|
| Document | `11_TEST_AND_SECURITY_VERIFICATION.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-20 |
| Related | `00-IMPLEMENTATION_PLAN.md`, `01_PRODUCT_REQUIREMENTS.md`, `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md`, `07_TRANSFER_PERFORMANCE.md`, `08_STORAGE_AND_SORTING.md` |

---

## 1. Purpose and Release Gates

This document defines how Liora proves the promises in docs 01–10 before release. It covers functional, protocol, security, privacy, performance, platform, accessibility, and release-integrity verification. Detailed feature behavior remains owned by the referenced specifications; this document owns **how it is tested, what evidence is required, and what blocks release**.

### 1.1 Quality gates (from doc 00 §8)

| Gate | Milestone | Exit evidence required |
|---|---|---|
| **G1 — Core proof** | M1 | Threat model reviewed; 64-way concurrent claim tests pass (QR + code); crypto library choices recorded with ADRs; no custom crypto; protocol test vectors TV-01–TV-10 committed and passing; `#![forbid(unsafe_code)]` enforced in core crates |
| **G2 — Alpha installables** | M2 | No plaintext metadata/content outside authenticated channel after pairing; QR/code screens capture-protected; all file writes path-safe; permission prompts contextual; Android APK + Windows installer complete a 5 GB folder transfer cross-platform |
| **G3 — Beta** | M3 | Fuzzers running in CI with no open crashes; dependency audit clean or time-bound accepted; performance within target tolerances or documented; accessibility baseline (AccessKit/TalkBack smoke, keyboard-only, 200% text); Radar scope tests pass |
| **G4 — v1.0 Android + Windows** | M4 | External security review complete with zero open Critical/High findings; signed Android APK + Windows Setup verified; SBOM + checksums + provenance published; privacy/security docs and contacts published; all P0 acceptance tests pass |
| **G5 — Linux v1.0** | M5 | Packaging QA on Ubuntu 24.04, Debian 12, Fedora 40; Secret Service/TPM fallback tested; no root daemon; three-OS interoperability matrix passes |

### 1.2 Definition of Done (per change)

A work item is done only when:

- Code is formatted, lint-clean, reviewed by a second engineer (or documented solo-review checklist before a team exists), and merged through CI.
- Unit tests cover new logic; security-relevant changes include negative tests; protocol changes update `06_PROTOCOL_SPECIFICATION.md`, test vectors, and compatibility notes.
- No plaintext file content, filenames, pairing codes, keys, IPs, or hostnames appear in logs, diagnostics, analytics, crash output, or notifications beyond the minimal UI.
- Dependency changes pass license and advisory gates and appear in the SBOM; new crypto/network crates have an ADR and security review.
- UI changes include light/dark, reduced-motion, large-text, keyboard/screen-reader, and localization-resource checks.
- Feature flags and protocol versioning rules are respected; no silent breaking changes within `liora/1`.
- Docs 00–14 and the test matrix are updated in the same change when behavior or user-visible text changes.

---

## 2. Test Levels, Environments, and Tooling

### 2.1 Test levels

| Level | Scope | Examples |
|---|---|---|
| **Unit / property** | Pure Rust crates, Dart widgets/controllers, Kotlin adapters | Scope guard CIDR checks, sanitizer table, transcript canonical bytes, protobuf bounds, ticket parsing, widget semantics |
| **Protocol component** | `liora-core` state machines against in-memory duplex streams | Offer CAS races, handshake ordering, ticket auth, resume, pause/ack credits, error mapping |
| **Process integration** | Two or more real processes on loopback / LAN namespaces | `liora-cli` sender↔receiver, TLS handshake group assertions, fault injection with `tc netem`/firewall rules, kill/restart cleanup |
| **Device / lab** | Real Android, Windows, Linux devices and reference router/AP | Cross-platform transfers, permissions, FGS/background, firewall profiles, MediaStore/SAF, notifications, capture shield, Radar |
| **System / acceptance** | Full app builds signed/unsigned as appropriate on clean VMs/devices | P0 acceptance run, WAN-blocked run, accessibility pass, benchmark suite W1–W6, installer/uninstaller QA |
| **Fuzz / adversarial** | Parsers, state machines, sanitizer, network inputs | Cargo-fuzz targets 1–8, hostile corpora, malformed mDNS/UDP/SSDP, MITM proxy |
| **External review** | Independent human review + penetration test before v1.0 | Scope in §12 |

### 2.2 Environment matrix

| Environment | Purpose |
|---|---|
| CI: Windows Server 2022/2025 runners (MSVC), Ubuntu 24.04 runners | Build, unit, integration, fuzz smoke, packaging checks, SBOM, provenance |
| Windows 11 x64 reference PC + Windows 10 22H2 x64 VM/PC | Desktop UI, installer, firewall, DPAPI/TPM, tray/taskbar/toasts, WSL-cross-LAN not used, capture API |
| Android 10 (API 29) old device if available, Android 13–16 mid-range + flagship, Android 17 (API 37) emulator/device | API-level permissions, MediaStore/SAF, FGS limits, share sheet, camera, Keystore StrongBox where present |
| Linux Ubuntu 24.04, Debian 12, Fedora 40 (M5) | Packaging, XDG dirs, Secret Service/TPM, X11 + Wayland, Orca/AT-SPI, libnotify/tray |
| Reference lab: 1 GbE, 2.5 GbE + NVMe, Wi-Fi 6 router (5/6 GHz, 160 MHz, clean channel), switch | Performance benchmarks W1–W6 and iperf3/storage baselines |
| Isolation lab: router with AP/client isolation, guest network, rogue AP/MITM proxy VM, WAN-blocked VLAN | Negative network, client isolation diagnostics, MITM/relay attempts, zero-WAN verification |
| Android emulator matrix (API 29, 33, 35, 36, 37) | Smoke UI, permission states, deep links/share intents; not a substitute for real-device performance/Keystore |

All test builds are clearly marked; performance and security acceptance use release-profile builds with logging off unless the test explicitly checks diagnostics.

### 2.3 Test data and corpus

- **Hostile filename corpus** from doc 08 §10 and doc 06: traversal, absolute paths, drive/UNC prefixes, ADS colons, reserved device names, trailing dots/spaces, bidi/control characters, 255/256-byte components, 1,024/1,025-byte paths, 32/33 components, NUL/invalid UTF-8, `.liora-part-` prefix collisions.
- **Type/danger corpus:** every listed magic family, renamed malware-style cases (`photo.jpg` = PE, `readme.txt` = HTML, `doc.pdf` = ZIP, `invoice.pdf.exe`, renamed ELF/APK, macro-enabled `.docm`/`.xlsm`, `.iso`, `.svg`, `.lnk`), benign files, truncated headers, ZIP-refined OOXML/ODF/EPUB/APK/JAR/MSIX.
- **Manifest/network corpus:** valid/boundary/oversized manifests, duplicate/gapped entry indexes, 10,000/10,001 entries, 4 MiB/4 MiB+1 aggregate, 64 KiB/64 KiB+1 control frames, 4 MiB/4 MiB+1 data payloads, malformed protobuf fields, unknown optional fields, unknown critical enums, zero/duplicate/oversized repeated fields.
- **Detection labels corpus:** bidi/zero-width/control characters, HTML/URLs, 10 KB strings, invalid UTF-8, right-to-left overrides, homoglyphs, ANSI escapes.
- **Test vectors TV-01–TV-10** are deterministic, committed, and non-secret; runtime values always come from the OS CSPRNG.

---

## 3. Acceptance Metrics and Exit Criteria

Release does not ship unless all of these hold (from doc 00 §7 and doc 01 §8):

| Area | Metric | Release target |
|---|---|---|
| Security | Critical/High open findings at release | 0 |
| Security | MITM / QR replay / offer-race test pass rate | 100% |
| Pairing | TTL accuracy / post-expiry successes | 30.0 s ± 0.25 s / 0 |
| Exclusivity | Second claimant successes on consumed or active offer | 0 (QR and code) |
| Integrity | Integrity mismatches accepted | 0 |
| Privacy | WAN packets from app during acceptance run | 0 |
| Privacy | Content bytes in app-private storage | 0 |
| Performance | `iperf3` overhead / 1 GbE / 2.5 GbE | ≤10% / ≥110 MB/s / ≥250 MB/s |
| Reliability | Resume success within 10 min grace; clean abort after expiry | Pass |
| Interop | Pairwise OS matrix Android↔Android, Android↔Windows, Windows↔Windows (+Linux at M5) | 100% |
| Usability | First-time transfer without help | ≥90% of 8 testers in ≤90 s |
| Accessibility | TalkBack/Narrator (+Orca at M5) smoke, keyboard-only flow, 200% text | Pass |
| Offline | Full send/receive/pair/Radar with WAN blocked | Pass |
| Stability | Crash-free acceptance runs | 100% |

---

## 4. Protocol and Cryptography Verification

### 4.1 Test vectors and deterministic crypto tests

| Vector | Automated check |
|---|---|
| TV-01 | Byte-exact `T` and both HMAC confirmations for fixed QR inputs |
| TV-02 | SPAKE2 PAKE messages/`K`/confirmations match reference vectors; RFC 9382 test vectors pass through the wrapper |
| TV-03 | Exact `session_id`, 4 phrase bytes, and phrase string |
| TV-04 | Exact Ed25519 + ML-DSA-65 signatures and both-verify success; single-signature/malformed/tampered transcript fails |
| TV-05 | Exact data-auth MACs for fixed session/ticket/exporter/stream IDs |
| TV-06 | Exact `ResumeAuth`/`ResumeAck` MACs |
| TV-07 | Valid/boundary manifests accepted; each invalid class rejected with the specified error/close code |
| TV-08 | Exact sanitizer outputs for the hostile filename corpus |
| TV-09 | DATA header parse results/errors for valid, boundary, and malformed headers |
| TV-10 | Exact TRUSTED-mode `T` and both `IdentityAuth` signatures; mismatched pinned bundle or certificate hash rejected |

Also asserted in unit/integration tests:

- TLS config exposes **only** TLS 1.3 and the single group `X25519MLKEM768`; handshake fails against a TLS 1.2-only peer or a classical-group-only peer (T-01, T-04).
- ALPN selects `liora-ctrl/1` / `liora-data/1`; wrong ALPN fails; no TLS resumption/0-RTT/session tickets are offered.
- `ServerCertVerifier` rejects a cert with the wrong SPKI pin (QR/data/resume) and accepts only the expected pin; code/trusted flows record the observed SPKI hash and bind it into `T`.
- Transcript canonicalization rejects identity length/encoding mismatches and mismatched cert hashes before any confirmation is sent.

### 4.2 Offers, pairing, and exclusivity

| ID | Test | Pass criterion |
|---|---|---|
| PR-01 | Offer creation, countdown, expiry with paused/fake monotonic clock | Expires at 30.0 s ± 0.25 s; late QR/code claims get uniform pre-auth failure; secret/code zeroized |
| PR-02 | **64-way concurrent claim — QR** | Exactly 1 authenticated session; 63 losers get `PairFailed{1}`/close; no second claim before or after session end |
| PR-03 | **64-way concurrent claim — code** | Exactly 1 authenticated session; losers uniform failure; repeated across wrong/valid code mixes |
| PR-04 | New offer while old open; background/lock/cancel/visibility change while open | Old offer revoked immediately; discovery stops advertising; late claim fails uniformly |
| PR-05 | Replay QR after claim, while session active, and after session close | All rejected with uniform pre-auth failure; no session metadata leaked |
| PR-06 | Wrong code attempts 1–5 | Host allows 5 attempts then locks/revokes (`UX-OFFER-LOCKED` host UI only); connector always sees generic `PAIR_UNAVAILABLE`; no “attempts remaining” leak |
| PR-07 | Rate limits (`RATE_PER_IP`, global handshake cap, UDP request limits) | Excess handshakes throttled/closed; legitimate pairing still succeeds after backoff; no unbounded task/socket growth |
| PR-08 | MITM proxy / relay between peers (QR, code, trusted) | Connection fails before manifest; no payload/file metadata exchanged; security event recorded locally |
| PR-09 | Version/capability mismatch | Unknown major rejected (`VERSION_UNSUPPORTED` where readable) or closed; missing `CAP_TRUSTED_RECONNECT` yields `PairFailed{1}` for TRUSTED; unknown optional caps ignored |
| PR-10 | Pre-auth failure message uniformity | Connector UI shows only the two generic messages in doc 06 §6.3; raw error codes/bytes identical for expired/claimed/wrong/locked/unknown offers (timing padded by failure delay) |
| PR-11 | Offer hidden from discovery after claim/expiry/background | mDNS/UDP `offer=0`/goodbye/no response; no pairing listener when idle/hidden |
| PR-12 | Wrong `cert_hash`, `offer_id`, mode, role, or `canon(identity)` | Connector aborts before confirm/auth; offer not claimed by malformed confirmation; host fails uniformly |
| PR-13 | SPAKE2 synthetic flow for nonexistent offer | Host computes synthetic SPAKE2/offer ID; wrong confirmation fails uniformly; no oracle for offer existence |
| PR-14 | Discovery spoof/fake peer pointed at attacker endpoint | Authentication still required; connection fails at QR/PAKE/identity; no manifest/payload sent |

### 4.3 Trusted reconnect (`mode = TRUSTED`, P1)

| ID | Test | Pass criterion |
|---|---|---|
| TR-01 | Happy path with both sides trusting each other and receiver armed | Mutual `IdentityAuth` verifies; no `PairConfirm`; standard manifest review appears; tickets/transfer proceed |
| TR-02 | Receiver not armed, expired 5-min window, backgrounded/locked, left screen, network changed | `PairFailed{1}` generic; no session; receiver UI not revealing trust existence |
| TR-03 | Sender unknown to receiver, receiver unknown to sender, key mismatch, forgotten entry | Fail closed with `PairFailed{1}`; no `IdentityAuth` sent when challenge mismatch detected; prompt to pair with a new code |
| TR-04 | TRUSTED handshake while a pairing offer is open | Offer unaffected; TRUSTED message never claims or consumes offer; trusted store lookup uses only trusted identities; one advert/listener policy enforced per state |
| TR-05 | Forgetting device / reset identity during active trusted session | Active session closes with `GoAway{SESSION_ENDED}`; pending cleaned; further trusted handshake fails |
| TR-06 | Replay or tamper `IdentityAuth` / cert hash / nonces | Verification fails; no manifest accepted; security event |
| TR-07 | Trusted-only mode enabled with open offer | Offer revoked after confirmation; unknown first-contact offers blocked; disabling restores pairing |
| TR-08 | Concurrent trusted attempts / armed trusted receive + new offer | Only one advert/session at a time; loser fails uniformly; arming disarms offer and vice versa |

### 4.4 Session, transfer, tickets, and resume

| ID | Test | Pass criterion |
|---|---|---|
| TF-01 | Consent gate: no `DATA_AUTH`/`DATA` before Accept | Receiver rejects pre-Accept data auth/data; no temp/pending file exists before Accept; Decline ends session with no payload |
| TF-02 | Directionality: receiver attempts to send payload / sender tries to write | Protocol error/close; only sender emits `DATA`; receiver only control/acks/verification |
| TF-03 | Data-channel auth & ticket tests | Valid single-use ticket succeeds; reused, expired (>10 min), cross-session, cross-epoch, wrong-stream, wrong-MAC, wrong-cert-SPKI tickets fail with `TICKET_INVALID`/close; invalid MAC does not consume a valid ticket |
| TF-04 | Channel binding | Relay/reconnect to data listener without matching exporter/ticket fails; data listener closed at session end |
| TF-05 | Credits & ordering | Credits start at 8/stream; sender never exceeds available credit; `PartAck` returns one credit; duplicate part ack/write is idempotent and returns OK |
| TF-06 | Corruption and retries | Corrupted part detected by BLAKE3; up to 3 attempts; third failure → `INTEGRITY_FAILED`; receiver deletes pending and never publishes bad file |
| TF-07 | File root / truncation / size mismatch | Wrong root or size → `FileVerified{status=2}`, pending cleaned, session failed; no final file |
| TF-08 | Zero-byte file, empty directory, one-part file, exact 4 MiB, 4 MiB+1, large multi-part file | Correct `part_count`, root hash, publish/creation behavior; no data frames for empty file |
| TF-09 | Pause/resume/cancel | Pause drains in-flight parts before `PAUSED`; no DATA while paused (violation rejected); resume sends missing parts only; cancel cleans pending, keeps earlier published files, warns when cancelling after partial delivery |
| TF-10 | Reconnect within grace (control drop at 30% and 80%, 10 s Wi-Fi toggle, cable pull) | New epoch via `ResumeAuth`; old tickets/credits revoked; fresh tickets/grant; missing parts only; success before absolute 10-min deadline |
| TF-11 | Resume negative tests | Wrong token, reused token, old epoch, expired grace, wrong cert pin, concurrent resume attempts, second drop before new grant received → fail closed; no session takeover/extension |
| TF-12 | Pause during drop | After resume both sides restore `Paused`; no DATA until `RESUME` |
| TF-13 | Heartbeat/idle | `Ping`/`Pong` every 2 s; timeout at 8 s triggers `Reconnecting`; unexpected message/sequence/epoch → `PROTOCOL_ERROR`/`PROTOCOL_STATE` |
| TF-14 | Partial-delivery policy | Pre-published files remain; all pending/incomplete files removed on failure/cancel/grace expiry; UI distinguishes delivered vs failed; temp/pending pattern verified |
| TF-15 | Resume after app process kill | Resume fails cleanly (grants/tickets gone); orphan sweep cleans pending temp/MediaStore items |
| TF-16 | 64-bit large files | Single file >20 GB; lab 100 GB file; folder >100 GB; progress/ETA/offsets correct; no 4 GB truncation |

---

## 5. Threat Matrix Verification (T-01–T-26)

The full threat table is in `05_SECURITY_ARCHITECTURE.md` §7. Verification evidence required per threat:

| Threat | Primary verification evidence |
|---|---|
| T-01 Harvest-now-decrypt-later | Config/unit tests assert TLS 1.3 + `X25519MLKEM768` only; packet capture shows TLS 1.3; classical-only peer fails handshake |
| T-02 MITM/relay | PR-08, TF-04, TR-06; external review confirms phishing-resistant binding and no transcript ambiguity |
| T-03 Rogue AP / ARP spoofing | MITM/rogue AP lab run fails authentication; verification phrase test; no plaintext before auth |
| T-04 Downgrade | TLS config negative tests (TLS 1.2, other groups, weak ciphers removed); unknown critical suite/capability rejected |
| T-05 QR replay | PR-01, PR-02, PR-05; captured QR bytes replay before/after expiry and after claim fail |
| T-06 Code brute force | PR-06, PR-07; simulated 5-attempt lockout, rate-limit load test; RFC 9382 vectors |
| T-07 Offline dictionary on PAKE | Crypto review of SPAKE2 usage/transcript; recorded transcript cannot be verified offline without live confirmation |
| T-08 Offer race | PR-02, PR-03 (64-way concurrent claim), repeated under load and both roles |
| T-09 Session hijack | TF-02, TF-03, TF-04, TF-10; no TLS resumption; socket audit shows no listener when idle |
| T-10 Rogue data channel / ticket replay | TF-03, TF-04; wrong SPKI/ticket/MAC/stream rejected; no ticket reuse across sessions/epochs |
| T-11 Resume token replay/takeover | TF-10, TF-11, TR-05; concurrent/expired/replayed resume fails; grace never extended |
| T-12 Malicious manifest/path abuse | TV-07, TV-08, storage corpus; before/after filesystem audit shows no escape/overwrite |
| T-13 Filename/type spoofing & malware | Type/danger corpus; dangerous warnings; renamed PE/ELF/APK/macro/SVG cases; arrival gate tests in §6; MOTW inspection |
| T-14 Parser/frame flooding DoS | Fuzz targets 1–8; boundary/oversize/fuzz tests; memory/RSS caps observed; no panics/over-allocation |
| T-15 Disk exhaustion / partial files | Free-space preflight tests; disk-full fault injection; crash/kill cleanup audit; no partial final path |
| T-16 Pairing secret leakage | Capture-shield checks (Android FLAG_SECURE, Windows WDA_EXCLUDEFROMCAPTURE where honored), no clipboard code, lock-screen notification check, logs/diagnostics scan, tapjacking overlay test |
| T-17 Out-of-scope/WAN egress | Scope-guard unit tests; packet capture during full acceptance + Radar; zero out-of-scope/WAN packets; dependency graph allowlist |
| T-18 Spoofed discovery | Fuzzed mDNS/UDP/TXT; fake-host tests (PR-14); hostile TXT/name sanitizer tests; no HTML rendering |
| T-19 Radar abuse | Packet capture review (only neighbor table, ICMP, TCP connect to fixed set, passive mDNS/SSDP); scope/limit tests; UI copy review |
| T-20 Radar label injection | Sanitizer corpus + fuzz target 7; bidi/zero-width/HTML/URL/huge labels render as inert text |
| T-21 Theft of app-private storage | Disk inspection: identity keys wrapped; no content/history; trust integrity tag tamper test resets to empty with warning |
| T-22 Logs/crash/swap leakage | Release build logs off; diagnostics redaction test; zeroization unit tests; no third-party crash SDK in SBOM |
| T-23 Supply-chain compromise | CI policy tests; lockfiles; license/advisory gates; pinned actions; protected release env; SBOM/attestation check |
| T-24 Update/release tampering | WAN-blocked run (no update check); signed artifact verification; SHA-256 checksums; official-source-only release notes/copy |
| T-25 Trust-list tampering | Tamper `trust.json` bytes → integrity tag fails → empty trust store + warning, trusted reconnect/auto-accept disabled |
| T-26 Offer/socket DoS | PR-07 load/lockout tests; handshake/concurrency caps; TTL recovery via new code |

---

## 6. Storage, Classification, and Dangerous-Content Verification

### 6.1 Core storage matrix (from doc 08 §10)

| Area | Required checks |
|---|---|
| No content in app-private storage | Before/after audit of app-private dirs after full transfers, failures, cancels, crashes; allowlist only identity keys, settings, trust, rules, diagnostics |
| Path safety | TV-08 hostile corpus; before/after filesystem audit that nothing escapes roots; symlink inside destination fails closed; manifest symlink/special skipped |
| Classification | Corpus of every family + renamed types; final category/destination from receiver sniff; `FLAG_TYPE_MISMATCH` diagnostic; preview label “based on file names and sender hints” |
| Collision | Pre-existing files/dirs, case-only differences, duplicate manifest paths, concurrent external creation; monotonic `name (n).ext`; never silent overwrite |
| Atomicity | Kill process/power-loss simulation during write, before/after flush, during publish; final file absent or complete+verified; pending sweep cleans |
| Destinations | Windows Known Folder relocation, long paths, FAT/exFAT MOTW skip note; Linux XDG overrides (M5); Android MediaStore pending/indexing; SAF rename supported/unsupported providers; revoked SAF grant disables Accept with guidance |
| Free space | Near-full volumes; margin `max(512 MiB, 5%)`; multi-volume categories; preflight blocks with `UX-STORAGE-FULL`; runtime ENOSPC cleans up and fails session |
| Cleanup | Seed temp/pending + unrelated user files; launch sweep/manual sweep delete only Liora-owned expired artifacts; thresholds 1–168 h; `.liora-part-` sanitizer protects final names |
| Folder structure | Mixed-type folder splits by category with relative paths preserved; empty dirs under Other (desktop/SAF) or skipped on MediaStore |
| App-private audit | Settings/trust files contain no filenames/paths beyond destination roots; no transfer history/DB; Android backup disabled and data-extraction rules exclude all domains |
| Reset/uninstall | Reset identity, reset all app data, uninstall behavior per doc 08 §8.1; delivered files never deleted by app reset/uninstall |

### 6.2 Dangerous-content gate scenarios (normative tests)

| # | Scenario | Expected result |
|---|---|---|
| D-01 | `.exe`/`.apk`/`.ps1`/`.docm`/`.iso`/`.html`/`.svg` declared normally | Preflight union has danger bit → danger card + second confirmation (**Accept anyway**); if accepted, saved to Apps or flagged Documents/Images; never auto-opened/executed/extracted; MOTW on NTFS |
| D-02 | `photo.jpg` whose bytes are PE; extension preview benign, sender `declared_flags=0` | No danger warning at preflight; head sniff at first bytes yields `FLAG_DANGEROUS_EXECUTABLE` → delete all pending session files, `FileVerified{status=4}`, `Error{2015}`, `SessionComplete{FAILED,2015}`, close; UI `UX-FILE-BLOCKED`; target file not saved |
| D-03 | `readme.txt` whose bytes are HTML/script while declared benign | Head sniff sets active/script danger → same 2015 block before publish |
| D-04 | Benign-looking ZIP/archive that refines to APK/MSIX/JAR/macro OOXML at completion | At completion refinement yields dangerous bit → block before publish, all pending removed, 2015 sequence; no partial final file |
| D-05 | File 1 verified/published, file 2 triggers 2015 | File 1 remains delivered; file 2 and all pending files removed; session fails 2015; UI explains saved count and blocked file |
| D-06 | Sender lies with `declared_flags=0`, `declared_category=images` for dangerous payload | Sender hints are advisory and never suppress arrival gate; D-02/D-04 behavior |
| D-07 | Unknown high bits set in `declared_flags` | Counted as disclosed danger for preflight (warning + second confirmation); still sniffed and routed safely; never auto-accepted |
| D-08 | Category-only mismatch: PNG named `.jpg` or ZIP refined to OOXML/ODF/EPUB | No new danger; file routes to sniffed category destination; completion shows actual folder; root re-verified; no overwrite |
| D-09 | Auto-accept rule matches only benign classes | Dangerous/unknown-bit manifest falls back to manual review + danger confirmation; benign manifest may auto-accept, but D-02/D-04 gate still aborts with 2015 |
| D-10 | Settings attempts to disable danger warnings / auto-open dangerous | No setting exists; auto-open folder suppressed for flagged session; notification actions never accept dangerous manifests |
| D-11 | Symlink / special file in selected folder | Sender skips and reports summary count; receiver never creates symlinks from manifest |
| D-12 | Windows FAT/exFAT destination | MOTW write skipped with note; danger warning/policy unchanged |

Pass criteria: exact protocol sequence/order (`FileVerified{status=4}` → `Error{2015}` → `SessionComplete{result=FAILED, reason=2015}` → close), pending deletion audit across desktop temp files, Android pending MediaStore rows, and SAF `.liora-part-*` documents; earlier published files remain.

---

## 7. Discovery and LAN Radar Verification

| ID | Test | Pass criterion |
|---|---|---|
| DR-01 | Visibility lifecycle | Hidden: no adverts/listeners; Available: responder only, `available/offer=0`; Pairing: `pairing/offer=1` + control listener; background/lock/claim/expiry: goodbye + sockets closed; `TRUSTED receive`: `receiving/offer=0` + caps while armed, disarms at 300 s/background/auth |
| DR-02 | TXT/UDP field audit | Only §2.1/§2.3 fields; no secrets/codes/serials/MAC; rotating ID changes every 10 min/visibility change/restart; TTL 120 s/refresh 60 s |
| DR-03 | UDP fallback | 512-byte datagrams, amplification ≤1×, nonce echo, unicast replies only, per-source 4/s burst, malformed/out-of-subnet ignored; discovery works with mDNS blocked |
| DR-04 | Stop/cleanup | Leaving pairing/search/Radar stops traffic immediately; no probes/packets after leaving; peer/scan data not on disk/logs/diagnostics |
| DR-05 | Scope guard | Table-driven CIDR/boundary tests: RFC1918, ULA, link-local allowed only in selected subnet; public/loopback/multicast/broadcast/unspecified/out-of-subnet rejected before packet |
| DR-06 | Host caps & large subnets | `/24` scans 254 hosts; >254 hosts requires confirmation; hard cap 1,024 (/22 around device); no scan proceeds without confirmation |
| DR-07 | Interface rules | VPN/overlay/cellular/loopback excluded; multi-interface selector; explicit physical LAN selection during VPN only; VPN banner shown |
| DR-08 | Probe method audit | Packet capture during scan shows only OS neighbor reads, ICMP echo, TCP connect to fixed ports `80/443/445/631`, passive mDNS/SSDP; no HTTP/app bytes after connect, no SSDP M-SEARCH, no banner/share reads, no packet capture/promiscuous mode |
| DR-09 | Timing/limits | Reference desktop `/24` completes ≤5 s; 32 host workers/96 sockets max; no retries; ICMP-denied environment still lists via TCP/neighbor; progress updates; Stop/leave stops scheduling promptly |
| DR-10 | Badges/classification/OUI | This device center, gateway detection, Liora-ready via discovery, Other device for non-Liora; vendor from offline OUI only; randomized MAC → “Unknown / randomized”; unknown → “Unknown vendor” |
| DR-11 | Sanitizer/fuzz | Hostile mDNS/UDP/SSDP labels/hostnames stripped/bounded/plain; fuzz target 7 no crash; no HTML/linkification |
| DR-12 | UX states/accessibility | Notice before first scan (“Look, don't touch.”); permission denied, VPN, no interface, client isolation, partial results states; list keyboard-navigable, screen-reader labels, radial canvas decorative; no auto-connect |

---

## 8. Automation (P1) Verification

| ID | Test | Pass criterion |
|---|---|---|
| AU-01 | Auto-accept defaults & rule creation | Off by default; master and per-rule switches; rule summary matches stored categories/size/window; no implicit rule creation |
| AU-02 | Eligibility exclusions | Fresh QR/CODE session never auto-accepts; wrong device, disabled rule, expired window, size over cap, category outside subset, insufficient space/revoked grant, non-TRUSTED mode → manual review |
| AU-03 | Danger exclusions | Any disclosed danger bit, unknown declared bits, Apps/Installer category, dangerous document/image → never auto-accepted; manual danger confirmation required |
| AU-04 | Arrival gate after auto-accept | Benign manifest auto-accepted, then sniff finds hidden danger → 2015 abort, pending deleted, no file published; auto-accept never suppresses gate |
| AU-05 | Time/clock handling | Rule expires at window end; forward clock disables expired rules; backward/inconsistent clock disables rule and falls back to manual |
| AU-06 | Revocation & kill switch | Forget device, trust-store tamper, master off, identity reset → rule inactive immediately; pending evaluations cancelled; active transfers clean up/close per policy |
| AU-07 | Trusted receive (wait-for-files) | Advertises only foreground/armed; 5-min countdown; disarms on auth/cancel/background/lock/leave/network change/new offer; no background receive |
| AU-08 | Launch at login | Off by default; enabling writes per-user autostart; autostart launch opens idle with no listeners, discovery, scan, update check, or auto-send; disable/uninstall removes entry |
| AU-09 | Auto-open folder | Off by default; opens only folder via file manager after confirmed success; suppressed for flagged/dangerous sessions, partial/failure, background; never opens/executes file |
| AU-10 | Folder Drop Zone / scheduled sends (when implemented, P2) | Explicit folder + trusted target only; no hidden/system/symlink files; no source deletion; in-memory/no persisted filenames; all manifest consent/danger rules still apply |

---

## 9. Performance Verification

Methods, workloads W1–W6, baselines, and metrics are specified in `07_TRANSFER_PERFORMANCE.md` §7. Required evidence:

| Workload / test | Pass criterion |
|---|---|
| W1 20 GB single file, 1 GbE + 2.5 GbE reference lab | ≥110 MB/s at 1 GbE (≥90% `iperf3`, overhead ≤10%); ≥250 MB/s at 2.5 GbE with NVMe; memory budgets respected (desktop RSS <150 MB, Android typical <120 MB) |
| W2 10,000-file folder ~10 GB | Completes without timeouts/UI freeze; small-file pipeline keeps overhead within targets; memory bounded |
| W3 5 GB media mix (Android + Windows) | Correct auto-sort into MediaStore/Known Folders; indexing works; no ANR/UI stall |
| W4 100 GB single file (lab) | Stable completion, correct 64-bit offsets/ETA/progress; no memory growth unbounded |
| W5 degraded network (`netem` 20–40 ms RTT / shaped Wi-Fi 6) | ≥85% of TCP baseline; Auto engages parallel streams; 60 fps UI target |
| W6 interruption (drop at 30%/80%, cable/Wi-Fi toggle) | Resume within grace; missing parts only; no integrity mismatch; expiry path clean |
| CPU / UI metrics | ≤1 core per side at 1 GbE on reference hardware; UI progress updates ≤250 ms; 60+ fps desktop/mid-range Android; start/complete latency recorded |
| Baselines & storage | `iperf3` and sequential storage baselines recorded per run; effective baseline = min(network, storage); report all numbers and any missed target honestly in `docs/benchmarks/` or release evidence |

Benchmark acceptance: all P0 floors met on reference lab or explicit documented product-owner exception with data; all runs include raw command logs, device/OS/filesystem, encryption/AV state, and median of 3 runs.

---

## 10. Platform, UX, Accessibility, and Brand Verification

### 10.1 UI acceptance checklist (doc 03 §11)

Executed per platform (Android 10–17 representative devices, Windows 10/11, Linux M5):

- All screens exist in light/dark, empty/loading/error/populated states; every error has plain-language guidance + recovery action.
- Offer sheet shows QR + spaced code + 30.0 s ring; expiry visibly blurs/zeros the code and server rejects late claims; new offer invalidates old; claimed state hides/zeroizes QR/code.
- No screenshot/recording of QR/code where OS protects; no clipboard copy; no code/filename in notifications/lock screen/recent apps preview (Android recents uses FLAG_SECURE/redacted task where available).
- Manifest review shows alias, phrase, counts, sizes, category chips, destination preview, danger card when applicable; Accept requires explicit action; dangerous manifests require second confirmation with **Accept anyway** not default-focused; no payload/temp before Accept.
- Active transfer shows percent, bytes, smoothed speed, ETA, current file, per-file state, graph, pause/resume/cancel; reconnect banner with remaining grace; completion summary matches actual destinations.
- Desktop: native Rust `egui` app on `wgpu`; minimum 960×640, initial 1180×760, DPI 100–200%, multi-monitor, custom title bar/window controls, single instance, tray states, taskbar progress, drag-drop, keyboard shortcuts, context-menu “Send with Liora” on Windows.
- Android: 360 dp width layouts, edge-to-edge insets, predictive back, Share Sheet receives multiple files/folders, floating notification/persistent FGS with Pause/Resume/Cancel, foreground/background transitions, no ANR.
- Reduced motion: every looping/travel signature animation replaced by ≤120 ms crossfades; no essential info conveyed only via animation.
- Radar notice/state checks from DR-12.

### 10.2 Accessibility

- **Android:** TalkBack smoke on onboarding, send queue, pairing sheet (countdown announcements at 10/5/0 s only), manifest review/Accept, active transfer, completion, Radar list, Settings, About; ≥48 dp targets with ≥8 dp spacing; 200% font scale; light/dark contrast WCAG 2.2 AA; obscured-touch filtering on Accept.
- **Windows:** Narrator + AccessKit/UIA names/roles/states for every control; keyboard-only full flow (pick files, pair, accept, pause/resume, open folder, settings, Radar, dialogs); visible focus; DPI 100–200%; dark/light contrast.
- **Linux (M5):** Orca/AT-SPI smoke, keyboard-only flow, Wayland + X11 launch/transfer/tray/notifications.
- **Localization:** pseudo-locale build expands strings; no clipping/overflow at 200% text; RTL pseudo-locale mirrors layouts while codes/IPs stay LTR; English copy reviewed for plain language (target Grade 8), Hindi QA when shipped (P1).

### 10.3 Brand and motion verification

- All logo/wordmark/icons/fonts match `02_BRAND_IDENTITY_AND_MOTION.md` and the brand pack (`brand/README.md`); no placeholder icons or off-palette colors.
- Brand board passes automated checks: assets exist, tokens valid, reduced-motion behavior, no console errors, no overflow at desktop and 390 px.
- Signature animations run at target 60 fps (measured with DevTools/profilers) and reduced-motion fallbacks verified; platform capture/splash assets use the exported brand layers (Android adaptive foreground/background/monochrome, Windows ICO, Linux hicolor).

---

## 11. Privacy and Offline Acceptance Run

Run on clean signed release candidates with WAN physically blocked or firewall-dropped, on both Android and Windows (and Linux at M5):

1. Fresh install → onboarding → pairing offer creation → QR scan → transfer → completion → Radar scan → settings changes → trusted-device add/forget → reset all app data.
2. Packet capture across the whole run:
   - **Zero WAN packets**, zero DNS/HTTP/HTTPS/QUIC/STUN/UPnP/NTP from the app.
   - LAN traffic limited to mDNS 5353, UDP 43872, TCP control/data listener (43871 or ephemeral), and Radar probe set (§7 DR-08); no other destinations.
3. Filesystem audit:
   - App-private directory contains only wrapped identity keys, settings, trust store/integrity key, optional rules, optional diagnostics (empty by default). Zero file content bytes, zero previews/thumbnails, zero filenames of received files, zero transfer history/DB.
   - Delivered files exist only in public/default folders as documented, with correct category placement and collision naming.
   - Pending/temp artifacts removed after success/failure/cancel/grace expiry; orphan sweep removes only Liora-owned old artifacts.
4. Log/notification/UI privacy:
   - Release logs empty by default; enabling diagnostics produces capped 2 MB redacted log with no filenames, paths, codes, keys, IPs, hostnames; export is explicit.
   - Lock-screen/notification shade shows no filenames/codes; recent-apps preview protected for pairing; Android backup/data extraction contains no app data.
5. Dependency/network static audit:
   - Shipping dependency graph contains no HTTP client, analytics SDK, crash-reporting SDK, ad SDK, WebView/JS runtime, or update checker; SBOM matches built artifacts.
   - Code search confirms no URL fetch/update code path except static text/documentation references to the public GitHub repository.
6. Uninstall/reset: delivered files remain; app data removed per OS behavior; Settings reset flows confirm and behave as documented.

Pass criterion (doc 01 §8): 0 WAN packets from app; 0 content bytes in app-private storage; all features functional offline.

---

## 12. Fuzzing, Static Analysis, and Security Tooling

### 12.1 Fuzz targets (doc 06 §12)

| # | Target | Required properties |
|---|---|---|
| 1 | QR URI parser | No panic; bounds/base64url/IP/zone/percent-encoding errors rejected; validated endpoints stay in local subnet |
| 2 | Envelope/protobuf decoder | Length/depth/oneof/required-field checks; unknown optional fields skipped; unknown critical enums rejected; no allocation from unvalidated lengths |
| 3 | Manifest chunk accumulator/validator | Counts/overflow sums/UTF-8/path bytes/ranges enforced; memory bounded; duplicate/gap indexes rejected |
| 4 | DataAuth/data frame headers | Length consistency, `part_index * PART_SIZE` overflow checks, payload bounds, header rules; no panic on truncated frames |
| 5 | SPAKE2 message validation | Wrapper length/point checks; library errors handled without panic/secret leak |
| 6 | ResumeAuth/Ack/TransferState ranges | Sorted/non-overlapping/within part bounds/encoded size cap enforced |
| 7 | mDNS/UDP discovery parser + Radar label sanitizer | Fixed datagram parsing, bounds on repeated records, sanitizer strips/bounds hostile labels |
| 8 | Storage filename sanitizer/path builder | Hostile corpus never escapes root; exact normalize/reject outcomes; no panic |

Additional fuzz/property targets: OUI database prefix parser (if runtime-loaded data), SSDP passive announcement parser, settings/trust JSON parser (corrupt/tampered/oversized → fail closed), Android intent/URI extras parser (Kotlin), dashboard/progress formatter property tests (no overflow/NaN), Clippy + `cargo deny` + `cargo audit`/OSV in CI.

### 12.2 Tooling and cadence

- **Rust:** `cargo fmt --check`, `cargo clippy -- -D warnings`, unit/integration tests, `cargo test --release` for acceptance, property tests (`proptest`), `cargo-fuzz` targets with committed seeds/corpus; ASan/UBSan builds for C/native dependencies where supported; Miri for pure unsafe-free crate logic where practical.
- **Flutter/Dart:** `flutter analyze`, `dart format --set-exit-if-changed`, widget/golden tests for key states, integration tests for flows.
- **Android/Kotlin:** lint, unit/instrumented tests for adapters (MediaStore/SAF/Keystore/FGS/capture guard), dependency verification/locking.
- **CI cadence:** PR smoke (unit + clippy + targeted fuzz corpus replay + sanitizer corpus + license/advisory gate), nightly longer fuzz runs (target: ≥1 hour total per target per night during hardening; ≥24 cumulative hours per target before v1.0), weekly dependency/advisory scan.
- **Crypto/network crates:** ADR + source review + advisory check before adoption; no custom primitives; `aws-lc-rs`/`rustls`/PAKE/ML-DSA crate versions pinned and recorded in SBOM.
- **Static/dependency checks:** `cargo deny` licenses/advisories/sources/bans, `cargo audit`/OSV, Gradle dependency verification, secret scanning, no disallowed networking crates in shipping dependency graph (allowlist test).

Exit condition G3: no open fuzzing crashes; all targets covered; corpora checked in; sanitizer corpus passing.

---

## 13. External Security Review and Penetration Test

**Timing:** after code freeze for v1.0 release candidate, before public release (G4); budget and reviewer selection are product-owner decisions (doc 00 §11). Findings must be triaged and retested before sign-off.

**Required scope:**

1. Protocol design and implementation: transcript/`T` construction, QR HMAC, SPAKE2 usage/vectors, exporter binding, identity dual-signature verification, trusted reconnect transcript, ticket/resume lifecycle, state machine, uniform pre-auth failures.
2. TLS configuration (`rustls`/`aws-lc-rs`): TLS 1.3 only, single hybrid group, cipher suites, cert verifier/SPKI pinning, no resumption/0-RTT, ALPN handling.
3. Offer exclusivity/TTL/rate-limit logic under concurrency and clock manipulation.
4. Android app: exported components/intents, share-sheet input validation, permissions, Keystore wrapping, MediaStore/SAF writes, FGS/lifecycle/pairing screen protection, tapjacking/overlay defenses, no backup leak.
5. Windows desktop app/installer: memory/process model, DPAPI/TPM wrapping, firewall rule scope, UAC boundary, local file/ACL handling, custom URL/drag-drop inputs, WebView-free design, update/egress absence.
6. Storage/classification: path sanitizer, symlink/TOCTOU, dangerous-content gate (undisclosed danger 2015 behavior), MOTW, collision handling, temp cleanup, robust against malicious archives/manifests.
7. LAN Radar: scope guard, interface selection, probe methods/limits, packet capture evidence, misuse resistance, no payload/credential reads.
8. Discovery: TXT/UDP parser, spoofing, no secrets, no amplification, lifecycle.
9. Supply chain/release: CI secrets/permissions, signing setup, artifact integrity/checksums/SBOM, reproducibility claims, dependency allowlist, update policy.
10. Privacy verification: independent confirmation of zero WAN/telemetry, app-private storage contents, logging/notification behavior.

**Deliverables:** written report with CVSS-rated findings, repro steps, evidence, retest results, and final sign-off letter (or documented risk acceptance by product owner for any residual Medium/Low).

---

## 14. Evidence Bundles, Defect Severity, and Sign-off

### 14.1 Evidence per gate / release

Each milestone (M1–M5) and public release publishes or retains an evidence bundle containing:

- CI run links/artifacts: build logs, unit/integration test reports, coverage summary (no secret logs), fuzz hours/corpus stats, lint/audit outputs.
- Protocol test-vector results (TV-01–TV-10) and concurrency/race test outputs (64-way claim).
- Benchmark report for W1–W6 with baselines/raw logs (`docs/benchmarks/` or release evidence).
- Device/lab acceptance report: OS/device matrix, permission/firewall states, accessibility checks, Radar packet-capture evidence, WAN-blocked run.
- Threat matrix status (T-01–T-26) with verification evidence links.
- SBOM (CycloneDX), checksums, signatures/attestations, and external review report/sign-off for G4/G5.
- Known issues/limitations and any approved exceptions with owner and expiry.

### 14.2 Defect severity and release blocking

| Severity | Definition | Release blocking? |
|---|---|---|
| **Critical (S0)** | Remote/cross-LAN code execution, key/signing compromise, auth bypass, file escape, unintended WAN data leak | Yes — stop release/build, incident process |
| **High (S1)** | MITM/identity bypass, offer reuse/exclusivity bypass, integrity bypass, dangerous-content auto-run/bypass of 2015 gate, Radar payload/credential probing, privacy content leak, crash/data loss in normal flow, signing/verification bypass | Yes — G4 requires 0 open |
| **Medium (S2)** | DoS on LAN requiring user recovery, non-default configuration leak, significant UX/accessibility blocker with workaround, spec deviation | Requires documented triage/owner approval; security review decides gate |
| **Low (S3)** | Cosmetic, minor copy/doc mismatch, rare non-security edge case | Track and fix before next minor release |

Security advisories for shipped versions follow doc 05 §12 and doc 14 §4.

### 14.3 Sign-off checklist

- [ ] G1–G4 (and G5 for Linux) exit evidence complete.
- [ ] All P0 acceptance tests pass; P1 features either pass their matrix or are disabled/absent per priority gate.
- [ ] Zero open Critical/High findings; external review retest clean; risk acceptances signed.
- [ ] Privacy/offline acceptance run passed; WAN packets = 0; app-private content bytes = 0.
- [ ] SBOM, checksums, signatures, provenance, release notes, privacy/security/user docs published; contacts/URLs filled before public release.
- [ ] Product owner approval recorded per doc 00 §11/§12.

---

*End of `11_TEST_AND_SECURITY_VERIFICATION.md`.*
