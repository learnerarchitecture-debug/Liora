# Liora — Automation and Feature Catalogue

| Field | Value |
|---|---|
| Document | `10_AUTOMATION_AND_FEATURES.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-20 |
| Related | `01_PRODUCT_REQUIREMENTS.md`, `03_UX_UI_SPECIFICATION.md`, `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md`, `08_STORAGE_AND_SORTING.md`, `09_DISCOVERY_AND_LAN_RADAR.md` |

---

## 1. Purpose and Principles

This document is the single feature catalogue and priority gate for Liora. It defines what ships in v1.0 (P0), what is strongly desired in v1.x (P1), and what is deferred (P2), with the behavioral and safety rules for each automation feature.

**Automation principles (non-negotiable):**

1. **Local rules only.** Every rule runs inside the app on the user's device from local settings/trust entries. There is no cloud rule engine, account, push service, remote configuration, or server-side scheduling.
2. **Consent is the default.** First contact always requires a live QR or code offer and an explicit receiver Accept. Automation may only remove repeated taps for devices the user already paired with and explicitly trusted.
3. **Danger is never automated.** No auto-accept rule, trusted status, notification action, CLI flag, or future automation may bypass the manifest review gate for a manifest with any disclosed dangerous flag, and none may bypass the receiver-side arrival content gate (`Error{2015 DANGEROUS_CONTENT_DETECTED}`).
4. **Off by default, explicit opt-in, instantly revocable.** Every P1/P2 automation is off until enabled per device, uses bounded scope, and has a visible off switch. Revoking trust cancels related automation and active sessions.
5. **Foreground / user-triggered unless explicitly stated.** No background discovery, no hidden listeners, no background scanning, no background daemon, and no auto-start of transfers at launch.
6. **No content or filename persistence.** Rules store categories, sizes, time windows, and trust references—not file names, paths of transferred files, or transfer history.
7. **Fail closed.** Missing permission, revoked SAF grant, low disk space, clock rollback, unavailable trusted peer, capability mismatch, or ambiguous state falls back to the normal manual flow or pauses safely; it never widens access.

---

## 2. Priority Model

| Priority | Meaning | Release gate |
|---|---|---|
| **P0** | Required for v1.0 on Android + Windows; Linux parity at M5 unless marked | Must pass acceptance before v1.0 |
| **P1** | Strongly desired for v1.x after v1.0 core hardening; design constrained now | May ship in v1.0 only after all P0 gates pass; otherwise v1.1/v1.2 |
| **P2** | Later / exploratory; requires its own ADR and privacy/security review | Not scheduled for v1.0 or v1.x commitments |

The priorities below mirror `01_PRODUCT_REQUIREMENTS.md` §5 and §7. If a conflict exists, doc 01 and doc 00 §2 are authoritative until this document is updated by ADR.

---

## 3. Feature Catalogue

### 3.1 Platform and core features

| Feature | Priority | Behavior summary | Primary spec |
|---|---|---|---|
| Receiver-hosted QR + code offer (default) | P0 | Receiver opens 30 s single-use offer; sender scans QR or enters 8-character code | `03` Flow A, `06` §6.1–6.2 |
| Sender-hosted QR + code offer | P0 | Sender displays offer; receiver scans/enters code, then reviews manifest | `03` Flow C, `06` §6.1–6.2 |
| QR scanner / manual code entry | P0 | On-device camera, no frame storage; Crockford input normalization; manual code always available | `01` FR-PAIR-02/09, `03` §4.5 |
| Briefcase-style multi-file queue, folders | P0 | Multiple files/folders, parallel data streams, relative structure preserved, symlinks/special files skipped | `01` FR-SEND-01/05, `07`, `08` |
| Pause / Resume / Cancel | P0 | User-controlled with in-flight part draining; cancel clears pending and keeps published files | `03` §4.7, `06` §8.3 |
| In-session reconnect | P0 | 10-minute absolute grace from first disconnect; fresh single-use tickets and rotated resume grant | `06` §10 |
| 64-bit huge files | P0 | Validated single file >20 GB, 100 GB lab workload, folder >100 GB; no 4 GB cap | `07` §1, §7 |
| Auto-sort by verified content | P0 | Destination chosen after sniffing bytes; extension cross-check; default folders | `08` §3–4 |
| Default-folder direct commit | P0 | Temp/pending beside destination; atomic publish; no content in app-private storage | `08` §2, §7 |
| Dangerous-type warning + second confirmation | P0 | Extension ∪ sender hints at preflight; receiver sniff gate blocks undisclosed danger with error 2015 | `08` §4.1, §4.3, `06` §8.2 |
| Trusted devices list (save, verify phrase, forget) | P0 | Optional pinning after successful pairing; trust store integrity-tagged; forget closes matching session | `01` FR-PAIR-10, `05` §7.1, `08` §2 |
| Security Center | P0 | Session protection facts, permissions/firewall checks, in-memory activity (where P1 feed shipped), Disconnect & revoke all | `03` §4.11 |
| Capture shield on pairing screens | P0 | Android `FLAG_SECURE`; Windows `WDA_EXCLUDEFROMCAPTURE` best-effort; no clipboard copy of code | `05` §8, `03` §4.4 |
| App lock (optional, P1 per FR-SEC-11 note) | P1 feature flag; P0 security primitives | Biometric/PIN gate for app open and Accept when enabled; never weakens accept warnings | `03` §4.12, `05` §10 |
| LAN Radar (all-host listing) | P0 | User-triggered bounded scan with scope guard, safety notice, no data reads | `09` §3 |
| Localization-ready UI (English ships) | P0 | ICU MessageFormat, no hard-coded strings, locale formatting, RTL-safe layouts | `01` FR-UX-08 |
| Light/dark/system theme + reduced motion + accessibility | P0 | WCAG 2.2 AA, AccessKit/TalkBack, keyboard operation, reduced-motion crossfades | `01` FR-UX-01–06, `02`, `03` |
| CLI proof harness (`liora-cli`) | P0 | Headless core proof, protocol/test-vector harness, loopback and LAN send/receive | `00` Phase 1, `06` §13 |
| Optional user CLI on Windows/Linux | P1 | Same core, terminal send/receive/QR workflows; see §3.3.10 | `01` §7.3 |
| Linux v1.0 (AppImage/.deb/.rpm) | M5 | Same desktop Rust app and core; XDG storage, Secret Service/TPM, packaging | `00` Phase 7, `12` |

### 3.2 Already-built-in P0 automation

| Automation | Trigger | Behavior | Guardrails |
|---|---|---|---|
| Auto-sort into category folders | File arrives | Content sniff determines final category and destination; category-only differences relocate to sniffed destination | No overwrite; re-check space/permission at commit; danger gate applies |
| Auto-clean orphan temp/pending artifacts | App launch, manual “Clean incomplete transfers”, optional timer while app open | Delete Liora-owned pending/temp items older than threshold (default 24 h, range 1–168 h) | Pattern-restricted (`\.liora-part-*` / pending MediaStore owned by app); symlinks never followed; delivered files untouched |
| Auto-pause/reconnect within grace | Control/data link drop | Enter `Reconnecting`; keep verified parts; resume within absolute 10 min with fresh ticket and rotated grant | User pause preserved; grace never extended; cleanup on expiry |
| Auto-revoke offer | 30 s TTL, background, lock, screen capture/off where reported, cancel, new offer, visibility change | Zeroize secret/code; stop advertisement; reject late claims uniformly | TTL enforced by host monotonic timer |
| Auto-clear session history | Process exit / memory pressure | Transfer list and security activity exist only in memory | No filenames/paths persisted |
| Keep awake during active transfer | Transfer active | `PowerInhibitor` held only while data is flowing; released on pause/completion/failure | On by default; user can disable in Performance settings |
| Auto-remove pending on terminal failure | Integrity/storage/danger/cancel/grace expiry | Delete all pending files for the session; keep earlier published files | UI lists delivered files and failed file |

### 3.3 P1 automations and features

#### 3.3.1 Trusted-device reconnect (Flow D)

- **Protocol:** `mode = TRUSTED` (doc 06 §6.4), capabilities include `CAP_TRUSTED_RECONNECT`; receiver is the host and must be in the foreground with **Trusted receive** armed; sender is the connector and initiates from the Trusted tab/Home chip when the armed receiver is discovered.
- **Prerequisites:** both devices have each other's exact hybrid identity bundle stored from an earlier explicit “Trust this device” action, both run a build implementing the capability, and the receiver's trust entry matches too. Missing capability or entry yields generic `PairFailed{1}` and a fallback prompt to pair with a new code.
- **Consent:** after mutual key authentication, the session still uses the standard manifest review and explicit **Accept & save** unless an eligible auto-accept rule (§4) matches. Trusted reconnect by itself never auto-accepts.
- **Roles in v1:** sender-initiated only; receiver-initiated requests are out of scope. Receiver must be foreground and actively armed (≤5 minutes); no background trusted receive.
- **Revocation:** forgetting the device, resetting identity, or mismatched keys removes eligibility immediately and closes any active matching session with `GoAway{SESSION_ENDED}`.
- **Trusted-only mode:** when enabled, new pairing offers are paused/revoked and only stored trusted devices in `TRUSTED` mode may connect. Turning the mode on while an offer is open requires confirmation and revokes that offer. Turning it off restores normal QR/code pairing. If the trust store fails its integrity check, it is treated as empty and trusted-only mode blocks all connections until re-pairing (fail closed).

#### 3.3.2 Auto-accept rules for trusted devices

**Priority:** P1. **Default:** Off. Auto-accept is a convenience for recurring, low-risk transfers between already-trusted devices.

**Rule model** (stored per trusted device in the local trust/settings store, integrity-tagged; no filenames or content):

| Field | Values / limits | Default |
|---|---|---|
| `device_ref` | Reference to a trusted-device entry (matched by pinned identity bundle) | — |
| `enabled` | Boolean; per-rule and master switch | Off |
| `categories` | Non-empty subset of `images`, `videos`, `audio`, `documents`, `archives`, `other` | None |
| `max_total_bytes` | 1 MiB – 20 GB per manifest | 2 GB |
| `window` | `1h`, `8h`, `24h` from rule activation | Off until activated |
| `activated_at` / `expires_at` | Local wall-clock timestamps used only for rule lifetime | Expired rules are deleted/disabled |

**Eligibility evaluation** occurs after mutual TRUSTED authentication, manifest structural validation, and metadata-only preflight classification (receiver extension map ∪ sender `declared_category`/`declared_mime`/`declared_flags` hints):

1. Session was authenticated via `mode = TRUSTED` (never a fresh QR/CODE session, even with a trusted peer).
2. Peer matches the rule's trusted-device entry exactly; trust store integrity tag is valid; session is not a resumed or downgraded mode.
3. Rule and master switch are enabled; rule window is active; stored `expires_at` is in the future; if the system clock moved backwards past `activated_at`, the rule is treated as expired (fail closed).
4. Preflight dangerous check: **no** disclosed dangerous flag and **no** unknown declared flag bits and **no** unknown/disallowed categories. Any `flags & FLAG_DANGEROUS_MASK != 0`, unknown declared bits, or category `apps`/`installers`/dangerous document/image makes the manifest ineligible. The user always sees the normal review and danger confirmation.
5. All files' preflight categories are in `rule.categories`.
6. Total manifest size (sum of file sizes) ≤ `rule.max_total_bytes`, and manifest entry count ≤ 10,000 and structural limits pass.
7. Storage preflight succeeds: destination mapping, available free space margin (`max(512 MiB, 5%)`), Android SAF permission if configured, collision plan, and no blocking warnings.
8. Session has exactly one sender and one receiver, standard direction, and no concurrent session.

If all checks pass, the receiver automatically emits the same authenticated `ManifestDecision{accept=true}` it would send on manual Accept, then runs the normal ticket/grant/data path. If any check fails, the session falls back to the standard **Manifest review** sheet and the rule is not mentioned to the sender.

**Invariants after auto-accept:**

- The arrival-time sniff and dangerous-content gate still run on every byte. Because disclosed danger was zero, any dangerous bit discovered from sniffing triggers the full `FileVerified{status=4}` / `Error{2015}` / `SessionComplete{FAILED}` abort and deletes all pending files for the session.
- Auto-accepted files are never auto-opened, auto-executed, or auto-extracted; completion opens nothing automatically unless the separate auto-open-folder setting (§3.3.5) is enabled and the transfer contained no flagged files.
- A visible notification is posted (subject to OS notification permission): “Auto-accepted from [alias] — [N] files, [size]”, tapping opens the active/completed transfer. Session activity records the auto-accept event in memory.
- Turning off the master switch, forgetting the device, changing the rule, backgrounding/locking, or turning on Trusted-only mode does not create a retroactive accept; an in-progress rule evaluation uses the settings snapshot at manifest receipt. Any rule change cancels pending (not yet accepted) evaluations.
- Rules are never configured from a notification, never accept on behalf of a different trusted device, and never extend themselves.

#### 3.3.3 Wait-for-files / Trusted receive (P1)

This is the receiver-side armed window defined in doc 06 §6.4 and doc 09 §2.2.

- Receiver taps **Ready for trusted senders** (Trusted tab or Receive screen); UI shows a visible 5:00 countdown (`TRUSTED_RECEIVE_WINDOW_MS = 300_000`, doc 06 §1.2) and **Stop** button.
- While armed in foreground: advertise `role=receiving`, `offer=0`, `caps` including `CAP_TRUSTED_RECONNECT`; open a control listener for `mode=TRUSTED` only. No code, QR, or offer is created.
- Sender sees the armed trusted receiver in its Trusted tab/Home and can send files by selecting the device. If auto-accept rules are off, receiver gets the standard manifest review sheet on authentication.
- Auto-disarm on: session authentication (atomic), countdown expiry, Stop, app background/lock, screen off where reported, leaving the screen, network/interface change, opening a new pairing offer, or forgetting the device. No background operation.
- Idle sessions (authenticated but no manifest within 30 s, or no progress within heartbeat timeout) close with standard errors and pending cleanup.

#### 3.3.4 Network safety automation (P1)

- Auto-disable discoverability and revoke live offers on networks flagged by the OS as **metered**, **public/guest**, or when a VPN/overlay interface is the only active route. No location permission or SSID/BSSID scanning is used; only OS network capability flags and interface types.
- Show an inline explanation when a setting is auto-suppressed: “Discovery paused on this network. Tap to allow for this session.”
- Explicit user override lasts only for the current foreground session and never changes firewall/profile settings.
- When no eligible physical LAN interface exists, pairing/Radar/trusted receive show empty states rather than opening sockets on VPN/loopback.

#### 3.3.5 Auto-open destination folder after completion (P1)

- **Setting:** “Open destination folder when a transfer finishes” — Off by default; opt-in in Settings → Storage/Notifications.
- **Behavior:** on confirmed completion (`SessionComplete{OK}`), open only the destination folder in the OS file manager (Explorer/Files or default Linux file manager) using the actual published category folder(s). If multiple category roots exist, open the primary category folder; the completion screen lists all.
- **Limits:** never opens, launches, previews, or invokes the received files themselves. Suppressed for the session if any file in the manifest had a disclosed dangerous flag or the receiver's sniff set any dangerous flag (even if stored in Apps). Also suppressed on failure/partial delivery, when the app is backgrounded (no background launches), or under reduced-motion? (Not motion-related; keep independent.) The completion screen always retains **Open folder** for manual action.

#### 3.3.6 Launch at login (desktop, P1)

- Off by default. Enabling writes the normal per-user OS autostart entry (Windows Run key/Startup-approved entry; Linux XDG autostart `.desktop`); no service, driver, or elevated helper.
- At launch the app starts in the foreground/main window or minimized-to-tray according to the existing tray preference? Default: normal window on manual launch; autostart starts minimized/idle with no listeners, no discovery, no scan, no update check, and no auto-send/receive unless the user has explicitly armed Trusted receive and opened the app (armed mode never persists across restarts).
- Disabling removes the entry immediately; uninstall removes it.
- WAN-silent: launch performs zero network calls.

#### 3.3.7 Single-folder storage mode (P1)

Specified fully in `08_STORAGE_AND_SORTING.md` §3.3:

- User chooses one root `R` (desktop folder picker; Android SAF tree with persistable permission).
- Liora creates `R/Images`, `R/Videos`, `R/Audio`, `R/Documents`, `R/Archives`, `R/Apps`, `R/Other`; the relative subtree and collision/sanitizer rules apply exactly as in standard mode; no extra `Liora` level is added.
- Preflight validates SAF grant/space; revoked grant disables Accept with re-choose guidance. Uninstall/reset never deletes delivered files.
- “Ask where to save each time” and per-category overrides remain P1 and use the same sanitizer/atomic-commit rules under user-chosen roots; they are configured before Accept and never allow paths outside the chosen root.

#### 3.3.8 Hindi localization and language readiness (P1)

- English ships in v1.0; Hindi (`hi-IN`) is the first additional locale after v1.0, followed by locales approved by the product owner.
- All user-visible strings live in ICU MessageFormat resources from day one; no hard-coded visible text in Rust/Flutter/Kotlin widgets. Numbers, bytes, dates, plurals, and lists use locale-aware formatters.
- Hindi UI is bundled in the app package (no runtime language downloads, no WAN). Translation review includes plain-language security terms, error catalog, pairing/Radar disclaimers, and accessibility labels.
- RTL mirroring is tested with a pseudo-locale before any RTL language ships; pairing codes and IP addresses render LTR inside RTL layouts. Fonts: bundled Noto/Devanagari fallback (subject to app-size budget) with the same OFL notices.
- Language selection follows the system locale by default with an in-app override; app data is text-only and stays locale-neutral.

#### 3.3.9 In-app offline help and FAQ (P1)

- Bundled illustrated “How Liora works” pages and a searchable FAQ covering pairing, 30-second codes, where files go, privacy boundaries, Radar safety, and troubleshooting.
- The essential error-recovery copy and legal/security summaries described in doc 03 and doc 14 ship as P0; expanded FAQ articles and help search ship as P1 polish. No remote help content or links are fetched at runtime.

#### 3.3.10 Optional user CLI (Windows/Linux, P1)

`liora-cli` starts as the P0 proof harness in Phase 1 and can later be exposed as an optional user CLI with the same core and security rules.

| Command (target UX) | Purpose | Safety requirements |
|---|---|---|
| `liora send <paths…> --code` / `--qr` | Queue files and connect via code entry or terminal QR display | Code entered/prompted without shell echo or stored in shell history; paths read-only; no hidden secrets in argv; same core manifest/transfer pipeline |
| `liora receive` | Open a 30 s QR/code offer in the terminal | ASCII/Unicode QR rendered locally; 30 s monotonic expiry; no clipboard copy; Ctrl-C cancels and zeroizes |
| `liora scan` | LAN Radar text list on the selected interface | Same scope guard, limits, safety notice, and no-payload rules as GUI; no data reads |
| `liora doctor` | Offline diagnostics (interfaces, permissions, firewall hints, protocol version) | Redacted output; no interfaces/content details persisted |

- No background daemon, no `--auto-accept` that bypasses danger exclusions, no insecure plaintext mode, no custom/legacy protocol downgrade, no `--no-verify`, and no update command.
- CLI shares the same config/trust store? Default to separate CLI profile or same per-user store with explicit `--profile`; trust and settings must not be silently duplicated. Decide in implementation ADR; v1 P1 CLI must stay local and never run commands from received files.
- Exit codes are documented and stable for scripting; human output avoids secrets.

### 3.4 P2 and later features

| Feature | Priority | Scope and guardrails |
|---|---|---|
| Resume across app restarts | P2 | Requires persisted pending metadata (filenames/paths conflict with content-free persistence) → needs explicit privacy ADR, encrypted local state, user opt-in; not before v1.1 |
| Folder Drop Zone (desktop) | P2 | User selects an explicit source folder and one trusted destination device; new regular files dropped there are offered/queued only while the app is running and the trusted receiver is armed/available; no hidden/system/temp/symlink files; no source deletion/move; per-file/total size caps; local allowlist only; off by default; never sends to an untrusted or non-armed peer; all normal manifest acceptance rules apply |
| Scheduled/queued sends and auto-retry | P2 | Only while both devices are running and discoverable/trusted; no cloud scheduler, no wake-on-LAN, no background daemon. Persisting schedules/file paths would require a privacy review because names/paths are otherwise never stored; initial version remains in-memory for the foreground session only |
| New security features | P2 | Hardware attestation-based peer identity, key transparency lookalike/verification enhancements, QUIC transport evaluation behind capability flag; each needs an ADR and external review |
| Additional platforms / packaging | P2 | iOS/macOS (portable core + new UI), Linux Flatpak, Windows ARM64 packaging after x64; not required for v1.0 |
| Text/link snippet sharing | P2 | Sends through the same manifest as a generated text file? Only with explicit destination folder; never auto-open or render HTML; still needs threat review |
| Enterprise policy templates | P2 | Offline exported/imported policy files for trusted-only mode, auto-accept disable, visibility lock; no MDM/server component in v1.x |

### 3.5 Explicit non-goals (all releases unless re-decided)

- No accounts, cloud relay, internet transfer, remote wake, or WAN fallback.
- No background discovery/scanning, no hidden always-on listener, no daemon/service.
- No auto-accept, auto-open, auto-install, or auto-extraction of dangerous files; no execution of received files by Liora.
- No telemetry, analytics, ads, crash-reporting SDK, remote config, update checker, or in-app network fetch.
- No LAN Radar port scanning, banner grabbing, vulnerability checks, credential attempts, packet capture, or data reads.
- No protocol downgrade, plaintext mode, custom cryptography, or auto-update channel outside the project's public GitHub repository.

---

## 4. Auto-Accept Rule Engine Design

### 4.1 Where it sits

```text
TRUSTED handshake complete
        │
        ▼
