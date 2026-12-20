# Liora — UX and UI Specification

| Field | Value |
|---|---|
| Document | `03_UX_UI_SPECIFICATION.md` |
| Status | Draft v1.0 |
| Date | 2026-12-19 |
| Related | `01_PRODUCT_REQUIREMENTS.md`, `02_BRAND_IDENTITY_AND_MOTION.md`, `06_PROTOCOL_SPECIFICATION.md` |
| Frontends | Android: Flutter 3.50+; Windows/Linux: native Rust `egui`/`eframe` 0.38+ |

---

## 1. Experience Principles

1. **Two taps to start.** From Home, “Send” or “Receive” is always one tap away; the pairing ritual is a single sheet with a QR, a code, and one countdown.
2. **One hero idea per screen.** Each view answers: *what is happening, who is it with, and what do I do next?*
3. **Consent is a moment, not a checkbox.** Receiving shows the manifest and waits for a deliberate Accept.
4. **Security is calm and visible.** A plain-language protection strip and verification phrase replace padlock clutter and fear-based warnings.
5. **Nothing hidden, nothing lost.** Every waiting/error/empty state explains itself and offers one clear recovery action.
6. **Native where it matters, unified where it counts.** Same brand, flow, and language on every platform; Android uses mobile patterns (bottom nav, sheets, share sheet), desktop uses desktop patterns (rail, drag-drop, shortcuts, tray, window controls).
7. **Motion clarifies, never delays.** Animations are interruptible, respect reduced motion, and never gate an action.

---

## 2. Information Architecture

### 2.1 Primary destinations (all platforms)

| Destination | Purpose |
|---|---|
| **Home** | Hero actions Send / Receive, active transfer card, current-session recent transfers, nearby trusted devices, protection status, quick link to Security Center |
| **Radar** | LAN Radar: all reachable hosts on the selected network + Liora-ready hosts, scan controls, safety notice, diagnostics |
| **Trusted** | Locally trusted devices, fingerprints/verification phrases, auto-accept rules (P1), forget/revoke, Trusted-only mode |
| **Settings** | Device alias, storage folders, visibility, appearance, accessibility, app lock, capture shield, diagnostics, About/legal |
| **Security Center** | Reachable from the shield/protection chip on Home and from Settings → Security. Summarizes session protection, trusted devices count, permissions/firewall health, session-only security activity, and the “Disconnect & revoke all” action. On desktop it also appears as a persistent item at the bottom of the rail. |

### 2.2 Task screens (not primary tabs)

| Screen | Entry | Exit |
|---|---|---|
| **Onboarding** | First launch | Home (or Send if launched from Android share sheet) |
| **Send queue** | Home → Send; desktop drag-drop; Android Share Sheet | Pairing / Transfer; Back returns to Home (draft queue kept only in memory) |
| **Pairing sheet** | Receive → Show QR & code; Send → Let receiver scan; code entry | Session verified / Expired / Cancelled |
| **QR scanner** | Send → Scan QR; Receive → Scan QR (for sender-hosted offers) | Decoded → Verify/Manifest; Cancel → back |
| **Code entry** | Send → Enter code; Receive → Enter code | Submitted → Verify/Manifest |
| **Verify & consent** | After channel authentication or from invite | Accept → Transfer; Decline → ended |
| **Manifest review** | After sender connects | Accept → Transfer; Decline → ended |
| **Active transfer** | After Accept | Complete / Cancelled / Failed / Paused |
| **Completion** | Transfer success | Open folder; Send more; Home |
| **Radar host details** | Tap host row/node | Dismiss |

### 2.3 Navigation chrome

| Platform | Primary navigation | Window / gestures |
|---|---|---|
| **Android** | Bottom navigation bar with 4 items: Home, Radar, Trusted, Settings. Hidden while a task screen (scanner, active transfer, pairing) is in focus. Edge-to-edge; Material 3 predictive back gestures respected; top app bar shows shield chip on Home. | Portrait and landscape phones; tablet/foldable: navigation rail at ≥ 840 dp width, Home uses two-column layout. Sheets expand to centered dialogs ≥ 600 dp width. |
| **Windows / Linux** | Left rail 232 px wide (collapsible to 72 px icon rail below 1,040 px window width) with Home, Radar, Trusted, Settings, and Security Center pinned above the protection status footer. Custom title bar 44 px high with brand mark, window controls on right, shield chip. | Minimum window 960×640; initial 1180×760; resizable freely; content max-width 1,280 px centered; multi-monitor and 100–200% DPI; single-instance (second launch focuses window). |

---

## 3. Core End-to-End Flows

### 3.1 Flow A — Receiver-hosted pairing (default, recommended)

1. **Receiver:** Home → **Receive** (primary secondary action). The Pairing Sheet opens immediately with role `receive`, a fresh offer, QR, 8-character code, and a 30.0 s countdown ring. Auto-discovery is announced: “Scan this on the sending device. Code works once and expires in 30 seconds.”
2. **Sender:** Home → **Send** → file picker / drag-drop / Share Sheet → Send queue lists files + total size → **Connect to receive** → **Scan QR** (or **Enter code**).
3. **QR scan (or code entry):**
   - QR: Sender’s scanner decodes offer, validates same-subnet address, opens TLS 1.3 hybrid connection, confirms QR secret via channel-bound HMAC, pins session cert. Host atomically claims the offer.
   - Code: Sender enters `XXXX-XXXX`; SPAKE2 exchange runs inside TLS, authenticated via channel binding.
