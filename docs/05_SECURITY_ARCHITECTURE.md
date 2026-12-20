# Liora — Security Architecture and Threat Model

| Field | Value |
|---|---|
| Document | `05_SECURITY_ARCHITECTURE.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Related | `04_SYSTEM_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md`, `11_TEST_AND_SECURITY_VERIFICATION.md` |

---

## 1. Purpose and Scope

This document defines the security objectives, cryptographic design, key lifecycle, trust boundaries, and threat model for Liora v1.0. It is the reference for implementation and for the independent security review.

**In scope:** the Rust core (`liora-core` and its crates), the Windows/Linux Rust desktop application, the Android Flutter application and Kotlin platform layer, the pairing and transfer protocol, storage adapters, discovery, LAN Radar, installers, and the build/release chain.

**Out of scope (delegated to the OS or environment):** kernel or firmware compromise, rooted/jailbroken devices, a compromised user account or administrator-level malware, keyloggers, malicious OS updates, physical coercion, hardware side channels, and the security of files after they are saved as ordinary user files (unless OS full-disk encryption is enabled).

> **Honest security claim.** Liora protects pairing and transfer metadata and file content in transit against LAN eavesdroppers, man-in-the-middle attackers, rogue access points, replay, and online guessing of the short pairing code. It does not make a compromised device safe, it does not encrypt delivered files at rest, and it cannot stop a user from accepting a malicious file from a trusted sender.

---

## 2. Security Objectives

| ID | Objective | Primary controls |
|---|---|---|
| SO-1 | **Confidentiality in transit** — no file content, names, sizes, or pairing secrets are readable on the LAN | TLS 1.3 with hybrid `X25519MLKEM768`; all pairing/control/data inside TLS; no plaintext metadata after TCP connect |
| SO-2 | **Mutual authentication** — each side knows the other holds the live offer or trusted key | QR 256-bit secret HMAC or SPAKE2 over 8-char code, both bound to the TLS exporter; hybrid identity signatures |
| SO-3 | **Offer exclusivity and freshness** — one offer, one session, thirty seconds | Host monotonic TTL, atomic `Open → Claimed` CAS, zeroization, uniform pre-auth errors, rate limits |
| SO-4 | **Integrity and completeness** — corrupted, reordered, truncated, or injected data is rejected | TLS record integrity, per-part BLAKE3, whole-file BLAKE3 root, sequence checks, bounded parsers |
| SO-5 | **Sender-to-receiver-only data flow** — the receiver cannot be made to send file content; the sender cannot write before consent | Directional protocol state machine; manifest consent gate; data channels accept DATA only from sender |
| SO-6 | **Local-only exposure** — no WAN egress, no relay, no third party | Subnet guard on listen/dial, no HTTP client/update checker, no STUN/UPnP/NAT-PMP, WAN-blocked acceptance tests |
| SO-7 | **Content-free app state** — no user content or history retained in app storage | Streaming I/O; temporary files live beside destination; session history in memory; logs off by default |
| SO-8 | **Safe file handling** — hostile names and dangerous types cannot escape destination folders or auto-execute | Path sanitizer, magic-byte classification, dangerous-type warnings, Mark-of-the-Web, never auto-open |
| SO-9 | **Least privilege and capture resistance** — pairing secrets are not leaked through screenshots, clipboard, notifications, or overlays | `FLAG_SECURE`/`WDA_EXCLUDEFROMCAPTURE`, obscured-touch filtering, no clipboard copy, minimal Android permissions |
| SO-10 | **Verifiable supply chain** — released artifacts match reviewed source | Pinned dependencies, SBOM, reproducible core build checks, signed APK/installer/packages, published checksums |

---

## 3. Assets and Adversary Model

### 3.1 Assets

| Asset | Sensitivity | Where it lives |
|---|---|---|
| File content being transferred | Critical | Sender source files; TLS buffers; receiver pending temp/pending MediaStore item; final user folder |
| File names, sizes, directory structure, manifest | High | Memory only plus TLS; never persisted in app storage |
| Pairing QR secret (256-bit) / 8-character code (40-bit) | Critical (short-lived) | Host memory and host screen only; zeroized at expiry/claim/revoke |
| Session keys, exporter values, tickets, resume tokens | Critical (ephemeral) | Core memory only; zeroized on teardown |
| Device identity private keys (Ed25519 + ML-DSA-65) | Critical (long-lived) | Wrapped by OS-protected key provider |
| Trusted-device public keys and aliases | Medium (integrity-sensitive) | App-private settings, local only |
| Settings and destination paths | Low/Medium | App-private storage |
| LAN Radar results | Medium (privacy-sensitive) | Memory only for the scan session |
| Signing keys and build pipeline | Critical | Protected CI environment / product owner custody |

### 3.2 Adversaries considered

| Adversary | Capability | Example |
|---|---|---|
| **A1 Passive LAN eavesdropper** | Reads all Wi-Fi/Ethernet frames, records traffic for later decryption | Shared café/office Wi-Fi, compromised router logging |
| **A2 Active on-path attacker / MITM** | Modifies, drops, injects, relays frames; operates a rogue AP | Rogue hotspot, ARP spoofing, TLS proxy |
| **A3 Replay attacker** | Captures and replays QR/code flows, data tickets, resume messages | Replays a photographed QR or captured handshake |
| **A4 Online code guesser** | Opens many connections during the 30 s window and guesses codes | Scripted LAN attacker |
| **A5 Malicious peer** | Has a valid pairing invitation or tricks a user into accepting; sends hostile manifests, names, files, or protocol frames | Malware sender, fuzzer, malicious "friend" |
| **A6 Local unprivileged attacker** | Reads app-private files under the same user account, inspects logs/backups (not root/admin) | Stolen unlocked laptop profile, backup extraction |
| **A7 Overlay / shoulder-surfing attacker** | Screenshots, screen-records, records notifications, overlays tapjacking UI, observes screen | Malicious app with screen-capture or accessibility access |
| **A8 Malicious network responder** | Spoofs mDNS/UDP discovery, SSDP, hostnames, OUI hints | Fake "Liora" advertisement, crafted TXT/SSDP strings |
| **A9 Resource-exhaustion attacker** | Floods connections, holds sockets, sends oversized/huge-count inputs, stalls transfers | DoS on LAN, memory/disk exhaustion attempts |
| **A10 Supply-chain attacker** | Compromises a dependency, build tool, CI secret, or update channel | Typosquatted crate, compromised CI token |

### 3.3 Security assumptions

- The OS CSPRNG is sound; `getrandom` is used for all random values.
- Each device's OS user account and OS keystore (Android Keystore, Windows DPAPI/TPM CNG, Linux Secret Service/TPM) provide the intended protection. Root/admin compromise is out of scope.
- The QR or code is displayed only on the host's screen and entered/scanned on the other device. Physical proximity and visual confidentiality of the host screen are assumed for the 30 s window.
- Both users can compare the short verification phrase on their own screens if they want an additional visual check.
- Rustls and the OS TLS stack are assumed to correctly implement TLS 1.3 and the hybrid group; no custom cryptography is written.

---

## 4. Cryptographic Design

### 4.1 Algorithm inventory

| Function | Algorithm / parameters | Library direction | Notes |
|---|---|---|---|
| Transport | TLS 1.3 only (`TLS_AES_256_GCM_SHA384`, `TLS_CHACHA20_POLY1305_SHA256`) | `rustls` 0.23+ with `aws-lc-rs` | TLS 1.2 disabled; no 0-RTT; no TLS session tickets/resumption |
| Key exchange | Hybrid **X25519MLKEM768** (mandatory, sole enabled group in v1) | `rustls` / `aws-lc-rs` | No classical-only fallback; downgrade fails handshake |
| Channel binding | TLS 1.3 exporter, 32 bytes, label `EXPORTER-liora-bind-v1` | `rustls` exporter API | Context includes protocol version and offer ID |
| Device identity signature | **Ed25519** AND **ML-DSA-65** (FIPS 204), both required | `ed25519-dalek`; vetted FIPS 204 crate pinned in ADR-0002 | Hybrid "both must verify"; signature payload covers full pairing transcript |
| Short-code PAKE | **SPAKE2** (RFC 9382), P-256 ciphersuite (exact group pinned by ADR after crypto spike) | Vetted RFC 9382 crate; no home-grown PAKE | Used only for 8-character code pairing; identities bind offer ID and roles |
| QR authentication | HMAC-SHA-256 with 256-bit QR secret over domain-separated transcript | `hmac` + `sha2`, or `aws-lc-rs` | Client and server use distinct labels |
| Key derivation | HKDF-SHA-384 (or HKDF-SHA-256 where TLS suite requires) | `hkdf` / `aws-lc-rs` | Domain-separated `info` strings; no key reuse |
| File integrity | **BLAKE3** 256-bit: per 4 MiB part hash and whole-file root | `blake3` | Root compared before atomic publish |
| Code generation | 5 random bytes → 8 Crockford Base32 characters | `getrandom` | 40 bits; formatted `XXXX-XXXX`; no dictionary words |
| Secret erasure | `zeroize` / `ZeroizeOnDrop` on all secret types | `zeroize` | Offer secrets, codes, PAKE state, tickets, resume tokens, private keys in memory |
| Password/code KDF | SPAKE2 consumes the code directly per RFC 9382; no slow hash inside PAKE | — | Throttling and TTL are the anti-guessing controls; see §6 |

**Suite identifiers.** The protocol carries explicit suite IDs so future agility does not require guessing: KEX `0x01 = X25519MLKEM768`; identity signatures `0x01 = Ed25519+ML-DSA-65`; AEAD selected by TLS cipher suite. Unknown critical suite IDs abort the handshake. Unknown optional capability flags are ignored.

### 4.2 What "hybrid post-quantum" means here

- **Key exchange:** `X25519MLKEM768` combines a classical X25519 ECDH with ML-KEM-768. Breaking the session key requires breaking both. A future quantum computer that can run Shor's algorithm against a recorded session cannot derive the key from X25519, and ML-KEM-768 is not known to be broken by Shor's algorithm. This addresses harvest-now-decrypt-later for every transfer.
- **Signatures:** Device identity signatures use Ed25519 **and** ML-DSA-65. Verification requires both signatures to be valid. If one algorithm fails catastrophically, the hybrid construction is intended to preserve authentication under the other (under standard hybrid-composition assumptions and assuming the implementation is correct). The identity public-key bundle (~2 KiB) and signatures (~3.4 KiB) are sent once per pairing, well inside the 64 KiB control-frame limit.
- **No hybrid claim beyond these uses:** SPAKE2 and BLAKE3 are not post-quantum PAKE/KEX replacements by themselves; session confidentiality and identity authentication come from the hybrid TLS key exchange and hybrid signatures. A quantum adversary could attack a recorded SPAKE2 exchange's password, but the 40-bit code is already ephemeral and single-use, and the offer expires after 30 seconds.

### 4.3 Transcript and binding

Every pairing derives a 32-byte transcript hash:

```text
T = SHA-256(
      "liora/1 pairing transcript" ||
      protocol_version || mode || offer_role || offer_id ||
      client_nonce || server_nonce ||
      server_cert_spki_sha256 || exporter_32 ||
      client_identity_hash || server_identity_hash ||
      capabilities || client_hello_fields || server_challenge_fields
)
```

- `exporter_32` is the TLS exporter value from the handshake. A relay or MITM terminates two different TLS sessions and therefore has different exporter values on each leg; the QR/PAKE confirmation and identity signatures do not match, and the handshake aborts.
- QR confirmation: `HMAC-SHA-256(qr_secret, "liora/1 qr client confirm" || T)` from the connector and `HMAC-SHA-256(qr_secret, "liora/1 qr server confirm" || T)` from the host.
- SPAKE2 confirmation: after SPAKE2 yields shared secret `K`, confirmations use `HMAC(HKDF(K, salt=T, info="liora/1 pake confirm c2s"), T)` and the mirrored `s2c` label.
- Device identity signatures sign `"liora/1 identity auth" || T` with both Ed25519 and ML-DSA-65. Public keys are bound into `T` through their hash and checked against the keys carried in the identity message.
- The human verification phrase is derived from `HKDF(exporter_32, salt=T, info="liora/1 verify phrase", length=4 bytes)` and mapped to `word-word-NN` using the bundled wordlist. It is a visual confirmation aid, not a replacement for cryptographic authentication.

### 4.4 TLS profile details

- **TLS 1.3 only.** `rustls` is configured with TLS 1.2 and below disabled, no early data, no TLS resumption, no key update restrictions beyond the library defaults, and only hybrid group `X25519MLKEM768`. If the library exposes other groups enabled by default, they are removed from the config and asserted by a protocol test.
- **Certificates.** Each offer/session uses a fresh ephemeral self-signed certificate generated in memory (P-256 or Ed25519 leaf; choice pinned by ADR). The private key never touches disk. The certificate is an authentication container for the ephemeral handshake, not a CA-trusted identity.
  - QR connector mode: the connector verifies that `SHA-256(SPKI)` equals the fingerprint in the QR **before** sending any application data.
  - Code connector mode: the connector cannot know the fingerprint in advance; it records the observed SPKI hash and the SPAKE2 transcript binds it together with the exporter. A substituted certificate changes the transcript and breaks the confirmation.
  - Data channels: the sender verifies the data connection's server SPKI hash equals the control session's pinned hash.
- **ALPN:** `liora-ctrl/1` and `liora-data/1`. A connection with any other ALPN or no ALPN is rejected.
- **Local scope guard:** before listening, the core enumerates enabled physical/LAN interfaces and binds only to their private/link-local addresses. Before dialing, it re-validates that the target IP is inside one of those local subnets. QR/mDNS/discovery can never direct a connection to a WAN, loopback, link-local metadata service, or arbitrary localhost port.
- **Uniform pre-auth failure:** all offer failures (unknown, expired, consumed, revoked, wrong code, wrong QR, CAS loser) return the same minimal error and close. Timing is equalized on a best-effort basis (synthetic SPAKE2 challenge for nonexistent offers; fixed failure delay). Timing perfection is not claimed; no file metadata or identity secret is revealed by the difference.

---

## 5. Identity, Keys, and Trust

### 5.1 Device identity

- Generated on first run: 128-bit random `identity_id`; `Ed25519` keypair; `ML-DSA-65` keypair; creation timestamp; suite IDs.
- The private bundle is serialized canonically, then encrypted/wrapped by the platform `KeyProtector`. No private key is ever written in plaintext. The public bundle (`IdentityPublicKey`) can be exported to the peer during pairing.
- **Reset identity:** Settings → Security → Reset identity (destructive confirm) deletes the wrapped bundle and all trusted-device entries, generates a new identity, and closes sessions. This is the v1.0 rotation mechanism.
- **Trusted devices:** user-opt-in after a successful pairing. Stores the peer's public identity bundle, alias, verification phrase, first-trusted date, and last-known protocol version. Never stores session keys or file data. Forgetting a device removes the entry and immediately closes an active trusted session with that peer.
- **Trusted-only mode:** once enabled, first-time pairing offers are not accepted; only stored public keys can authenticate (still followed by the receiver Accept gate). Enabling it revokes any open offer.

### 5.2 Platform key protection

| Platform | Primary provider | Fallback | Notes |
|---|---|---|---|
| **Android 10+** | Android Keystore AES-256-GCM key (StrongBox when available, otherwise TEE-backed) wrapping a random data-encryption key; the wrapped identity bundle is stored in app-private storage | TEE-backed Keystore if StrongBox unavailable | Keystore key non-exportable; user-authentication requirement is not set for the identity key so background transfers work. App lock is a separate UI gate. If Keystore is unavailable (rare broken device), the app refuses to generate a persistent identity and explains why rather than silently storing plaintext. |
| **Windows 10/11** | TPM 2.0-backed CNG Platform Crypto Provider key wrapping the identity bundle (non-exportable where hardware supports it) | DPAPI `CryptProtectData` with `CRYPTPROTECT_CURRENT_USER` + optional entropy | Provider is recorded in metadata; Security Center shows whether TPM or DPAPI is in use. DPAPI alone does not protect against malware running as the same user; that is out of scope. |
| **Linux** | Secret Service item (via libsecret/keyring) holding a random 256-bit wrapping key, optionally TPM 2.0 sealed | Restricted file fallback | Fallback file is `0600` inside a `0700` directory; Security Center shows an explicit warning that hardware-backed protection is unavailable. No root daemon, no custom kernel module. |

### 5.3 Key lifecycle rules

- Pairing secrets, PAKE state, tickets, resume tokens, and session exporter keys live only in memory with zeroizing types.
- Offer secrets/codes are zeroized immediately after a successful claim, after expiry, or on revoke. Zeroization is best-effort (the OS may have already copied memory to swap/hibernation; Android does not swap app memory; Windows/Linux hibernation/swap is an OS-level concern).
- No long-term identity private key enters the UI process on desktop because UI and core share one process; the boundary is enforced by module ownership and API design (UI only receives view models). On Android the Rust core owns keys; Flutter/Dart never receives private key bytes.
- Ephemeral session certificates/keys are destroyed at session end; libp2p-style identity reuse is not used.
- The trust store is integrity-sensitive but not secret. It is stored in app-private settings with OS user-profile ACLs (and is included in Android Auto Backup unless disabled). **Auto Backup is disabled** for Liora (`android:allowBackup="false"`, `dataExtractionRules` exclude all) so wrapped keys and trust entries never leave the device via cloud backup.

---

## 6. Pairing Security Analysis

### 6.1 Entropy and guessing

| Secret | Entropy | Lifetime | Online defense | Offline defense |
|---|---|---|---|---|
| QR secret | 256 bits | ≤ 30 s, single use | Unpredictable; no guessing feasible | HMAC with 256-bit key; transcript-bound |
| 8-character code | 40 bits (Crockford Base32) | ≤ 30 s, single use, max 5 attempts | 5 attempts per offer; per-IP and global handshake limits; 30 s TTL; lock/revoke after 5 failures | SPAKE2 prevents offline dictionary attacks from a recorded transcript |
| Verification phrase | 30 bits | Session | Visual comparison only | Not a credential; cryptographic auth already happened |

With 5 allowed attempts against a fresh 40-bit code, an online attacker's success probability per offer is at most `5 / 2^40 ≈ 4.5 × 10^-12`, before considering the 30-second TTL and per-IP rate limiting. The 30-second TTL is enforced by the host's monotonic clock; a client cannot extend it by keeping a connection open, reconnecting, or delaying confirm. Expiry is checked when a claim would be committed, not when pairing starts.

### 6.2 Exclusivity and race handling

- `OfferManager` holds at most one open offer. States: `Idle → Open → Claiming → Claimed → Consumed`, with terminal `Expired` and `Revoked`.
- A claim reserves an in-flight attempt slot (bounded concurrency, e.g., 16) so a flood cannot exhaust memory. After cryptographic confirmation verifies, the host executes a single atomic compare-and-swap:
  - `Open → Claimed` succeeds for exactly one attempt; that attempt becomes the session and the secret/code is zeroized.
  - Every other attempt receives the uniform failure and closes.
- Consumed/expired/revoked offers cannot be reused, even by the same peer, even if the winning session later drops. Continuing a dropped session requires the in-memory resume token from that session; starting a new pairing requires a new offer.
- On successful claim, the pairing offer is removed from mDNS/UDP advertisements synchronously before the first session message is processed.
- Test requirement: 64 concurrent valid claims produce exactly one success; all losers get byte-identical pre-auth errors.

### 6.3 SPAKE2 details and pitfalls

- Use a vetted RFC 9382 implementation; do not implement group arithmetic or the PAKE ourselves. Phase 1 crypto spike must confirm test vectors and that the selected crate/group is maintained.
- The client is SPAKE2 role A, the host is role B. Password bytes are the 8-character normalized code in ASCII (no dash), e.g., `K7M2Q9XR`. PAKE identities are `"liora/1|" || offer_id || "|client"` and `"liora/1|" || offer_id || "|server"`.
- The PAKE messages are carried inside TLS; the TLS exporter and both identities are included in the confirmation transcript. A rogue AP that relays the PAKE between client and host over two TLS sessions fails because the exporter differs on each leg.
- If the host has no open offer (unknown/expired/consumed), it generates a synthetic SPAKE2 challenge using random material and an ephemeral fake offer ID, then rejects any confirmation uniformly. It does not reveal whether an offer ID exists.
- Wrong-code attempts increment the host offer's counter only after a PAKE confirmation failure. At five failures the offer transitions to `Revoked` (reason `attempt_limit`), is zeroized, and removed from advertisements. Legitimate users must create a new code. A malicious LAN peer can intentionally burn a visible offer (DoS); this is accepted because a new code costs one tap and the exposure window is 30 seconds. Per-IP throttling limits how fast an attacker can burn offers.
- Rate limits (defaults, tunable by ADR): max 5 failed confirmations per offer; per source IP 10 TLS handshakes per minute with burst 5; max 32 concurrent unauthenticated handshakes; TLS handshake timeout 3 s; confirmation timeout 2 s; accept backlog bounded to 64. Limit exceedance closes the connection without a detailed error.

### 6.4 QR and code exposure

- **On screen:** QR/code screens set `FLAG_SECURE` (Android) and `WDA_EXCLUDEFROMCAPTURE` (Windows, where supported) while the offer is open. Notifications show only “Pairing code ready — open Liora”; recent-apps previews are blanked/blurred. Android `setFilterTouchesWhenObscured(true)` protects Accept/Decline and trust controls. App lock optionally blocks app opening and Accept.
- **Clipboard:** no “Copy code” or “Copy QR” action. The code widget is not selectable as copyable text. Paste into the code-entry field is allowed (not auto-read); content is normalized and cleared after use.
- **Logs/screenshots:** no log line, analytics event, crash breadcrumb, or toast contains a code, secret, export key, file name, or full path.
- **Lifecycle revocation:** leaving the pairing screen, locking the device, backgrounding the app (v1.0 treats any backgrounding, including transient system dialogs, as revocation), disabling Wi-Fi/network change, or closing the lid revokes the open offer immediately. On resume, the previous QR/code is never shown; a new one must be generated.
- **Screen-capture limits:** Windows `WDA_EXCLUDEFROMCAPTURE` is best-effort (older Windows 10 builds, some capture drivers, or a user taking a photo of the screen with another camera cannot be blocked). Linux Wayland screen capture exclusion depends on the compositor; Liora documents it as best-effort and still revokes on background. Shoulder-surfing and camera photography of the screen are physical threats outside app control; the 30-second single-use window limits exposure.

---

## 7. Threat Matrix

| # | Threat | STRIDE | Mitigation | Verification |
|---|---|---|---|---|
| T-01 | Passive capture now, decrypt later with quantum computer | Information disclosure | Hybrid `X25519MLKEM768` mandatory in every session; no classical fallback | TLS config test asserting group; packet capture shows TLS 1.3; unit tests fail config without hybrid |
| T-02 | MITM relays or terminates TLS between peers | Spoofing / Tampering | Exporter bound into QR/PAKE confirmation; identity signatures; QR cert pin | MITM proxy test fails; proxy modifying exporter/handshake rejected |
| T-03 | Rogue Wi-Fi/Ethernet AP or ARP spoofing | Spoofing / Tampering | All traffic TLS 1.3; same channel binding; optional user verification phrase | Rogue AP lab test |
| T-04 | Downgrade to TLS 1.2/classical group or weaker cipher | Downgrade | Only TLS 1.3 and one KEX group enabled; unknown critical suite rejected | Config/negative handshake tests |
| T-05 | QR photographed/replayed within or after 30 s | Spoofing / Replay | 256-bit one-time secret; single-use CAS; expiry checked at claim; claimed/expired QR rejected | Replay tests before expiry (first wins, second loses), after expiry, after claim |
| T-06 | Code brute force / online guessing | Spoofing | 40-bit CSPRNG code, 30 s TTL, 5 attempts, per-IP/global limits, SPAKE2 | Brute-force simulation; lockout test; RFC 9382 vectors |
| T-07 | Passive offline dictionary attack on recorded PAKE | Information disclosure | SPAKE2 transcript does not permit offline verification; exporter-bound confirmation | Crypto review; transcript analysis |
| T-08 | Multiple parties race the same offer | Spoofing / Elevation | Atomic CAS; max concurrency; losers closed; offer removed from discovery | 64-way concurrent claim test; repeated with code and QR modes |
| T-09 | Offer/session hijack after connection | Session hijacking | Ephemeral TLS, single-use tickets, no TLS resumption, no listener when idle | Socket audit; ticket reuse tests |
| T-10 | Rogue data channel injection or ticket replay | Spoofing | TLS data channel pinned to session SPKI; single-use ticket verified with channel exporter; revoked on resume/new epoch | Ticket replay, cross-session ticket, wrong SPKI tests |
| T-11 | Resume token replay or session takeover | Spoofing | Resume only while Reconnecting, within absolute 10 min from disconnect; single-use token rotated every use; pinned cert; token never leaves memory | Replay, concurrent resume, expired grace, wrong-pin tests |
| T-12 | Malicious manifest: huge counts/sizes, path traversal, symlink, absolute/UNC/drive path, ADS, reserved names, bidi spoofing | Tampering / Elevation | Manifest caps; path sanitizer; skip symlinks/special files; relative-path-only under validated root; sanitized display names | Hostile corpus + fuzz tests; before/after filesystem audit |
| T-13 | Filename/type spoofing to deliver malware (`invoice.pdf.exe`, renamed ELF/PE/APK, macro docs, `.lnk`, `.svg`/`.html` scripts) | Tampering / Elevation | Magic-byte sniffing first, dangerous-type policy based on sniff OR extension, second confirmation, never auto-open, MOTW on Windows, no auto-accept for Apps/installers | Corpus tests; UI warning tests; MOTW inspection |
| T-14 | Malicious peer sends oversized/unknown/malformed frames or floods control messages | DoS | Length caps checked before allocation; 64 KiB control / 4 MiB data; strict protobuf/bounds; sequence/state checks; bounded channels; fuzzing | Fuzz targets, boundary tests, soak tests |
| T-15 | Disk exhaustion or partial/corrupt final files | Tampering / DoS | Free-space preflight + margin; pending temp; verify before atomic publish; cleanup on fail/cancel/grace expiry; orphan sweep | Disk-full, kill/cancel, corruption tests |
| T-16 | Pairing secret leaks via screenshot, clipboard, notification, recent apps, logs, overlay | Information disclosure | Capture guard, no clipboard copy, no code in logs/notifications, obscured-touch filtering, background revoke, app lock | Capture attempts, log audit, overlay/tapjacking test |
| T-17 | Platform offers relay traffic outside LAN (SSRF, WAN, UPnP, metadata endpoint) | Tampering / Info disclosure | No HTTP client; subnet guard for listen/dial; reject loopback/public/non-local targets; no UPnP/STUN/TURN; VPN excluded by default | Packet capture; out-of-subnet tests; dependency audit |
| T-18 | Spoofed discovery: fake Liora hosts, crafted TXT/hostnames/SSDP data | Spoofing | Discovery is only a hint; connection auth always required; names sanitized; no HTML rendering; fixed field lengths | Fuzzed discovery packets; sanitizer tests; fake host test |
| T-19 | LAN Radar abused or considered offensive scanning | Legal / reputational | User-triggered; private subnet only; fixed small probe set; no credentials/banner/payload/exploit; rate limits; authorization notice; no export | Code/packet review; out-of-scope packet count zero |
| T-20 | Malice via Radar host labels causing UI injection or bidi tricks | Tampering | Sanitize control/bidi/zero-width chars, clamp length, plain text only, no URLs/HTML | Hostile label corpus |
| T-21 | Theft of app-private storage exposes identity or trust list | Information disclosure | Identity wrapped by OS keystore/DPAPI/TPM/Secret Service; no content/history stored; Android backup disabled | Disk inspection test; backup exclusion test |
| T-22 | Sensitive data in logs, crash reports, OS swap, screenshots | Information disclosure | Release logs off; redacted opt-in diagnostics; no third-party crash SDK; zeroization; capture guard | Log/audit tests; SBOM |
| T-23 | Supply-chain compromise: malicious crate/plugin, compromised CI secret, tampered release | Tampering | Lockfile, license/advisory gates, `cargo-vet` where feasible, pinned CI actions, protected signing environment, SBOM, signatures, checksums | CI policy tests; artifact verification; release review |
| T-24 | Update-channel / release tampering | Tampering | Updates come only from the official public GitHub repository (https://github.com/learnerarchitecture-debug/Liora); signed artifacts and published checksums; no background network check or telemetry in v1.0; user-initiated verification | Code audit; WAN-blocked run; signature and checksum tests |
| T-25 | Trust-list tampering (forged trusted device) | Spoofing | Trust entries only stored after mutually authenticated pairing; forgetting closes sessions; Trusted-only mode | Tamper tests (modify store → signature/parse fails closed or requires re-pair; see below) |
| T-26 | Denial of service by burning offers or holding sockets | DoS | Short TTL, bounded handshakes, per-IP/global limits, timeouts, one-tap new code; no availability guarantee | Load tests; lockout tests |

### 7.1 Trust-store integrity note

Trusted-device entries are public keys and metadata, not secrets. An attacker with the same OS user account can likely modify app-private settings (out of scope). To reduce silent tampering, the trust store is written atomically with a keyed integrity tag derived from a random local integrity key protected by the same `KeyProtector`. A failed tag is treated as an empty trust store with a Security Center warning (“Trusted devices were reset because local data could not be verified”) and no trusted reconnects are allowed until re-pairing. This is tamper-evidence against casual edits, not a defense against malware running as the user.

---

## 8. Authorization and Least Privilege

### 8.1 Android permissions

| Permission | Why | When requested | If denied |
|---|---|---|---|
| `INTERNET` (normal) | Required by Android to open any TCP/UDP socket, including LAN-only sockets | Manifest | App cannot transfer; core requires socket use |
| `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE` | Enumerate LAN interfaces, multicast lock, metered/VPN flags | Manifest | Core diagnostics degraded; app explains |
| `CHANGE_WIFI_MULTICAST_STATE` | mDNS multicast reception on Wi-Fi | Manifest (normal) | Discovery falls back to UDP broadcast/QR |
| `NEARBY_WIFI_DEVICES` (`neverForLocation`, API 33–36) | Wi-Fi/multicast APIs on Android 13–16 | In context on first discovery/pairing/Radar use on those API levels | QR/code pairing with manual fallback if possible; Radar may be limited |
| `ACCESS_LOCAL_NETWORK` (API 37 runtime) | Android 17 local-network protection for LAN sockets | In context before first pairing/discovery/Radar with rationale screen | LAN features show permission empty state; offline help works |
| `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` | Keep active transfer alive with visible notification | Manifest; FGS starts when transfer begins | Transfers pause when app backgrounded; in-app warning |
| `POST_NOTIFICATIONS` | Transfer progress and completion notifications | After onboarding or at first transfer start, with rationale | Transfer still works with in-app progress; FGS notification behavior follows OS rules |
| `CAMERA` | On-device QR scanning | When scanner is opened | Code entry remains available |
| `USE_BIOMETRIC` | Optional app lock | When user enables App lock | PIN/device credential fallback or feature stays off |
| `WAKE_LOCK` | Keep CPU/Wi-Fi awake only during active transfer | Manifest; used only while transferring | Transfer may slow when screen off |
| Storage permissions | **None** | — | MediaStore + SAF; no broad storage access |

Explicitly **not requested:** location, contacts, microphone, `MANAGE_EXTERNAL_STORAGE`, `REQUEST_INSTALL_PACKAGES`, `QUERY_ALL_PACKAGES`, `ACCESS_FINE_LOCATION` (so SSID/BSSID scanning is not used), or any account permission.

### 8.2 Windows privileges and firewall

- `Liora.exe` runs as the standard user. No service, driver, or always-running elevated helper.
- Installer requires elevation only to write `Program Files`, shortcuts/context-menu entries, and the firewall rule. The firewall rule is program-scoped to `Liora.exe`, inbound, **Private profile only**, and remote-scoped to the local subnet. It is added only with user consent shown by the installer.
- In-app “Repair firewall rule” launches a narrow elevation prompt (`ShellExecute` `runas`) for the firewall command only.
- Network profile changes (Public → Private) are never performed by Liora; the app explains the issue and offers a link to Windows network settings.
- `WDA_EXCLUDEFROMCAPTURE` is applied to the window while pairing; no global hooks, no keyboard hooks, no screen scraping.

### 8.3 Linux privileges

- Runs as the user, no root daemon, no setuid helper, no automatic firewall edits. `ufw`/`firewalld` guidance is informational.
- Secret Service access through the desktop keyring; if unavailable, explicit fallback warning.
- Packaging installs binaries under `/usr/bin` or `/opt` and desktop files under `/usr/share` via the package manager; the AppImage runs entirely unprivileged.

---

## 9. File-Handling Security

- **Consent gate:** no payload or temp file is created before the receiver accepts the manifest. Validation and preflight occur on metadata only.
- **No path trust:** only normalized relative paths constructed from sanitized components are used. Absolute paths, drive letters, UNC prefixes, `..`, ADS colons, reserved names, trailing dots/spaces, control/bidi characters, and overlong components are rejected or sanitized per `08_STORAGE_AND_SORTING.md`. Destination root is canonicalized once and every publish path is verified to remain under it (no symlink traversal; symlinks in the incoming tree are skipped, never followed).
- **Type detection:** magic bytes in the first bytes of each file (read as it streams) take precedence over extension and sender-declared MIME. Dangerous categories are flagged if *either* sniffed content or extension indicates executable/installer/script/active content.
- **Never execute:** Liora never launches or installs received files. The completion screen only opens the destination folder in the OS file manager. Clicking a file in the OS is outside Liora.
- **Mark-of-the-Web:** on NTFS, Windows received files get `Zone.Identifier` (`ZoneId=3`) so SmartScreen/Office Protected View apply. On filesystems without ADS (FAT/exFAT), the write is skipped and the UI notes that MOTW could not be applied for those files. The dangerous-type warning remains authoritative.
- **Archive handling:** archives are saved as-is and never auto-extracted. Archive contents are not inspected or previewed.
- **Receiver-side disk writes:** every write uses a Liora-owned pending temp/pending MediaStore entry; final names are published only after verification and collision re-check, with no silent overwrite.
- **Sender-side reads:** sender opens selected files read-only; optional re-validation of size/mtime before each file; a file that changes during transfer is reported as failed rather than silently sending inconsistent data.
- **Metadata display:** all names/aliases are rendered as plain text with bidi/control characters stripped; no HTML, links, or markup from untrusted strings.

---

## 10. Privacy and Logging

- **No telemetry, analytics, ads, crash-reporting SDK, remote config, account, or cloud.** Dependencies are audited in CI; any networking crate that can reach WAN (HTTP clients, analytics SDKs) must not appear in the shipping dependency graph (test asserts dependency tree allowlist).
- **No WAN egress by design:** no HTTP client in product code paths, no DNS lookups for WAN names, no update checker, no CDN assets/fonts. The only sockets are LAN-scoped: control/data TCP, mDNS/UDP, Radar probes as specified.
- **Logs off by default in release builds.** Debug builds may log component/error identifiers without secrets, file names, aliases, IPs, or paths.
- **Optional local diagnostics:** off by default; when enabled by the user, writes a size-capped, redacted local log (event codes, component, durations, byte counts rounded; no filenames, paths, codes, keys, hostnames, or IP addresses except interface class). Never uploaded automatically. User may export/share it explicitly.
- **In-memory history:** transfer summaries and security activity live only in memory and disappear on process exit. No file names are stored in settings or trust entries.
- **Android backup:** disabled (`allowBackup=false`, data-extraction rules exclude everything) so wrapped keys, settings, and trust entries do not sync to Google Drive or transfer via device-to-device backup. Users re-pair after device migration; OS app data is not a backup target.
- **Notifications:** generic by default (“Transfer 64%”, “Ready to receive”); file names are never shown on the lock screen or notification shade in v1.0 (no setting to enable them).

---

## 11. Supply Chain and Release Security

- **Dependency policy:** `Cargo.lock`, Gradle dependency locking/verification, and pinned Flutter packages are committed. CI runs license checks, advisory scanning (`cargo audit`/`cargo deny`, OSV/Gradle dependency check), and fails on disallowed licenses or unpatched high/critical advisories unless a documented, time-bound exception exists.
- **Crypto/network crates** require an ADR, source review, and maintainer check before adoption. `unsafe` is forbidden in core crates (`#![forbid(unsafe_code)]`); any exception requires security review and is isolated.
- **CI hardening:** third-party actions pinned to commit SHAs; least-privilege `GITHUB_TOKEN`; signing secrets only in protected release environments with required reviewers; pull-request builds never receive signing keys; artifacts attested and checksummed.
- **SBOM:** CycloneDX SBOM for Rust, Dart/Flutter, Android/Kotlin, and bundled C/native libraries published with every release; open-source notices bundled in-app.
- **Signing:** Android APK signed with a release keystore (APK Signature Scheme v2/v3+); Windows Setup and `Liora.exe` Authenticode-signed with timestamping; Linux packages/checksums signed; SHA-256 checksums published. Key custody, rotation, and compromise procedure are in `12_BUILD_RELEASE_AND_SIGNING.md`.
- **Reproducibility:** the Rust core and CLI are built with locked dependencies and recorded toolchain versions; CI verifies a repeat build hash where practical. Android/Windows signed artifacts include unavoidable signing timestamps and are compared with normalized content manifests rather than claiming bit-identical output.
- **No in-app updates:** release updates are user-downloaded signed artifacts published only in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora); the app has no code path to fetch updates or contact the repository.

