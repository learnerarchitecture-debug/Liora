# Liora — Discovery and LAN Radar Specification

| Field | Value |
|---|---|
| Document | `09_DISCOVERY_AND_LAN_RADAR.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-20 |
| Related | `01_PRODUCT_REQUIREMENTS.md`, `03_UX_UI_SPECIFICATION.md`, `04_SYSTEM_ARCHITECTURE.md`, `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md` |

---

## 1. Purpose and Principles

Liora uses two separate local-network mechanisms with different jobs and different risk profiles:

| Mechanism | Crate | Job | Trigger | Scope |
|---|---|---|---|---|
| **Liora discovery** | `liora-discovery` | Find peers that can pair or receive right now (open offer, available, armed trusted receive) | Offer open, active session, or user-armed trusted receive (P1) | Liora peers on enabled LAN interfaces only |
| **LAN Radar** | `liora-radar` | Show every reachable host on the selected local subnet, including devices that do not run Liora | Explicit user action on the Radar screen | Selected local subnet, bounded probes only |

Shared rules:

1. **LAN only.** No WAN DNS, HTTP, STUN/TURN, UPnP/NAT-PMP, cloud lookup, or public-internet egress of any kind. Discovery answers come from the local link.
2. **No secrets in discovery.** Discovery packets never contain pairing secrets, codes, session IDs, device serial numbers, hardware addresses, account data, file names, or user content. Protocol secrets stay inside `liora-core` and travel only in the QR/code UI or the authenticated TLS channel (doc 06).
3. **Discovery is a hint, never authentication.** A discovered peer, alias, role, capability, or address is untrusted routing data. Every connection is authenticated by QR secret, SPAKE2 code exchange, or pinned trusted-device keys (doc 05, doc 06).
4. **Look, don't touch (Radar).** Radar observes reachability with a fixed, bounded probe set. It never captures payload, requests banners or web pages, reads shares, attempts logins, tests credentials, or runs exploits.
5. **In-memory only.** Peer lists, discovery caches, scan results, and host metadata live only in process memory for the current foreground session. Nothing is written to settings, logs, or diagnostics as a list of hosts.
6. **Sockets exist only while needed.** mDNS, UDP fallback, and TCP listeners open only for the states in §2.2 and close when idle or backgrounded (FR-DISC-04).

---

## 2. Liora Discovery (`liora-discovery`)

### 2.1 Advertised identity and fields

Service type: **`_liora._tcp.local.`** on standard mDNS UDP port `5353`. SRV target is the device's current local hostname/label and SRV port is the active control listener (default TCP `43871`, ephemeral fallback allowed). A/AAAA records contain only addresses of the advertising LAN interface(s).

| TXT key | Example | Rules |
|---|---|---|
| `v` | `1` | Discovery schema version. Unknown major values are ignored by peers. |
| `proto` | `1` | Liora protocol major version (`liora/1`). |
| `id` | 24 lowercase hex chars | Rotating 96-bit discovery ID (12 random bytes from OS CSPRNG). Never derived from hardware, account, or installation ID. |
| `name` | `Quiet Falcon 42` | Current local alias, UTF-8, 1–32 grapheme characters after the same sanitization used for display; no control/bidi characters. Advisory only. |
| `role` | `available` \| `pairing` \| `sending` \| `receiving` | Current advertised state (§2.2). |
| `offer` | `0` \| `1` | `1` only while a pairing offer is open; `role=pairing` requires `offer=1`. |
| `caps` | `3` | Lowercase hex of the protocol capability bitmask (doc 06 §1.2: `CAP_RESUME = 0x0000_0001`, `CAP_TRUSTED_RECONNECT = 0x0000_0002`). Unknown bits are ignored. |

Rules:

- TXT record total size stays small (well under one 512-byte DNS message; target ≤256 bytes) and is encoded as normal mDNS key/value strings. No extra keys are defined in v1.0; peers ignore unknown keys.
- The rotating ID is regenerated with fresh CSPRNG bytes every **10 minutes**, on every visibility change, on app restart, and when advertising resumes after a pause. Regeneration during an open offer updates the TXT record in place; the open offer's ID, secret, and TTL are unaffected.
- Aliases are sanitized before advertising and again before display. Peers never render received TXT values as HTML, links, or markup (T-18, T-20).
- No IPv6 global addresses are advertised; AAAA records only for link-local or ULA addresses on the selected interface.

### 2.2 Visibility modes, roles, and socket lifecycle

| Mode / state | Trigger | Advertised role | `offer` | Listener / responder | Notes |
|---|---|---|---|---|---|
| **Hidden** (settings default; recommended) | User selects Hidden, or app leaves foreground/locks | None | — | Closed | Opening an explicit offer temporarily advertises `pairing`; after the offer ends the app returns to Hidden. |
| **Available** | Visibility = Available while app foreground and idle | `available` | `0` | mDNS/UDP responder only | Lets senders see a peer before an offer exists; no TCP pairing listener is opened until an offer exists. |
| **Pairing** | User explicitly creates an offer | `pairing` | `1` | Responder + TCP control listener | Starts in the same transaction that creates the offer. Ends immediately on claim, expiry, cancel, revoke, background, lock, visibility change, or a new offer. |
| **Transferring** | Session authenticated and active | `sending` or `receiving` (active role) | `0` | Responder + control/data listeners needed by the session | Offer flag is cleared and pairing listener no longer accepts new offers. |
| **Trusted receive armed** (P1) | Receiver explicitly arms Trusted receive | `receiving` | `0` | Responder + trusted control listener | Only while foreground and unexpired (`TRUSTED_RECEIVE_WINDOW_MS = 300_000`); `caps` includes `CAP_TRUSTED_RECONNECT`. Ends on auth, cancel, background, lock, leaving the screen, network/interface change, expiry, or new offer. |

- **One state at a time.** At most one advert entity and one pairing/trusted listener exist per device. Creating an offer while Trusted receive is armed disarms it; arming Trusted receive while an offer is open revokes the offer.
- **No background discovery.** Moving the app to the background or locking the screen stops responding, clears caches, closes mDNS/UDP sockets, and revokes any live offer (doc 05 §8, doc 06 §2). The P1 Trusted receive window is also foreground-only.
- **Goodbyes.** On leaving a discoverable state, the responder sends mDNS goodbye records (TTL 0) when the network stack permits, then closes sockets. Failure to send goodbye is harmless because records expire.
- **Discovery TTL.** mDNS records use TTL 120 s and are refreshed every 60 s while advertising. Peer-table entries expire when their TTL elapses or a goodbye arrives. Offer liveness is enforced only by the offer host's monotonic 30 s timer; `offer=1` is a routing hint and never extends or proves an offer.
- **Android NsdManager hints.** Platform discovery hints may be merged for diagnosis but the Rust responder/parser remains the protocol source of truth; no pairing decision depends on NsdManager data.

### 2.3 UDP fallback transport (port 43872)

Used when multicast filtering blocks mDNS or on networks where mDNS is unreliable. It is a small request/response protocol, not a general directory.

- **Port:** UDP `43872`. Requests are sent only to the subnet broadcast address of the selected interface (and limited broadcast where the OS permits). Replies are **unicast** to the requester's source address and port.
- **Fixed-size datagrams (no amplification):** request is a 512-byte datagram; response is at most 512 bytes. The response cannot be larger than the request (amplification factor ≤ 1×).
- **Request layout:** 4-byte magic `LQ1\0`, 1-byte type `0x01`, 1-byte version `0x01`, 8-byte random nonce, zero padding to 512 bytes. No other fields are accepted.
- **Response layout:** 4-byte magic `LQ1\0`, 1-byte type `0x02`, 1-byte version `0x01`, 8-byte echoed nonce, followed by the same fields as mDNS TXT (`role`, `offer`, `id`, `caps`, `name`) plus an endpoint list (interface address + port small endian) and zero padding to 512 bytes. Unknown TLVs are skipped with bounds checks.
- **Host behavior:** only respond while in a discoverable state on the receiving interface. Rate limit per source to 1 request/second with burst 4; drop malformed, non-broadcast-destination, wrong-port, or out-of-scope requests silently. Never reply to a packet whose source address is not on the receiving local subnet.
- **Client behavior:** sends at most one request per 2 seconds per interface while searching, stops on leaving the pairing/search screen, and validates every endpoint against the local-subnet guard before displaying or dialing. Unicast replies with a nonce that was not sent are ignored.
- **Excluded:** no subnet-wide scanning, no echo/amplification, no WAN forwarding, no fragmentation, no arbitrary queries. UDP fallback carries no secrets and cannot claim or confirm an offer; it only points to the TCP listener.

### 2.4 Peer model and selection

The in-memory peer model stores: rotating `id`, sanitized `name`, `role`, `offer`, `caps`, interface index, addresses, TCP port, protocol version, and `last_seen` monotonic timestamp.

- Entries with wrong discovery major or protocol major are shown only as a generic non-actionable incompatible entry in diagnostics, never offered as a pairing target.
- A peer is shown as **Liora ready** when its role/capabilities allow the current screen's action: `available` or `pairing` for sending, `pairing` for code entry, `receiving` with `CAP_TRUSTED_RECONNECT` for trusted senders, and so on.
- For code entry, the 8-character code is never in discovery. If more than one peer advertises `role=pairing, offer=1`, the UI requires the user to pick the device that displays the code (doc 03 §4.5).
- For QR pairing, the scanned endpoint and addresses are validated by the local-subnet guard; discovery is not required for the QR payload to work.
- Pairing failure semantics stay uniform through discovery: seeing a peer disappear does not reveal whether a code was wrong, expired, locked, or already claimed (doc 06 §6.3).

### 2.5 Platform integration

| Platform | Discovery behavior | Permissions / notes |
|---|---|---|
| **Android 10–16** | Rust mDNS/UDP responder + `NsdManager`/multicast lock hints | `NEARBY_WIFI_DEVICES` on API 33–36 requested in context; `CHANGE_WIFI_MULTICAST_STATE` normal permission |
| **Android 17+ (API 37)** | Same | `ACCESS_LOCAL_NETWORK` runtime permission before first discovery/offer/Radar; denial shows contextual empty state and keeps offline help/Settings usable |
| **Windows 10 22H2+/11** | Rust mDNS/UDP on selected Private-profile interface(s) | Inbound allowed by program-scoped Private-profile firewall rule; Public profile or blocked multicast shows diagnostics, never bypasses firewall |
| **Linux (M5)** | Rust mDNS/UDP via `NetworkProvider` interface list | No root daemon; firewall hints only; VPN/overlay interfaces excluded by default |

---

## 3. LAN Radar (`liora-radar`)

### 3.1 Purpose and safety posture

LAN Radar answers one question: **which devices are reachable on the selected local subnet right now?** It lists all discovered hosts, whether or not they run Liora or hold files, and never reads their data.

> **User-facing safety notice** (shown before the first scan, acknowledged locally, re-openable from the info icon): **“Look, don't touch.”** “Liora lists devices reachable on this network, whether or not they use Liora or store files. It never reads their data. Scan only networks you own or are allowed to check.”

Radar is a visibility feature, not a security-assessment, exploitation, or port-scanning tool. Product copy, code comments, and release notes avoid “scan for vulnerabilities”, “find open ports”, or similar framing. The allowed methods in §3.4 are exhaustive; anything not listed is out of scope.

### 3.2 Interface and subnet selection

1. On entering Radar, enumerate enabled interfaces via `NetworkProvider`. Include physical/bridged LAN interfaces (Wi-Fi, Ethernet) that have an IPv4 address and a private, link-local, or ULA scope.
2. **Exclude by default:** loopback, VPN/tunnel/overlay interfaces (`tun`, `tap`, `wg`, `ppp`, WireGuard, Tailscale-style adapters), cellular, point-to-point, and interfaces flagged metered-only or with no LAN subnet. A VPN-active banner is shown: “VPN detected — Radar scans the Wi-Fi/Ethernet network only.”
3. A user with multiple LAN interfaces chooses one from the network selector; that explicit selection is allowed to be a physical LAN interface even while a VPN is active. Radar never scans two interfaces at once.
4. The target set is the usable IPv4 host addresses in the selected interface's subnet (`network + 1` through `broadcast - 1`), minus this device's own address(es).

### 3.3 Scope guard and limits

The scope guard runs in `liora-radar` immediately before every probe and again when results are admitted. UI or discovery input cannot bypass it.

| Rule | Normative behavior |
|---|---|
| Allowed destinations | Inside the selected interface's IPv4 subnet and inside RFC 1918 (`10/8`, `172.16/12`, `192.168/16`), RFC 4193 ULA (`fc00::/7`), or link-local (`169.254/16`, `fe80::/10` on the interface zone). |
| Always forbidden | Loopback (`127/8`, `::1`), multicast (`224/4`, `ff00::/8`), unspecified (`0.0.0.0`, `::`), broadcast, public internet addresses, and any address outside the selected interface's subnet. |
| Host cap | Maximum **1,024** candidate IPv4 addresses per scan. |
| Large subnets | If the subnet has more than 254 usable hosts, a confirmation card states the address count and confirms that only the **/22 block containing this device** (at most 1,024 addresses) will be scanned. No silent full-subnet scan. |
| IPv6 | No active IPv6 sweep. IPv6 hosts appear only from the OS neighbor cache and passive mDNS/SSDP hints; link-local entries always carry the interface zone index. |
| Rate / concurrency | 32 concurrent host workers, at most 96 concurrent probe sockets, one pass per host, no retries within a scan. |
| Timeouts | ICMP echo 500 ms; TCP connect 250 ms. Target completion for a `/24` on desktop reference hardware: **≤ 5 s** (§3.4). |
| User trigger | Scan starts only after Radar is opened and the notice is acknowledged, or when the user taps **Scan again**. No scan on network change, app launch, or in the background. |
| Cancel / leave | Stopping or leaving Radar stops scheduling within 100 ms, closes probe sockets promptly, and discards results. |
| Memory | Results exist only in RAM for the Radar screen session; leaving Radar clears them. No history, export, database, or diagnostics host list. |

Scope validation is a pure function over `(interface, target_ip)` with unit tests covering private/public boundaries, IPv4-mapped IPv6, CIDR edge cases, and the `/22` cap. The engine never resolves hostnames to obtain targets and never accepts a target from a peer or manifest.

### 3.4 Allowed observation methods

| Method | What is sent | What is collected | Limits |
|---|---|---|---|
| **OS neighbor / ARP table** | Nothing (read-only OS cache) | IP, MAC where exposed, reachability hints, interface mapping | Passive; no cache poisoning or cache flush |
| **ICMP echo** | One standard echo request per host where OS permits unprivileged/ICMP sockets | Reply/no-reply only | 1 request, 500 ms timeout, no payload data beyond standard header; skipped gracefully if OS denies |
| **Bounded TCP connect** | TCP handshake (`SYN`) to a fixed liveness probe set on the host: `80`, `443`, `445`, `631` | Open/closed/timeout as liveness and coarse hint only | 1 connect per port per host, 250 ms, no write after connect, immediate close; never sends an HTTP request or any application bytes |
| **Passive mDNS/SSDP hints** | Nothing (observe local multicast announcements during the scan) | Sanitized service/device-type hints, hostname/name, model hints | No active SSDP `M-SEARCH`, no HTTP fetch of description URLs, no unicast follow-up |

Notes:

- **No packet capture or promiscuous mode.** Radar never opens raw packet capture, never inspects other hosts' traffic, and never performs ARP scanning beyond the OS neighbor table and the bounded ICMP/TCP probes above.
- **No service interrogation.** An open TCP port yields only a generic hint label (“Web interface”, “File sharing hints”, “Printer hints”). Radar does not read banners, TLS certificates, SMB shares, printer attributes, UPnP description XML, or directories.
- **Scheduling.** Host workers run in waves of 32. A host's ICMP echo and TCP connects run concurrently within the host's 500 ms budget, so a `/24` completes in roughly 8 waves × 500 ms plus local neighbor-table and passive-listener time, meeting the ≤5 s desktop target. Larger confirmed scans scale proportionally and show progress. If the OS rate-limits or denies ICMP, TCP probes and neighbor hints still provide liveness; if all methods are denied, the UI shows the actionable diagnostics instead of guessing.
- **Stopping.** Cancellation uses a shared cancellation token checked before every probe and while waiting; sockets are closed/dropped on cancel so pending connects abort.

### 3.5 Host normalization and classification

Each discovered host is normalized into one in-memory `RadarHost` record:

| Field | Source | Rules |
|---|---|---|
| `ip` | Neighbor table, probe replies, passive hints | Canonical textual IPv4 or IPv6 link-local/ULA address. |
| `mac` | OS neighbor/ARP table | Optional; never required. Never sent to discovery or persisted. |
| `vendor` | Bundled offline OUI database lookup on MAC prefix | Locally administered/randomized MACs show “Unknown / randomized”; unknown prefixes show “Unknown vendor”. Never an online lookup. |
| `name` | OS/mDNS/SSDP hint, sanitized | Empty → UI shows “Unknown device”. **Never** taken from reverse DNS or an HTTP request. |
| `type` | Rules below | `this_device`, `gateway`, `phone`, `laptop_desktop`, `printer`, `router`, `media_tv`, `unknown`. |
| `badges` | Computed locally | `This device`, `Gateway`, `Liora ready`, `Other device` (mutually exclusive for Liora status). |
| `hints` | Probe results + passive hints | At most a small fixed vocabulary such as “Web interface”, “File sharing hints”, “Printer hints”; never raw banners or arbitrary text. |
| `liora` | Parsed Liora discovery records for that IP | Role, sanitized alias, offer flag, capabilities; “Liora ready” requires a valid Liora discovery record. |

Classification rules, in order:

1. **This device:** the host matches any address assigned to this device on the selected interface; always shown at the center of the radial view and at the top of the list.
2. **Gateway:** matches the OS default gateway for the selected interface; badge “Gateway”, diamond marker.
3. **Liora ready:** a valid Liora mDNS/UDP record or Liora-mDNS passive hint maps to that IP. The badge shows “Liora ready”; capability text is limited to safe guidance such as “Can receive — ask them to show a code.”
4. **Inferred type:** from sanitized mDNS service types/names (e.g., `_ipp`, `_pdl-datastream` → printer; `_googlecast`, `_airplay` → media/TV), sanitized SSDP announcement type strings, sanitized OS hostname patterns, and vendor category. Type inference is best-effort and labeled as inferred.
5. **Other device:** any reachable host that is not this device or Liora ready.

**Sanitization of all Radar-originated display strings** (names, service hints, vendor fallback):

- Decode as UTF-8 with replacement; strip C0/C1 control characters, zero-width and bidi formatting characters, and line/paragraph separators.
- Collapse whitespace, trim, clamp to 64 Unicode scalar values and 192 UTF-8 bytes (append an ellipsis only when truncated).
- Never interpret `http(s)://`, angle brackets, Markdown, or HTML; display as plain text only. No linkification, no WebView, no remote images/icons.
- Vendor names come only from the bundled OUI table; host-provided “server” strings are not displayed verbatim (they are mapped to the fixed hint vocabulary).
- The same sanitizer corpus and fuzz target cover mDNS TXT names, UDP fallback names, SSDP strings, and OS hostnames (doc 06 §12, T-20).

