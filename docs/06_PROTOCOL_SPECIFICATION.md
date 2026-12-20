# Liora — Protocol Specification v1

| Field | Value |
|---|---|
| Document | `06_PROTOCOL_SPECIFICATION.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Wire version | `liora/1` (protocol version `1`) |
| Default port | TCP `43871` (ephemeral fallback); mDNS UDP `5353`; discovery fallback UDP `43872` |
| Related | `04_SYSTEM_ARCHITECTURE.md`, `05_SECURITY_ARCHITECTURE.md`, `07_TRANSFER_PERFORMANCE.md`, `08_STORAGE_AND_SORTING.md` |

---

## 1. Conventions and Scope

- **Roles:** `sender` (the only side that transmits file payload) and `receiver` (the only side that accepts payload and writes files). The **offer host** can be either role; the **connector** is the other role.
- **Directions:** `C→S` means connector to offer host on the initial control connection. After authentication, messages are directional by role (`sender → receiver` etc.) as stated per message.
- **Byte order:** network byte order (big-endian) for all fixed-width integer fields; protobuf uses its standard little-endian wire encoding.
- **Random values:** generated with the OS CSPRNG (`getrandom`) at the exact sizes given; never derived from time, counters, or aliases.
- **Base64url:** RFC 4648 §5 without `=` padding.
- **MUST / MUST NOT / SHOULD** are normative.
- **No custom cryptography:** the primitives and constructions in `05_SECURITY_ARCHITECTURE.md` §4 are used via vetted libraries. This document specifies how they are composed, not how to implement them.

### 1.1 Protocol versioning

- Major version is carried in QR (`v=1`), the `protocol_version` envelope field, ALPN (`liora-ctrl/1`, `liora-data/1`), mDNS TXT (`v=1`, `proto=1`), and UDP fallback.
- Unknown major versions are rejected cleanly (`VERSION_UNSUPPORTED` if parseable, otherwise close). No best-effort compatibility across majors.
- Capability bits and unknown optional protobuf fields are ignored; unknown values in fields marked critical (mode, suite, frame type, enum commands) reject the message.
- Suite IDs are `u32`: KEX `1 = X25519MLKEM768`; identity suite `1 = Ed25519+ML-DSA-65`. `v1` accepts only these values; any other value fails authentication/negotiation.

### 1.2 Constants

| Constant | Value | Notes |
|---|---|---|
| `OFFER_TTL_MS` | `30_000` | Host monotonic clock; hard deadline |
| `OFFER_ID_LEN` | 16 bytes | Random, unique per offer |
| `QR_SECRET_LEN` | 32 bytes | 256-bit, one-time |
| `CODE_LEN` | 8 characters (5 bytes → Crockford Base32) | 40 bits, shown `XXXX-XXXX` |
| `NONCE_LEN` | 32 bytes | Client and server nonces |
| `EXPORTER_LEN` | 32 bytes | TLS 1.3 exporter |
| `MAX_CONTROL_FRAME` | `65_536` bytes (type byte + protobuf) | Hard cap; checked before allocation |
| `MAX_MANIFEST_BYTES` | `4_194_304` bytes aggregate | Chunked across control messages |
| `MAX_MANIFEST_ENTRIES` | `10_000` | Files + directories |
| `PART_SIZE` | `4_194_304` bytes (4 MiB) | Last part smaller; empty file has 0 parts |
| `MAX_DATA_PAYLOAD` | `4_194_304` bytes | Equals `PART_SIZE` |
| `MAX_DATA_FRAME` | `4_194_361` bytes (`1 + 56 + 4_194_304`) | Type + fixed header + payload |
| `MAX_DATA_CHANNELS` | `8` | Per session; default active 2–8 |
| `INITIAL_CREDITS_PER_STREAM` | `8` parts | Returned one per `PartAck` |
| `MAX_PART_ATTEMPTS` | `3` transmissions | Then session fails |
| `MAX_OFFER_FAILURES` | `5` failed confirmations | Then offer locked/revoked |
| `RESUME_GRACE_MS` | `600_000` | Absolute from first disconnect; never extended |
| `DATA_TICKET_TTL_MS` | `600_000` | To open a data channel; revoked on resume/epoch change |
| `HEARTBEAT_INTERVAL_MS` | `2_000` | Control connection idle keepalive |
| `HEARTBEAT_TIMEOUT_MS` | `8_000` | Then `Reconnecting` |
| `TLS_HANDSHAKE_TIMEOUT_MS` | `3_000` | Per connection |
| `CONFIRM_TIMEOUT_MS` | `2_000` | Pairing confirm |
| `MAX_UNAUTH_HANDSHAKES` | `32` concurrent | Global; accept backlog 64 |
| `RATE_PER_IP` | 10 TLS handshakes/minute, burst 5 | Token bucket |
| `TRUSTED_RECEIVE_WINDOW_MS` | `300_000` (5 minutes) | Armed trusted-receive window on the receiver (§6.4); ends earlier on cancel/background/lock/network change |

**Capability bits (`capabilities`, `u32`):**

| Bit | Name | Meaning |
|---|---|---|
| 0 | `CAP_RESUME = 0x0000_0001` | Peer implements in-session reconnect/resume (§10). v1 implementations set it; if either side omits it, control loss is terminal for both sides. |
| 1 | `CAP_TRUSTED_RECONNECT = 0x0000_0002` | Peer implements trusted-device reconnect (§6.4). Required on both sides to use `mode=TRUSTED`; absence yields `PairFailed{1}`. |
| 2–31 | Reserved | Sent as 0; unknown bits are ignored (forward compatibility). |

---

## 2. Offer Model

### 2.1 Offer fields

| Field | Description |
|---|---|
| `offer_id` | 16 random bytes |
| `role` | `1 = host_is_receiver` (receiver waits for sender) or `2 = host_is_sender` (sender invites receiver) |
| `mode_allowed` | Both QR and code are generated for every offer; QR carries the 256-bit secret, code carries the 8-character code |
| `qr_secret` | 32 random bytes, zeroized at expiry/claim/revoke |
| `code` | 8 Crockford Base32 characters from 5 random bytes, zeroized at expiry/claim/revoke |
| `created_mono`, `expires_mono` | `expires_mono = created_mono + 30_000 ms` using the host monotonic clock |
| `state` | `Open`, `Claimed`, `Consumed`, `Expired`, `Revoked` |
| `failed_confirmations` | 0–5 |
| `tls_cert_keypair` | Fresh ephemeral key/cert generated for the offer |
| `connector_identity` | Bound on successful claim |
| `claim_token` | Internal single-use ownership for the one winning task |

At most **one** open offer exists per device. Creating a new offer immediately revokes the previous one.

### 2.2 Offer state machine

```mermaid
stateDiagram-v2
    [*] --> Open: CreateOffer (fresh id, secret, code, cert)
    Open --> Claimed: valid confirmation + atomic CAS
    Open --> Expired: now_mono >= expires_mono
    Open --> Revoked: cancel / new offer / background / lock / network change / 5 failures
    Claimed --> Consumed: secret+code zeroized, session bound, offer removed from discovery
    Expired --> [*]
    Revoked --> [*]
    Consumed --> [*]