4. **Host side pairing sheet transitions** to “Connected” card (QR/code disappear; offer is consumed and zeroized). Both sides show **Verify** block: peer alias, generated phrase (e.g., `amber-fox-42`), security line “Direct • Hybrid PQC • Code single-use”.
5. **Receiver** taps **Trust this device** only if desired. Sender sends manifest. Receiver sees **Manifest review** sheet (sender alias, file count, total size, category breakdown, dangerous-type warnings, destination summary). Receiver taps **Accept** (or **Decline**).
6. On Accept, sender receives tickets, opens data channels, and both enter **Active transfer**.
7. On completion: both show **Completion** with category chips and destination path(s). Receiver: **Open folder**; Sender: **Send more** / **Done**.
8. If the 30 s countdown hits zero before a valid claim: QR blurs and dims, code is replaced by dashes, ring closes, copy changes to “Code expired — codes last 30 seconds for your privacy.” Only **New code** is enabled. Any late claim is rejected by the host even if the other device still shows the old QR.

### 3.2 Flow B — Code entry without camera (Windows-friendly)

Same as Flow A steps 1–2; sender chooses **Enter code**, types the 8 characters into a segmented mono input (auto-uppercase, auto-dash, `I/L` normalized to `1`, `O` normalized to `0` per Crockford Base32; paste allowed only for the code field), taps **Connect**. Scanner is never requested. After 5 wrong attempts on the same offer, the host’s pairing sheet locks and shows “Too many tries — this code is locked. Generate a new code.” The remote sender is not told the reason and sees only the generic “Code didn't work or is no longer valid” state (`06_PROTOCOL_SPECIFICATION.md` §6.3).

### 3.3 Flow C — Sender-hosted offer (“Let receiver scan”)

1. **Sender:** Send queue → **Connect** → **Show QR & code for receiver**. Pairing Sheet opens with role `send` and 30 s countdown.
2. **Receiver:** Home → **Receive** → **Scan QR** (or **Enter code**), scans sender’s offer. The receiver sees **Manifest review** directly after channel authentication (with verification phrase), taps **Accept**, and transfer begins. If the sender-hosted offer expires, the sender taps **New code**.
3. This flow matters when the receiver’s camera is unavailable (e.g., desktop without webcam) but the sender can show a QR to a phone that will receive.

### 3.4 Flow D — Trusted-device reconnect (P1)

1. A device previously marked **Trust** appears in the **Trusted** list and as a quick-send chip on Home when discovered on the LAN.
2. Tapping a trusted device initiates mutual key-pinned TLS (no code). Receiver gets the standard manifest Accept prompt, unless a local auto-accept rule explicitly matches.
3. If keys don’t match or the peer was forgotten, the connection is refused and the user is offered “Pair with a new code instead”.

### 3.5 Flow E — Radar

1. Radar opens → safety notice shown once (persisted in settings as acknowledged, re-openable via info icon) → scan runs automatically for the current screen session only.
2. Radial view + list: This device at center; Liora hosts with Ion halo; Other devices slate; gateway marked with a diamond glyph; unknown vendor shown as “Unknown vendor”.
3. Tapping a host opens a details sheet with name (sanitized), IP, MAC, vendor, inferred type, service hints (e.g., “Printer hints”, “Web admin”), and badge. For a Liora host without an open offer the only guidance is “Ask them to tap Receive and share their code.” Radar never initiates pairing.
4. **Scan again** reruns; **Stop** cancels immediately; leaving Radar stops scanning and discards results.

### 3.6 Flow F — Network drop mid-transfer

1. Link drops → both devices show a non-blocking banner: “Connection interrupted — trying to reconnect (9:41 remaining)” while preserving progress and verified parts.
2. If the same peer/network returns within 10 minutes, data channels reconnect with a fresh single-use resume ticket and transfer resumes from missing parts (no new code).
3. After grace expiry or peer cancel: status becomes “Transfer stopped”, partial/pending output is cleaned up, and both sides offer **Try again** (which requires a new pairing offer) or **Close**.

---

## 4. Screen Specifications

Conventions: **M** = Android mobile, **D** = Windows/Linux desktop. Spacing uses the 4 px base scale. All interactive controls have visible default/hover/focus/pressed/disabled states; focus ring 2 px Iris with 2 px offset.

### 4.1 Onboarding (first launch)

**Goal:** establish trust and set up permissions without an account.

| Step | Content (M & D) | Actions |
|---|---|---|
| 1 — Promise | Brand Ignite intro (≤900 ms, plays once) + headline **“Send it. Nothing else leaves.”** + three plain lines: “Direct over your local network”, “Encrypted end to end, post-quantum ready”, “No account. No cloud. No tracking.” | **Continue**; small “Learn how pairing works” link → step 2 |
| 2 — Pairing ritual | Three illustrated cards with mini-animations: **Show** (QR/code, 30 s), **Scan** (or type code), **Accept** (see files before saving). Copy: “Codes work once and expire in 30 seconds.” | **Continue** / **Back** |
| 3 — Device alias & privacy | Editable alias prefilled from wordlist (e.g., “Quiet Falcon 42”); no telemetry or analytics toggle exists because no telemetry or analytics exists. Privacy summary card: “Liora keeps no file content and no history in the app. Received files go to your Pictures, Movies, Music, Documents or Downloads folders.” | **Finish setup** → contextual permission prompts |

**Contextual permissions (after step 3, not upfront)**
- Android: Notifications (for background transfer progress) → Camera (only when first scanning a QR, or “Set up later”) → Nearby devices/Local network (when first using discovery/pairing; Android 17+ `ACCESS_LOCAL_NETWORK` runtime dialog with rationale). Biometric prompt only if user enables App lock.
- Windows: firewall rule is installed silently-consented by installer; on first Receive, if firewall/status unhealthy, show an inline diagnostic card with “Repair firewall rule” (elevation prompt) or clear manual instructions. No camera permission until webcam scanning is chosen.
- Linux: no upfront prompts; diagnostics when first receiving if firewall blocks inbound connections.

### 4.2 Home