### 3.6 OUI database

- Bundled read-only data file derived from the public IEEE MA-L/MA-M/MA-S registries, stored with its license/attribution notice and a hash recorded in the SBOM.
- Lookup is a local longest-prefix match in memory (24/28/36-bit prefixes supported). No network lookup and no download at runtime.
- Locally administered MACs (second-least-significant bit of the first octet set) bypass lookup and display “Unknown / randomized”.
- Updates ship with app releases; stale entries degrade to “Unknown vendor”, never an error.

### 3.7 Radar screen behavior and states

These states match doc 03 §4.9:

- **First use:** safety notice “Look, don't touch.” with **I understand**; acknowledgement is stored locally (not a secret). Dismissing without acknowledgement leaves Radar idle with the notice.
- **Scanning:** animated sweep (A6) only while scanning; progress `Scanning N of M…` (host count); **Stop** available; results stream in politely to the accessible list in batches.
- **Results:** radial canvas (decorative) plus accessible list as source of truth; rows expose name, IP, vendor, type, badge, hints; details sheet shows the same fields and never auto-connects.
- **Empty / limitations:** permission missing (Android 17+), VPN active, no LAN interface, client isolation suspected (“Only this device is visible…”), partial results (“Some devices didn't respond. That's normal for firewalls or sleeping devices.”), and IPv6-only limitation notice.
- **Leaving Radar:** stop scan, close sockets, clear hosts, stop sweep.