```

**Rules**

1. The expiry deadline is set once at creation and never extended. It is checked when a claim would be committed, not when the TCP connection opened.
2. `Open → Claimed` is a single atomic compare-and-swap. Exactly one valid claimant wins; every other task receives the same `PAIR_UNAVAILABLE` failure.
3. On successful CAS (or at expiry/revoke) the host immediately zeroizes `qr_secret` and `code`, stops advertising the offer, and removes it from the pairing UI. A `Claimed`/`Consumed` offer cannot authenticate anyone again, including the original peer.
4. Failed confirmations increment `failed_confirmations`; at 5 the offer moves to `Revoked (attempt_limit)`. The remote peer is not told the difference between wrong code, lock, expiry, consumed, or unknown.
5. Host lifecycle revokes an open offer on: user cancel, new offer, leaving pairing screen, device lock, app background, Wi-Fi/network disable or interface change, Trusted-only mode enabled, or shutdown.
6. A synthetic challenge is generated for nonexistent/closed offers so the code flow does not reveal whether an offer exists.

### 2.3 QR payload

The QR encodes a single URI (UTF-8, no whitespace):

```text
liora://pair/v1?o=<offer_id>&r=<receiver|sender>&h=<ip>[,<ip>...]&p=<port>&c=<spki_b64u>&s=<secret_b64u>&x=<caps_hex>
```

| Parameter | Meaning | Validation |
|---|---|---|
| `v` (path) | Protocol version `1` | Reject any other version |
| `o` | `offer_id`, 16 bytes base64url (22 chars) | Decoded length 16 |
| `r` | Role of the offer host: `receiver` or `sender` | Reject other values |
| `h` | One or more comma-separated host IP literals (IPv4 or IPv6) reachable on the host's LAN interface(s) | At least one; each MUST be inside a local subnet on the connector's enabled LAN interfaces; loopback/public/link-local-metadata targets rejected |
| `p` | TCP port, decimal 1–65535 | Range check |
| `c` | `SHA-256(SubjectPublicKeyInfo)` of the offer's ephemeral TLS certificate, 32 bytes base64url (43 chars) | Decoded length 32; matches TLS cert observed on connect |
| `s` | QR one-time secret, 32 bytes base64url (43 chars) | Decoded length 32; zeroized after use |
| `x` | Capability bitmask, lowercase hex | Unknown bits ignored |

**QR rendering requirements:** white background, dark modules, quiet zone ≥ 4 modules, error correction level M, no logo overlay inside the code area that covers modules. The secret is never sent to any discovery service, log, clipboard, or notification.

### 2.4 Manual code

- Alphabet (Crockford Base32): `0123456789ABCDEFGHJKMNPQRSTVWXYZ` — excludes `I`, `L`, `O`, `U` to avoid ambiguity.
- Generation: 5 random bytes → 8 characters; display as `XXXX-XXXX`; protocol password is the 8 uppercase characters without the dash.
- Input normalization: uppercase; strip spaces and dashes; map `I`/`L` → `1`, `O` → `0`; length must be exactly 8 and every character in the alphabet, otherwise the connector rejects locally before connecting.
- The code is **not** an identifier. The connector finds the host endpoint through discovery while the host advertises an open offer (`_liora._tcp.local.` TXT `role=pairing`, `offer=1`), or by scanning the host's QR. If more than one host is advertising a pairing offer, the UI asks which device is showing the code before connecting. No code is sent to discovery.

---

## 3. TLS Profile and Channel Binding

### 3.1 Handshake

- TLS 1.3 only; `rustls` with `aws-lc-rs`; ALPN `liora-ctrl/1` (control and resume) or `liora-data/1` (data channels).
- Enabled key-exchange group: **only** `X25519MLKEM768`. Other groups are removed from the configuration. Handshake fails if the peer cannot negotiate it.
- Cipher suites: `TLS_AES_256_GCM_SHA384`, `TLS_CHACHA20_POLY1305_SHA256` only.
- No TLS 1.2, no early data/0-RTT, no session resumption, no TLS-level client certificates.
- Server certificate: fresh ephemeral self-signed cert/key in memory per offer (control listener), per armed trusted-receive listener, and per session data listener. Validity dates are broad and irrelevant because trust comes from the QR fingerprint, the exporter-bound PAKE, or pinned trusted identities, and for data channels from the SPKI pin delivered inside the authenticated control channel. The certificate is never persisted.
- TLS ServerName is the fixed string `liora.invalid`; no SNI-based routing or real domain is used.
- Custom `ServerCertVerifier` accepts only the exact expected SPKI hash (QR flow) or records the observed SPKI hash for transcript binding (code flow). Standard TLS signature verification, `CertificateVerify`, and handshake integrity remain enforced, and expired or invalid handshake signatures are rejected; only PKI chain/name validation is replaced by fingerprint/exporter binding.

### 3.2 Exporters

| Purpose | Exporter label | Context | Output |
|---|---|---|---|
| Pairing binding | `EXPORTER-liora-bind-v1` | `"liora/1" \|\| offer_id` | 32 bytes, `exporter_32` |
| Data channel binding | `EXPORTER-liora-data-v1` | `session_id` (16 bytes) | 32 bytes, `exporter_d` |
| Resume binding | `EXPORTER-liora-bind-v1` | `"liora/1-resume" \|\| session_id` | 32 bytes, `exporter_r` |

The server certificate SPKI hash is `SHA-256(DER(SubjectPublicKeyInfo))`. The client derives it from the peer certificate presented in the handshake and verifies any copy sent in `PairChallenge` or `DataTicketBatch` matches it.

### 3.3 Local endpoint validation

- **Listening:** resolve enabled LAN interfaces (Wi-Fi/Ethernet/bridge; VPN, loopback, cellular, point-to-point excluded by default). Bind the control/listener socket to the selected interface address, not `0.0.0.0` unless unavoidable on a single-interface device (and never with a VPN interface active by default). The actual bound addresses/port are what QR/discovery advertise.
- **Dialing:** before every TCP connect (pairing, data, resume, Radar probes), validate the target IP is inside the subnet of an enabled local interface. Reject loopback, multicast, unspecified, broadcast, public, and out-of-subnet addresses. Discovery and QR never cause a connection outside the local subnet.

---

## 4. Framing

### 4.1 Control frames

```text
+------------------+------------+-------------------------------------+
| frame_len (u32be)| type = 0x10| Envelope (protobuf, frame_len - 1 B)|
+------------------+------------+-------------------------------------+
```

- `frame_len` counts the type byte plus the protobuf bytes. It MUST be `1 < frame_len <= 65_536`. A violation closes the connection as a protocol error without allocating the declared size.
- `type` MUST be `0x10` on control connections. Any other value is a protocol error.
- The `Envelope` is parsed with a depth/field limit (protobuf recursion is not used; all messages are flat or single-level repeated entries).

### 4.2 Data-channel frames

```text
+------------------+------------+-------------------------------------+
| frame_len (u32be)| type (u8)  | body (frame_len - 1 bytes)          |
+------------------+------------+-------------------------------------+
```

| Type | Name | Body | Max `frame_len` |
|---|---|---|---|
| `0x01` | `DATA` | 56-byte fixed header + payload (0–4,194,304 bytes) | `1 + 56 + 4_194_304` |
| `0x02` | `DATA_AUTH` | protobuf `DataAuth` | 1,024 |
| `0x03` | `DATA_AUTH_OK` | protobuf `DataAuthOk` | 1,024 |
| `0x7F` | `DATA_ERROR` | protobuf `Error` | 1,024 |

`DATA` fixed header (56 bytes, big-endian):

| Offset | Size | Field | Rule |
|---|---|---|---|
| 0 | 4 | `file_index` (u32) | Must reference a manifest file (not directory) |
| 4 | 4 | `flags` (u32) | Must be 0 in v1; unknown flags reject the frame |
| 8 | 8 | `part_index` (u64) | `< part_count(file_index)` |
| 16 | 4 | `payload_len` (u32) | Equal to `frame_len - 1 - 56`; for all parts except the last equals `PART_SIZE`; last equals `size - (part_count-1)*PART_SIZE` (or 0 if part_count is 0, which is never sent) |
| 20 | 2 | `header_len` (u16) | Must equal 56 |
| 22 | 2 | `reserved` (u16) | Must be 0 |
| 24 | 32 | `part_hash` | BLAKE3-256 of the plaintext payload bytes |
| 56 | var | payload | Raw file bytes; never compressed/transformed |

Data-channel frames MUST NOT carry control envelopes; all control, credit, ack, and command messages use the control connection. Both sides enforce state-dependent allowed frame types.

### 4.3 Protobuf envelope

All control messages are protobuf v3 inside `Envelope`. Field numbers below are normative for wire compatibility; unknown fields are ignored unless noted.

```proto
syntax = "proto3";
package liora.v1;

message Envelope {
  uint32 protocol_version = 1;   // must be 1
  uint32 epoch = 2;              // 0 for initial handshake, +1 per resume
  uint32 seq = 3;                // per-direction, per-epoch; starts 0
  oneof body {
    PairHello       pair_hello       = 10;
    PairChallenge   pair_challenge   = 11;
    PairConfirm     pair_confirm     = 12;
    IdentityAuth    identity_auth    = 13;
    PairFailed      pair_failed      = 14;
    GoAway          go_away          = 15;
    Ping            ping             = 16;
    Pong            pong             = 17;
    Error           error            = 18;
    ManifestBegin   manifest_begin   = 20;
    ManifestChunk   manifest_chunk   = 21;
    ManifestDecision manifest_decision = 22;
    DataTicketBatch data_tickets     = 23;
    ResumeGrant     resume_grant     = 24;
    ResumeAuth      resume_auth      = 25;
    ResumeAck       resume_ack       = 26;
    TransferState   transfer_state   = 27;
    PartAck         part_ack         = 28;
    FileComplete    file_complete    = 29;
    FileVerified    file_verified    = 30;
    ControlCommand  control_command  = 31;
    SessionComplete session_complete = 32;
  }
}

message PairHello {
  uint32 mode = 1;                     // 1 = QR, 2 = CODE, 3 = TRUSTED (§6.4)
  bytes  offer_id = 2;                 // 16 bytes for QR; empty for CODE/TRUSTED
  bytes  client_nonce = 3;             // 32 bytes
  IdentityPublicKey client_identity = 4;
  uint32 capabilities = 5;
  bytes  pake_msg_a = 6;               // CODE only, 33 bytes for P-256 compressed or RFC 9382 encoding
}

message PairChallenge {
  uint32 mode = 1;                     // 1 = QR, 2 = CODE, 3 = TRUSTED (§6.4)
  bytes  offer_id = 2;                 // 16 bytes: real offer, synthetic id (CODE), or 16 zero bytes (TRUSTED)
  bytes  server_nonce = 3;             // 32 bytes
  IdentityPublicKey server_identity = 4;
  bytes  server_cert_spki_sha256 = 5;  // 32 bytes; must equal TLS-observed SPKI hash
  uint32 capabilities = 6;
  bytes  pake_msg_b = 7;               // CODE only
}

message PairConfirm { bytes mac = 1; }  // 32 bytes

message IdentityAuth {
  bytes ed25519_sig = 1;               // 64 bytes
  bytes mldsa65_sig = 2;               // 3309 bytes
}