**M layout (top→bottom)**
1. Top bar: avatar/alias chip (opens alias edit) and shield chip **“Protected”** → Security Center.
2. Hero zone with ambient halo (Drift A7): mark spark, headline **“Yours alone. Nearby.”**, supporting line “Direct, encrypted transfer — no cloud in between.”
3. Two action cards: **Send** (primary; Beam gradient border/glow; “Choose files or folders”) and **Receive** (secondary; “Show a code to get started”).
4. **Active transfer** card (only when a session exists): peer alias, state, progress bar (Beam A4), percent/speed/ETA, and **View**.
5. **This session** list: recent transfers completed/declined/failed since launch, with category chips and “Open folder” for received items. Empty state: illustration of spark + “Nothing sent yet. Files you share appear here until you close Liora.” No persisted history.
6. **Nearby trusted** row (P1): discovered trusted devices as chips/avatars; tap to reconnect. If none, hidden on first run.
7. Footer trust strip (text only): “No account • No cloud • No tracking”.

**D layout**
- Two-column content max 1,280 px: left 58% hero + Send/Receive cards; right 42% active transfer card, session list, trusted-nearby. On window < 1,100 px it stacks into one column. Whole window is a drop target: dragging files anywhere raises a beam-outline drop overlay “Drop to send”.

**Empty / loading / error states**
- No active transfer: hide card; no fake placeholder progress.
- No network: yellow banner “You're offline — connect to a Wi-Fi or wired network to transfer. Bluetooth tethering and hotspots work too.” Actions still open but show network guidance.
- VPN active: subtle info line in Receive/Pairing sheet “Liora shares on Wi-Fi/Ethernet, not VPN.” (No automatic VPN blocking unless user chose that interface.)

### 4.3 Send queue

**Entry:** Home → Send; desktop drag-drop; Android Share Sheet (pre-populated with shared files).

**Contents**
- Header **“Send”**; back/close.
- File list: icon/category glyph, sanitized display filename, size, remove button per row; folder rows show item count. Skeleton while Android URIs resolve. Cap display smoothly for thousands of items (virtualized).
- Optional message/note field: out of scope for v1.0 (keeps the send flow focused).
- Summary bar: `N files · 1 folder · 4.2 GB` and category chips (Images 12 · Videos 2 · Documents 4…).
- Danger banner if any executable/installer/script types: amber card listing extensions; copy “These files can run programs. Send only if the receiver expects them and trusts you.”
- Destination hint: receiver decides; sender does not choose destination.
- Primary action **Connect** (disabled while resolving or if 0 files). On desktop, **Add files**, **Add folder** secondary buttons and drag-drop hint.
- After Connect: bottom sheet / dialog with two choices **Scan QR** (camera; on desktop shown with “Use webcam” if camera exists) and **Enter code**; secondary link **Let receiver scan my QR instead** (Flow C). Nearby receivers currently advertising an open offer listed above with alias and signal? No signal strength (not available); show “Ready with code” and selecting opens code entry.

**States**
- Resolving files: indeterminate thin beam line; cancel stops and clears.
- Unreadable/vanished file: row shows error chip and is excluded; sender can remove or retry. If none remain, Connect disabled.
- Empty folder: allowed if it contains subfolders; empty directory entries are included as directories in manifest when selected as a folder. A selection with zero bytes and zero directories shows “Nothing to send yet.”
- Very large selection: show count/bytes immediately as computed asynchronously; allow Connect once sizing completes.

### 4.4 Receive landing and Pairing Sheet

**Receive landing (M & D):** Header **“Receive”**; explainer “The sender scans your code or types it in.” Primary **Show QR & code**; secondary **Scan a QR instead** (to join a sender-hosted offer, Flow C) and **Enter code** (for sender-hosted code). Small text: “Only one device can join each code. Codes expire after 30 seconds.” When Trusted-only mode is on, a notice says new codes are blocked until switched off, with **Open Trusted settings**.

**Pairing Sheet (modal; centered dialog on desktop ≥ 640 px, full-width sheet on mobile)**

| Element | Specification |
|---|---|
| Header | Role-specific: receiver-host: **“Show this to the sending device”**; sender-host: **“Let the receiving device scan this”** |
| QR card | White rounded card (quiet zone ≥ 4 modules), QR rendered crisp at ≥ 240 px mobile / 280 px desktop, error correction level M; logotype “liora” tiny at bottom of card |
| Code block | 8 characters as `XXXX-XXXX` in JetBrains Mono 32/36, letter spacing 0.14em, large tap-free presentation, no copy button; caption “Or type this code on the other device” |
| Countdown | Circular ring around a small spark + seconds numeral (`30` → `0`), A2 Seal animation; at ≤10 s ring turns Solar; ≤5 s Rose; screen reader announces at 10, 5, 0 |
| Protection note | “Code works once • Expires in 30 seconds • Screen capture blocked” with shield glyph (A8) |
| Actions | **New code** (enabled after expiry; also available before expiry and immediately invalidates current offer), **Cancel** |
| State: open | QR bright, code legible, ring depleting |
| State: claimed | Replace QR/code area with connected state: peer alias, verification phrase, “Code used — no one else can join.” Auto-transition to Verify/Manifest flow. No QR remains on screen. |
| State: expired | QR blurred/dimmed (CSS/filter equivalent), code replaced by `••••-••••`, ring collapsed, title **“Code expired”**, body “Codes last 30 seconds for your privacy. Generate a new one to continue.” Only **New code** and **Close** enabled |
| State: locked | After 5 wrong attempts server-side: title **“Too many tries”**, copy “This code is locked. Generate a new code.” Code/QR dimmed; **New code** only |
| State: revoked | Offer invalidated by leaving app/locking screen/network change; sheet closes with brief toast “Pairing cancelled for your privacy.” |
| Lifecycle | Leaving pairing screen, locking screen (Android), minimizing to background, or disabling Wi-Fi invalidates the live offer immediately. On resume, no previous QR/code is shown—user must tap **New code** |

**New code behavior:** Always generates a fresh CSPRNG offer ID, code, secret, QR, and a new TLS session certificate; never reuses any bytes from the prior offer.

### 4.5 QR scanner and code entry