### 3.8 Liora-ready hosts

Radar never initiates pairing, never opens a TCP connection to Liora's protocol port as part of a scan, and never claims or touches an offer. For a Liora-ready host:

- If `offer=1, role=pairing`, the details sheet explains that the host has a code open: “Ask them to show you their code, then go to Send → Enter code.”
- If `role=available` or `offer=0`, the guidance is: “Ask them to tap Receive and share their code.”
- If `role=receiving` with `CAP_TRUSTED_RECONNECT` and this device trusts it, the details sheet notes that a trusted send is possible from the Trusted tab; Radar itself does not start it.

---

## 4. Security, Privacy, and Threat Mapping

| Threat (doc 05 §7) | How discovery and Radar address it | Verification |
|---|---|---|
| T-17 Platform offers relay traffic outside LAN / SSRF | No HTTP client; subnet guard on listen, dial, and every Radar probe; VPN/overlay excluded; no UPnP/STUN/TURN | Scope-guard unit tests + packet capture shows zero out-of-scope packets |
| T-18 Spoofed discovery: fake hosts, crafted TXT/SSDP | Discovery is only a hint; auth always required; fixed field lengths; sanitizer corpus + fuzz; no HTML/URL rendering | Fuzzed discovery packets; fake-host MITM attempts fail auth; sanitizer corpus |
| T-19 Radar abuse / offensive-tool perception | User-triggered, private subnet only, fixed small probe set, no credentials/banners/payload/exploit, safety notice, no export | Code/packet review; out-of-scope packet count zero; UI copy review |
| T-20 Malicious Radar labels / bidi/UI injection | Control/bidi/zero-width stripping, clamp, plain text only, fixed hint vocabulary | Hostile label corpus + fuzz target |
| T-14 Malformed discovery/Radar input DoS | Bounded datagram sizes, fixed 512-byte UDP fallback, bounded mDNS parser, caps on hosts and interfaces, no allocation from unvalidated lengths | Parser fuzz targets; oversized packet tests |
| T-26 Offer burning / socket DoS | Short TTL, bounded handshakes, rate limits; discovery listener closes when idle | Load and lifecycle tests |