message PairFailed { uint32 code = 1; } // always 1 = PAIR_UNAVAILABLE

message IdentityPublicKey {
  uint32 suite = 1;                    // 1 = Ed25519 + ML-DSA-65
  bytes  ed25519_pub = 2;              // 32 bytes
  bytes  mldsa65_pub = 3;              // 1952 bytes
}

message GoAway { uint32 code = 1; }

message Ping { uint64 nonce = 1; }
message Pong { uint64 nonce = 1; }

message Error { uint32 code = 1; string detail = 2; } // detail must be generic, <= 128 bytes

message ManifestBegin {
  uint32 total_entries = 1;
  uint32 total_files = 2;
  uint32 total_dirs = 3;
  uint64 total_bytes = 4;
  uint32 part_size = 5;                // must be 4194304
  uint32 capabilities = 6;
}

message ManifestChunk { repeated ManifestEntry entries = 1; }

message ManifestEntry {
  uint32 index = 1;                    // 0..total_entries-1, contiguous
  uint32 kind = 2;                     // 1 = file, 2 = directory
  string relative_path = 3;            // '/' separated, valid UTF-8, no NUL
  uint64 size = 4;                     // files only, 0 for directories
  uint64 part_count = 5;               // ceil(size / PART_SIZE), 0 for dirs and empty files
  uint32 declared_category = 6;        // advisory only
  string declared_mime = 7;            // advisory only, <= 127 bytes
  uint32 declared_flags = 8;           // advisory bitmask only (08_STORAGE_AND_SORTING.md §4.1)
}

message ManifestDecision { bool accept = 1; }

message DataTicketBatch {
  uint32 epoch = 1;
  repeated DataTicket tickets = 2;     // 1..8 tickets; old epoch tickets revoked
  repeated bytes data_addresses = 3;   // 4 or 16 bytes each, local interface addresses
  uint32 data_port = 4;
  bytes  data_cert_spki_sha256 = 5;    // 32 bytes, pin for data TLS server cert
}

message DataTicket { bytes ticket_id = 1; bytes secret = 2; } // 16 + 32 bytes

message DataAuth { bytes session_id = 1; bytes ticket_id = 2; uint32 stream_id = 3; bytes mac = 4; }
message DataAuthOk { uint32 initial_credits = 1; bytes mac = 2; }

message ResumeGrant {
  bytes  token_id = 1;                 // 16 bytes
  bytes  secret = 2;                   // 32 bytes
  uint32 next_epoch = 3;
  uint32 grace_remaining_ms = 4;       // ms until absolute grace deadline; 0 before any disconnect is recorded (§10)
}

message ResumeAuth { bytes session_id = 1; bytes token_id = 2; uint32 target_epoch = 3; bytes mac = 4; }
message ResumeAck  { bytes session_id = 1; bytes token_id = 2; uint32 new_epoch = 3; bytes mac = 4; }

message TransferState {
  uint32 first_incomplete_file = 1;    // files [0, first_incomplete_file) are verified+published
  repeated FileProgress files = 2;     // only files >= first_incomplete_file with progress
}

message FileProgress {
  uint32 file_index = 1;
  uint32 status = 2;                   // 1 = in_progress, 2 = root_verified (awaiting publish allowed)
  repeated PartRange verified_parts = 3; // sorted, non-overlapping, merged ranges
}

message PartRange { uint64 start = 1; uint64 count = 2; }

message PartAck {
  uint32 stream_id = 1;
  uint32 file_index = 2;
  uint64 part_index = 3;
  uint32 status = 4;                   // 1 = OK, 2 = CORRUPT
  uint32 credits_returned = 5;         // must be 1
}

message FileComplete {
  uint32 file_index = 1;
  bytes  file_root = 2;                // 32 bytes, two-level BLAKE3 root (§8.2)
  uint64 part_count = 3;
  uint64 size = 4;
}

message FileVerified {
  uint32 file_index = 1;
  uint32 status = 2;                   // 1 = verified+published, 2 = integrity failure, 3 = storage failure, 4 = dangerous content blocked (not published)
}

message ControlCommand {
  uint32 command = 1;                  // 1=PAUSE 2=RESUME 3=CANCEL 4=PAUSED
}

message SessionComplete {
  uint32 result = 1;                   // 1=OK 2=DECLINED 3=CANCELLED 4=FAILED
  uint32 reason = 5;                   // detailed code (post-auth only)
  uint64 files_delivered = 6;
  uint64 bytes_delivered = 7;
}
```

### 4.4 Envelope rules

- `protocol_version` MUST be 1. A peer receiving another value after parsing replies `GoAway{VERSION_UNSUPPORTED}` if the envelope is otherwise readable, then closes.
- `epoch` MUST equal the current session epoch: 0 for the initial pairing/handshake and first session epoch; after the first resume it is 1, then increments by 1 per successful resume. Pre-auth messages use epoch 0.
- `seq` is per direction and per epoch, starting at 0 for each sender, incrementing by exactly 1 for every envelope sent by that endpoint. Receivers track the expected peer sequence independently. A gap, duplicate, wrap, or message on the wrong connection is a protocol error.
- A control connection is in one of four modes: `Unauthenticated` (only pairing messages), `Control` (session messages, `liora-ctrl/1` on the initial/reconnected control socket), or `Data` (only data frames; envelopes are not valid there), or `Closed`.
- Receiving a body not allowed in the current state is a protocol error. Post-auth protocol errors send `GoAway{PROTOCOL_ERROR}` best-effort (no secrets) and close; repeated malformed traffic counts toward failure handling in Security activity (in memory).

---

## 5. Transcript Construction

To avoid protobuf serialization ambiguity, the pairing transcript is a hand-encoded byte string hashed with SHA-256:

```text
T = SHA-256(
  ASCII("liora/1 transcript")
  || u8(mode)                      // 1=QR, 2=CODE, 3=TRUSTED
  || u8(offer_role)                // 1=host_is_receiver, 2=host_is_sender
  || offer_id[16]                  // 16 zero bytes for TRUSTED
  || client_nonce[32]
  || server_nonce[32]
  || server_cert_spki_sha256[32]   // TLS-observed hash; must equal field in challenge/QR
  || exporter_32[32]
  || canon(client_identity)        // u32 suite || u16 len(ed pub) || ed pub || u16 len(mldsa pub) || mldsa pub
  || canon(server_identity)
  || u32be(client_capabilities)
  || u32be(server_capabilities)
  || u16be(len(pake_msg_a)) || pake_msg_a   // empty (len 0) for QR
  || u16be(len(pake_msg_b)) || pake_msg_b   // empty (len 0) for QR
)
```

- `canon(identity)` is checked against the `IdentityPublicKey` carried in `PairHello`/`PairChallenge`; a mismatch aborts.
- The `offer_id` in `T` is the client's QR offer ID for QR mode, the server-provided offer ID from `PairChallenge` for CODE mode (which may be synthetic on the host), or 16 zero bytes for TRUSTED mode. In TRUSTED mode both sides use the TLS exporter with context `"liora/1" || 16 zero bytes`; `pake_msg_a`/`pake_msg_b` are empty and no synthetic secret exists.
- Both sides compute `T` from the same fields and compare implicitly through confirmations and signatures. The host MUST use its TLS-observed own cert hash; the client MUST use its TLS-observed peer cert hash; if the challenge field differs, the client aborts before computing a confirmation.

### 5.1 Confirmation values

| Flow / direction | Definition |
|---|---|
| QR connector (`C→S`) | `HMAC-SHA-256(qr_secret, "liora/1 qr client confirm" \|\| T)` |
| QR host (`S→C`) | `HMAC-SHA-256(qr_secret, "liora/1 qr server confirm" \|\| T)` |
| CODE connector (`C→S`) | `K_c2s = HKDF-SHA-256(K, salt=T, info="liora/1 pake c2s", len=32)`; `HMAC-SHA-256(K_c2s, "liora/1 pake confirm c2s" \|\| T)` |
| CODE host (`S→C`) | `K_s2c = HKDF-SHA-256(K, salt=T, info="liora/1 pake s2c", len=32)`; `HMAC-SHA-256(K_s2c, "liora/1 pake confirm s2c" \|\| T)` |
| TRUSTED (both) | No `PairConfirm` is sent; mutual possession of pinned hybrid identity keys is proven directly by the two `IdentityAuth` messages over `T` (§5.2, §6.4). |

`K` is the SPAKE2 shared secret from RFC 9382 for password = 8-character code ASCII and identities `idA = "liora/1|" || offer_id || "|client"`, `idB = "liora/1|" || offer_id || "|server"`. The host uses real values only if an open, unexpired offer exists; otherwise it uses a random synthetic 16-byte offer ID and a random fake 8-character code for the SPAKE2 server computation. Confirmation comparisons are constant-time.

### 5.2 Identity authentication

`IdentityAuth` for each side signs `M = ASCII("liora/1 identity auth") || T`:

- Ed25519: standard Ed25519 signature over `M` (64 bytes).
- ML-DSA-65: FIPS 204 signature over `M` with empty context (3,309 bytes).
- Both signatures MUST verify under the public keys that were hashed into `T` for that side. The host's `server_identity` comes from `PairChallenge`; the connector's `client_identity` comes from `PairHello`.
- Sending order after confirmation: the host sends its `PairConfirm`, then its `IdentityAuth`; the connector verifies the host's confirmation, sends its own `IdentityAuth`, and verifies the host's `IdentityAuth`. The host verifies the connector's `IdentityAuth` before transitioning to authenticated. Either side may send its `IdentityAuth` immediately after its own confirmation; both MUST verify before any manifest/session message is accepted.
- In TRUSTED mode there is no `PairConfirm`: after `PairChallenge` each side sends `IdentityAuth` over `T` and MUST verify that the peer's two signatures are valid under the exact hybrid public-key bundle in its own trust entry and match the canonical bundle hashed into `T`. Identity mismatch (one side does not have the other stored, or keys differ) fails closed with `PairFailed{1}`.
- If identity authentication fails, the connection closes with the uniform pre-auth failure (from the connector's view the pairing simply fails); the offer remains consumed/claimed and is never reopened.
- An offer is claimed once confirmation verifies, even if identity authentication subsequently fails. This prevents an attacker who somehow obtained the code from probing identities without burning the offer.

### 5.3 Verification phrase and session ID

```text
session_id   = HKDF-SHA-256(exporter_32, salt=T, info="liora/1 session id", len=16)
phrase_bytes = HKDF-SHA-256(exporter_32, salt=T, info="liora/1 verify phrase", len=4)
phrase       = word[(phrase_bytes[0] << 2) | (phrase_bytes[1] >> 6)]  // 10 bits, 1024-word list
             + "-" + word[((phrase_bytes[1] & 0x3F) << 4) | (phrase_bytes[2] >> 4)] // 10 bits
             + "-" + two-digit decimal(((phrase_bytes[2] & 0x0F) << 6) | ((phrase_bytes[3] >> 2) & 0x3F)) % 100 // 0..99, zero-padded