Manifest validation (limits, paths, counts)  ──fail──► INVALID_MANIFEST / close
        │
        ▼
Metadata-only preflight (extension ∪ declared hints)
        │
        ├─ any danger bit / unknown declared bits / Apps category
        │        └──────────────► NEVER auto-accept → normal review + danger confirmation
        ▼
Rule match? (enabled, active window, category subset, size cap, preflight storage OK)
        │ yes                                │ no / any doubt
        ▼                                    ▼
Emit ManifestDecision{accept=true}       Normal Manifest review sheet
(normal tickets/grants/transfer)
        │
        ▼
Arrival sniff + dangerous-content gate on every file (never bypassed)
```

The rule engine is a pure evaluator over a `PreflightSummary`, a `TrustSnapshot`, and `Autostart/StorageStatus`. It performs no I/O and cannot emit protocol messages itself; `liora-core` applies the decision through the same accept path as a user tap. Unit tests cover every eligibility condition independently and in combination.

### 4.2 Storage and privacy

- Auto-accept rules live in the local settings/trust store (integrity-tagged like trust entries; wrapped/integrity key via `KeyProtector`).
- Stored fields: device reference, enabled flags, category bitmask, size cap, window enum, timestamps. No filenames, file counts, transfer history, or paths of transferred files.
- UI shows a plain-language summary per rule (same copy as doc 03 §4.10): “Auto-accept: Photos up to 2 GB for 1 hour.” Master switch disables all rules instantly and is shown on the Trusted tab and Settings → Receiving.
- Rules are revoked when the device is forgotten or identity reset. Trust store integrity failure disables all rules and requires re-pairing.
- No rule is created implicitly from a completed transfer, notification action, or repeated manual acceptance; creation is always an explicit Settings/Trusted action with confirmation of the summary.

### 4.3 Clock and lifecycle handling

- Rule windows use wall-clock timestamps for persistence across app restarts, with monotonic time for the active session. If the clock moves forward, expired rules are disabled; if the clock moves backward before `activated_at` or yields inconsistent time, the rule is disabled and falls back to manual review.
- Rule evaluation uses a snapshot taken when the manifest is received; changing settings later affects only future manifests.
- Auto-accept cannot begin a data transfer while the app is backgrounded or the screen is locked unless the app is already the foreground receiver of a TRUSTED session started by the user's sender action; if Android background/FGS limits are hit, transfer pauses/fails gracefully under normal rules.

---

## 5. Priority Matrix and Release Gating

| Capability | P0 v1.0 | P1 v1.x | P2 later |
|---|---|---|---|
| QR/code offers (either host role), 30 s TTL | ● | | |
| In-session reconnect/resume (10 min) | ● | | |
| Auto-sort, orphan cleanup, capture shield, MOTW | ● | | |
| Trusted list (trust this device, forget) | ● | | |
| Trusted reconnect (`mode=TRUSTED`) + Trusted receive | | ● | |
| Trusted-only mode | | ● | |
| Auto-accept rules (trusted, non-dangerous only) | | ● | |
| Network safety auto-disable (metered/public/VPN) | | ● | |
| Launch at login (desktop) | | ● | |
| Auto-open destination folder (no danger) | | ● | |
| Single-folder mode, ask-each-time, per-category overrides | | ● | |
| Hindi + expanded offline help | | ● | |
| Optional user CLI | | ● | |
| Resume after app restart | | | ● |
| Folder Drop Zone, scheduled sends/auto-retry | | | ● |
| QUIC / new platforms / enterprise policy templates | | | ● |

**Gating rule:** no P1/P2 feature may reduce P0 security coverage, exceed app-size or memory budgets without an ADR, add WAN code paths, or ship without tests listed in `11_TEST_AND_SECURITY_VERIFICATION.md`. P1 features default to off unless noted (e.g., Hindi follows system locale; launch at login and auto-open are off by default).

---

## 6. Privacy, Security, and UX Review Checklist

Every automation/feature proposal must answer **yes** to all applicable checks before merge:

- [ ] Runs 100% locally; adds no HTTP/DNS/WAN dependency or third-party SDK.
- [ ] Does not require an account or cloud service; works with WAN blocked.
- [ ] Persists no file content, previews, filenames, transfer history, or host lists beyond the allowed settings/trust/rule fields.
- [ ] Is off by default or follows the explicitly approved default; can be disabled in one step and changes take effect immediately.
- [ ] Cannot bypass the manifest review/danger confirmation for manifests with dangerous or unknown flags; cannot bypass the arrival content gate.
- [ ] Never opens, executes, installs, or extracts received files; folder opening is the only OS action.
- [ ] Uses the same sanitizer/scope guard/rate limits as the base feature and adds negative tests.
- [ ] Fail-closed on permission denial, revoked grant, clock anomaly, corruption, low disk, capability mismatch, or missing trust.
- [ ] Works with reduced motion, screen readers, keyboard, 200% text, and both themes; copy follows doc 03 tone.
- [ ] Updates doc 01/03/10/11 and test plan in the same change; ADR added if a locked decision changes.

---

## 7. Traceability

| Source requirement / suggestion | Priority | Where detailed |
|---|---|---|
| FR-PAIR-11 trusted reconnect, trusted-only | P1 | §3.3.1, doc 06 §6.4 |
| Doc 01 §7.2 auto-accept rules | P1 | §3.3.2, §4 |
| Doc 01 §7.2 wait-for-files mode | P1 | §3.3.3, doc 06 §6.4 |
| Doc 01 §7.2 auto-disable discoverability | P1 | §3.3.4 |
| Doc 01 §7.2 launch at login | P1 | §3.3.6 |
| Doc 01 §7.2 auto-open destination folder | P1 | §3.3.5 |
| FR-STORE-04/07 single-folder, ask-each-time | P1 | §3.3.7, doc 08 §3.3–3.4 |
| Doc 01 §7.3 Hindi, CLI, in-app FAQ | P1 | §3.3.8–3.3.10 |
| Doc 01 §7.2 Folder Drop Zone, scheduled sends/auto-retry | P2 | §3.4 |
| NFR-REL-03 app-restart resume (P2) | P2 | §3.4 |
| Automation invariants / danger exclusions | P0 | §1, §3.3.2, doc 08 §4.3 |

---

*End of `10_AUTOMATION_AND_FEATURES.md`.*
