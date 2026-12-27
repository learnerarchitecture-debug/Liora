# Liora — Privacy, Security, and User Guide

| Field | Value |
|---|---|
| Document | `14_PRIVACY_SECURITY_AND_USER_GUIDE.md` |
| Status | Draft v1.0 — for approval; user-facing policies to be reviewed before public release |
| Date | 2026-12-20 |
| Related | `01_PRODUCT_REQUIREMENTS.md`, `03_UX_UI_SPECIFICATION.md`, `05_SECURITY_ARCHITECTURE.md`, `08_STORAGE_AND_SORTING.md`, `09_DISCOVERY_AND_LAN_RADAR.md`, `12_BUILD_RELEASE_AND_SIGNING.md` |

---

## 1. About This Guide

This document combines the three user-facing references that ship with Liora (and are bundled offline in the app's About/Help section):

- **§2 User Guide** — installing, pairing, sending, receiving, storage, Radar, recovery, and updates.
- **§3 Privacy Policy** — what the app does and does not collect or store.
- **§4 Security Policy** — supported versions, vulnerability reporting, safe harbor, verification, and incident response.
- **§5 Credits, Licensing, and Legal Notices.**

Liora is developed and maintained by **Ayush Gupta**. Official source code, releases, checksums, SBOMs, and security advisories are published only in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). The app works fully offline, has no account or cloud service, and performs **no background update check or telemetry**. Liora makes one *foreground* request to GitHub's Releases API when it opens (if a newer release exists, an "Update available" card appears on Home); a **Check for updates** action in Settings repeats the check on demand. Both contact only the public GitHub Releases API.

> **Draft notice:** Items marked “to be published before first public release” (repository URL, security mailbox, signing fingerprints) are filled in before any public binary is published; placeholders are not acceptable in a public release.

---

## 2. User Guide

### 2.1 What Liora is

Liora is a private, direct file-transfer app for Android, Windows, and (after v1.0) Linux. **Tagline: “Yours alone. Nearby.”**

- Files travel directly from sender to receiver over your local Wi-Fi or wired network, encrypted end to end between the two devices.
- There is no account, no cloud, no internet requirement, and no copy of your files on any server.
- Received files are automatically sorted into your normal public folders (Pictures, Videos, Music, Documents, Downloads) by their **actual content**, not just their name.
- Pairing uses a one-time QR code or 8-character code that expires after **30 seconds** and can be used once.

**What Liora is not:** a cloud drive, chat app, internet transfer service, backup, antivirus, or file manager. It cannot transfer over the internet, cannot recover files after you delete them, and does not run or open received files for you.

### 2.2 System requirements

| Platform | Supported versions | Notes |
|---|---|---|
| Android | Android 10 (API 29) through Android 17+ (target API 37) | Phone/tablet; camera optional for QR, code entry always available |
| Windows | Windows 10 22H2 or Windows 11, x64 | Native desktop app; ARM64 timing to be announced separately |
| Linux (after v1.0 / M5) | Ubuntu 22.04+/24.04 LTS, Debian 12+, Fedora 40+, x86_64 | AppImage, `.deb`, `.rpm` |

Both devices must be on the same local network (same Wi-Fi/hotspot or wired LAN). Guest Wi-Fi, hotel networks, and “client isolation” access points block device-to-device traffic; a phone hotspot usually works. No internet connection is needed at any point.

### 2.3 Installing Liora

**Official source only:** download installers/APKs only from the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). Releases are signed and accompanied by `SHA256SUMS`; verify them as described in §4.4. Liora never updates itself in the background; it contacts the repository at most once when the app opens in the foreground, plus whenever you explicitly use **Check for updates** in Settings.

- **Android (direct APK):** open the downloaded `Liora-<version>-…apk`, allow installation from that source when Android prompts, and install. If you previously installed a build signed by a different key, Android will refuse to update it; uninstall the old build first (delivered files stay in your public folders). Pick the APK for your device ABI (`arm64-v8a` for most modern phones) or the universal APK.
- **Windows (Setup):** run `Liora-Setup-<version>-x64.exe` and follow the installer. Windows SmartScreen may warn until the signing certificate builds reputation; choose “More info” to check the publisher and signature before running. The installer offers an optional firewall rule scoped to `Liora.exe`, inbound, **Private networks only**. It does not change your network profile or open Public-profile ports. A portable ZIP (same signed `Liora.exe`, no installer/firewall rule) may be published as an alternative.
- **Linux (M5):** install the `.deb` or `.rpm` with your package manager, or run the `.AppImage` after making it executable. No root daemon is installed; firewall setup is left to your normal tools and is explained in-app.

### 2.4 First launch

1. Liora generates a random local alias such as “Quiet Falcon 42”. It is only a display name; you can change it in Settings and it is not a device identifier.
2. You see a plain-language privacy summary. There is **no sign-in, email, phone number, or telemetry toggle** because there is no account and no data collection.
3. Liora creates a device identity on your device. Its private keys are stored wrapped by your platform's protected storage (Android Keystore, Windows DPAPI/TPM, Linux Secret Service/TPM). They never leave your device.
4. Permissions are requested only when needed, with an explanation: local-network access (Android 17+), nearby Wi-Fi devices (Android 13–16), notifications, camera (only when you open the QR scanner), and biometrics (only if you enable App lock). Denying a permission leaves unrelated features and offline help usable.