```

- 1024-word list: short, unambiguous English words; no offensive/confusable terms; bundled in core. Both sides display the same phrase. Mapping 30 bits total gives a compact human-checkable value; it is not an authentication factor.
- `session_id` is used in data-channel binding, resume messages, and redacted diagnostics (first 8 hex chars only in UI Details, never logged in release).
- In TRUSTED mode (no QR/PAKE), `session_id`, the verification phrase, and the same `T` are derived from the TLS exporter, both nonces, both pinned identity bundles, the observed server certificate hash, and both capability masks. Each side verifies both hybrid signatures over `T` against the exact public-key bundle stored in its own trust entry (§6.4).

---

## 6. Pairing Flows

### 6.1 QR flow (connector scans host QR)

```mermaid
sequenceDiagram
    participant C as Connector (sender if host=receiver)
    participant H as Offer Host
    Note over H: Open offer: offer_id, qr_secret, code, cert (30 s TTL)
    C->>H: TCP connect to QR endpoint; TLS 1.3, ALPN liora-ctrl/1, pin cert SPKI from QR
    C->>H: seq0 PairHello{mode=QR, offer_id, client_nonce, identity, caps}
    H-->>C: seq0 PairChallenge{mode=QR, offer_id, server_nonce, identity, cert_hash, caps}
    Note over C: verify cert_hash == TLS cert == QR c; compute exporter, T
    C->>H: seq1 PairConfirm{mac_c = HMAC(qr_secret, "qr client confirm" || T)}
    Note over H: lookup offer; check Open and now < expires; verify mac_c; CAS Open->Claimed
    H-->>C: seq1 PairConfirm{mac_s = HMAC(qr_secret, "qr server confirm" || T)}
    H-->>C: seq2 IdentityAuth (Ed25519 + ML-DSA-65 over T)
    C->>H: seq2 IdentityAuth (over T)
    Note over C,H: Both verify signatures; session authenticated (offer Consumed; secrets zeroized)
```

- **Connector pre-checks:** URI version, role, port, each IP is local-subnet, SPKI fingerprint and secret lengths. It tries listed endpoints in order with a short per-endpoint connect timeout (≤1.5 s, total ≤3 s). If all fail, UI reports unreachable.
- **Host behavior for unknown/expired/claimed offers:** still returns `PairChallenge` (with a synthetic/echoed `offer_id`, random nonce, real identity, real cert hash). On `PairConfirm` it fails uniformly: no matching secret exists, so it sends `PairFailed{1}` after the standard failure delay and closes. No retry count for nonexistent offers.
- **Host on bad QR confirmation:** if an open offer exists and the MAC does not match, increment `failed_confirmations`, apply failure delay, send `PairFailed{1}` while `failed_confirmations < 5` (at 5 revoke and still send `PairFailed{1}` / close). For QR, the probability of random valid MAC is 2^-256; the counter exists to bound garbage attempts.
- **Host on valid QR confirmation:** CAS claim; if it loses the race, send `PairFailed{1}` (no server confirm). If it wins, send server confirm, zeroize secret/code, remove advertisement/QR UI, then complete identity exchange.

### 6.2 Code flow (connector enters 8-character code)

```mermaid
sequenceDiagram
    participant C as Connector
    participant H as Offer Host (advertising role=pairing, offer=1)
    Note over C: User selects the discovered host showing the code (auto if only one)
    C->>H: TCP connect; TLS 1.3, ALPN liora-ctrl/1 (no prior pin)
    Note over C: record TLS-observed server SPKI hash
    C->>H: seq0 PairHello{mode=CODE, client_nonce, identity, caps, pake_msg_a}
    Note over H: find single Open offer or create synthetic offer_id + fake code
    H-->>C: seq0 PairChallenge{mode=CODE, offer_id, server_nonce, identity, cert_hash, caps, pake_msg_b}
    Note over C: verify cert_hash == TLS-observed; compute SPAKE2 K with code; compute exporter, T
    C->>H: seq1 PairConfirm{mac_c2s = HMAC(K_c2s, ...)}
    alt MAC valid and CAS wins and before expiry
        H-->>C: seq1 PairConfirm{mac_s2c}
        H-->>C: seq2 IdentityAuth
        C->>H: seq2 IdentityAuth
        Note over C,H: Verify signatures; authenticated
    else invalid/expired/claimed/lost race
        H-->>C: PairFailed{1} after standard failure delay
        Note over C: UI: code didn't work or is no longer valid
    end
```

- **Code entry prerequisite:** the host MUST have its offer open and be discoverable as `role=pairing`, `offer=1` on the same LAN, or the connector MUST have received the endpoint from a QR that it scanned through the Receive → “Scan a QR instead” path. In the latter case `PairHello.mode` is `QR` (the QR contains the secret), not `CODE`.
- **Discovery selection:** `PairHello` for CODE carries no offer ID. The host applies it to its one open offer (or synthetic). If the connector sees multiple pairing hosts, the UI asks the user which host alias is showing the code. Discovery data is an untrusted routing hint; authentication is still the PAKE + exporter + identity signatures.
- **Host on bad confirmation:** if a real open offer exists, increment `failed_confirmations`; at 5 revoke/zeroize. Always send the same `PairFailed{1}` and close after the fixed failure delay (e.g., 250 ms minimum from receipt of `PairConfirm`). Do not include attempts remaining, whether the offer exists, or whether it expired.
- **Host on valid confirmation but lost CAS:** `PairFailed{1}`, no confirmation, no identity signature exchange. The winning task proceeds.
- **SPAKE2 failure note:** after a wrong code, the connector's locally derived `K` differs from the host's; the connector's confirmation fails at the host. The connector learns only `PAIR_UNAVAILABLE`.
- **Client timeout:** if no `PairChallenge` within 2 s after `PairHello`, or no `PairConfirm` within 2 s after own confirm, abort locally and show the generic invalid/unreachable state.

### 6.3 Pre-auth failure semantics

Every pre-auth failure uses `PairFailed{code=1}` followed by TCP close, or a silent close when the peer violated framing/TLS limits. The connector MUST display one of two generic messages:

1. **“Code didn't work or is no longer valid. Check the characters or ask the other device for a new code.”** — for any `PairFailed`, timeout after confirm, or connection closed during confirmation.
2. **“Couldn't reach that device. Make sure both devices are on the same Wi-Fi or hotspot.”** — only when no TCP/TLS connection to any advertised endpoint could be established before any confirmation, or local validation (e.g., out-of-subnet/version parse) failed.

The connector MUST NOT display “expired”, “already used”, “wrong code”, “locked”, or “too many attempts” based on remote pre-auth responses. The host UI may show its own local lock/expiry state. After 5 wrong attempts by a remote peer, the host shows “Too many tries — this code is locked. Generate a new code.”

---

### 6.4 Trusted-device reconnect (`mode = TRUSTED`)

Trusted reconnect removes the code for devices that have already paired and explicitly trusted each other. It is **mutual**: each side must hold a trust entry whose stored hybrid public-key bundle exactly equals the other side's current identity. Trust entries are created only after a successful QR/CODE pairing when the user opts in (“Trust this device”), never by first-use trust-on-first-use.

**Roles and availability**

- In v1.0 the **sender is the connector** and the **receiver is the host**. The receiver explicitly arms **Trusted receive** from the Trusted tab, Home, or Receive screen; arming advertises discovery as `role=receiving`, `offer=0`, with `caps` including `CAP_TRUSTED_RECONNECT` only while the app is in the foreground. The armed window lasts at most `TRUSTED_RECEIVE_WINDOW_MS` (5 minutes, visible countdown) and is cancelled immediately by user cancel, app background/lock, leaving the screen, network/interface change, or creating an offer. At most one pairing offer or armed trusted-receive advertisement exists on a device at a time, and at most one session can be authenticated.
- The sender discovers armed trusted receivers through mDNS/UDP discovery (or the Trusted tab's nearby list), queues files, and taps the trusted receiver's **Send** chip. No QR, code, or offer is involved. Trusted reconnect requires both peers to advertise `CAP_TRUSTED_RECONNECT` and both to hold the peer's identity; otherwise the user pairs with a fresh QR/CODE offer. Failures return only `PairFailed{1}`, shown generically as “Couldn't connect — pair with a new code”.
- A forgotten trust entry, reset identity, or identity rotation immediately invalidates the stored match; if a session with that identity is active it is closed as a security event (`GoAway{SESSION_ENDED}`) and the peer must pair again.

**Handshake**

```mermaid
sequenceDiagram
    participant S as Sender (connector)
    participant R as Receiver (host, Trusted receive armed)
    Note over R: role=receiving, offer=0, CAP_TRUSTED_RECONNECT, <=5 min
    S->>R: TCP connect to discovered endpoint; TLS 1.3, ALPN liora-ctrl/1
    S->>R: seq0 PairHello{mode=TRUSTED, client_nonce, client_identity, caps}
    Note over R: verify armed + client_identity == trust entry (else PairFailed{1})
    R-->>S: seq0 PairChallenge{mode=TRUSTED, offer_id=0^16, server_nonce, server_identity, cert_hash, caps}
    R-->>S: seq1 IdentityAuth (Ed25519 + ML-DSA-65 over T)
    Note over S: verify cert_hash == TLS-observed; server_identity == own trust entry; compute exporter, T
    S->>R: seq1 IdentityAuth (over T)
    Note over S,R: Both verify both hybrid signatures against pinned bundles; authenticated (epoch 0)
    S->>R: ManifestBegin ... (standard consent gate, §7.2)
