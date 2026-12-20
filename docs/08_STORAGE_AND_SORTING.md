# Liora — Storage, Classification, and Sorting Specification

| Field | Value |
|---|---|
| Document | `08_STORAGE_AND_SORTING.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Related | `04_SYSTEM_ARCHITECTURE.md`, `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md` |

---

## 1. Principles

1. **No received file content lives in app-private storage.** File bytes stream directly from the network into a Liora-owned temporary/pending entry beside the final destination, then are atomically published into OS-standard user folders. App-private storage holds only wrapped keys, settings, and optional trusted-device metadata.
2. **The OS standard folder is the default.** Windows Known Folders, Android MediaStore collections, and Linux XDG user directories are used—not hard-coded drive paths. A single user-chosen folder mode is an optional alternative.
3. **Sort by verified content type.** Magic-byte sniffing takes precedence; extension is a cross-check; the sender's declared MIME/category is advisory only. Dangerous types are flagged if *either* content or extension indicates executable/active content.
4. **Consent before writing.** Destination planning, free-space validation, categorization, and danger warnings happen on metadata before the receiver taps Accept. No payload or pending file is created before Accept.
5. **No silent overwrite; no partial final files.** Collisions produce a new name. Files become visible under their final name only after part hashes and the two-level file root verify and the pending file is flushed. Incomplete artifacts are removed on failure, cancel, grace expiry, and next launch.
6. **Folder structure is preserved per category.** A folder transfer prepends the selected folder name and keeps its relative subdirectories under the destination folder of each file's category. Loose selected files go directly into their category folder.

> **Folder-sorting behavior.** Because files are sorted by type, a mixed folder is intentionally split across category destinations (for example, `Pictures/Liora/Trip/raw/a.jpg` and `Documents/Liora/Trip/notes/b.pdf`); the relative layout under each category root is preserved. Empty directories carry no type and are recreated under the `Other` destination (desktop; Android SAF/single-folder mode only).

---

## 2. Persistence Map

| Data | Location | Lifetime / cleanup | Contains user content? |
|---|---|---|---|
| Identity private bundle (Ed25519 + ML-DSA-65) | App-private, encrypted/wrapped by OS `KeyProtector` (`05_SECURITY_ARCHITECTURE.md` §5.2) | Until reset/uninstall/data clear | No |
| Settings (alias, theme, visibility, storage choices, performance, accessibility, cleanup age, lock/capture prefs) | Desktop: `%LOCALAPPDATA%\Liora\settings.json` / `$XDG_CONFIG_HOME/liora/settings.json` (0600, dir 0700). Android: app-private DataStore/SharedPreferences | Persistent until cleared/uninstalled | No |
| Trusted-device entries (public keys, alias, phrase, first-trusted date) + integrity tag | Same app-private settings store (separate file `trust.json`) | Persistent until forgotten/reset; integrity tag failure resets to empty with warning | No |
| Integrity key for trust-store tag | Wrapped by `KeyProtector` | Until reset | No |
| Transfer queue, history, session security activity | Process memory only | Until app exits/process death | Metadata only; never persisted |
| Offers, codes, session keys, tickets, resume tokens | Core memory only, zeroized | 30 s / session / grace period | No |
| Incomplete received file | **Not app-private.** Liora-owned pending file in the final destination directory (desktop), pending MediaStore row with `IS_PENDING=1` (Android standard), or `.liora-part-*.tmp` document in the SAF tree (Android custom/single-folder) | Transfer duration; removed on failure/cancel/grace expiry/orphan sweep | Yes, transient |
| Delivered files | Public/default user folders (§4) | User-controlled | Yes (plain user files) |
| Diagnostic log (optional, off by default) | App-private file, redacted, size-capped (2 MB) | Until cleared; never automatic upload | No |
| LAN Radar results | Process memory only | Scan session | No |

**Android backup is disabled** (`android:allowBackup="false"`, `dataExtractionRules` excluding all app data) so wrapped keys, settings, and trusted devices are not uploaded to Google Drive or transferred by device-to-device backup. **No SQLite database** is used for content or history.

---

## 3. Directory Choices and Modes

### 3.1 Standard folders (default, v1.0)

- **Windows:** resolved via `SHGetKnownFolderPath` for `FOLDERID_Pictures`, `FOLDERID_Videos`, `FOLDERID_Music`, `FOLDERID_Documents`, `FOLDERID_Downloads`. Relocated Known Folders (e.g., Pictures on `D:`) are honored automatically.
- **Linux (M5):** resolved via the XDG user directories (`xdg-user-dir PICTURES|VIDEOS|MUSIC|DOCUMENTS|DOWNLOAD`), falling back to `~/Pictures`, `~/Videos`, `~/Music`, `~/Documents`, `~/Downloads` if unset or missing. Never hard-code `$HOME`.
- **Android (API 29+):** MediaStore collections with `RELATIVE_PATH` (`Pictures/Liora/…`, `Movies/Liora/…`, `Music/Liora/…`, `Download/Liora/…`). No storage permission is requested. Optional Documents destination via SAF (below).

### 3.2 Category → destination table

| Category | Internal key | Windows (Known Folder) | Android standard (MediaStore collection, `RELATIVE_PATH`) | Linux (XDG) |
|---|---|---|---|---|
| Images | `images` | `{Pictures}\Liora\` | Images, `Pictures/Liora/` | `{XDG_PICTURES}/Liora/` |
| Videos | `videos` | `{Videos}\Liora\` | Video, `Movies/Liora/` | `{XDG_VIDEOS}/Liora/` |
| Audio | `audio` | `{Music}\Liora\` | Audio, `Music/Liora/` | `{XDG_MUSIC}/Liora/` |
| Documents | `documents` | `{Documents}\Liora\` | Downloads, `Download/Liora/Documents/` (or chosen SAF tree `…/Liora/` + document subtree) | `{XDG_DOCUMENTS}/Liora/` |
| Archives & Disk Images | `archives` | `{Downloads}\Liora\Archives\` | Downloads, `Download/Liora/Archives/` | `{XDG_DOWNLOAD}/Liora/Archives/` |
| Apps & Installers | `apps` | `{Downloads}\Liora\Apps\` | Downloads, `Download/Liora/Apps/` | `{XDG_DOWNLOAD}/Liora/Apps/` |
| Other | `other` | `{Downloads}\Liora\Other\` | Downloads, `Download/Liora/Other/` | `{XDG_DOWNLOAD}/Liora/Other/` |

- **Relative subdirectories:** for a file at manifest path `Trip 2026/raw/clip.mov` (folder transfer), the directory part `Trip 2026/raw/` is appended after the category root and before the sanitized filename. For loose files, only the filename is appended to the category root.
- **Empty directories:** on desktop they are created under `{category root of Other}/` using their relative path; on Android standard MediaStore they are skipped (MediaStore has no empty-directory concept); SAF/single-folder mode creates them under the `Other` folder.
- **Android optional Documents SAF destination:** Settings → Storage → Documents destination → **Choose folder**. The user picks a tree (typically `Documents`); persistent read/write URI permission is taken; Documents are written under `<chosen tree>/.?` → concretely `<chosen tree>/Liora/<relative dirs>/<file>` (if the tree is the Documents root, files land in `Documents/Liora/...`). The final displayed path is the SAF document path. If the grant is revoked, Documents preflight fails with guidance to re-choose; Accept is disabled until fixed.
- **Windows Downloads subfolders:** Archives/Apps/Other are separate subfolders to keep installers and unknown files away from images/documents. Document exactly as listed.

### 3.3 Single-folder mode (P1 / v1.1)

User picks one root `R` (desktop folder picker; Android SAF tree with persistable permission). Liora creates `R/Images`, `R/Videos`, `R/Audio`, `R/Documents`, `R/Archives`, `R/Apps`, `R/Other` and applies the same relative-subtree and collision rules inside each. No extra `Liora` level is added. On Android this mode requires SAF; atomic-commit caveats in §7.4 apply.

### 3.4 Per-category overrides and ask-each-time (P1)

- “Ask where to save each time” (default off) shows a destination picker at Accept; the plan is then built from that root using Single-folder layout or a chosen folder.
- The category table is fixed in v1.0 except for the Documents SAF override and Single-folder root. Arbitrary per-category folder overrides are P1; if added, they must remain under user-chosen trees and obey the same sanitizer/publish rules.

---

## 4. Content Classification

### 4.1 Detection pipeline

1. **Structure validation** at manifest receipt (§5). Declared MIME/category are stored only as hints.
2. **Content sniffing** on the first bytes (up to 4 KiB; plus targeted checks below) as each file starts streaming:
   - Signatures/magic values for image, video, audio, archive, document, executable, and container families.
   - ZIP container refinement: inspect central directory file names (bounded: first 4 KiB of central directory, first 200 entries, no decompression) to distinguish OOXML (`[Content_Types].xml` + `word/`, `xl/`, or `ppt/`), ODF (`mimetype`), EPUB (`application/epub+zip`), APK (`AndroidManifest.xml` + `classes.dex` or binary manifest), JAR (`META-INF/MANIFEST.MF` + `.class`), MSIX/APPX (`AppxManifest.xml` or `AppxBlockMap.xml`), and ordinary ZIP archives.
   - OLE2 compound files: extension/stream hints distinguish `.msi` (Apps) from legacy Office `.doc/.xls/.ppt` (Documents); `.docm` etc. are macro-enabled by extension.
   - Text sniff: valid UTF-8/UTF-16 without NULs and extension in text set → Documents; HTML/SVG/XHTML markers → Documents/Images with `ACTIVE_CONTENT`.
3. **Extension classification** from the lowercased final extension using the bundled mapping table. Unknown/no extension → none.
4. **Combine:**
   - `category = sniff_category` when sniffing yields one; otherwise `extension_category`; otherwise `other`.
   - `flags` = union of sniff flags and extension flags (flag bits below). `dangerous` means `(flags & FLAG_DANGEROUS_MASK) != 0`. `FLAG_TYPE_MISMATCH` is a diagnostic set when both sniff and extension are known and disagree on category, or when declared MIME/category conflicts with the detected category; it is not itself dangerous.
   - If the file has a dangerous extension but benign sniff (e.g., `.exe` text file, or PE not yet recognized because truncated), it stays in Apps and flagged.
5. **Display:** receiver UI shows the receiver-computed category and flags, never the sender's declared label as authoritative. Classification is deterministic for the same bytes/name.
6. **Sender advisory vs receiver final:** the sender computes the same classification on bounded initial bytes/ZIP central directory at manifest creation and puts the result in `declared_category`, `declared_mime`, and `declared_flags`. Hints are advisory. The receiver computes the final category/flags from the arriving bytes and enforces the arrival-time content gate (`06_PROTOCOL_SPECIFICATION.md` §8.2).

**Flag bits (`declared_flags` and receiver-computed `flags`, `u32`):**

| Bit | Name | Meaning |
|---|---|---|
| 0 | `FLAG_ACTIVE_CONTENT` | HTML/XHTML/SVG or similar markup that can carry active content |
| 1 | `FLAG_DANGEROUS_EXECUTABLE` | Native executable/library or class container (PE, ELF, Mach-O, `.class`/`.jar`, etc.) |
| 2 | `FLAG_DANGEROUS_INSTALLER` | Installer/package (`.msi`, `.msp`, MSIX/APPX, APK, `.deb`, `.rpm`, `.pkg`, etc.) |
| 3 | `FLAG_DANGEROUS_SCRIPT` | Script or command file (batch, PowerShell, shell, Python/Ruby/Perl/PHP/Lua, JS/VBS/HTA, etc.) |
| 4 | `FLAG_DANGEROUS_DOCUMENT` | Macro-enabled or auto-executing document (`.docm`, `.xlsm`, `.pptm`, …) |
| 5 | `FLAG_DANGEROUS_DISK_IMAGE` | Disk/volume image (`.iso`, `.img`, `.dmg`, `.vhd`/`.vhdx`, `.vmdk`, `.vdi`) |
| 6 | `FLAG_DANGEROUS_OTHER` | Other risky apps/system files (shortcuts, `.reg`, `.lnk`, `.url`, profiles, unknown risky types) |
| 7 | `FLAG_TYPE_MISMATCH` | Diagnostic only: sniff and extension/declared classification disagree |

`FLAG_DANGEROUS_MASK = 0x7F` (bits 0–6). Any file with a nonzero `flags & FLAG_DANGEROUS_MASK` requires the danger warning and second confirmation; settings cannot disable this. Unknown `declared_flags` bits from a peer are treated as danger for preflight warning purposes only.

- **Dangerous-type policy (summary):** extension flags and sender `declared_flags` are unioned for the manifest-review warning and second confirmation; `declared_flags`/category/MIME are never authoritative. On arrival, the receiver's own sniff decides the final category and enforces the un-disclosed-danger abort (`Error{2015 DANGEROUS_CONTENT_DETECTED}`, session failed) before publish.
- **Sender sniffing at manifest time:** sender hints are a courtesy, not a gate. A buggy or malicious sender that omits a dangerous flag only causes its own transfer to be blocked when the receiver sniffs the bytes on arrival; a false-positive hint only adds a confirmation step, never removes one.

### 4.2 Category rules

| Category | Examples / signatures | Dangerous flag? |
|---|---|---|
| **Images** | JPEG `FF D8 FF`; PNG `89 50 4E 47 0D 0A 1A 0A`; GIF `GIF87a/89a`; WebP `RIFF….WEBP`; BMP `BM`; TIFF `II*\0` / `MM\0*`; HEIC/HEIF/AVIF (`ftyp` brands); ICO | **SVG** (XML/SVG) is Images + `ACTIVE_CONTENT` (can carry scripts); raster images are not flagged |
| **Videos** | MP4/MOV/M4V/3GP (`ftyp` brands); MKV/WebM (`1A 45 DF A3`); AVI (`RIFF….AVI `); MPEG-TS (`0x47` sync); FLV; ASF/WMV (`30 26 B2 75 8E 66 CF 11`) | No |
| **Audio** | MP3 (`ID3` or valid frame sync); FLAC (`fLaC`); Ogg/Opus (`OggS`); WAV (`RIFF….WAVE`); M4A/AAC (ftyp M4A/AAC, ADTS); AIFF (`FORM….AIFF`); WMA/ASF | No |
| **Documents** | PDF (`%PDF-`); OLE2 Office `.doc/.xls/.ppt`; OOXML/ODF/EPUB (ZIP refined); RTF (`{\rtf`); plain text formats (`.txt .md .csv .log .json .xml .yaml .yml .toml .ini`); source-like plain text not listed as scripts | **HTML/XHTML** (`.html .htm .xhtml` with markup sniff) → Documents + `ACTIVE_CONTENT`; **macro-enabled Office** (`.docm .xlsm .pptm .dotm .xltm .potm .xlam .xlsb` with VBA/macro semantics) → Documents + `DANGEROUS_DOCUMENT` |
| **Archives & Disk Images** | ZIP (ordinary), 7z (`37 7A BC AF 27 1C`), RAR (`52 61 72 21 1A 07`), GZ (`1F 8B`), BZ2 (`BZh`), XZ (`FD 37 7A 58 5A 00`), ZSTD (`28 B5 2F FD`), TAR (`ustar` at 257), ISO9660 (`CD001` at 0x8001), DMG (`koly` trailer), VHD/VHDX/VMDK/VDI (extension) | Disk images (`.iso .img .dmg .vhd .vhdx .vmdk .vdi`) → `DANGEROUS_DISK_IMAGE`; ordinary archives not flagged but never auto-extracted |
| **Apps & Installers** | Windows PE (`MZ` + PE header) `.exe/.dll/.scr/.com/.cpl`; `.msi/.msp/.msix/.appx/.appxbundle`; `.bat .cmd .ps1 .vbs .vbe .js .jse .wsf .wsh .hta .lnk .url .reg .msc .pif .scf`; Android `.apk` (ZIP refined with manifest+dex or manifest ext) / `.apks/.xapk`; Linux ELF (`7F 45 4C 46`), `.deb .rpm .sh .bash .zsh .run .AppImage`; Java `.jar/.class`; scripts `.py .pyw .rb .pl .lua .php`; Apple `.dmg/.pkg/.command` (flagged; platform may also treat DMG as disk image — Apps takes precedence when flagged) | **All Apps & Installers** → `DANGEROUS_EXECUTABLE` / `DANGEROUS_INSTALLER` / `DANGEROUS_SCRIPT` |
| **Other** | Fonts, databases, model/data blobs, unknown binary/text, extension not mapped; `.bin/.dat` etc. | No (unknown binaries are simply Other and never auto-opened) |

**Precedence notes:** a ZIP refined as APK/MSIX/JAR → Apps (precedence over Archives/Documents); OOXML/ODF/EPUB → Documents; PE/ELF/MSI/APK/script extension → Apps even if content sniff is unknown or mismatched. Profiles (`.mobileconfig`), registry files, and shortcut-like formats are Apps/flagged. The extension map is a bundled data file reviewed with the test corpus; changing it requires a test update.

### 4.3 Dangerous-type policy

- **Warning required on send queue:** if the sender's selected files include any dangerous extension/content, the queue shows the danger card listing extensions. The sender may still send; the receiver is the consent gate.
- **Second confirmation on receiver:** the manifest review shows the danger card with the list of risky extensions and the count of flagged files. The primary action changes to **Accept anyway** and opens a second explicit confirmation sheet listing the categories/extensions. The initial default focus is not on the risky accept; desktop Enter does not accept. Android obscured-touch filtering applies to both Accept controls.
- **Arrival-time gate (disclosed vs discovered danger):** Before Accept there are no bytes, so preflight classifies from the receiver's extension map unioned with sender `declared_flags`/`declared_category`/`declared_mime` hints. If that union has no dangerous bit, the file was presented as benign and no danger warning was shown. If the receiver's own sniff of arriving bytes (head sniff at first bytes; ZIP/container refinement at completion) later yields any dangerous bit, the file is **blocked before publish**: the receiver deletes all pending files for the session, sends `FileVerified{status=4}`, `Error{2015 DANGEROUS_CONTENT_DETECTED}`, `SessionComplete{FAILED}`, closes, and the UI explains that a file was not what its name said and was not saved. This abort happens as soon as the dangerous content is detected (first bytes) or at container refinement, whichever reveals it first; earlier verified/published files remain per protocol.
  - **Shadow-rename example:** `photo.jpg` whose bytes are a Windows PE: extension preview is Images and sender hints are benign (or omitted) → no warning at Accept → receiver head sniff sees PE → `FLAG_DANGEROUS_EXECUTABLE` → blocked, pending removed, session fails with 2015; nothing from that file is saved.
  - **Disclosed danger is not blocked:** `.exe`, `.apk`, `.ps1`, macro-enabled `.docm`, `.iso`, `.html`/`.svg`, etc. carry a dangerous bit from the extension (and/or sender `declared_flags`) at preflight, so the danger card and second confirmation were shown and the file is in the disclosed set. The receiver still applies its own category/flags on arrival (dangerous → Apps or flagged Documents/Images as per §4.2), and the file is never executed, opened, extracted, or auto-accepted.
  - **Category-only mismatch (no danger):** if arrival sniff yields a different category without any dangerous bit (for example a PNG named `.jpg`, or a ZIP refined to OOXML/ODF/EPUB → Documents), no new confirmation is needed; the file is routed to the sniffed category's destination and the completion summary shows the actual folder.
- **Never auto-accepted:** future auto-accept rules (P1) MUST exclude any manifest containing `dangerous` flags. Desktop notification actions never accept dangerous manifests; the notification offers **Review** only.
- **Never executed/opened/installed/extracted:** after delivery, Liora only opens the destination folder. Arrows/Open-folder buttons never pass the file to an application on the user's behalf.
- **Mark-of-the-Web (Windows):** all published files on NTFS receive `Zone.Identifier` ADS (`ZoneId=3`, `HostUrl=liora://local`, `ReferrerUrl=` empty) before publish. If the destination filesystem has no ADS support (FAT/exFAT), the write is skipped and the UI/diagnostics note it; the danger warning still stands.

---

## 5. Manifest Validation and Filename Sanitization

### 5.1 Structural validation (reject manifest with `INVALID_MANIFEST`)

- Entry count 1–10,000; files + directories = total entries; aggregate manifest encoding ≤ 4 MiB; indexes contiguous in order; no duplicate index.
- `relative_path`: valid UTF-8; byte length 1–1,024; no NUL; split on `/` (and treat `\` as a separator for safety); at most 32 non-empty components; each component ≤ 255 UTF-8 bytes; **reject** any empty component, `.` or `..` component, leading/trailing separator, drive prefix (`X:`), UNC/leading `\\`, or absolute path. These are structural attacks, not names to “fix.”
- `kind` is file (1) or directory (2); directory has `size=0`, `part_count=0`; file has `size` and `part_count` matching `ceil(size / 4,194,304)`; `sum(file sizes) == total_bytes` with overflow-checked addition; `declared_mime` length ≤ 127 bytes; `declared_flags` is an arbitrary `u32` hint (never grounds for rejection; unknown bits count as disclosed danger at preflight and are ignored otherwise); paths decoded as UTF-8, not percent-decoded.
- Sender UI also prevents creating such paths; rejection on receiver is always enforced server-side.

### 5.2 Lexical component sanitization (safe names within validated structure)

Applied by the receiver to every path component before use on disk. The **display name** is derived separately by stripping control/bidi characters; it is never used directly as a filesystem path.

1. **Control and invisible formatting characters:** replace U+0000–U+001F, U+007F–U+009F with `_`; remove bidi/format controls U+061C, U+200E, U+200F, U+202A–U+202E, U+2066–U+2069, U+200B–U+200D, U+FEFF, U+00AD. (Zero-width joiners are removed even in emoji sequences; names remain valid UTF-8.)
2. **Windows-incompatible characters (on Windows, and Android SAF for safety):** replace `< > : " | ? *` and stray `\`/`/` with `_`.
3. **Trailing dots/spaces:** trim trailing `.` and space characters (Windows and Android; on Linux only control characters are replaced, but trailing dots/spaces are harmless and preserved unless a collision arises; for cross-platform consistency the sanitizer trims them on all platforms and documents the mapping).
4. **Windows reserved device names:** if the component's base (portion before the first dot, trimmed, case-insensitive) is `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, `COM¹`, `COM²`, `COM³`, `LPT¹`, `LPT²`, `LPT³`, prefix `_`.
5. **Empty result:** if a component becomes empty, `.`, or `..`, replace with `file`/`folder` + `_` + first 8 hex of SHA-256(original component + entry index).
6. **Length cap:** if a component exceeds 255 UTF-8 bytes (or 255 UTF-16 code units on Windows), truncate at a grapheme boundary, preserving the final extension when reasonable, and append `~<8 hex of SHA-256(original)>` before the extension. Re-check trailing dots/spaces and reserved names after truncation.
7. **Unicode:** no general normalization is applied to path bytes (names are displayed/stored as valid UTF-8); collision comparison normalizes to NFC for comparison only. Linux comparison is case-sensitive; Windows and Android are case-insensitive; collisions are resolved regardless of case on all platforms for portability (decision: always use case-insensitive comparison for collision suffixing).
8. **Temp-pattern prefix guard:** if a component's lowercased name begins with `.liora-part-`, prefix it with `_` so delivered files can never match cleanup patterns (§7, §9).

### 5.3 Collision policy

- **Never overwrite silently.** If `name.ext` exists in the destination directory, try `name (1).ext`, `name (2).ext`, … up to 10,000, then `name (random8).ext`. Hidden dotfiles: `.env` → `.env (1)` (suffix at end); multi-extension `archive.tar.gz` → `archive.tar (1).gz` (before last extension) or `archive.tar.gz (1)`; choose **before the final extension**: `stem (n).ext` where `stem` is everything before the last dot (empty stem `.env` → `.env (n)`).
- **Directories:** if a required directory component exists as the wrong type (file) or as a collision, create a unique directory (`name (n)`) using the same rule; subsequent files under that same source directory map to the same resolved destination directory (one resolution per source directory path, kept in the planning map).
- **Atomic race resolution:** final publish always uses no-replace semantics (O_EXCL/`RENAME_NOREPLACE`/Windows rename without replace/MediaStore insert/SAF create-new). If the name was taken between preflight and publish, increment and retry; never replace.
- **Case-insensitive check:** collision suffixing avoids names differing only by case even on case-sensitive filesystems, so a folder sent from Linux behaves the same on Windows.

---

## 6. Destination Planning and Preflight

Computed after manifest validation, before showing Accept:

1. **Category preview:** classify each file for the manifest-review preview from metadata only: receiver extension classification unioned with sender advisory hints (`declared_category`, `declared_mime`, `declared_flags`); precedence extension → `declared_category` → Other. Before Accept there are no file bytes, so the review labels categories and counts as **“based on file names and sender hints.”** The preview destination is not a guarantee: final category and flags are computed by the receiver from content on arrival (§4.1) and the destination path is fixed when the pending file is placed/published.
2. **Free space:** per preview destination volume, required = sum of file sizes routed to that volume + margin `max(512 MiB, 5% of that volume's file bytes)` (round up). Check with `GetDiskFreeSpaceExW` (Windows), `statvfs` (Linux), `StatFs`/`StorageStatsManager` (Android). If any preview target volume lacks space, Accept is disabled; UI shows required vs available and the name of the folder/category. Because arrival sniff can move a file to another category/volume, free space and permissions are re-checked at commit for the final destination; a failure there is a normal storage failure (`FileVerified{status=3}`, session failed).
3. **Permission/availability:** destination roots exist/creatable; Windows Known Folders accessible; Android SAF URI grant valid and writable; primary storage mounted. No writes during preflight.
4. **Danger summary:** disclose every file whose preview flags have any bit in `FLAG_DANGEROUS_MASK`, computed as receiver extension flags ∪ sender `declared_flags` (any unknown declared bits are treated conservatively as dangerous for the warning). The list shows risky extensions/reasons and count. Any disclosed danger forces the **Accept anyway** path with a second explicit confirmation and is recorded as “disclosed danger” for the arrival gate (§4.3).
5. **Name plan:** precompute sanitized relative paths, resolved collision names/directory map in memory for UI preview, not persisted; publish re-checks atomically.
6. **Empty entries:** count directories; preview summary; directories carry no content, so they are created at the end of a successful session (or as parents of published files), never before Accept.

Preflight cannot catch every runtime failure (disk fills from another process, media removed, permission revoked, sniffed category changing the destination). Those fail closed at runtime with cleanup and clear UI codes. The completion summary always reports the actual saved folders.

---

## 7. Temp Files and Atomic Publish

### 7.1 Common lifecycle

1. Receiver accepts → preview destinations are computed from metadata (§6). No temp file, MediaStore row, or destination directory exists yet.
2. Each file gets a pending destination handle lazily when its first part arrives (or `FileComplete` for a zero-byte file). Before creating the pending handle, the receiver runs the head sniff on the first bytes (§4.1) and applies the arrival-time gate (§4.3). If the head sniff reveals dangerous content that was not disclosed, the session aborts immediately (2015); no pending handle for that file is created.
3. The pending handle is placed under the provisional destination from the receiver's own classification (head sniff, else extension, else Other). Parts are written to the pending file at their offsets. `PartAck{OK}` is sent after part hash verification and write completion.
4. When all parts are verified and `FileComplete` root matches, the receiver runs the final classification before publish. For ZIP/OLE2 containers it reads the bounded head and central-directory hints back from the completed pending file to refine category and flags (§4.1). If refinement reveals dangerous content that was not disclosed at Accept, the arrival-time gate aborts the session (`FileVerified{status=4}`, `Error{2015}`, `SessionComplete{FAILED}`); all pending files are removed and previously published files remain per protocol.
5. If the final category differs from the provisional category without danger, the pending item is relocated before publish: same-volume rename into the final category directory (atomic under a temporary pending name); for a cross-volume or cross-collection change, a bounded stream copy to a new pending temp in the final destination re-verifying size and file root, then the old pending is deleted. Free space and permission for the final destination are re-checked here; failure is a normal storage failure. On Android, folder-only changes within Downloads update `RELATIVE_PATH`/MIME while `IS_PENDING=1`; collection changes use the copy fallback.
6. Publish finalizes the pending file in the commit pool: apply metadata (MOTW on Windows where supported), flush/`fsync`, close, atomic no-replace publish to the final name, then send `FileVerified{status=1}`.
7. Failure/cancel/grace expiry/arrival-gate abort: close and delete every pending item for the session (including app-owned pending MediaStore rows); never touch completed/published files.

### 7.2 Desktop (Windows and Linux)

- **Pending name pattern:** `<final-directory>/.liora-part-<session16hex>-<fileindex>-<random8hex>.tmp` (opened exclusively). It is in the same directory as the final target, guaranteeing same-volume atomic rename. It is hidden by the leading dot (Windows hidden attribute can also be set best-effort).
- **Windows write:** `CreateFileW` with `GENERATE_UNIQUE` semantics or `CREATE_NEW`; write parts with overlapped positional I/O; on verify, set `Zone.Identifier` ADS on the temp file; `FlushFileBuffers`; close; rename via `SetFileInformationByHandle(FileRenameInfo)` with replace disabled, looping name candidates on collision; if rename returns collision error, generate next `name (n).ext` and retry. No final path is ever opened for write.
- **Linux write:** `open` temp with `O_CREAT|O_EXCL|O_WRONLY|O_CLOEXEC`, mode `0600`; positional writes; `fdatasync`; `fchmod(0666 & ~umask)`; close; `renameat2(temp, final, RENAME_NOREPLACE)`; on `EEXIST` retry next candidate; if `ENOSYS`/unsupported, fallback `link(temp, final)` (fails `EEXIST` atomically) then `unlink(temp)`; `fsync` the parent directory at the end of publish (or once per directory per session). Any error triggers candidate retry or cleanup; no fallback to overwrite.
- **Long paths:** internal Windows paths use `\\?\` extended-length prefix; the 1,024-byte relative limit keeps paths within the 32,767-unit extended limit. Display strips the prefix.
- **Empty files:** temp file created, flushed, verified with empty-file root, renamed; no DATA parts.
- **Directories:** created recursively under the category root before file publish, with collision-resolved names; if creation fails, storage failure for affected files. Symlinks are never followed inside the destination root: the root is canonicalized once; created subdirectories are opened with no-follow semantics where available; if an existing path component is a symlink, storage failure (do not traverse) rather than following it.

### 7.3 Android — MediaStore standard mode

- For each file, Kotlin inserts a pending row into the appropriate collection on `MediaStore.VOLUME_EXTERNAL_PRIMARY`:
  - `Images`: `MediaStore.Images.Media.EXTERNAL_CONTENT_URI` / `getContentUri(VOLUME_EXTERNAL_PRIMARY)`; `RELATIVE_PATH = "Pictures/Liora/<relative dirs>/"`; MIME from receiver-sniffed/extension map (`image/jpeg`, …).
  - `Video`: `MediaStore.Video.Media...`; `RELATIVE_PATH = "Movies/Liora/<relative dirs>/"`.
  - `Audio`: `MediaStore.Audio.Media...`; `RELATIVE_PATH = "Music/Liora/<relative dirs>/"`.
  - `Documents`/`Archives`/`Apps`/`Other`: `MediaStore.Downloads.getContentUri(VOLUME_EXTERNAL_PRIMARY)`; `RELATIVE_PATH = "Download/Liora/<Category>/<relative dirs>/"`; MIME `application/pdf`, `application/octet-stream`, `application/vnd.android.package-archive`, `application/zip`, etc.
- Insert values include `DISPLAY_NAME` (sanitized candidate name), `MIME_TYPE`, `RELATIVE_PATH`, `IS_PENDING=1`. `openFileDescriptor(resolver, uri, "rw")` supplies a raw fd transferred to Rust. Parts are written positionally to that fd.
- **Publish:** after root+size verify, flush/`fsync` fd in commit pool, close fd, then update `IS_PENDING=0` via `ContentResolver.update` (Kotlin). Only then send `FileVerified{1}`. MediaStore makes the item visible and indexes media automatically. Read back the row's actual `DISPLAY_NAME`/`RELATIVE_PATH` after update for the completion summary (MediaStore may de-duplicate names by appending a suffix; it never overwrites an existing row on insert).
- **Failure/cancel:** close fd, `ContentResolver.delete(uri)` for pending rows. Never update `IS_PENDING=0` on failure. On app crash, pending rows owned by Liora remain with `IS_PENDING=1`; launch sweep deletes own pending rows (best effort: query pending rows in the collections with `IS_PENDING=1`; the app sees its own pending items).
- **Empty directories:** skipped in this mode; empty files are valid (insert, write 0 bytes, finalize).
- **Display names:** MediaStore requires `DISPLAY_NAME` be a plain filename; collision candidates are precomputed case-insensitively from manifest duplicates; MediaStore is authoritative for final de-duplication.
- **MIME types:** use receiver classification; unknown `application/octet-stream`; dangerous types still land in `Download/Liora/Apps` with appropriate generic MIME (e.g., `application/vnd.microsoft.portable-executable` or octet-stream); never trigger installation.

### 7.4 Android — SAF (optional Documents destination, Single-folder mode P1)

- Tree access via `ACTION_OPEN_DOCUMENT_TREE` + `takePersistableUriPermission`. Core computes relative paths (categories + folder subtree + sanitized filename); Kotlin executes `DocumentsContract` calls; file bytes go through file descriptors supplied by `openFileDescriptor` so Rust still writes directly.
- Directories: `DocumentsContract.createDocument(resolver, parentDocUri, DocumentsContract.Document.MIME_TYPE_DIR, dirName)`; find-or-create by listing children (name collision resolved by ` (n)`). SAF providers may return a different display name; use the returned document URI and display name.
- **Pending temp:** create a temp document `.liora-part-<session16hex>-<index>-<random8hex>.tmp` in the final directory; write via fd; verify; flush; then `DocumentsContract.renameDocument(resolver, tempUri, finalName)`.
  - If rename succeeds and final display name matches (provider may auto-suffix on collision; accept provider result, verify not overwriting), send `FileVerified`.
  - If the provider cannot rename (`UnsupportedOperationException`/null) or returns a different name, fallback: create final document with `createDocument`, `copyDocument` temp→final via bounded copy stream, confirm size, delete temp; only after copy completes send `FileVerified`. **Caveat:** on such providers the final document is visible while the provider-side copy runs (no pending flag in SAF); this is documented in Settings/diagnostics. Default Documents destination (MediaStore Downloads) avoids this caveat.
  - On failure delete temp and any partially created final document.
- **Empty directories:** created under the `Other` category root in Single-folder mode; in SAF Documents override, empty dirs that belong to the document subtree are created if they contain/precede documents; standalone empty dirs are skipped if the provider forbids or fails (not fatal, report count).
- **Orphan sweep:** recursively list the chosen tree (depth ≤ 32) for names starting `.liora-part-`; delete own temp docs older than threshold or on launch when no session can own them.

### 7.5 Launch sweep and manual cleanup

- **On app start (after core init, before any new transfer):**
  - Desktop: sweep all registered destination roots (default Liora directories that exist + Single-folder/custom roots from settings) for files matching `.liora-part-*` with the exact Liora pattern; delete them (a fresh process owns no live session, so all are orphans). Do not traverse symlinks; skip anything not matching the pattern; cap traversal depth 32 and report errors silently to diagnostics.
  - Android MediaStore: query own pending rows (`IS_PENDING=1`) in Images/Video/Audio/Downloads collections and delete them; SAF trees: remove `.liora-part-*` temp documents.
- **Periodic/age-based cleanup:** Settings → Storage → **Clean incomplete transfers now** (default age 24 h, configurable 1–168 h) removes matching pending artifacts older than the threshold in registered roots; used for artifacts missed by a crashed sweep or custom roots added later.
- **Uninstall:** Android removes app-private data, pending rows become inaccessible/invalid; public delivered files remain. Windows uninstaller removes app files, shortcuts, firewall rule, context-menu registration, and asks whether to remove app settings/trusted devices; received files are never touched. Linux package removal leaves user config unless purged; user files untouched.

---

## 8. App-Private State Details

- Desktop settings: `%LOCALAPPDATA%\Liora\settings.json` (Windows) / `$XDG_CONFIG_HOME/liora/settings.json` (Linux), written atomically (temp + rename), mode 0600. Contains only settings listed in §2. Destination roots for Single-folder/SAF overrides are included.
- Trust store: `trust.json` with entries `{public_key_bundle, alias, phrase, first_trusted_utc}` and an HMAC-SHA-256 integrity tag keyed by the wrapped local integrity key. Failed tag → empty store + Security Center warning (fail closed).
- Android: DataStore Preferences for settings; wrapped identity + trust entries in app-private files. `android:allowBackup="false"`, `android:fullBackupContent="false"`, `android:dataExtractionRules` excluding all domains (cloud-backup and device-transfer). No external storage access except MediaStore/SAF APIs.
- **No persisted:** file names, paths of received files (except destination root choices in settings), manifests, transfer queue, transfer history, session activity, IP/MAC addresses, Radar hosts, QR/code values, keys in plaintext, or logs by default.
- Optional redacted diagnostics log: off by default; enables only event codes/timings/byte counts; capped 2 MB; user-initiated export; never includes names, codes, keys, IPs, hostnames.

### 8.1 Uninstall / reset behavior

- **Reset identity (Security):** deletes wrapped identity keys and the trust store, closes/revokes all sessions and offers, generates a fresh identity, and keeps settings (theme, storage roots) and already delivered files.
- **Reset all app data (About & Settings):** after an explicit confirmation, clears settings, trust store, keys, and diagnostics, cleans any pending temp items, then exits/reinitializes as first run. Already delivered files are never deleted.
- **Pending files:** cleaned by the launch/reset sweep before reset completes.
- **Uninstall:** does not delete delivered files in public folders (standard OS behavior, documented in Help).

---

## 9. Edge Cases

| Situation | Behavior |
|---|---|
| File name only differs by case or Unicode normalization | Collision suffix ` (n)` applied; case-insensitive comparison on all platforms |
| Duplicate entries in manifest (same relative path) | Both accepted structurally; second file gets collision suffix at destination |
| Destination directory path component exists as a file | Create unique directory component `name (n)`; map source dir to resolved destination dir |
| File larger than destination filesystem limit | Preflight or write failure → `STORAGE_FAILED`; pending removed; UI explains |
| Disk fills during transfer | Write error → stop, fail session, delete pending; already published files remain |
| Destination root deleted/unmounted mid-transfer | Write/commit failure → pending cleaned best effort, session failed, UI guidance |
| Pending file survives crash | Launch sweep removes; no final partial file exists |
| Symlink inside destination tree | Never followed; if any resolved destination component is a symlink, storage failure for the affected target (fail closed, no traversal) |
| Symlink in incoming manifest/folder | Sender skips it during selection; receiver treats manifest as plain file/dir only; no symlink creation |
| Source file deleted/changed before read | `FILE_CHANGED` / read error; session fails, no final file |
| Zero-byte file / empty folder | Empty file published normally; empty folder created under Other (desktop/SAF) |
| `.liora-part-` prefix in user's real filename | Sanitizer rule: any path component whose lowercased name begins with `.liora-part-` is prefixed with `_` (e.g., `_.liora-part-abc.tmp`), so a received final filename can never match temp cleanup patterns |
| User file inside destination root happens to match temp pattern | Cleanup only touches files matching `.liora-part-<16hex>-<digits>-<8hex>.tmp`; sender sanitizer prevents incoming final names matching this prefix pattern, so no delivered file is deleted |
| Windows FAT/exFAT destination | MOTW skipped with note; temp/rename still works (atomicity per filesystem guarantees; rename no-replace supported) |
| Android Documents SAF provider lacks rename | Copy fallback with caveat; default MediaStore Downloads unaffected |
| Dangerous content discovered on arrival despite benign manifest | Receiver aborts as soon as its own sniff finds undisclosed dangerous flags (head sniff or container refinement before publish), deletes all pending files, sends `FileVerified{status=4}`, `Error{2015 DANGEROUS_CONTENT_DETECTED}`, `SessionComplete{FAILED}`; UI explains the file was not saved; earlier published files remain |
| Disclosed dangerous files accepted anyway | `.exe`, `.apk`, `.ps1`, macro `.docm`, `.iso`, `.html`/`.svg` pass preflight with danger card and second confirmation; receiver still sniffs, places dangerous files in Apps (or flagged Images/Documents per §4.2), never executes/opens/extracts/auto-accepts, MOTW where supported |
| Preview vs final category | PNG named `.jpg` and ZIP refined to OOXML/ODF/EPUB route to sniffed category; preview copy says “based on file names and sender hints” and completion summary shows actual saved folder; cross-volume/collection relocation never overwrites and re-verifies root |

**Temp-pattern protection in sanitizer:** any component whose lowercase name matches `^\.liora-part-` is prefixed with `_` (so received user files cannot collide with Liora cleanup patterns).

---

## 10. Verification Plan (summary; full matrix in doc 11)

| Area | Tests |
|---|---|
| No content in app storage | Before/after directory audit of app-private dirs after full transfers, failures, cancels, and crashes; only keys/settings/trust/diagnostics allowed |
| Path safety | Hostile path corpus: `../`, `..\\`, `/abs`, `C:\\x`, `\\\\server\\share`, `file.txt:ads`, `CON`, `NUL.txt`, `COM1`, trailing dots/spaces, bidi/control names, 1,024-byte paths, 33 components, 256-byte components, NUL, invalid UTF-8; expected reject/sanitize outputs; before/after audit that nothing escapes roots |
| Type classification | Corpus of every listed family plus renamed files (`photo.jpg` = PE, `doc.pdf` = ZIP, `readme.txt` = HTML, macro-enabled Office, APK, ELF, scripts, disk images); verify category, danger flags, second-confirm flow, and arrival-time abort for hidden dangerous content |
| Collision | Pre-existing files/dirs, case-only differences, duplicate manifest paths, concurrent external creation between preflight and publish; no overwrite; ` (n)` monotonic |
| Atomicity | Kill process / power-loss simulation during write, before/after flush, during publish; final file either absent or complete+verified; cleanup removes pending |
| Destinations | Windows Known Folder relocation, long paths, FAT/exFAT MOTW skip; Linux XDG overrides; Android MediaStore pending visibility/indexing, SAF rename supported/unsupported providers, permission revoked |
| Free space | Mock/real near-full volumes; margin formula; multi-volume categories; preflight disables Accept; runtime ENOSPC cleanup |
| Cleanup | Seed temp/pending artifacts + unrelated user files; launch sweep and manual age sweep delete only matching Liora artifacts; age thresholds 1–168 h |
| Folder structure | Mixed-type folder → per-category trees preserve relative paths and folder root; empty dirs land under Other (desktop) and are skipped on MediaStore |
| Backup/uninstall | Android backup excludes app data; uninstall leaves delivered files, removes app data per OS; Windows uninstaller removes integration and optionally settings |

---

*End of `08_STORAGE_AND_SORTING.md`.*