**Scanner (M camera; D optional webcam dialog)**
- Full-screen dark camera preview with 280 px rounded-square cutout, corner brackets, A3 scan line; top bar close + torch toggle (mobile); bottom sheet: “Scan the code on the other device” + **Enter code instead** button + privacy line “Frames are read on this device and never saved.”
- Invalid QR: non-blocking hint appears above sheet: “That isn't a Liora pairing code.” Shake once; keep scanning.
- Decoded but expired/claimed/host-gone: close scanner and show centered state **“Code didn't work or is no longer valid”** / “Ask the other device to show a new code. Codes last 30 seconds and work once.” Actions: **Scan again** / **Enter code** / **Cancel**. (Deliberately uniform with a wrong code; the scanner never distinguishes expired, claimed, or locked.)
- Camera permission denied: explanatory empty state with **Open settings** + **Enter code instead**.
- On decode success: scan line vanishes, brackets contract, light haptic, transition to Verify/Manifest.

**Code entry (M & D)**
- Title **“Enter code”**; subtitle “Type the 8-character code shown on the other device.” One segmented field grouped `XXXX-XXXX`; auto-uppercase; Crockford normalization; input mode text (no autocorrect/autocapitalize IME suggestions); paste into field allowed; no clipboard auto-read.
- Primary **Connect** enabled only at 8 characters. Loading state with indeterminate beam + “Securing connection…” for ≤ few seconds.
- Errors inline, field cleared after a failed confirmation, with uniform security copy:
  - Any confirmation failure (wrong code, expired, unavailable, claimed, locked, or lost race): **“That code didn't work or is no longer valid. Check the 8 characters or ask the other device for a new code.”** Remaining attempts are never revealed to the remote sender; only the host’s own pairing sheet shows the local lock state. The sender may retry up to 5 times; if the host locks the offer, every later attempt shows the same copy, and the host’s own sheet shows “Too many tries”.
  - Network unreachable (no TCP/TLS connection established before confirmation): “Couldn't reach that device. Make sure both devices are on the same Wi-Fi or hotspot and try again.”
  - Version mismatch (readable `VERSION_UNSUPPORTED`): “The other device needs a Liora update to connect.”

### 4.6 Verify and Manifest review

**Verify block (shown on both sides after authentication; part of transition or top of manifest)**
- Peer alias (sanitized), phrase `word-word-NN` in JetBrains Mono, “Direct • Hybrid PQC • Verified” status pills (text + icons).
- Copy: “Check this phrase matches on both devices before accepting.”
- Optional checkbox/toggle **Trust this device** with helper “Reconnect later without a new code. You can forget it anytime.”

**Manifest review (receiver)**
- Title **“Accept transfer?”**; sender alias + phrase; total size and file count; category breakdown chips.
- File list preview (virtualized): up to first 50 rows with “and N more files…” expandable; folders shown with `folder/` suffix; names sanitized for display. Preview is metadata only; no content is written yet.
- Danger card (if any): amber/rose header **“Dangerous file types included”**, listing extensions and copy “These can run programs or install apps. Only accept if you trust the sender.”
- Destination summary: “Images → Pictures/Liora; Documents → Download/Liora/Documents …” with a link **Storage settings**. If free space is insufficient: blocking error card with required vs available and only **Decline** available.
- Primary **Accept & save** (Beam gradient). Secondary **Decline**. Accept button ignores taps when another window overlays on Android and stays disabled until manifest/preflight finishes; no global Enter-to-accept shortcut on desktop.
- While waiting: sender sees **“Waiting for [alias] to accept…”** with animated subtle beam dots and **Cancel**.
- On Decline: receiver sees brief “Transfer declined” → Home; sender sees **“Receiver declined”** with “Your files weren't sent.” → Send again/Close. No temp files exist.
- Protected storage note: no thumbnail/content preview is fetched from sender; receiver only receives file bytes after Accept.

### 4.7 Active transfer

**Shared layout**
- Top: peer alias + verification phrase small; protection pill **“Direct • Hybrid PQC”**; connection state pill (Connected / Reconnecting / Paused).
- Hero progress: large overall percent, Beam progress bar (A4 particles), `2.1 GB of 4.2 GB · 96 MB/s · 00:22 left`.
- Speed graph: 2 px line + fill, 60 s rolling window, axis hidden, toggleable numeric speed.
- Current file section: name, size, per-file progress, “File 3 of 12”.
- File list (expandable): each row category glyph, name, size, state (Queued / Sending / Verifying / Done / Failed / Skipped), per-file progress for active.
- Actions:
  - Primary **Pause** / **Resume** (M icons + labels; D buttons + Space shortcut).
  - **Cancel** (ghost/danger; opens confirmation: “Cancel transfer? Partial files will be removed.” with **Keep transferring** / **Cancel transfer**).
  - Overflow: **Details** (session ID short form, protocol, KEX group, cipher, paths/destination — no secrets), **Keep screen awake** (on by default during active transfer where OS allows; desktop uses power-inhibit).