```

1. Sender performs TLS 1.3 with ALPN `liora-ctrl/1`; only `X25519MLKEM768` negotiates. It records the TLS-observed server certificate SPKI hash. No certificate pin exists in advance.
2. Sender sends `PairHello{mode=3, offer_id=empty, client_nonce=32 random bytes, client_identity, capabilities (must include CAP_TRUSTED_RECONNECT), pake_msg_a=empty}`.
3. Receiver accepts only while Trusted receive is armed in the foreground and the presented `client_identity` exactly matches a stored trust entry (suite and both public keys). If not armed or no entry matches, it waits the standard failure delay and sends `PairFailed{1}` then closes; it does not reveal whether an entry exists. Otherwise it sends `PairChallenge{mode=3, offer_id=16 zero bytes, server_nonce=32 random bytes, server_identity, server_cert_spki_sha256=its TLS-observed cert hash, capabilities, pake_msg_b=empty}` followed by its `IdentityAuth`.
4. Sender verifies `server_cert_spki_sha256` equals the TLS-observed server certificate hash and `server_identity` exactly matches its own trust entry for this receiver; otherwise it aborts without sending `IdentityAuth`. It computes `exporter_32` with context `"liora/1" || 16 zero bytes` and `T` (§5, mode=3), then verifies the receiver's `IdentityAuth` and sends its own.
5. Both sides verify both hybrid signatures over `T` under the canonical pinned bundle (the bundle hash is also part of `T`). Both MUST verify before entering `Authenticated`. No `PairConfirm` is sent.
6. The session proceeds with the standard post-auth ordering (§7): the sender sends `ManifestBegin`/chunks; the receiver applies the full manifest validation, preview, danger disclosure and explicit **Accept & save** consent gate (automation never bypasses the gate and never applies to dangerous manifests; see `10_AUTOMATION_AND_FEATURES.md`). After Accept, `DataTicketBatch` and `ResumeGrant` are issued normally, and `session_id`, verification phrase, data tickets, pause/resume and in-session reconnect (§10) are derived exactly as for a code session. Trusted receive is disarmed atomically when the session authenticates; the receiver may re-arm later.
7. `PairHello{mode=TRUSTED}` never affects an open pairing offer or its secret/code. An offer cannot be claimed by a TRUSTED message. Rate limits, failure delay, and `PairFailed{1}` uniformity apply to trusted handshakes as to offers.

**Security properties and scope**

- **Mutual explicit pinning:** both devices must already hold the other's hybrid identity keys. The receiver never accepts an unknown key, so trusted-only behavior holds even if an offer is open.
- **No new reusable secret:** there is no code or QR secret; freshness comes from the two nonces and TLS 1.3 ephemeral key exchange, and MITM/relay fails because `T` binds the exact exporter, certificate hash, nonces, and pinned identity bundles into both signatures.
- **Revocation:** forgetting the device deletes the entry locally and closes any matching active session. There is no global directory or server-side revocation.
- **Out of scope in v1.0:** receiver-initiated trusted requests (asking a trusted sender to send), trusted receive while backgrounded/locked (the armed window is foreground-only), and automatic acceptance by a durable rule (see `10_AUTOMATION_AND_FEATURES.md`).

---

## 7. Session Setup, Consent, and Directionality

### 7.1 Post-auth ordering

After both sides have verified `PairConfirm` and `IdentityAuth`:

| Offer host role | Sender | Receiver | First post-auth message |
|---|---|---|---|
| `host_is_receiver` | Connector | Host | Sender → Receiver: `ManifestBegin` |
| `host_is_sender` | Host | Connector | Sender → Receiver: `ManifestBegin` |

- Only the sender may send `ManifestBegin`/`ManifestChunk`/`FileComplete`/`DataAuth`/`DATA`. Only the receiver may send `ManifestDecision`/`DataTicketBatch`/`FileVerified`/`PartAck`.
- `ResumeGrant` is sent by the receiver (receiver owns the pending destination and resume state). `ResumeAuth` is sent by the sender. `ResumeAck` is sent by the receiver.
- `Ping`/`Pong` may be sent by either side; a `Ping` MUST be answered with a `Pong` echoing `nonce` when the connection state allows control traffic.
- `ControlCommand`, `Error`, `SessionComplete`, `GoAway` may be sent by either side within the rules below.
- Data channels are **always** opened by the sender as TLS client to the receiver's data listener. The receiver sends `DataTicketBatch` with its data listener's addresses, port, and certificate SPKI pin. This works identically for both offer host roles (in the sender-hosted flow the receiver opens a fresh data listener after Accept).

### 7.2 Manifest exchange

- Sender sends `ManifestBegin` then one or more `ManifestChunk` envelopes. The total decoded entries MUST equal `total_entries` and indexes MUST be contiguous `0..N-1` in order. Chunks MUST contain at least one entry and each envelope MUST fit within 64 KiB. After the final entry the manifest is complete.
- The receiver enforces: `total_entries <= 10_000`; `total_files + total_dirs == total_entries`; aggregate encoded manifest bytes `<= 4 MiB`; `part_size == 4_194_304`; `relative_path` valid UTF-8, 1–1,024 bytes, no NUL, at most 32 `/`-separated components, each component 1–255 bytes after UTF-8 encoding (sender-side limit; receiver still sanitizes); `kind` 1 or 2; directory `size == 0` and `part_count == 0`; file `part_count == ceil(size / PART_SIZE)` (0 for empty files); sum of file sizes equals `total_bytes` (checked with overflow protection); `declared_mime` ≤127 bytes; `declared_flags` is a 32-bit advisory bitmask (any value accepted; unknown bits are treated conservatively as a danger warning at preflight). Index duplicates or gaps reject the manifest (`INVALID_MANIFEST`).
- Sender derives `relative_path` from the OS picker as a path relative to the chosen file/folder selection root, using `/`; folder transfers preserve relative structure. Symlinks/special files are skipped before manifest creation and reported in the UI summary.
- No payload or destination temp file is written before `ManifestDecision{accept=true}`.

### 7.3 Receiver decision and tickets

- Receiver validates the manifest, computes a destination preview and preflight (free space, category mapping, dangerous-type flags, collision resolution plan) from metadata only: receiver extension classification unioned with sender `declared_category`/`declared_mime`/`declared_flags` hints. The preview is explicitly labeled as based on file names and sender hints; content is re-verified on arrival (§8.2). The user must explicitly accept; trusted-device status and automation rules never bypass this gate and never pre-accept a manifest containing dangerous types (`10_AUTOMATION_AND_FEATURES.md`).
- `ManifestDecision{accept=false}`: sender and receiver transition to `Declined`; receiver sends `SessionComplete{result=DECLINED}` best-effort, both close; no tickets are issued. Sender UI reports declined.
- `ManifestDecision{accept=true}`: receiver issues `DataTicketBatch` (epoch 0 or current epoch) with:
  - 8 fresh single-use tickets (or fewer if implementation caps channels; at least 2),
  - one or more `data_addresses` on the receiver's enabled LAN interfaces and `data_port` of the data listener,
  - `data_cert_spki_sha256` pin of the data listener's ephemeral TLS certificate.
- Also, if the initial session begins at epoch 0, the receiver issues the initial `ResumeGrant` (unused token for the next epoch). `grace_remaining_ms` is 0 until a disconnect is detected; once disconnected, the receiver uses the fixed 10-minute deadline.
- Receiver ensures the data listener is accepting before sending `DataTicketBatch`. Sender validates every `data_address` against its local-subnet guard and connects only to those endpoints; invalid endpoints remove that address (if none remain, the session fails).

### 7.4 Data-channel authorization

1. Sender opens a TCP connection to a validated receiver data endpoint and performs TLS 1.3 with ALPN `liora-data/1`, verifying the server certificate SPKI hash equals `data_cert_spki_sha256`. (The data cert is ephemeral and stored only in receiver memory; reconnecting after a temporary control drop does not change it unless a new batch is issued.)
2. Sender sends `DATA_AUTH` (type `0x02`): `DataAuth{session_id, ticket_id, stream_id, mac}` where `stream_id` is a free integer `0..7` for this session, and
   `mac = HMAC-SHA-256(ticket.secret, "liora/1 data auth c2s" || exporter_d || session_id || ticket_id || u32be(stream_id))`.
3. Receiver computes `exporter_d` with label `EXPORTER-liora-data-v1`, context `session_id`. It looks up `ticket_id` in the current epoch's unused set. A ticket from another session/epoch, already used, expired, or unknown fails. Invalid MAC does not consume a valid ticket; the channel closes with `DATA_ERROR{TICKET_INVALID}` and the source is rate-limited. On match, receiver atomically consumes the ticket, assigns `stream_id` (must not already be active), initializes credits = 8, and replies `DATA_AUTH_OK{initial_credits=8, mac_s2c}` where `mac_s2c = HMAC-SHA-256(ticket.secret, "liora/1 data auth s2c" || exporter_d || session_id || ticket_id || u32be(stream_id))`.
4. Sender verifies `mac_s2c`; only then may it send `DATA` frames. A failed verification closes the channel.
5. Each ticket authorizes exactly one data channel. Tickets are valid until used, 10 minutes from issue, session end, or epoch change (whichever is first). Unused tickets are zeroized when revoked.
6. Receiver capacity: max 8 concurrent data channels per session; a new `DATA_AUTH` with an in-use `stream_id` is rejected.

### 7.5 Consent and directionality invariants

- Before `ManifestDecision{accept=true}`, receiver has no destination temp/pending file and sender has sent no `DATA` frame. Receiver enforces this by rejecting `DATA_AUTH` and `DATA` before Accept.
- Sender never accepts a data connection from receiver; receiver never initiates file payload. The only receiver→sender payload on data channels is `DATA_AUTH_OK`/`DATA_ERROR` control frames.
- Both sides accept only one authenticated peer identity per session. Messages are accepted only from the control connection bound to that peer and data channels authenticated by that session's tickets. A second control connection using the same offer is impossible after claim; later connections receive uniform pre-auth failure.
- A session begins at epoch 0 and is identified by `session_id`. `session_id` is never sent in clear and never placed in the QR payload; it is carried only inside TLS in data-auth/resume messages.

---

## 8. Transfer Control Protocol

Detailed engine design is in `07_TRANSFER_PERFORMANCE.md`; wire-level rules are below.

### 8.1 Sending parts

- Parts of files are dispatched in ascending `(file_index, part_index)` order globally; up to 8 streams may carry parts concurrently. Within each stream, DATA frames are sent in order.
- Sender consumes 1 credit from the chosen stream per DATA frame. It MUST NOT exceed available credits. Initial credits = 8 per stream. Every `PartAck` returns 1 credit for the stream identified in the ack.
- `PartAck` is sent by receiver for every DATA frame received, after validation, part hash verification, and write completion; it confirms the part was received and hash-checked (not that the whole file is verified) and returns credit because the receive buffer is freed.
  - `status=OK`: hash matched; data written to pending output at offset `part_index * PART_SIZE`. If the part was already verified (duplicate), no write occurs and `OK` is still returned.
  - `status=CORRUPT`: hash mismatch or malformed payload length; bytes discarded; credit returned. Sender increments attempts for that part and retransmits by re-reading the source; at 3 attempts total for the same part, sender aborts the session (`INTEGRITY_FAILED`).
- Frame-level validation failures (wrong `file_index`, out-of-range `part_index`, wrong header length, flags nonzero, payload length not matching frame length) are protocol errors, not retryable `CORRUPT`: receiver sends `GoAway{PROTOCOL_ERROR}` and closes.

### 8.2 File completion and verification

- After all parts of file `i` have been dispatched, sender sends `FileComplete{i, file_root, part_count, size}`.
- **File root definition (two-level BLAKE3):**
  - `part_hash_j = BLAKE3-256(plaintext bytes of part j)` for `j = 0..part_count-1` (each part is 4 MiB except the last).
  - `file_root = BLAKE3-256(ASCII("liora/1 file root") || u64be(part_count) || u64be(size) || part_hash_0 || ... || part_hash_{part_count-1})`.
  - For an empty file (`part_count = 0`, `size = 0`), `file_root = BLAKE3-256(ASCII("liora/1 file root") || u64be(0) || u64be(0))`; no DATA frames are sent and the sender still sends `FileComplete` with this root.
  - This construction binds the ordered sequence of parts, the part count, and the total size, allows out-of-order arrival across streams without retaining or re-reading the whole file, and is verified before publish.
- Receiver waits until all `part_count` parts for file `i` are verified (each part hash checked against the DATA header and each `PartAck{OK}` sent), then computes the file root from the stored verified part hashes and compares it with `FileComplete`. It also checks `size` and `part_count` against the manifest. A mismatch sends `FileVerified{i, status=2}`.
- **Arrival-time content gate:** before publishing, the receiver classifies the received bytes (`08_STORAGE_AND_SORTING.md` §4.1) and combines the result with extension flags. Let the file's *disclosed flags* be the dangerous bits shown at Accept (receiver extension flags ∪ `declared_flags`; unknown declared bits count as disclosed danger while present). If disclosed flags contain **no** dangerous bit (benign preview, no warning shown) and the receiver's own sniff yields any dangerous bit, the receiver MUST NOT publish: it deletes all pending files for the session, sends `FileVerified{i, status=4}`, `Error{code=2015 DANGEROUS_CONTENT_DETECTED}`, and `SessionComplete{result=FAILED, reason=2015}`, then closes. The abort occurs as soon as the receiver sniff detects the undisclosed danger (at first bytes), or at completion when ZIP/container refinement reveals it (`08_STORAGE_AND_SORTING.md` §4.1, §7.1). If disclosed flags already contained a dangerous bit, the user explicitly confirmed the danger at Accept; the receiver still applies its own flags/category (dangerous files route to Apps) and never auto-opens them. Sender-declared hints are advisory and never suppress this gate.
- The final category is the receiver-computed category from the received bytes (fallback to extension, then Other). A category difference from the preflight preview without newly disclosed danger is allowed: the file is routed to the sniffed category's destination, re-checking space and permission at commit; the completion summary shows the actual folder.
- Receiver publishes the file atomically via the storage adapter (see `08_STORAGE_AND_SORTING.md`). On success it sends `FileVerified{i, status=1}`. On root/size mismatch it deletes that file's pending temp and sends `FileVerified{i, status=2}`; on storage failure it cleans up per policy and sends `FileVerified{i, status=3}`. Any non-1 status is fatal for the session: sender stops dispatching new parts; receiver sends `SessionComplete{result=FAILED, reason=...}` after cleaning up all pending files.
- **Partial delivery policy (v1.0):** files already verified and published before a later failure remain delivered (they were verified and user-visible); all pending/incomplete files are removed. The UI lists delivered files and marks the failed file. Cancel before completion removes all pending files; files published earlier in the same session remain because they are complete, verified user files, and the UI warns when cancelling after some files were already saved.
- Completion: after the sender receives `FileVerified{status=1}` for the final file, it sends `SessionComplete{result=OK}`. Receiver, once all files are published, replies `SessionComplete{result=OK, files_delivered, bytes_delivered}` and closes. Sender treats that reply as terminal success. If the connection closes after all `FileVerified` messages but before `SessionComplete` reply, sender may treat all files acknowledged as success only if it received `FileVerified` for every file; receiver's UI still shows delivered once published.

### 8.3 Pause, Resume, Cancel

- **Pause:** either side sends `ControlCommand{PAUSE}`. On receipt (or local pause), sender stops dispatching new parts, keeps processing `PartAck`s for already-sent parts, and once all in-flight parts are acknowledged (sent but unacked count reaches 0) sends `ControlCommand{PAUSED}`. Both sides enter `Paused` when they receive `PAUSED` (the initiating sender enters directly when it sends it). While `Paused`, DATA frames MUST NOT be sent; a DATA frame received while paused is a protocol error. Credits are full (8 per stream) at the paused point. Duplicate pause commands are idempotent.
- **Resume:** either side sends `ControlCommand{RESUME}`. Sender resumes dispatching in ascending global part order (skipping already verified parts); receiver returns to normal DATA acceptance. Both sides go to `Transferring` upon sending/receiving `RESUME` (sender sends only after state allows). No new tickets or resume token are needed for a user pause.
- **Cancel:** either side sends `ControlCommand{CANCEL}` only after local user confirmation. On receipt/send, both close data channels, clean pending temp/pending MediaStore items, send `SessionComplete{result=CANCELLED}` best-effort, and close. Already published completed files remain. Cancel is terminal.

### 8.4 Heartbeats and idle

- Each side sends `Ping` if it has not sent any control frame for 2 seconds. `Pong` echoes `nonce`. If no control frame of any kind is received for 8 seconds, or a socket error occurs, the control connection is considered lost → `Reconnecting` (§10).
- During manifest review (waiting for human Accept), heartbeats continue; there is no automatic accept and no session timeout while the user decides. If the user leaves the app/declines, send `ManifestDecision{accept=false}` (or `Cancel` if already accepted).
- Data channels are not required to send heartbeats; loss of a data channel is handled by reconnect/replacement as described in §10. If a data channel socket closes or errors, sender frees its in-flight credits for that stream and treats parts that were sent on it but not acked as unsent (they will be retransmitted on a replacement channel).

---

## 9. Session State Machine

```mermaid
stateDiagram-v2
    [*] --> Pairing
    Pairing --> Authenticated: confirm + identity signatures verified
    Pairing --> Closed: fail / timeout / cancel
    Authenticated --> ManifestReview: sender sends full manifest
    ManifestReview --> Declined: receiver declines
    ManifestReview --> Preparing: receiver accepts; tickets + resume grant issued
    Preparing --> Transferring: first data channel authorized
    Transferring --> Paused: PAUSED
    Paused --> Transferring: RESUME
    Transferring --> Reconnecting: control lost
    Paused --> Reconnecting: control lost (user pause state preserved)
    Preparing --> Reconnecting: control lost
    Reconnecting --> Transferring: resume success (or Paused if it was paused)
    Reconnecting --> Failed: grace expired / resume rejected / cancel
    Transferring --> Completing: all parts dispatched and FileComplete sent
    Completing --> Completed: all FileVerified OK + SessionComplete OK
    Completing --> Failed: integrity/storage failure / timeout
    Transferring --> Failed: integrity/protocol/storage error
    Paused --> Cancelled: CANCEL
    Transferring --> Cancelled: CANCEL
    Declined --> [*]
    Completed --> [*]
    Cancelled --> [*]
    Failed --> [*]
    Closed --> [*]
