# Liora Documentation Index

**Liora — “Yours alone. Nearby.”** Private, direct file transfer for Android, Windows, and Linux.

Developer and maintainer: **Ayush Gupta**. Official source, releases, and updates will live in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora).

This folder contains the complete v1.0 documentation set (documents 00–14) plus the brand identity pack in [`../brand/`](../brand/) (open [`../brand/README.md`](../brand/README.md) or [`../brand/brand-board.html`](../brand/brand-board.html)).

> **Status:** all documents are **Draft v1.0 — for approval** (dated 2026-12-19/20). The brand pack and export pipeline are complete; application code, CI, installers, and signed artifacts are not built yet. No placeholders are acceptable in a public release; open product-owner inputs are listed in doc 00 §11 and doc 13 §5.

---

## 1. Document Map

| # | Document | What it owns | Primary audience | Status |
|---|---|---|---|---|
| 00 | [`00-IMPLEMENTATION_PLAN.md`](00-IMPLEMENTATION_PLAN.md) | Master plan: scope, locked decisions D-01–D-13, phases M0–M5, gates G1–G5, budget, top risks, product-owner decisions | Everyone; read first | Draft v1.0 — for approval |
| 01 | [`01_PRODUCT_REQUIREMENTS.md`](01_PRODUCT_REQUIREMENTS.md) | Functional requirements (`FR-*`), non-functional requirements (`NFR-*`), priority tables P0/P1/P2, success metrics | Product, engineering, QA | Draft v1.0 — for approval |
| 02 | [`02_BRAND_IDENTITY_AND_MOTION.md`](02_BRAND_IDENTITY_AND_MOTION.md) | “The Seal and the Spark,” palette, typography, lockups, motion signatures A1–A8, asset ownership/rename procedure | Design, frontend, brand | Draft v1.0 — working brand pending clearance |
| 03 | [`03_UX_UI_SPECIFICATION.md`](03_UX_UI_SPECIFICATION.md) | Flows A–F, screen-by-screen specs, copy, error catalogue, accessibility, UI acceptance checklist | Design, frontend, QA | Draft v1.0 |
| 04 | [`04_SYSTEM_ARCHITECTURE.md`](04_SYSTEM_ARCHITECTURE.md) | Repository/component layout, Rust core crates and traits, ports, persistence, failure handling, baseline ADRs | Engineering | Draft v1.0 |
| 05 | [`05_SECURITY_ARCHITECTURE.md`](05_SECURITY_ARCHITECTURE.md) | Cryptography, identity/trust, key management, permissions, firewall, threat matrix T-01–T-26, supply chain, disclosure | Security, engineering, QA | Draft v1.0 — for approval |
| 06 | [`06_PROTOCOL_SPECIFICATION.md`](06_PROTOCOL_SPECIFICATION.md) | Normative `liora/1` wire contract: offers, QR/SPAKE2/trusted modes, TLS/exporter binding, consent, tickets, resume, frames, errors, test vectors TV-01–TV-10 | Core engineering, security review, interop | Draft v1.0 — for approval |
| 07 | [`07_TRANSFER_PERFORMANCE.md`](07_TRANSFER_PERFORMANCE.md) | Transfer engine, part/credit/resume mechanics, memory/I/O budgets, speed targets, benchmark methodology W1–W6 | Core/performance engineering, QA | Draft v1.0 — for approval |
| 08 | [`08_STORAGE_AND_SORTING.md`](08_STORAGE_AND_SORTING.md) | Destination tables per OS, sanitizer, content classification, dangerous-type policy and arrival gate, atomic publish, cleanup, storage verification | Core engineering, QA, privacy review | Draft v1.0 — for approval |
| 09 | [`09_DISCOVERY_AND_LAN_RADAR.md`](09_DISCOVERY_AND_LAN_RADAR.md) | mDNS `_liora._tcp.local.` and UDP 43872 fallback, visibility/socket lifecycle, Radar scope guard, permitted probes, OUI, sanitization | Core engineering, QA, security review | Draft v1.0 — for approval |
| 10 | [`10_AUTOMATION_AND_FEATURES.md`](10_AUTOMATION_AND_FEATURES.md) | Feature catalogue and P0/P1/P2 gate; trusted reconnect, auto-accept rules, armed trusted receive, launch-at-login, auto-open, P2 candidates | Product, engineering, QA | Draft v1.0 — for approval |
| 11 | [`11_TEST_AND_SECURITY_VERIFICATION.md`](11_TEST_AND_SECURITY_VERIFICATION.md) | Release gates and DoD, test levels/matrix/corpora, protocol/storage/Radar/automation tests, fuzzing, external review scope, evidence/severity | QA, security, release management | Draft v1.0 — for approval |
| 12 | [`12_BUILD_RELEASE_AND_SIGNING.md`](12_BUILD_RELEASE_AND_SIGNING.md) | Toolchains, build entry points, artifact names/versioning, CI/CD, packaging details, signing/key custody, release process and checklist | Build/release engineering, maintainer | Draft v1.0 — for approval |
| 13 | [`13_RISKS_AND_DECISIONS.md`](13_RISKS_AND_DECISIONS.md) | Consolidated ADRs (ADR-0001–ADR-0017), locked decision map, risk register R-01–R-30, open product-owner decisions, change log | Everyone | Draft v1.0 — for approval |
| 14 | [`14_PRIVACY_SECURITY_AND_USER_GUIDE.md`](14_PRIVACY_SECURITY_AND_USER_GUIDE.md) | User guide and troubleshooting; privacy policy; security policy and reporting; credits/licensing/notices | End users, security researchers, legal review | Draft v1.0 — for approval; user-facing policies to be reviewed before public release |
| — | [`LOCALIZATION.md`](LOCALIZATION.md) | Localization readiness: Android ARB setup, localized strings, remaining hard-coded strings, Hindi plan, desktop localization status | Engineering, localization, QA | Current status note |