- Android background: notification with progress, Pause/Resume and Cancel actions; returning restores full screen. If Android 6-hour `dataSync` limit is hit: transfer pauses gracefully with notification + in-app explanation “Android paused background transfer. Open Liora to resume.” Resuming in foreground continues.
- Desktop minimized: tray icon active state + tooltip “Liora — Sending 64% • 96 MB/s”; if user closes window during transfer, dialog: “Transfer in progress. Keep running in the tray?” [Keep transferring] [Cancel transfer]; Quit from tray confirms cancellation. Taskbar progress synced (`ITaskbarList3`).
- **Reconnecting state:** progress frozen, banner with countdown grace, disabled Pause, enabled Cancel, auto-resume. If grace expires: **Transfer stopped** state with **Try again** (requires new pairing) / **Close**; partial outputs cleaned.
- **Paused state:** subtle desaturated beam, explicit “Paused by you” or “Paused by receiver.” Either side may pause via `ControlCommand{PAUSE}` (symmetric in protocol); sender stops dispatching, drains in-flight acks, both show Paused with Resume/Cancel until resumed or cancelled.
- **Failure:** specific copy + recovery (integrity failure: “File didn't pass its integrity check and was removed.” [Retry]; disk full: “Not enough space to finish. Free up space and try again.” no partial final file; network lost beyond grace; peer cancelled).
- **Security event:** if peer verification fails/revoked: immediate disconnect, “Connection stopped for your safety.” with code LIORA-SEC-xxx for support docs (no sensitive data).

**Sizes & layouts**
- M: single column; sticky action bar bottom with Pause + Cancel; hero percent large; file list scrolls under.
- D: two columns: left 60% hero/graph/actions, right 40% file list + destination panel; resizable window scales cleanly.

### 4.8 Completion

- **A5 Deliver** plays once (≤720 ms), reduced-motion crossfade.
- Title **“Delivered”** (sender) / **“Received”** (receiver); summary `12 files · 4.2 GB · 1 min 48 s`; category chips.
- Receiver: destination summary with paths; **Open folder** and **Show in Explorer/Files** (desktop), **Open** folder via file manager (mobile). For multiple category roots, primary opens main category folder and list rows have per-category open actions.
- Sender: **“Delivered to [receiver alias]”** with file count/bytes; remote filesystem paths and folder names are never disclosed to the sender. Receiver sees the actual destination folders (§4.8 receiver summary).
- Secondary **Send more** / **Done**. No confetti, no automatic opening of files.
- Session list on Home updated in memory only.

### 4.9 LAN Radar

- Header **“Radar”** + network selector pill (e.g., “Wi-Fi • 192.168.1.0/24”); if multiple LAN interfaces, a dropdown lists them; VPNs excluded unless explicitly selected.
- Safety notice first time: **“Look, don't touch.”** Body: “Liora lists devices reachable on this network, whether or not they use Liora or store files. It never reads their data. Scan only networks you own or are allowed to check.” Button **I understand**; info icon reopens it. Acknowledgement stored locally.
- Main visualization: dark rounded canvas with concentric rings, This device at center (spark glyph, label “This device”), discovered hosts positioned by stable hash of IP around rings (no real geolocation or signal strength implied). Sweep (A6) runs only while scanning. Icons by inferred type: phone, laptop, printer, router/gateway, media/TV, unknown. Liora-ready hosts get Ion halo + small Liora dot; others slate outline.
- List below/alongside (M stacked; D split: radial canvas left 58%, list right 42%): rows with icon, sanitized name/“Unknown device”, IP, vendor or “Unknown vendor”, badge (“Liora ready”, “Other device”, “This device”, “Gateway”).
- Scan bar: **Scan again**; while scanning progress `Scanning 42 of 254…` with **Stop**. Cancel stops probes and sweep immediately.
- Details sheet: name (if any), IP, MAC, vendor (or “Unknown / randomized”), inferred type, service hints (e.g., “Web interface”, “Printer hints”, “File sharing hints”), “Liora ready” badge and capability text (e.g., “Can receive — ask them to show a code”). Never auto-connect.
- States:
  - Permission missing (Android 17+): explanation card + **Allow local network access** (opens runtime prompt / app settings).
  - Wi-Fi/client isolation suspected: empty state “Only this device is visible. Your Wi-Fi may block device-to-device traffic (guest network or AP isolation). Try a hotspot or another network.”
  - VPN active: banner “VPN detected — Radar scans the Wi-Fi/Ethernet network only.”
  - No network interface: “Connect to Wi-Fi or Ethernet to scan your network.” Button disabled.
  - Scan failure: partial results shown + “Some devices didn't respond. That's normal for firewalls or sleeping devices.”
- Accessibility: radial view is decorative; the list is the accessible source of truth, updated as hosts appear (announced politely in batches). Keyboard arrow navigation through list; details open on Enter.

### 4.10 Trusted devices

- Explainer: “Trusted devices can reconnect without a new code. Their keys are stored only on this device.”
- Toggle **Trusted-only mode** (default off): “Only devices you've trusted can connect. New pairing codes are paused.” Changing to on requires confirmation; enabling while an offer is open revokes it.
- List: alias, verification phrase, first-trusted date (local), last seen (session only → “Seen nearby”), actions **Forget** (confirm dialog: “Forget [alias]? They'll need a new code next time.”). Empty state: “No trusted devices yet. Toggle ‘Trust this device’ after your next pairing.”
- P1 Auto-accept rules: per-device list of rules (Categories, Max file size, Time window) with default Off; clearly summarized “Auto-accept: Photos up to 2 GB for 1 hour.” A master switch can disable all rules instantly. Rules never apply to apps/executables. (v1.0 shows UI as “Coming soon” only if not shipped; see doc 10 for gating.)

### 4.11 Security Center

- Header **“Security”**; protection seal graphic (static under reduced motion).
- **Session protection** rows: “Transport: TLS 1.3 (hybrid post-quantum)” / “Identity: Ed25519 + ML-DSA-65” / “Pairing: single-use, 30 s expiry” / “Cloud dependency: none” — static facts with check icons.
- **Device checks:** Android local-network permission, camera, notifications; App lock status; screen capture shield status (enabled default); Windows firewall rule status (Private profile), network profile (Private/Public), app lock; Linux firewall hints.
- **Activity (this session only):** last ≤20 security events: offer created, offer expired, code locked, pairing succeeded, failed auth count, trust added/forgotten, disconnect-all. No filenames or codes. If none: “No security activity yet.” Caption “Cleared when you close Liora.”
- **Danger zone:** **Disconnect & revoke all** (closes active transfers, invalidates offers/tickets, clears session keys; confirm dialog). Disabled when nothing active/open, with caption.
- Link **Security guide** (opens bundled offline help), **Report a vulnerability** (shows contact text — no external browser call required; copy button for email address is acceptable because it is not secret).

### 4.12 Settings

Sections (searchable on desktop, simple scroll on mobile):

| Section | Items |
|---|---|
| **Device** | Alias (edit, 1–32 grapheme chars, sanitized); discovery visibility (Available / Hidden; Pairing is automatic during offers); network interface info + diagnostics |
| **Storage** | Mode: **Standard folders** (default) vs **One folder** (P1; folder picker; Android SAF tree); category destination list with paths and “Change” where allowed; **Ask where to save each time** (P1, default off); **Clean incomplete transfers now** + age threshold (default 24 h) |
| **Receiving** | Require Accept always (locked on for untrusted); Trusted-only mode; auto-accept rules (P1); dangerous-type warnings (locked on; can add extra confirm, not disable) |
| **Security** | App lock (system biometric/PIN), lock after (Immediately / 1 min / 5 min); screen capture shield (default on for pairing, optional all app); Trusted devices link; Disconnect & revoke all |
| **Appearance** | Theme System/Light/Dark; **Reduce motion** (default: Follow system); accent: fixed Liora brand palette; text size follows system |
| **Language** | English (v1.0); Hindi when shipped |
| **Performance** | Keep screen awake during transfers (default on); parallel streams Auto/2/4/8 (Advanced, default Auto); diagnostics graph toggle under Advanced |
| **Notifications** | Transfer progress, completion, incoming request, security notices; Android channel management hint |
| **About & legal** | Version/build, protocol version, licenses (OFL fonts, dependencies), privacy summary, terms, security policy, developer/maintainer credit (Ayush Gupta). Updates: **no in-app network check or fetch in v1.0**; copy states that releases are published only in the project's public GitHub repository (URL shown once provided) and installed from signed releases downloaded by the user. |

### 4.13 About and offline help

- Short “How Liora works” illustrated pages (pairing, 30-second codes, where files go, what is never stored, difference between in-transit encryption and at-rest full-disk encryption, LAN Radar safety).
- Licenses and open-source notices bundled offline.
- Version, build commit, protocol v1, support/security contact.

---

## 5. Component Library

| Component | Anatomy & behavior |
|---|---|
| **Primary button** | 48 dp/40 px min height (mobile 52 dp for hero actions); Beam fill or Ion fill on dark with Ink text; label 13–15 SemiBold; 120 ms press scale 0.98; loading replaces label with thin spinner + retains width; disabled 38% |
| **Secondary button** | Raised surface + 1 px hairline border; hover glow/border Ion; focus ring Iris; same sizes |
| **Ghost / text button** | Text + optional leading icon; 40 px hit area minimum (48 dp mobile); hover tint 8% |
| **Danger button** | Rose outline or fill for final destructive confirm only; never the default focus |
| **Icon button** | 40×40 px desktop, 48×48 dp mobile; tooltip on desktop; accessible label required |
| **Segmented control / tabs** | Pill container with animated selection indicator 200 ms; used for theme/mode, Radar filters |
| **Chips** | Category chips with icon + text; read-only (not filters unless specified); 28 px height; no color-only meaning |
| **Card** | Radius 24 (hero) / 16 (standard); 1 px hairline border (dark: white 8%, light: ink 8%); padding 20/24; raised surface; optional Beam top-glow for active |
| **Pairing QR card** | White card radius 20, padding 20, QR inside with ≥4-module quiet zone; never inverted in dark mode; optional tiny wordmark below QR |
| **Code display** | `XXXX-XXXX`; mono bold; not selectable/copyable; spacing wide; screen-reader reads digit by digit with grouping pause |
| **Countdown ring** | 4 px ring, Ion→Solar→Rose; centered seconds; updates only when integer second changes; ring tied to host expiry monotonic clock offset from creation |
| **Progress bar** | 6 px track, Beam fill, rounded; determinate; indeterminate variant is a single beam segment sliding 1.4 s; progressbar role + aria value |
| **Speed graph** | 60 s rolling line + subtle area fill; no gridlines; under reduced motion still updates at 2 Hz (graph is data, not decoration) |
| **File row** | Category glyph/thumbnail-free icon, name (2-line clamp, bidi-safe), size, state/status, optional trailing remove icon; desktop 44 px, mobile 60 dp minimum |
| **Banner / callout** | Info (Sky tint), Warning (Solar tint), Danger (Rose tint), Success (Ion tint); icon + title + body + optional action; never dismissible if it blocks safety-critical info (e.g., insufficient space) |
| **Bottom sheet (M) / Dialog (D)** | Radius 28 top corners mobile, 24 desktop; scrim 60%; drag handle mobile; focus trap; Esc/scrim dismiss only when safe (not during active security confirm) |
| **Toast / snackbar** | Bottom (M) / lower-center or tray notification (D); 3–5 s; actionable where useful; not used for critical errors |
| **Status pill** | Icon + text e.g., “Direct • Hybrid PQC”; never a bare colored dot |
| **Shield chip** | Compact header control showing “Protected” (Ion) or “Needs attention” (Solar) → opens Security Center |
| **Empty state** | 48 px line glyph in Halo circle + headline + 1–2 line body + single action; calm tone |
| **Focus ring** | 2 px Iris 400/600 with 2 px offset; never removed without replacement |

**Input behavior (desktop):** standard pointer cursor on interactive elements, I-beam on text; hover transitions 120 ms; scrollbars slim and auto-hide in dark; tab order matches visual order; Esc closes top-most dismissible layer; Enter activates focused control only.

**Text handling:** truncate middle for filenames in dense lists; tooltip shows full sanitized name (desktop); wrap code grouping on very narrow widths as `XXXX` newline `XXXX`; never apply bidi overrides from untrusted filenames in UI (strip U+202A–U+202E, U+2066–U+2069 and other controls before display).

---

## 6. Layout Tokens

| Token | Mobile | Desktop |
|---|---|---|
| Base spacing unit | 4 dp | 4 px |
| Screen horizontal padding | 20 dp | 32 px content padding |
| Card gap | 16 dp | 20 px |
| Section gap | 24–32 dp | 32 px |
| Bottom nav height | 64 dp + safe area | — |
| Rail width | — | 232 px expanded / 72 px compact |
| Title bar | Android system | 44 px custom (drag region; controls 46×32 px hit area) |
| Minimum touch/click target | 48 dp | 40×40 px (list rows 44 px) |
| Corner radius | 12/16/24/28 | 8/12/16/24 |
| Window sizes | phone 360–480 dp; tablet ≥ 840 dp rail | min 960×640; default 1180×760; max content 1280 px |
| Breakpoints | <600 compact; 600–839 medium; ≥840 expanded | <1040 collapse rail; ≥1040 expanded rail; ≥1440 wider margins |

---

## 7. Desktop Interaction Details (Windows + Linux, Rust `egui`)

**Title bar**
- Left: small brand mark (20 px) + “Liora” + slim shield chip. Center: current screen title optional. Right: minimize, maximize/restore, close controls following OS conventions; double-click title bar maximizes; drag region excludes interactive controls.
- Windows: optional Mica/Acrylic backdrop when supported, solid Ink otherwise; Windows snap layouts appear on hover over maximize. Linux: client-side decorations with shadow; respect system button layout where feasible.

**Keyboard shortcuts**

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Add files to Send queue |
| `Ctrl+Shift+O` | Add folder to Send queue |
| `Ctrl+N` | New receive offer (on Home/Receive) |
| `Ctrl+R` | Rescan Radar (on Radar) |
| `Ctrl+,` | Open Settings |
| `Space` | Pause/Resume when Active Transfer screen has focus (not while typing) |
| `Esc` | Close top sheet/dialog; during active transfer prompts before cancel |
| `Tab` / `Shift+Tab` | Move focus |
| `Ctrl+Q` | Quit (confirm if transfer active) |
| `F1` | Open offline help / shortcuts reference |

No global shortcut accepts transfers; Accept must be clicked/focused explicitly on the manifest sheet.

**Tray menu:** Open Liora; active transfer line (e.g., “Sending 64% — 96 MB/s”); Pause/Resume; Cancel transfer; Disconnect & revoke all; Quit. Left-click toggles window; closing to tray only while transfer is active or “Keep running in tray” is enabled (default: closing with no active transfer quits to avoid hidden background listening).

**Notifications (Windows toasts; Linux libnotify)**
- Incoming request (only when window not focused): “Liora — [alias] wants to send 12 files (4.2 GB)” with actions Accept / Review (opens window). Accept from notification only accepts manifest, never skips preflight; if manifest is dangerous, notification offers **Review** only.
- Progress notifications: not spammed; taskbar progress for foreground/background, tray tooltip for status. Completion toast with **Open folder** for receiver. Errors toast only for background failures.

**Drag and drop:** dropping files/folders onto any screen (except a modal pairing sheet) opens Send queue with them and returns a visible confirmation; dropping on Radar does not scan. Drop overlay uses Beam outline + “Drop to send directly” + subtle spark.

**Explorer/Files integration (Windows):** optional context-menu verbs for files/folders and “Send with Liora” on the app; registered by installer; opens app with items queued. None of the shell extensions run a background service. Linux: `.desktop` actions / file manager “Open With Liora”.

**Windows specifics:** single instance; firewall status probe; network profile detection (Private vs Public) with a non-scary diagnostic when Public: “Windows is treating this network as Public, which may block incoming transfers. Set it to Private for trusted home/office networks or repair the Liora firewall rule.” Button **Open network settings** (ms-settings URI) and **Repair firewall rule** (elevation prompt). Never silently change network profile.

**Linux specifics (M5):** portal dialogs (`ashpd`) preferred for file pickers; tray via StatusNotifier; libnotify; XDG paths; autostart `.desktop` entry in `~/.config/autostart` only if enabled; no root.

---

## 8. Android Interaction Details (Flutter)

- **Share Sheet:** `ACTION_SEND` / `ACTION_SEND_MULTIPLE` for `*/*` files. Folder selection stays in-app (document-tree picker for SAF folder send). Shared URIs are streamed directly from their providers through the Rust transfer engine; no copy is made into app-private storage. Temporary read grants are held in memory only for the active session; if a provider needs persisted permission, the app requests it only when a session is started and releases it when the session ends. Previews/names/sizes are queried as metadata only. Android Share Sheet action label “Liora” with the brand icon.
- **Foreground service:** type `dataSync`; notification channel “Transfers” (low importance, ongoing progress); actions Pause/Resume, Cancel. Respect Android 15+ 6-hour cumulative limit by pausing gracefully and prompting foreground resume. No foreground service while idle; discovery stops when app backgrounded unless an active transfer or explicit trusted-receive wait mode (P1).
- **Permissions in context:**
  - Notifications (API 33+): asked after onboarding step 3 or at first send/receive start, with rationale.
  - Camera: requested when scanner opens; denied → camera-empty state + code entry.
  - Nearby/Local network: `NEARBY_WIFI_DEVICES` (`neverForLocation`) on API 33–36 for Wi-Fi/multicast APIs; `ACCESS_LOCAL_NETWORK` runtime on API 37+ when first opening pairing/discovery/Radar, with rationale screen.
  - No storage permissions; MediaStore/SAF only. No location, contacts, or “install unknown apps”.
- **Screen security:** Pairing/QR/code screens set `FLAG_SECURE`; app switcher preview uses a branded blur/blank; `setFilterTouchesWhenObscured(true)` on Accept/Decline and trust controls; optional App lock also covers app switcher when backgrounded.
- **Haptics:** light on QR decode, medium on Accept/success, subtle selection ticks. No countdown ticking haptic by default; optional 10 s and 5 s ticks are off by default.
- **Predictive back:** mirror system animation; if leaving pairing sheet, offer instant cancel (offer invalidated); if back during active transfer, falls back to background rather than cancelling.
- **Foldables/tablets:** ≥840 dp uses navigation rail and two-pane Home/Radar; dialogs max width 560 dp; scanner stays centered.
- **Battery:** active transfer holds Wi-Fi lock + partial wake lock only while transferring; released on pause/complete. Offer countdown uses a single coroutine timer tied to lifecycle; no polling discovery in background.

---

## 9. Content and Error Code Catalog (Representative)

| Code | Where | Title | Body | Primary action |
|---|---|---|---|---|
| UX-OFFER-EXPIRED | Pairing sheet | Code expired | Codes last 30 seconds for your privacy. Generate a new one to continue. | New code |
| UX-OFFER-LOCKED | Host pairing sheet only | Too many tries | This code is locked. Generate a new code. | New code |
| UX-OFFER-UNAVAILABLE | Sender code entry / scanner | Code didn't work or is no longer valid | Check the 8 characters or ask the other device for a new code. | Try again / Scan again |
| UX-SCAN-INVALID | Scanner | Not a Liora code | Point the camera at the QR shown on the other device. | Keep scanning |
| UX-NET-UNREACHABLE | Code entry | Couldn't reach that device | Make sure both devices are on the same Wi-Fi or hotspot. | Try again |
| UX-NET-DIAG | Radar / Receive | Only this device is visible | Your Wi-Fi may block device-to-device traffic (guest network or AP isolation). Try a hotspot or another network. | Rescan / Help |
| UX-PERM-LOCAL | Android | Liora needs local network access | It's used only to find nearby devices and receive files. Nothing is sent to the internet. | Allow / Open settings |
| UX-STORAGE-FULL | Manifest review | Not enough space | Need 4.4 GB more. Free up space, then ask the sender to try again. | Decline |
| UX-FILE-DANGER | Manifest / Send queue | Dangerous file types included | These files can run programs or install apps. Only continue if you trust the sender and expect them. | Review → Accept anyway (second explicit confirmation) |
| UX-FILE-BLOCKED | Active transfer / failure | File stopped for your safety | A file wasn't what its name said. Liora stopped the transfer before saving it and removed the unfinished files. | Close |
| UX-TRANSFER-RECONNECT | Active transfer | Connection interrupted | Trying to reconnect… 9:41 remaining | Cancel |
| UX-TRANSFER-STOPPED | Active transfer | Transfer stopped | Partial files were removed. Ask the other device for a new code to try again. | Close |
| UX-TRANSFER-INTEGRITY | Active transfer | File didn't pass its integrity check | The file was removed. Try sending it again. | Retry / Close |
| UX-TRUST-ONLY | Receive landing | Trusted-only mode is on | New pairing codes are paused. Trust a device after pairing, or switch the mode off. | Open Trusted settings |
| UX-APP-LOCK | App open | Liora is locked | Unlock to continue. | Unlock |

**Dangerous file acceptance note:** For manifests with disclosed dangerous types, the primary button label changes to **Accept anyway** and requires a second explicit confirmation sheet listing the risky extensions/reasons. It is never the default focused control, and never available from a desktop notification/toast. Auto-accept rules (P1) never apply to manifests containing any disclosed danger. If the receiver's own arrival sniff discovers dangerous content that was not disclosed at Accept (for example a PE file named `photo.jpg`), the arrival gate fails the transfer automatically before publish (`UX-FILE-BLOCKED`, protocol error 2015) and removes all pending files.

---

## 10. Accessibility, Localization, and Content Rules

- **Screen readers:** Android TalkBack + Flutter `Semantics`; Windows Narrator/UIA + `egui` AccessKit; Linux Orca/AT-SPI. Every control exposes role, name, state; progress uses progressbar semantics; countdown uses live-region announcements at 10/5/0 s only.
- **Keyboard:** full desktop operation without pointer; logical focus order; visible focus ring; disabled buttons are skipped; focus returns to invoking control after dialogs close.
- **Touch targets:** ≥48 dp on Android with ≥8 dp separation; remove icon in file rows is a visible button, not swipe-only.
- **Text scaling:** layouts must survive 200% font scale without clipping critical actions; Desktop 100–200% scale; minimum hit targets unaffected.
- **Color independence:** all statuses include icon + label; high-contrast mode respected; dark/light both tested.
- **Localization:** ICU MessageFormat for plurals/genders; no concatenated sentences; dates/times/bytes use locale formatters; RTL mirror layout (not yet shipped but pseudo-RTL tested); pairing code always LTR in RTL locales.
- **Reduced motion:** described in brand doc; UI tests verify no looping animations and reduced crossfades.
- **Plain language:** target ~Grade 8 reading level for primary flows; technical terms explained on first use or in help.

---

## 11. UI Acceptance Checklist (per platform)

- [ ] All screens in §4 exist in light/dark, empty/loading/error/populated states.
- [ ] Offer sheet displays QR + formatted code + 30 s countdown; expires visibly and server-side; claimed state removes QR/code.
- [ ] No screenshot/screen recording of QR/code on Android/Windows where OS supports protection.
- [ ] Manifest Accept requires explicit user action; dangerous types need second confirmation; no content written before Accept.
- [ ] Active transfer shows speed, ETA, progress, graph, pause/resume/cancel, reconnect, and background/tray behavior.
- [ ] Session list clears on app restart; no app-private content/thumbnails/history stored.
- [ ] Radar requires acknowledgement, runs only while on Radar screen, shows all-host list + radial view, and stops promptly.
- [ ] Desktop app is native Rust (`egui`) with full keyboard access, tray, toasts, taskbar progress, drag-drop, shortcuts, and AccessKit names.
- [ ] Android fits 360 dp width, respects insets/predictive back, uses Share Sheet, handles permissions contextually.
- [ ] Reduced motion, 200% text, TalkBack/Narrator smoke pass; contrast AA verified for both themes.
- [ ] All copy is in localization resources; no hard-coded user-visible strings in widgets.

---

*End of `03_UX_UI_SPECIFICATION.md`.*