```

| State | Allowed inbound (besides Ping/Pong/Error/GoAway) | Allowed outbound |
|---|---|---|
| `Pairing` (unauth) | `PairHello` (host), `PairChallenge` (connector), `PairConfirm` (QR/CODE only), `IdentityAuth`, `PairFailed` | Same, per flow order (TRUSTED omits `PairConfirm`) |
| `Authenticated` | — (waiting for manifest) | Sender: `ManifestBegin`/`ManifestChunk`; Receiver: none |
| `ManifestReview` | Receiver: manifest chunks; Sender: `ManifestDecision` | Sender: manifest chunks; Receiver: `ManifestDecision` |
| `Preparing` | Sender: `DataTicketBatch`, `ResumeGrant`; Receiver: none until channels open | Receiver: tickets/grant; Sender: starts data TLS connections |
| `Transferring` | Both: `PartAck`, `FileComplete`, `FileVerified`, `ControlCommand`, `DataTicketBatch` (replenish), `ResumeGrant` (initial/rotated per §10) | Both per role; Sender sends DATA; Receiver acks/verifies |
| `Paused` | Same as Transferring except no DATA; `ControlCommand` | `RESUME`, `CANCEL`, heartbeats; no DATA |
| `Reconnecting` | Only `ResumeAuth` on new control connection; no session messages on old sockets | `ResumeAuth` (sender); after `ResumeAck`: grants/tickets/state (receiver), sender opens data channels |
| `Completing` | `FileVerified`, `FileComplete`, `SessionComplete` | Receiver `FileVerified`/`SessionComplete`; Sender waits |
| Terminal | `Ping`/`Pong`/`GoAway` until close | close after terminal messages |

Any message not allowed in the current state is a protocol error. `SessionComplete` may also be sent from `Declined`, `Cancelled`, or `Failed` as a terminal summary where the connection is still usable.

### 9.1 Transfer sub-state tracking

- **Sender** tracks for each file: `queued`, `sending` (parts dispatched/acked), `file_complete_sent`, `verified`, `failed`; tracks per part attempts (0–3) and per-stream credits; tracks `pause_requested`/`paused`; tracks current epoch and resume token/cert pin/endpoint for reconnect.
- **Receiver** tracks per file: `collecting` (with verified part ranges), `root_verified`, `publishing`, `published`, `failed`; keeps each file's pending handle open until publish/remove. `TransferState` is derived from this table.
- Progress updates to UI are derived snapshots, not protocol messages.

---

## 10. In-Session Reconnect and Resume

### 10.1 Triggers and grace window

- A control connection loss (socket error/EOF, or 8 s without any received control frame) transitions both sides to `Reconnecting`. All data channels are closed/aborted; the receiver keeps pending temp files and verified-part state for the in-progress session in memory. The receiver also keeps the data listener and its ephemeral cert alive while reconnecting.
- The **first** transition to `Reconnecting` starts an absolute grace deadline on the receiver: `grace_deadline = disconnect_mono + 600_000 ms`. The deadline is never extended: a later drop after a successful resume must occur before the same absolute deadline, and once it has passed no further resume is accepted. Retries within the 10-minute budget are allowed; the budget is absolute from the first drop. If the drop happened before the receiver noticed it (one-way failure), the receiver sets `grace_deadline = now + 600_000 ms` when a valid resume arrives, capped by the same session lifetime rule (§10.3).
- If the receiver has not yet detected the drop (e.g., a one-way radio failure where only the sender notices), it may still believe it is in `Transferring`/`Paused`/`Preparing`. A valid `ResumeAuth` on a new control connection is allowed from these non-terminal states; the receiver immediately closes the old control connection and all data channels and treats the resume as authoritative (old epoch retired). Invalid resume auth gets `GoAway{RESUME_FAILED}` (or silent close under rate limiting) and never disturbs the live session.

### 10.2 Resume grant and token rotation

- Whenever a session is active at epoch `e` (after Accept and before terminal), the receiver maintains exactly one unused `ResumeGrant` for the next epoch `e+1`: `token_id` (16 random bytes), `secret` (32 random bytes), `next_epoch=e+1`. The initial grant is sent with the post-Accept messages at epoch 0. It is stored only in memory, overwritten by a new grant after each successful resume, and zeroized on session end/timeout.
- The receiver never reuses or reissues an old token. A token is single-use. In v1.0 the initial grant is sent once with the post-Accept messages (`ResumeAck`/grant/tickets order per §10.3); if the control connection drops before the sender receives it, the sender has no usable token and the session fails closed after grace expiry. After a successful resume, the fresh grant is included in the new epoch's post-resume messages before any data continues.
- `ResumeGrant` is sent reliably over the authenticated control connection after Accept and after each successful resume (`ResumeAck`, new grant, new `DataTicketBatch`, `TransferState`, in that order). Sender stores the latest unused grant; it never exposes it to the UI.

### 10.3 Resume handshake

The sender reconnects to the receiver's data/listener endpoint from the latest `DataTicketBatch` (addresses, port, cert SPKI pin), using ALPN **`liora-ctrl/1`** for the resume control connection.

1. TLS 1.3 handshake; sender verifies server cert SPKI == pinned `data_cert_spki_sha256`. Sender computes `exporter_r` with label `EXPORTER-liora-bind-v1`, context `"liora/1-resume" || session_id`.
2. Sender sends Envelope `epoch = target_epoch` (`= current_epoch + 1`), `seq = 0`, body `ResumeAuth{session_id, token_id, target_epoch, mac}` with
   `mac = HMAC-SHA-256(grant.secret, "liora/1 resume auth" || exporter_r || session_id || token_id || u32be(target_epoch))`.
3. Receiver, on ALPN `liora-ctrl/1` data listener, reads the first envelope. It must be `ResumeAuth` with epoch `target_epoch`. It verifies:
   - session exists and is not terminal;
   - `target_epoch == current_epoch + 1` and matches the stored unused grant's `next_epoch`;
   - `token_id` equals the stored unused grant's `token_id`;
   - `now_mono < grace_deadline` (where `grace_deadline` is set on first disconnect; if no disconnect was recorded yet, the receiver sets it to `now + 600_000` when this valid resume arrives — this covers the receiver-not-yet-detected case);
   - MAC matches in constant time.
   On any failure it sends `GoAway{RESUME_FAILED}` (or closes under rate limiting) and leaves the live session untouched unless the grace deadline has already expired, in which case it aborts the session.
4. On success, receiver atomically consumes/zeroizes the grant, increments `epoch = target_epoch`, resets peer sequence expectation (sender seq starts 0 on the new connection), closes old control/data sockets, revokes all old-epoch tickets and in-flight credits, and replies on the new control connection (`epoch=target_epoch`, `seq=0` from receiver): `ResumeAck{session_id, token_id, new_epoch=target_epoch, mac}` with
   `mac = HMAC-SHA-256(grant.secret, "liora/1 resume ack" || exporter_r || session_id || token_id || u32be(new_epoch))`.
5. Receiver then sends, in order, with consecutive sequence numbers on the new epoch:
   - `ResumeGrant` (fresh token for epoch+1, same absolute grace deadline; the old grant is gone),
   - `DataTicketBatch` (epoch = new epoch, fresh 8 tickets, same data endpoint, same data cert pin),
   - `TransferState` describing verified/published files and verified parts.
6. Sender verifies `ResumeAck` MAC before honoring any subsequent message. If a second disconnect happens before all of these arrive, the sender has no usable new grant and the session fails closed. (Trade-off: one resume per graceful message set; any subsequent drop requires a new session if the grant wasn't received. The 10-minute window is for retries within the transport; in practice a lost connection after resume ACK but before the new grant is rare and fail-closed.)
7. Sender resets its epoch to `new_epoch`, clears in-flight state, computes which parts remain missing from `TransferState`, and opens new data channels using the new tickets (stream IDs 0–7), resuming dispatch of only the missing parts. Receiver accepts new data channels for the new epoch only.
8. If grace expires before a valid resume completes, receiver cleans up all pending/incomplete output for the session, closes the data listener, and transitions to `Failed{GRACE_EXPIRED}`. Sender transitions to `Failed` after its resume attempts time out/are rejected. Both UIs show “Transfer stopped — partial files were removed”.

**Resume security properties:** pinning the receiver's data cert ties the reconnect to the same session endpoint; exporter binding ties each `ResumeAuth` to the specific TLS connection (a relay gets a different exporter); single-use token with epoch binding prevents replay; absolute grace deadline prevents indefinite extension; closing old sockets and revoking old tickets prevents two live control connections for one session.

### 10.4 Resume edge cases

- **Pause state during drop:** if the session was user-`Paused` when the control dropped, after a successful resume both sides restore `Paused` (sender must not send DATA until `RESUME`). The UI shows “Paused — connection restored”.
- **After resume, user resume:** sender sends/waits for `RESUME` as usual; `DATA` only after resumed.
- **Resume not supported by peer:** v1 requires `CAP_RESUME`; if capabilities lack it, both treat control loss as terminal failure (no reconnect). Manifest review/preparing states can resume only if tickets were issued; if the drop occurs before the sender received `DataTicketBatch`/grant, no resume is possible and the session fails; the receiver cleans up when grace expires or immediately on explicit cancel.
- **App process death/restart:** all in-memory grants/tickets are gone; resume fails; pending temp artifacts are cleaned by the orphan sweeper per `08_STORAGE_AND_SORTING.md`. Cross-restart resume is not part of v1.0.
- **Replay of old resume messages:** old tokens are zeroized/consumed; old epoch rejected; old TLS exporter differs; no effect.
- **Concurrent resume attempts:** only one token exists; receiver atomically consumes it; losers get `RESUME_FAILED` and do not disturb the winning connection. If two valid attempts race (same token from duplicated sender state — not expected), first consumes, second fails.

---

## 11. Error and Close Semantics

### 11.1 Pre-auth and transport close codes (`GoAway`)

| Code | Name | Meaning / UI |
|---|---|---|
| 1000 | `NORMAL` | Graceful close |
| 1001 | `CANCELLED` | Local user cancelled |
| 1002 | `PROTOCOL_ERROR` | Malformed/unexpected message; generic error |
| 1003 | `VERSION_UNSUPPORTED` | Peer needs update |
| 1004 | `RESUME_FAILED` | Resume rejected; session stops, new pairing required |
| 1005 | `SESSION_ENDED` | Session already closed |
| 1006 | `TIMEOUT` | Idle/heartbeat/handshake timeout |
| 1007 | `INTERNAL` | Local failure; generic error |
| 1008 | `RATE_LIMITED` | Sent only post-auth; pre-auth rate limiting closes silently or uses `PAIR_UNAVAILABLE` |

Pre-auth `PairFailed{code=1}` (`PAIR_UNAVAILABLE`) is the only application-level failure the connector sees before authentication. `GoAway{VERSION_UNSUPPORTED}` may be sent before auth only if the envelope version is readable and unsupported.

### 11.2 Post-auth error codes (`Error.code` and `SessionComplete.reason`)

| Code | Name | Typical cause |
|---|---|---|
| 2000 | `INVALID_MANIFEST` | Counts/sizes/paths/entries violate limits |
| 2001 | `MANIFEST_TOO_LARGE` | Aggregate >4 MiB or >10,000 entries |
| 2002 | `PREFLIGHT_FAILED` | Receiver destination check failed after accept (rare) |
| 2003 | `PART_OUT_OF_RANGE` | DATA header references invalid file/part |
| 2004 | `TICKET_INVALID` | DataAuth failed |
| 2005 | `INTEGRITY_FAILED` | Part hash mismatch after 3 attempts, or root mismatch |
| 2006 | `STORAGE_FAILED` | Publish/write failed (disk full, permission) |
| 2007 | `FILE_CHANGED` | Sender source changed during transfer |
| 2008 | `RESUME_EXPIRED` | Grace window elapsed |
| 2009 | `PROTOCOL_STATE` | Message not allowed in current state |
| 2010 | `UNSUPPORTED_CAPABILITY` | Required version/capability missing |
| 2011 | `CANCELLED` | User cancelled |
| 2012 | `DECLINED` | Receiver declined |
| 2013 | `GRACE_EXPIRED` | Resume window ended |
| 2014 | `INTERNAL` | Unexpected local error |
| 2015 | `DANGEROUS_CONTENT_DETECTED` | Receiver detected dangerous content not disclosed in the accepted manifest; blocked before publish, session failed, pending files removed |

`Error.detail` is short, generic, English/internal only, contains no file names, paths, secrets, or peer data, and is not displayed verbatim to users; UI maps codes to localized copy (`03_UX_UI_SPECIFICATION.md` §9 displays representative copy).

### 11.3 Close procedure

- Normal: send terminal message if state allows, half-close/close socket, zeroize session secrets, clear per-session buffers. `SessionComplete{OK}` from receiver is the last session message before close.
- Cancel/fail: best-effort terminal message; close data sockets first, then control; clean pending files per state; zeroize; UI shows result.
- Protocol violation: send `GoAway{PROTOCOL_ERROR}` only if it is safe and the socket is still usable; then close immediately. Do not send details that help an attacker map internal state.

---

## 12. Validation and Fuzz Targets

The following are security-critical parser entry points and MUST have dedicated fuzz targets and property tests:

1. QR URI parser (bounds, base64url, IP literal parsing, subnet guard).
2. Envelope protobuf decoding with length/depth/oneof required-field checks, oneof body allowed by state.
3. Manifest chunk accumulation and validator (counts, overflowed sums, path bytes, UTF-8, ranges).
4. `DataAuth`/`DataAuthOk`/data frame header parsing (length consistency, integer overflow in `part_index * PART_SIZE`, payload bounds).
5. SPAKE2 message length/curve-point validation (delegated to library plus wrapper checks).
6. `ResumeAuth`/`ResumeAck`/`TransferState` range list validation (sorted, non-overlapping, within part bounds, encoded size cap).
7. mDNS/UDP discovery packet parser and LAN Radar label sanitizer.
8. Storage filename sanitizer and path builder (separate corpus in `08_STORAGE_AND_SORTING.md`).

Invariants: no panic on any input; no allocation based on unvalidated length; arithmetic checked (no overflow); zero-length/oversized fields handled; repeated fields bounded before accumulation; unknown proto fields skipped safely.

---

## 13. Manual Test Vectors (to be generated in Phase 1)

The implementation MUST include deterministic test vectors committed to the repository:

| Vector | Contents | Expected |
|---|---|---|
| TV-01 | Fixed QR secret, nonces, exporter, identities, capabilities | Exact `T`, client/server HMACs |
| TV-02 | Fixed SPAKE2 code/offer/nonces (using library test-vector-compatible deterministic scalars) | Exact PAKE messages, `K`, confirmations |
| TV-03 | Fixed `T`, exporter | Exact `session_id`, 4-byte phrase bytes, phrase string |
| TV-04 | Fixed Ed25519 + ML-DSA-65 keys, `T` | Exact signatures/verification result |
| TV-05 | Fixed session/ticket secrets, exporter, stream IDs | Exact data-auth MACs |
| TV-06 | Fixed resume token, exporter, epoch | Exact ResumeAuth/ResumeAck MACs |
| TV-07 | Valid and boundary manifests | Accepted/rejected with specific error codes |
| TV-08 | Hostile filenames corpus | Exact sanitized/blocked outputs |
| TV-09 | DATA frame headers (valid/boundary/malformed) | Exact parse results/errors |
| TV-10 | Fixed trusted-mode nonces, exporter, certificate hash, pinned identity bundles, capabilities | Exact `T`, exact `IdentityAuth` signatures; mismatched bundle or cert hash rejected |

Test vectors are not secrets and may be committed; real runtime values always come from the CSPRNG.

---

*End of `06_PROTOCOL_SPECIFICATION.md`.*