Brand pack and tooling:

| Resource | Purpose |
|---|---|
| [`../brand/README.md`](../brand/README.md) | Brand pack guide: board, source assets, export manifest, regeneration, licensing |
| [`../brand/brand-board.html`](../brand/brand-board.html) | Single-file, offline animated brand reference (System / Full / Reduced motion) |
| [`../brand/tokens.json`](../brand/tokens.json) | Single source of truth for colors, typography, shape, spacing, logo geometry, motion, and metadata |
| [`../brand/exports/`](../brand/exports/) | Generated Android adaptive icon layers/Play icon, Windows `liora.ico`, Linux hicolor PNGs, transparent PNG set |
| [`../brand/tools/`](../brand/tools/) | Reproducible `build-brand.cjs` and `export-assets.cjs` generators |
| [`../README.md`](../README.md) | Project overview, status, repository layout, build/release summary, licensing note |

---

## 2. Reading Order

1. **New to Liora:** [`../README.md`](../README.md) → doc 00 §1–§4 → doc 01 §1–§3 → doc 03 §3 (flows) → doc 14 §2 (user guide).
2. **Product/design:** doc 00 → doc 01 → doc 02 + brand pack → doc 03 → doc 10 → doc 14.
3. **Core/protocol engineering:** doc 04 → doc 05 → doc 06 (authoritative wire contract) → doc 07 → doc 08 → doc 09 → doc 10.
4. **Security review/threat modeling:** doc 05 (incl. T-01–T-26) → doc 06 → doc 08 §4/§7 → doc 09 §3–§4 → doc 10 §4 → doc 11.
5. **QA/release:** doc 11 → doc 12 → doc 13 → doc 00 §8–§9.

The reading order is a guide, not a dependency hierarchy. Where documents overlap, the ownership rules in §3 apply.

---

## 3. Cross-Document Conventions and Authority

### 3.1 Normative ownership

| Topic | Authoritative document |
|---|---|
| Locked product decisions, scope, phases, gates, budget | Doc 00 (§2, §5, §8, §9); tracked in doc 13 |
| Requirements and priorities (`FR-*`, `NFR-*`, P0/P1/P2) | Doc 01; feature details and automation gates in doc 10 |
| Brand identity, tokens, motion patterns | Doc 02; machine-readable values in `brand/tokens.json`; asset/export procedure in `brand/README.md` |
| Flows, screens, user-facing copy, error display IDs, accessibility | Doc 03 |
| Component boundaries, ports, dependency direction, baseline ADRs | Doc 04; ADR log indexed in doc 13 |
| Cryptography, key management, permissions, threat matrix | Doc 05 |
| Wire protocol, state machines, message schemas, error/close codes, test vectors | Doc 06 (`liora/1`) — no other doc may redefine wire behavior |
| Transfer engine mechanics, buffers, flow control, performance methods | Doc 07 |
| Storage destinations, path/name sanitizer, classification, dangerous-content gate, commit/cleanup rules | Doc 08 |
| Discovery format/lifecycle and LAN Radar scope/probes | Doc 09 |
| Verification strategy, release gates/evidence, fuzzing/lab scope, external review | Doc 11 (release gate definitions originate in doc 00 §8) |
| Build, CI/CD, packaging, signing, key custody, release checklist | Doc 12 |
| Active risks, ADR decisions, open product-owner decisions | Doc 13; owner decisions also listed in doc 00 §11 |
| User guide, privacy policy, security policy/reporting, credits | Doc 14 |

If two documents conflict, the more specific/authoritative document above wins and the other document is corrected in the same change. Locked decisions change only through an ADR in doc 13 (and doc 00 §2 if product-level). Protocol changes update doc 06, test vectors, and compatibility notes together.

### 3.2 Identifiers and requirement conventions