Additional privacy guarantees:

- Radar results are never written to disk, logs, diagnostics exports, clipboard, or screenshots shared by the app. Optional redacted diagnostics may record only event codes and counts (e.g., `RADAR_SCAN_COMPLETED`, interface class, host count rounded), never IPs, MACs, hostnames, or vendors.
- Android backup exclusion applies to all settings/trust data, so acknowledged Radar notices and interface preferences do not leave the device (doc 08 §2).
- Liora discovery never includes owner names, hardware IDs, or pairing secrets; rotating ID limits long-term tracking on the LAN.

---

## 5. Requirements Traceability

| Requirement | Where implemented / specified |
|---|---|
| FR-DISC-01 mDNS `_liora._tcp.local.` + UDP fallback, no WAN discovery | §2.1, §2.3 |
| FR-DISC-02 Beacons contain only version, rotating ID, alias, role, visibility, caps; no secrets/hardware IDs | §2.1, §2.3 |
| FR-DISC-03 Visibility modes Hidden/Available/Pairing/Transferring | §2.2 |
| FR-DISC-04 Listener only while needed; closes/clears when idle or hidden | §2.2, §2.5 |
| FR-RADAR-01 All reachable hosts incl. non-Liora and no-files devices | §3.1, §3.4, §3.5 |
| FR-RADAR-02 User-triggered only; no background/network-change scans; Cancel stops promptly | §3.3, §3.4, §3.7 |
| FR-RADAR-03 Scope guard private/ULA/link-local, no public/WAN/loopback, host cap + large-subnet confirmation | §3.2, §3.3 |
| FR-RADAR-04 Limited methods; no capture/promiscuous, banners, logins, exploits, data reads | §3.4 |
| FR-RADAR-05 Bounded concurrency (32), timeouts, `/24` ≤5 s target, progress | §3.3, §3.4 |
| FR-RADAR-06 IP, MAC, vendor from offline OUI, sanitized name, inferred type, badges | §3.5, §3.6 |
| FR-RADAR-07 In-memory only, no history | §1, §3.3 |
| FR-RADAR-08 Platform permissions and diagnostics | §2.5, §3.2, §3.7 |
| FR-RADAR-09 Safety notice | §3.1, §3.7 |
| FR-RADAR-10 VPN/overlay excluded by default; explicit physical LAN selection | §3.2 |