### 2.5 Sending and receiving

#### Flow A — Receiver shows the code (recommended)

1. **Receiver:** tap **Receive**. A pairing sheet opens with a QR code, an 8-character code like `K7M2-9QXD`, and a 30.0-second countdown ring.
2. **Sender:** tap **Send**, choose files or folders (or drag-and-drop on desktop, or use Android's Share sheet → Liora), check the queue summary, then tap **Connect to receive**.
3. **Sender:** scan the QR code (recommended) or tap **Enter code** and type the 8 characters.
4. Both devices show a **verification phrase** such as `amber-fox-42` and a security line (“Direct • Hybrid PQC • single-use code”). Compare the phrase on both screens before continuing. Optionally tap **Trust this device** to allow code-free reconnect later (§2.7).
5. **Receiver:** reviews the manifest — sender alias, file count, total size, category breakdown, destination preview, and any dangerous-file warning. Nothing has been written yet. Tap **Accept** (or **Decline**).
   - If the manifest contains dangerous file types (for example `.exe`, `.apk`, `.ps1`, `.docm`, `.iso`, `.html`/`.svg`), the button becomes **Accept anyway** and requires a second explicit confirmation listing the risky files. Accept only if you trust the sender and expect those files.
6. The transfer runs. Both sides see progress, speed, ETA, current file, and pause/resume/cancel controls. On Android you can turn the screen off; a foreground notification keeps the transfer running (subject to OS battery rules).
7. When finished, the receiver sees **Received** with the actual folder(s) saved and an **Open folder** button; the sender sees **Delivered** (sender never sees the receiver's folder paths). Liora never opens or runs the files.

**If 30 seconds pass before a valid connection:** the QR blurs, the code becomes dashes, and the sheet shows “Code expired — codes last 30 seconds for your privacy.” Tap **New code**. The old QR/code cannot be used after expiry even if another device still shows it.

#### Flow B — Entering the code without a camera

On the pairing sheet or Send → **Enter code**, type the 8 characters (`XXXX-XXXX`). Input is auto-uppercased; `I`/`L` become `1`, `O` becomes `0`; dashes/spaces are ignored. On Windows, code entry works without a webcam. Pasting is allowed in the code field, but Liora never copies codes to the clipboard itself.

If the code is wrong, expired, already used, locked, or belongs to another device, the sender sees one generic message: **“Code didn't work or is no longer valid. Check the characters or ask the other device for a new code.”** This is intentional so strangers cannot probe offers. After 5 wrong tries, the host's pairing sheet locks and shows **“Too many tries — this code is locked. Generate a new code.”**

#### Flow C — Sender shows the code (“Let the receiver scan”)

1. **Sender:** in the Send queue, tap **Connect** → **Show QR & code for receiver**. A 30-second pairing sheet appears on the sender's device.
2. **Receiver:** tap **Receive** → **Scan QR** (or **Enter code**), scan/enter the sender's offer, compare the verification phrase, then review and **Accept** the manifest.

This is useful when the receiver has no camera, or the sender prefers to host the offer.

#### Flow D — Trusted-device reconnect (P1 feature)

Once both devices have paired and opted in with **Trust this device**:

1. **Receiver:** open the Trusted tab (or Receive) and tap **Ready for trusted senders**. A visible 5-minute countdown runs; this works only while Liora is open in the foreground.
2. **Sender:** open Trusted (or the Home shortcut) and tap the trusted receiver's **Send** button next to your queued files.
3. Both devices verify each other's stored keys automatically — no QR or code. The receiver still reviews the manifest and taps **Accept**, unless you have created a matching auto-accept rule (P1, off by default; never for dangerous files).
4. If keys do not match or the receiver is not ready, the connection is refused generically; pair again with a new code.

#### Flow E — Pause, resume, cancel, and network drops

- **Pause** stops sending new parts and waits for in-flight parts to finish; **Resume** continues with missing parts. Either side can pause or cancel.
- **Cancel** asks for confirmation, removes unfinished temporary files, and keeps any files already published earlier in the same session. If some files were already saved, the confirmation warns you.
- **Connection interrupted:** the screen shows “Connection interrupted — trying to reconnect (time remaining)” for up to **10 minutes** from the first disconnect. If the same devices reconnect within that window, Liora resumes from missing parts. If the window expires or the app is closed/killed, unfinished files are removed; earlier completed files remain. Start again with a new code.
- **App closed/killed:** resume across app restarts is not part of v1.0; pending temp files are cleaned by the orphan sweep or “Clean incomplete transfers”.

#### Folders

Selecting a folder preserves its relative structure, but files are still sorted by type. For example, a mixed folder `Trip/` may place `Trip/raw/a.jpg` under `Pictures/Liora/` and `Trip/notes/b.pdf` under `Documents/Liora/`. Symlinks, sockets, device files, and other special files are skipped and counted in the sender's summary. Empty folders are created under the `Other` folder on desktop (skipped on Android's standard MediaStore storage, which has no empty folders).

### 2.6 Where received files go

Liora sorts every file by its **verified content** (magic bytes first, extension as a cross-check). Sender-declared type information is only a hint.

| Category | What goes here (examples) | Windows | Android (standard) | Linux (M5) |
|---|---|---|---|---|
| **Images** | JPEG, PNG, GIF, WebP, HEIC, TIFF, BMP, SVG* | `Pictures\Liora\` | `Pictures/Liora/` | `~/Pictures/Liora/` / XDG Pictures |
| **Videos** | MP4, MOV, MKV, WebM, AVI, MPEG-TS | `Videos\Liora\` | `Movies/Liora/` | XDG Videos `/Liora/` |
| **Audio** | MP3, FLAC, Ogg/Opus, WAV, M4A | `Music\Liora\` | `Music/Liora/` | XDG Music `/Liora/` |
| **Documents** | PDF, Office/ODF/EPUB, RTF, plain text/data, HTML* | `Documents\Liora\` | `Download/Liora/Documents/` | XDG Documents `/Liora/` |
| **Archives & Disk Images** | ZIP, 7z, RAR, GZ, TAR, ISO*, disk images* | `Downloads\Liora\Archives\` | `Download/Liora/Archives/` | XDG Downloads `/Liora/Archives/` |
| **Apps & Installers** | EXE, MSI, APK, ELF, scripts, shortcuts, installers | `Downloads\Liora\Apps\` | `Download/Liora/Apps/` | XDG Downloads `/Liora/Apps/` |
| **Other** | Fonts, databases, unknown binary/data types | `Downloads\Liora\Other\` | `Download/Liora/Other/` | XDG Downloads `/Liora/Other/` |

`*` Flagged dangerous types may still be saved in the category shown by the rules (for example SVG → Images, HTML/macro documents → Documents, disk images → Archives & Disk Images with a danger flag, apps/scripts/installers → Apps & Installers). The warning and second confirmation always appear first.

Notes:

- **Windows** uses your actual Known Folders, so relocated folders (for example Pictures on `D:`) are honored automatically.
- **Android** uses MediaStore collections with no broad storage permission. For Documents, you can optionally choose a folder (for example `Documents`) via Settings → Storage; Liora then saves documents under `Documents/Liora/…` using Android's SAF picker. If that folder permission is revoked, Liora asks you to choose it again before accepting Documents.
- **Linux** uses XDG user folders (`xdg-user-dir`) with fallbacks if unset.
- **Files in a folder transfer** keep their relative subfolders inside the category folder, for example `Pictures/Liora/Trip/raw/a.jpg`.
- **Name collisions never overwrite:** `photo.jpg` becomes `photo (1).jpg`, then `photo (2).jpg`, compared case-insensitively.
- **Temporary pending files** live next to the final destination (or as Android pending MediaStore entries) and are published atomically only after full BLAKE3 verification. They are removed on failure, cancel, grace expiry, or orphan cleanup (default older than 24 h; adjustable 1–168 h in Settings → Storage).
- **Android backup is disabled** for Liora app data, so wrapped keys/settings/trust do not sync to Google Drive or device-to-device backup. After moving to a new phone you pair again; delivered files remain normal user files in your folders.
- **Uninstall:** removing Liora does not delete files already saved in your public folders. “Reset all app data” in Settings also leaves delivered files untouched.
- **Windows Mark-of-the-Web:** published files on NTFS get the standard “downloaded from the internet” marker so SmartScreen/Office Protected View can apply. FAT/exFAT drives cannot store this marker; Liora notes that limitation in diagnostics/UI, while dangerous-type warnings still apply.
- **Single-folder mode** (P1): choose one root folder; Liora creates `Images`, `Videos`, `Audio`, `Documents`, `Archives`, `Apps`, `Other` inside it. “Ask where to save each time” is also P1.

### 2.7 Trusted devices

- You can tap **Trust this device** after a successful QR/code pairing. Liora stores the other device's public keys, alias, verification phrase, and date locally. This is the only persistent record of another device.
- Trusted reconnect (P1) and trusted receive let you skip the QR/code next time while still requiring the other device's stored keys and, normally, your Accept.
- **Trusted-only mode** (P1): only devices you have trusted can connect; new pairing offers are paused. Turning it on while an offer is open revokes that offer.
- Tap **Forget** next to any trusted device to remove it. If a session with that device is active, it is closed immediately. A forgotten device must pair with a new code.
- **Reset identity** (Settings → Security) deletes your device keys and all trust entries, closes active sessions/offers, and creates a fresh identity. Your settings and already delivered files remain.
- The verification phrase (`word-word-NN`) is derived from the encrypted session. It is a visual check, not a password; both devices show the same phrase for the same session. It is never used for authentication by itself.

### 2.8 LAN Radar

LAN Radar lists devices reachable on your current local network — **including devices that do not run Liora and devices with no files to share**. It never reads their data.

**Before first scan:** you must acknowledge the safety notice **“Look, don't touch.”**

> “Liora lists devices reachable on this network, whether or not they use Liora or store files. It never reads their data. Scan only networks you own or are allowed to check.”

How Radar works:

- **User-triggered:** a scan starts when you open Radar and acknowledge the notice, or when you tap **Scan again**. It stops when you tap **Stop** or leave Radar. There is no background scanning and no automatic scan on network changes.
- **Scope:** only the local subnet of the network interface you select (Wi-Fi/Ethernet). VPN/overlay interfaces are excluded by default; a banner tells you if a VPN is active. Public internet addresses are never probed. Large subnets require confirmation and scans are capped at 1,024 addresses; `/24` home networks are typical.
- **Methods:** the app reads the OS neighbor/ARP table, sends one ICMP echo where permitted, makes one TCP connection attempt to a fixed small set of liveness ports (`80`, `443`, `445`, `631`), and passively observes local mDNS/SSDP announcements. It sends **no HTTP requests, no banners, no share requests, no login attempts, no credentials, no payloads**, uses no packet capture/promiscuous mode, and does not auto-connect to any device.
- **What you see:** IP address, MAC address where the OS exposes it, vendor from a bundled offline database (unknown/randomized MACs are labeled), sanitized device name if advertised, an inferred type (phone, laptop, printer, gateway, TV/media, unknown), and badges: **This device**, **Gateway**, **Liora ready**, or **Other device**.
- **Liora ready:** means a Liora device is advertising nearby. Radar never starts pairing for you. The details sheet tells you what to do: ask them to show their code and use Send → Enter code, or ask them to tap Receive.
- **Permissions:** Android 17+ requires the local-network permission; Android 13–16 may ask for nearby Wi-Fi devices. If denied, Radar shows an explanation and an Allow/Open settings action. Windows requires the network profile to allow local discovery; if the network is Public or a firewall rule is blocking, Radar/Receive shows diagnostics and a link to Windows network settings. Liora never changes your network profile.
- **Privacy:** scan results exist only in memory while Radar is open. Leaving Radar discards them. No history, export, or host list is saved or logged.
- **Limitations:** sleeping, firewalled, or stealth devices may not answer; guest Wi-Fi/client isolation hides other devices (“Only this device is visible…”). Radar reports **reachable hosts**, not every device that exists.

### 2.9 Security Center and important settings

- **Disconnect & revoke all:** immediately closes active transfers, revokes offers/tickets/session keys, stops listeners, and clears session state. The button is disabled when nothing is active.
- **Screen capture shield:** pairing screens are protected from screenshots/screen recording where the OS supports it (Android `FLAG_SECURE`; Windows `WDA_EXCLUDEFROMCAPTURE` where honored). Liora never copies pairing codes to the clipboard or shows codes/filenames in notifications or on the lock screen.
- **App lock** (optional, off by default): requires your device biometric/PIN when opening Liora and before Accept, when enabled. It gates the app UI; it does not encrypt files at rest.
- **Diagnostics:** off by default. If you turn it on, Liora writes a local, size-capped (2 MB) redacted log with event codes/timings/byte counts only — no filenames, paths, codes, keys, IPs, or hostnames. It is never uploaded automatically; exporting/sharing it is your explicit action.
- **Clean incomplete transfers:** removes only Liora-owned temporary/pending items older than your chosen age (default 24 h; 1–168 h). It never deletes delivered files or unrelated files.
- **Reset all app data:** after confirmation, clears settings, trust, keys, diagnostics, pending items, and returns to first-run. Delivered files stay.
- **Diagnostics for connectivity:** check local-network permission, Windows network profile/firewall, VPN, and whether the other device is on the same subnet/hotspot.

### 2.10 Updates and the official source

- Liora has **no auto-update and no background network access**. Opening the app triggers a single foreground check of GitHub's Releases API; if a newer version exists, an "Update available" card appears on Home. To update in-app, tap **Download & install** on that card (or open **Settings → Updates → Check for updates**). Nothing is downloaded until you tap; nothing is installed without your confirmation. The installer/APK must be signed by the same key as your installed copy.
- To update manually instead, visit the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora), read release notes, download the signed artifact, verify it (§4.4), and install it. Installing over an existing same-signer version keeps your settings, keys, and trusted devices.
- Only the public GitHub repository is official. Ignore APKs/installers from other sites, mirrors, or chat messages. If a release has a security advisory, the repository advisory and release notes explain which versions are affected and how to update.
- Uninstalling: Android/Windows/Linux normal uninstall removes the app and integration; delivered files remain in your public folders. Android app data is not backed up; Windows/Linux app settings/trust may remain unless you reset or remove app data.

### 2.11 Troubleshooting

| What you see | What it means | What to do |
|---|---|---|
| “Code expired — codes last 30 seconds…” | The 30 s host-side TTL elapsed | Tap **New code** on the host device; scan/enter the new code |
| “Code didn't work or is no longer valid…” | Wrong/expired/claimed/locked code, or wrong host selected | Check the 8 characters; make sure you picked the device showing the code; ask for a new code |
| “Too many tries” (on host only) | 5 wrong confirmations for that offer | Tap **New code**; the sender will simply see the generic error |
| “Couldn't reach that device…” | No TCP/TLS connection (different network, guest isolation, firewall, VPN, permission) | Put both devices on the same Wi-Fi/hotspot; disable VPN; check Android local-network permission; on Windows set network to Private and check the Liora firewall rule in Security Center |
| Other device never appears | Discovery blocked, hidden visibility, different subnet, AP isolation, permission denied | Open an offer and show QR (QR works without discovery); check both devices are on the same subnet; allow local-network permission; try a hotspot |
| Radar shows only this device | Permission denied, VPN, or client/AP isolation | Grant local-network permission; disconnect VPN; try a phone hotspot; guest networks often block device-to-device traffic |
| “Connection interrupted — trying to reconnect…” | Link dropped; grace timer running from first disconnect | Keep both apps open and on the same network; resume automatically within 10 minutes; after expiry unfinished files are removed and you need a new code |
| “Transfer stopped — partial files were removed” | Grace expired, resume rejected, cancel/failure | Earlier completed files remain; ask the receiver to show a new code and send remaining files again |
| “File stopped for your safety” (`File not what its name said`) | Receiver's content scan found dangerous content not disclosed in the manifest; session failed with error 2015 | Unfinished/pending files were removed and nothing from that file was saved. Ask the sender what the file is; never rename files to bypass warnings |
| “File didn't pass its integrity check” | A part or whole-file BLAKE3 check failed | Failed file was removed; send again with a new code after checking network/storage stability |
| “Dangerous file types included” | The manifest includes executable/installer/script/macro/disk image/active content | Review the listed files; tap **Accept anyway** only if you trust the sender and expect them; never double-click/install files you did not expect |
| “Not enough space” | Destination free space lacks `max(512 MiB, 5%)` margin | Free space on the destination volume, then ask sender to try again; or change destination before accepting |
| Android Documents option unavailable / wants folder again | SAF folder permission was revoked or provider removed | Settings → Storage → Documents destination → choose folder again; Accept stays disabled for Documents until fixed |
| App lock blocks Accept | App lock is enabled | Unlock with biometric/PIN/device credential |
| Windows SmartScreen warns on installer | New certificate has not built reputation | Verify publisher/signature via file Properties → Digital Signatures and SHA-256 checksum; only use the official repo |
| Stuck at “Waiting for other device…” | Offer may be hidden because app backgrounded/locked | Bring both apps to the foreground; offers are revoked when the app backgrounds/locks; create a new offer |

For anything else, check the bundled offline Help (P1 expanded FAQ; essential guidance is always available) or open an issue in the official public GitHub repository (https://github.com/learnerarchitecture-debug/Liora) without including secrets or personal files.

---

## 3. Privacy Policy

**Scope:** this policy describes the Liora applications for Android, Windows, and Linux, including the Liora brand and docs. It does not cover third-party websites such as GitHub, or your device manufacturer/OS services.

### 3.1 Summary

- **We collect no personal data.** There is no account, email, phone number, name, contacts, location, advertising ID, analytics, telemetry, crash-reporting SDK, or remote logging.
- **We operate no servers** for Liora. No file, filename, pairing code, key, IP address, or usage record is sent to the developer or any third party.
- **Your files go directly to the receiving device** over your local network, encrypted in transit.
- **Local app data is minimal:** wrapped identity keys, settings, optional trusted-device public keys, optional auto-accept rules, and (if you enable it) a redacted local diagnostics log. No file content, previews, thumbnails, filenames, or transfer history are stored in app-private storage.
- **Delivered files are normal files in your public folders**, protected at rest only if you enable OS full-disk encryption.

### 3.2 Data the app processes on your device

| Data | Where it lives | Why | Retention | Leaves your device via Liora? |
|---|---|---|---|---|
| Device identity key bundle (Ed25519 + ML-DSA-65; private keys wrapped by OS provider) | App-private file | Authenticate your device to peers and sign sessions | Until reset identity / reset all app data / uninstall | Only public keys are exchanged during authenticated pairing; private keys never leave protected storage |
| Settings (alias, theme, visibility, storage roots, language, accessibility, diagnostics toggle, thresholds) | App-private settings | Remember your preferences | Until reset all data / uninstall | No |
| Trusted-device entries (public keys, alias, verification phrase, first-trusted date) + local integrity key/tag | App-private trust store | Optional trusted reconnect/trusted-only mode | Until you forget the device or reset | No; public keys are used locally for verification |
| Auto-accept rules (device reference, allowed categories, size cap, time window) | App-private settings/trust store (P1) | Local automation you explicitly enable | Until deleted, expired, device forgotten, or reset | No |
| Optional diagnostics log (off by default) | App-private file, capped 2 MB | Local troubleshooting you choose to export | Until cleared/reset | No automatic upload; only if you explicitly export/share |
| Active/past transfer list, security activity, discovery peers, Radar results | Process memory only | Show current-session UI and security status | Until app exits/process death | No |
| Pairing codes, QR secrets, session keys, tickets, resume tokens | Process memory only, zeroized | Authenticate and encrypt the session | 30 s / session / 10 min grace then zeroized | Only as protocol messages inside TLS/QR display; never logged or notified |
| Incomplete received files (temp/pending) | Destination folder as Liora-owned temp file, or Android pending MediaStore entry / SAF `.liora-part-*` document | Stream and verify before atomic publish | Removed on completion/failure/cancel/expiry; orphan sweep default >24 h | Only to the receiver's own device storage |
| Delivered files | OS public/default folders (`Pictures/Liora`, `Download/Liora/...`, etc.) | The files you chose to send/receive | User-controlled | No further Liora access beyond what you request |
| OS-level crash dumps (if OS creates them) | Managed by your OS | Platform diagnostics | OS policy | Not uploaded by Liora (no crash SDK); OS vendor policy applies |

Liora does not use cookies, advertising identifiers, analytics SDKs, or fingerprinting. The bundled offline OUI vendor table is static data; MAC addresses observed during Radar stay in memory and are never stored or transmitted.

### 3.3 Network activity

Liora communicates only on your local network and only as needed:

- mDNS (`_liora._tcp.local.`, UDP 5353) and UDP fallback (port 43872) while discoverable or offering.
- TCP control/data channels on port 43871 (or an ephemeral port) with TLS 1.3, only during an offer, active session, or armed Trusted receive (P1).
- LAN Radar probes during an explicit Radar scan: OS neighbor table reads, one ICMP echo where permitted, one TCP connect to fixed liveness ports (`80`, `443`, `445`, `631`), and passive local mDNS/SSDP observation. No HTTP requests, banners, payloads, credential attempts, or data reads.
- **No WAN/internet communication:** no HTTP/HTTPS client, no cloud/update check, no WAN DNS lookups, no STUN/TURN/relay, no UPnP/NAT-PMP, no remote fonts/assets, no WebView. The app works with internet access physically blocked.

Downloading Liora or manuals from the public GitHub repository is a separate action you take in your browser; GitHub's own privacy policy applies to that visit, not to the Liora app.

### 3.4 Permissions and why they are needed

| Platform | Permission / capability | Purpose | If denied |
|---|---|---|---|
| Android | `INTERNET` | Required by Android to open any TCP/UDP socket, including LAN-only sockets | Core cannot transfer |
| Android | `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE` | Find LAN interfaces, multicast lock for mDNS, metered/VPN flags | Discovery falls back or is limited |
| Android 13–16 | `NEARBY_WIFI_DEVICES` (`neverForLocation`) | Wi-Fi/multicast discovery on those versions | QR/manual fallback; Radar may be limited |
| Android 17+ | `ACCESS_LOCAL_NETWORK` (runtime) | Required for local-network sockets | LAN features show permission guidance; offline help/settings still work |
| Android | `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` | Keep an active transfer running while screen is off/backgrounded, with visible notification | Transfer may pause when backgrounded |
| Android | `POST_NOTIFICATIONS` | Transfer progress/completion/incoming request notifications | In-app progress only |
| Android | `CAMERA` | On-device QR scanning (frames decoded in memory, never stored/sent) | Manual code entry remains available |
| Android | `USE_BIOMETRIC` | Optional App lock | Feature stays off / device credential fallback |
| Android | `WAKE_LOCK` | Keep CPU/Wi-Fi awake only during active transfer | Transfers may slow with screen off |
| Windows | Optional firewall rule for `Liora.exe` (Private profile, local subnet) | Allow peers to reach Liora on private networks | Discovery/transfer may fail; diagnostics shown |
| Linux (M5) | Desktop keyring (Secret Service) / TPM2 / user autostart (P1 launch at login) | Wrap identity key, optional autostart | Explicit fallback warning if keyring unavailable; autostart off by default |

Liora does **not** request location, contacts, microphone, broad storage (`MANAGE_EXTERNAL_STORAGE`), install-packages (`REQUEST_INSTALL_PACKAGES`), all-packages query, or account permissions. Android app data is excluded from cloud backup and device-to-device transfer.

### 3.5 Encryption and at-rest boundary

- **In transit:** every control and data connection uses TLS 1.3 with hybrid `X25519MLKEM768` key exchange (no classical-only fallback), authenticated via QR 256-bit secret or SPAKE2 8-character code exchange plus hybrid Ed25519 + ML-DSA-65 device identity signatures, bound to the TLS exporter. Data channels use single-use session tickets; files are verified with per-part and whole-file BLAKE3 roots before publish.
- **In app-private storage:** private identity keys are wrapped by the platform's protected storage (Android Keystore, Windows DPAPI/TPM, Linux Secret Service/TPM). Trust entries carry an integrity tag; tampering resets trust to empty with a warning.
- **At rest (delivered files):** Liora does not encrypt delivered files at rest and does not modify your filesystem encryption. They are normal files in public folders. If you want at-rest encryption, enable OS full-disk encryption (BitLocker on Windows, LUKS on Linux, File-Based Encryption on Android) and keep your device locked. **App lock** only gates access to the app UI; it does not encrypt files or app data at rest.
- **Screen capture shield:** best-effort per OS (`FLAG_SECURE` on Android; `WDA_EXCLUDEFROMCAPTURE` on Windows where supported). Some drivers/compositors may ignore it; offers still expire in 30 seconds and are revoked on background/lock.

### 3.6 Sharing, retention, and your choices

- **No sale or sharing:** Liora does not sell, rent, share, or transmit personal data to the developer or any third party. No third-party SDKs are embedded in the shipping app.
- **No server-side data:** because no data is sent to us, there is no server-side account or record to access, correct, export, or delete.
- **Your local controls:** forget trusted devices; turn diagnostics on/off and clear them; adjust cleanup age and clean incomplete transfers; reset identity; reset all app data; revoke OS permissions; uninstall. Delivered files remain yours in your folders and can be managed with your file manager.
- **Retention:** settings/trust stay until you reset or uninstall; diagnostics stay until cleared/reset; pending files are cleaned as described above; memory-only state disappears on exit.
- **Android backup:** disabled, so Liora app data is not copied to Google Drive or device-to-device backup; you re-pair after moving devices.
- **Children:** Liora is a general file-transfer utility not directed to children and collects no personal data from anyone.
- **International transfers:** Liora performs none; files travel only between your own devices on your LAN.
- **Changes:** policy updates are published in the public repository and bundled with the next app release. Because the app collects no data, changes will generally clarify behavior; material changes are noted in release notes. The offline copy bundled with your installed version remains available.

---

## 4. Security Policy

### 4.1 Supported versions

| Version line | Platform | Security support |
|---|---|---|
| Latest v1.x release (currently v1.0.x) | Android 10+ (target API 37), Windows 10 22H2+/11 x64; Linux x86_64 for M5+ builds | Full security fixes; advisories + signed manual updates |
| Immediately preceding v1.x minor | Same | Security fixes for at least 90 days after a newer minor is released |
| Older versions, alpha/beta/RC builds | Any | Not supported for production; upgrade manually to a supported signed release |

Security fixes are delivered only as manually downloaded, signed releases from the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). Liora has no automatic update mechanism (only an explicit, user-initiated check that reads GitHub Releases); users remain responsible for installing updated signed builds after advisories. Supported versions and this policy are maintained in the repository's `SECURITY.md` (published with the repository); the in-app copy is generated from the same text.

### 4.2 Reporting a vulnerability

We welcome good-faith security research. **Do not open a public issue containing exploit details, user data, or step-by-step attack instructions.**

- **Preferred channel:** GitHub **private vulnerability reporting** / Security Advisory on the official Liora public GitHub repository (https://github.com/learnerarchitecture-debug/Liora).
- **Alternate channel:** the security mailbox published in the repository and release notes (mailbox to be appointed in Phase 0; not yet public).
- **Include:** affected version/build, platform and OS version, protocol/feature area, impact, minimal reproduction steps or proof-of-concept (no real user data or third-party secrets), and how you would like to be credited.
- **What to expect:** acknowledgement within **3 business days**; triage and severity assessment (CVSS-based); a remediation plan and timeline; coordinated disclosure target **90 days** from report or sooner by agreement; credit in release notes/advisories unless you request anonymity.
- **Safe harbor:** good-faith research conducted on your own devices/networks (or with explicit authorization) that avoids privacy violations, service disruption beyond your test environment, data destruction, and social engineering/physical attacks will not be pursued by the project. Do not access, modify, or exfiltrate other people's data or devices, and do not test on public/shared networks or devices you do not own.
- **Paid bounty:** no paid bug bounty program is currently committed; valid reports are acknowledged, credited, and fixed according to severity.
- **Out of scope:** vulnerabilities requiring a rooted/jailbroken/compromised OS or same-user malware; physical attacks; social engineering; denial of service via network flooding/jamming or shared-medium offer burning beyond documented controls; issues in third-party OS/apps/GitHub infrastructure; reports without a reproducible Liora issue; automated scanner output without validation.
- **In scope examples:** pairing/offer exclusivity bypass, MITM/relay/authentication bypass, TLS/hybrid-PQC downgrade or transcript ambiguity, dangerous-content gate bypass (error 2015 avoidance), path traversal/overwrite/symlink escape, LAN Radar out-of-scope probes or data reads, pairing secret leakage via UI/notifications/logs, signing/release verification bypass, unintended WAN egress, trust-store tampering leading to access.

### 4.3 Security design summary

Liora's security architecture is specified in docs 05 and 06. In plain terms:

- **Hybrid post-quantum transport:** TLS 1.3 only, `X25519MLKEM768` mandatory (no classical fallback), AES-256-GCM/ChaCha20-Poly1305, no resumption/0-RTT; hybrid device identity signatures Ed25519 + ML-DSA-65.
- **Single-use pairing:** 30-second host-monotonic offers; 256-bit QR secret or 40-bit Crockford code protected by SPAKE2 (RFC 9382) inside TLS with exporter channel binding; atomic first-claim consumption; uniform pre-auth failures; 5-attempt lock and per-IP/global rate limits; secrets zeroized.
- **Consent before bytes:** receiver validates manifest and destination preflight before Accept; no payload/temp file is created before Accept; data channels require single-use session tickets pinned to the session's ephemeral certificate.
- **Integrity and recovery:** 4 MiB parts with BLAKE3 per-part hashes and a two-level file root verified before atomic publish; 10-minute absolute in-session reconnect grace with rotated single-use resume tokens; pending files removed on failure/expiry; no partial final files.
- **Dangerous-content gate:** sender hints are advisory; receiver-style extension classification ∪ declared hints drives warnings and a second confirmation; if the manifest looked benign and the receiver's own sniff finds dangerous content (at first bytes or container refinement at completion), the session fails before publish with `FileVerified{status=4}`, `Error{2015 DANGEROUS_CONTENT_DETECTED}`, pending files deleted, and UI explains the file was not saved.
- **File safety:** path traversal/absolute/UNC/ADS/reserved/bidi names neutralized; symlinks never followed or created; collisions auto-renamed, never silently overwritten; received files never executed/opened/installed/extracted; Windows MOTW applied on NTFS; Android scoped storage only.
- **Trusted reconnect (P1):** mutual pinned identity keys (`mode=TRUSTED`), foreground-only 5-minute armed trusted receive, no first-use trust, generic failure, revocation closes active sessions; auto-accept rules exclude all dangerous/unknown flags and never bypass the arrival gate.
- **LAN Radar:** user-triggered, private-subnet-only scope guard, fixed limited probe set (no payloads/banners/credentials/data reads), rate limits, in-memory results, safety notice.
- **Privacy by architecture:** no telemetry/accounts/WAN; optional redacted local diagnostics off by default; app-private storage limited to wrapped keys, settings, trust, rules.
- **Supply chain and release:** pinned dependencies/actions, CI advisory/license gates, SBOM, signed artifacts (APK v2/v3+, Authenticode, Linux signatures), checksums, provenance, external security review before v1.0, coordinated disclosure.

### 4.4 Release verification

Official releases include `SHA256SUMS`, a signature over it, SBOMs, and provenance. Release notes publish SHA-256 checksums and signing fingerprints, plus the public key/certificate identity. **Only trust fingerprints published in the official repository/release notes**, never those sent via chat or third-party sites.

- **All platforms:** download from the official repository, compare the artifact's SHA-256 with `SHA256SUMS`/release notes.
  - Windows PowerShell: `Get-FileHash .\Liora-Setup-<version>-x64.exe -Algorithm SHA256`
  - Linux: `sha256sum Liora-<version>-x86_64.AppImage` (and verify the signed checksum file against the release key fingerprint)
  - Android: check the SHA-256 on a computer or with a hash tool; advanced users can run `apksigner verify --verbose --print-certs Liora-<version>-universal.apk` and compare the certificate SHA-256 fingerprint with release notes.
- **Windows signature:** File → Properties → Digital Signatures, or PowerShell `Get-AuthenticodeSignature .\Liora-Setup-<version>-x64.exe`; verify status is valid and signer matches the published identity. SmartScreen reputation may lag for new certificates, so signature and hash checks matter.
- **Update discipline:** installing a new signed version over an existing one (same signing key) keeps settings/identity/trust. Never install repackaged or unsigned builds. No in-app update prompt exists; updates are your explicit download/install decision.

### 4.5 Incident response and advisories

- If a vulnerability or signing-key/release compromise is confirmed, the maintainer will stop distribution of affected artifacts, publish a security advisory naming affected versions and artifact SHA-256 hashes, rotate affected keys where needed, rebuild and sign patched artifacts in a clean environment, and publish verification fingerprints and manual update instructions in the official repository.
- If a protocol flaw requires breaking changes, the protocol major version is incremented (`liora/2`) with migration notes; v1 peers fail closed on unknown major versions.
- Users are informed through GitHub Security Advisories and release notes. Because the app performs no background network access, no push notification or automatic update is possible or used.

### 4.6 Contacts and fingerprints

| Item | Value |
|---|---|
| Developer and maintainer | Ayush Gupta |
| Official repository (source, releases, advisories, private vulnerability reporting) | Public GitHub repository: https://github.com/learnerarchitecture-debug/Liora |
| Security mailbox (alternate) | To be appointed in Phase 0 and published in the repository/release notes |
| Android signing certificate SHA-256 | To be published with first signed release; included in release notes and in-app About |
| Windows Authenticode signer subject / thumbprint / timestamp authority | To be published with first signed release |
| Linux release key fingerprint | To be published with first signed release |

Until these values are formally published, do not trust any fingerprint, APK, or installer claiming to be official from another source.

---

## 5. Credits, Licensing, and Legal Notices

- **Developer and maintainer:** Ayush Gupta. **Copyright © 2026 Ayush Gupta.** Brand identity “Liora”, “The Seal and the Spark”, and the tagline “Yours alone. Nearby.” are working assets subject to trademark/domain clearance (doc 00 §11, doc 02 §8).
- **Brand pack:** logo/wordmark/app icon exports and brand board under `brand/`; fonts **Sora** and **Manrope** are bundled under the SIL Open Font License (license texts in `brand/fonts/`); brand board tooling uses **opentype.js** under the MIT License (notice in `brand/tools/LICENSE-opentype.txt`). Brand assets are generated with the repository's Node scripts; see `brand/README.md`.
- **Open-source components:** Liora's app bundles third-party Rust, Dart/Flutter, Android/Kotlin, and native libraries under their respective licenses. The in-app About → Licenses screen and the release SBOM list components, versions, and license texts offline; no third-party notices are downloaded at runtime.
- **Project license:** A license model for Liora's own source code and binaries has not yet been selected (doc 00 §11 item 3). Until a project license is published in the repository, no license is granted for Liora's own code beyond applicable law, and third-party components remain governed by their own licenses. Release artifacts will include the project license and complete notices once approved.
- **No warranty / legal review:** This document is product documentation, not legal advice. The privacy policy and security policy text will receive legal review and final repository URLs/contacts before the first public release; the in-app copies are generated from the same source document.

---

*End of `14_PRIVACY_SECURITY_AND_USER_GUIDE.md`.*