- **Priority:** `P0` (required for v1.0 on Android + Windows; Linux parity at M5), `P1` (strongly desired v1.x; may ship in v1.0 only after P0 gates pass), `P2` (later/exploratory; requires its own ADR).
- **Requirements:** `FR-<AREA>-<NN>` functional, `NFR-<AREA>-<NN>` non-functional, `UX-<AREA>` error/UX display IDs, `T-01..T-26` threats, `TV-01..TV-10` protocol test vectors, `ADR-0001..ADR-0017` decisions, `D-01..D-13` locked product decisions, `R-01..R-30` risks, `G1..G5` quality gates, `M0..M5` milestones/phases.
- **Protocol constants and versions:** wire major `liora/1`; ALPN `liora-ctrl/1` / `liora-data/1`; TLS exporter context `liora/1`; TCP default port `43871` (ephemeral fallback); mDNS `_liora._tcp.local.` on UDP `5353`; UDP fallback port `43872`; offer TTL `30 s`; `PART_SIZE = 4_194_304`; manifests ≤10,000 entries / ≤4 MiB aggregate; `TRUSTED_RECEIVE_WINDOW_MS = 300_000`; capability bits `CAP_RESUME = 0x0000_0001`, `CAP_TRUSTED_RECONNECT = 0x0000_0002`; pairing mode values `QR=1`, `CODE=2`, `TRUSTED=3`; dangerous flag mask `FLAG_DANGEROUS_MASK = 0x7F`; undisclosed-danger error `2015 DANGEROUS_CONTENT_DETECTED` with `FileVerified{status=4}`.
- **Dates and versions:** document dates use ISO `YYYY-MM-DD`; protocol/app versions follow doc 06 §2 and doc 12 §4.

### 3.3 Brand, privacy, and offline wording (must stay consistent)

- Name **Liora** (lee-OR-ah, /liˈɔːrə/), from Hebrew *or*, “my light”; tagline **“Yours alone. Nearby.”**; descriptor “Private, direct file transfer for Android, Windows & Linux.”
- Official source, releases, and updates: **the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora)**. Never name a mirror or store as official.
- **No telemetry, no background update checks, no WAN code path in v1.0.** The app makes one foreground request to GitHub's Releases API when it opens (an "Update available" card may appear on Home); otherwise updates are explicit, downloaded manually from the official repository, and verified against signed artifacts/checksums.
- App-private persistence holds only wrapped identity keys, settings, optional trusted-device entries/rules, and (off by default) capped redacted local diagnostics. **Zero file content, previews, thumbnails, filenames, or transfer history in app-private storage.**
- Radar safety copy: **“Look, don't touch.”** and “Liora lists devices reachable on this network, whether or not they use Liora or store files. It never reads their data. Scan only networks you own or are allowed to check.”
- Delivered files are **not encrypted at rest by Liora**; at-rest protection relies on OS full-disk encryption. Trusted/automation features never bypass the receiver Accept gate for dangerous content or the arrival-time gate (`2015`).
- Developer and maintainer: **Ayush Gupta**; © 2026 Ayush Gupta. “Liora” is a working name pending trademark/domain clearance.

### 3.4 Size, links, and source-of-truth notes

- Documents are UTF-8 Markdown, one topic per file, zero-padded numeric prefix `NN_`. Links are relative within `liora/` (for example [`../brand/README.md`](../brand/README.md)).
- Tables and code fences are the preferred format for normative lists/messages; wire layouts in doc 06 are authoritative over any prose summary.
- Machine-readable brand values live only in `brand/tokens.json`; the platform constants (`tokens.rs`, `tokens.g.dart`) are generated from it during implementation.
- `docs/benchmarks/` and release evidence bundles described in doc 11 are produced during implementation/release; they do not exist yet.

---

## 4. Current State and Next Steps

| Area | State |
|---|---|
| Documents 00–14 | Complete drafts for approval; consistency-checked (no placeholders beyond explicitly tracked open inputs) |
| Brand identity pack (`brand/`) | Complete: 7 source SVGs, tokens, fonts + OFL, offline animated brand board, export scripts, raster/ICO/Android/Linux exports |
| Application code (`core/`, `desktop/`, `android/`, `installer/`, `ci/`) | Not started — Phase 0 toolchain setup and scaffolding begin after approval |
| Release artifacts (APK, Setup EXE, Linux packages) | Not built; no unsigned or signed public binaries exist yet |

**Open product-owner inputs before public release** (doc 00 §11, doc 13 §5): brand clearance authorization; store channels (deferred); project license model; signing ownership/custodians; first locales after English (baseline Hindi); external security review budget/vendor; Windows ARM64 timing; public GitHub repository URL, security contact mailbox, and final signing fingerprints.

---

## 5. Credits and Ownership

- **Developer and maintainer:** Ayush Gupta. **Copyright © 2026 Ayush Gupta.**
- Specification set authored for the Liora project; brand pack designed and generated with the project's reproducible scripts (see [`../brand/README.md`](../brand/README.md)).
- Bundled Sora, Manrope, and JetBrains Mono fonts are under the SIL Open Font License 1.1 (`brand/fonts/OFL-*.txt`); `opentype.js` is MIT-licensed (`brand/tools/LICENSE-opentype.txt`).
- No project-wide license for Liora's source code or binaries has been selected yet (doc 00 §11 item 3); no license is granted for Liora's own code beyond applicable law until one is published. Doc 14 §5 records third-party credits and will receive legal review before the first public release.