---

## 6. Verification Summary

Full test matrix and release gates are in `11_TEST_AND_SECURITY_VERIFICATION.md`. Minimum checks for this document:

- **Discovery lifecycle:** offer open → `pairing/offer=1` visible; claim/expiry/background/lock → goodbye, sockets closed, no listener; Available advertises `available/offer=0` with no pairing listener; Trusted receive armed advertises `receiving` only in foreground and stops at 300 s.
- **Packet audit:** mDNS/UDP fallback packets contain only §2.1 fields; no QR/code/secret/ID/serial/MAC; WAN egress zero with WAN blocked.
- **Discovery negative tests:** malformed/oversized TXT, duplicate fields, unknown major, fake Liora peer, UDP nonce mismatch, out-of-subnet reply, broadcast flood → ignored safely, no crash, no dial outside subnet.
- **Radar scope:** table-driven CIDR boundary tests; out-of-scope packet count = 0; large-subnet confirmation; 1,024 cap; IPv6 passive-only; VPN excluded unless explicit physical selection.
- **Radar behavior:** `/24` reference scan target ≤5 s; cancel promptness; no probes after leaving Radar; only ICMP + TCP `80/443/445/631` connect + neighbor table + passive mDNS/SSDP observed in packet capture; zero application bytes after TCP connect; no SSDP `M-SEARCH`; no HTTP/DNS.
- **Sanitizer/fuzz:** hostile labels (bidi, zero-width, control chars, 10 KB names, HTML/URLs, invalid UTF-8) never overflow or inject UI; fuzz targets for mDNS/UDP/SSDP/label renderer run in CI.
- **UX/accessibility:** notice gating, empty/permission/VPN/isolation states, keyboard list navigation, TalkBack/Narrator labels, radial canvas marked decorative.

---

*End of `09_DISCOVERY_AND_LAN_RADAR.md`.*