---

## 12. Vulnerability Management and Disclosure

- **Security contact:** published in-app (Security Center → Report a vulnerability) and in release notes; placeholder until Phase 0 appoints the mailbox (see doc 14).
- **Disclosure policy:** acknowledge within 3 business days; coordinated disclosure target 90 days or sooner by agreement; credit in release notes unless anonymity is requested; safe-harbor statement for good-faith research that avoids privacy violations, service disruption, and data destruction.
- **Severity handling:** CVSS-based triage with security-review owner; critical/high issues block release; a security advisory and patched signed builds are published for supported versions.
- **Incident response:** if a signing key or release artifact is suspected compromised, stop distribution, publish an advisory with affected hashes, rotate keys/identity, and ship a clean signed build. If a protocol flaw is found, the protocol version is bumped (`liora/2`) with a migration note; v1 peers fail closed on unknown major versions.
- **External review:** independent review of protocol design, crypto integration, pairing/race logic, storage sanitizer, Radar scope guard, Android/Windows native code, and release pipeline before v1.0.

---

## 13. Residual Risks (Accepted or Delegated)

| Residual risk | Why accepted / owner |
|---|---|
| User photographs the QR/code with another camera during the 30 s window | Physical observation; 30 s single-use TTL and optional verification phrase limit impact; user education |
| Malicious LAN peer burns the visible offer with 5 bad attempts | Cheap to recover (new code); prevents unlimited guessing; DoS is unavoidable on shared media |
| Malware running as the same OS user can read decrypted files in memory or user folders, inject input, or use DPAPI | OS account compromise is out of scope; rely on OS security, FDE, endpoint protection |
| Windows 10 builds/capture drivers may ignore `WDA_EXCLUDEFROMCAPTURE`; Linux Wayland capture exclusion is compositor-dependent | Best-effort platform APIs; background revoke and TTL still apply |
| Some devices/firewalls do not answer any Radar probe (stealth/sleep/AP isolation) | Radar reports “reachable hosts”; diagnostics explain; completeness is best-effort |
| FAT/exFAT cannot store Mark-of-the-Web | Dangerous-type warning still shown; document limitation |
| Delivered files are plain files at rest | Explicit product boundary; rely on OS FDE (BitLocker/LUKS/Android FBE) if at-rest encryption is desired |
| Android OEM background killers and 6-hour `dataSync` limit | Graceful pause/resume; user must foreground to continue; documented |
| Rooted/jailbroken device, compromised OS keystore, or hardware side channels | Out of scope |
| 8-character code has only 40 bits | Acceptable only because of live 30 s TTL, 5-attempt lock, per-IP limits, and SPAKE2; documented; QR provides 256-bit alternative |

---

*End of `05_SECURITY_ARCHITECTURE.md`.*
