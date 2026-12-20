# Liora — Brand Pack

**Liora** (lee-OR-ah, /liˈɔːrə/) — from Hebrew *or* (אוֹר, light), “my light.”
Tagline: **Yours alone. Nearby.**

Designed and developed by **Ayush Gupta** (developer and maintainer).
“Liora” is a working name pending trademark and domain clearance; the mark is designed to survive a rename (see `../docs/02_BRAND_IDENTITY_AND_MOTION.md` §8).

Official source, releases, and updates are delivered only through the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora). The Liora app is fully offline: v1.0 makes no background update check, sends no telemetry, and calls no cloud service. Any update is explicit, user-initiated, and verified against signed release artifacts.

---

## 1. Open the brand board

`brand-board.html` is a single-file, fully offline animated brand reference. Open it in any modern browser (Edge, Chrome, Firefox, Safari). It bundles its fonts locally (`fonts/*.woff2`), needs no network, and includes:

- Name story and pronunciation
- Logo construction, lockups, and don'ts
- Core color palette, gradients, semantic tokens, and 60/30/10 ratio
- Typography specimens and type scale
- Motion tokens and interactive animation signatures **A1 Ignite**, **A2 Seal**, **A3 Scan**, **A4 Beam → A5 Deliver**, **A6 Sweep**, **A7 Drift**, **A8 Shield**
- Choreography rules, asset library, developer credit, and update policy
- Motion toggle: **System → Full → Reduced** (reduced-motion CSS/JS behavior)

---

## 2. Source assets

All SVGs are clean vectors; wordmark glyphs are outlined (no font dependency at render time).

| File | Purpose | Notes |
|---|---|---|
| `liora-mark.svg` | Primary symbol “The Seal and the Spark” | Transparent background, Beam gradient; works on dark surfaces |
| `liora-mark-mono.svg` | Single-colour symbol | Uses `currentColor`; set `color` or CSS to recolor; for light surfaces, tray glyphs, monochrome small sizes |
| `liora-wordmark.svg` | Horizontal lockup | **Light backgrounds** (ink wordmark + Beam arcs + mini-spark i-dot) |
| `liora-wordmark-dark.svg` | Horizontal lockup | **Dark backgrounds** (white wordmark + Beam arcs + mini-spark i-dot) |
| `liora-stacked.svg` | Stacked lockup | Symbol above wordmark, for square/vertical placements |
| `liora-app-icon.svg` | App icon tile | Rounded dark tile with symbol; transparent corners |
| `liora-app-icon-mono.svg` | Thematic monochrome app icon | Single-colour tile with cut-out symbol (`currentColor`) |
| `tokens.json` | Design-token source of truth | Colors, gradients, semantic tokens, type scale, shape, spacing, logo geometry, motion tokens/easings/signatures, accessibility, platform notes, developer/update metadata |
| `fonts/` | Bundled web fonts | Sora, Manrope, JetBrains Mono variable WOFF2 + their SIL OFL 1.1 license files |
| `brand-board.html` | Offline animated brand board | Single file; references local SVGs and fonts |
| `exports/` | Generated raster/platform assets | See §3; regenerate with the script below |
| `tools/build-brand.cjs` | SVG generator | `node brand/tools/build-brand.cjs` (from repo root) |
| `tools/export-assets.cjs` | Raster/platform exporter | `node brand/tools/export-assets.cjs`; needs a local Chromium browser (Edge, Chrome, or Chromium) or `BROWSER_PATH` |

**Clear space:** 25% of the mark's visual bounding box on all sides. Never place the symbol inside another shape or add effects; use the mono SVG below 24 px.

**Do nots:** don't rotate/skew/stretch, recolor outside the palette, add drop shadows/outlines, re-space the arcs, place the light-background wordmark on dark backgrounds, rename to “LIORA”/“liora.”/“LioRa”, or substitute the i-dot with any other shape.

---

## 3. Generated exports

Run `node brand/tools/export-assets.cjs` after changing any source SVG. It renders transparent PNGs with headless Chromium and writes:

```
exports/
├─ png/
│  ├─ liora-app-icon-512.png
│  ├─ liora-mark-512.png
│  ├─ liora-wordmark-dark-1100x360.png
│  ├─ liora-wordmark-light-1100x360.png
│  ├─ liora-stacked-760x740.png
│  ├─ liora-mark-mono-navy-512.png
│  └─ liora-app-icon-mono-navy-512.png
├─ windows/
│  ├─ liora.ico                 # 16, 20, 24, 32, 40, 48, 64, 128, 256 px
│  └─ icon-<size>.png           # individual sizes
├─ linux/hicolor/<N>x<N>/apps/liora.png   # 16, 24, 32, 48, 64, 128, 256, 512 px
└─ android/
   ├─ ic_launcher-playstore-512.png        # store listing icon
   ├─ ic_launcher_foreground-432.png       # adaptive foreground (108dp @ xxxhdpi; 66dp safe zone content)
   ├─ ic_launcher_monochrome-432.png       # themed-icon alpha mask (white glyph, transparent)
   └─ ic_launcher_background-432.png       # solid #0B1020 background layer
```

**Notes for implementers**

- Android: wire `ic_launcher_foreground-432.png`, `ic_launcher_monochrome-432.png`, and `ic_launcher_background-432.png` into an adaptive icon XML (`mipmap-anydpi-v26`) with a `monochrome` layer for Android 13+ themed icons. Notification small icons use the mono symbol as a white alpha vector/drawable. A 512 px Play icon is included for store listings.
- Windows: installer/executable icon uses `exports/windows/liora.ico`; tray icons use the 16/20/24/32 PNG or ICO sizes; the window/header mark uses `liora-mark.svg` or the 256 px PNG.
- Linux: install `exports/linux/hicolor` into `share/icons/hicolor`; `.desktop` icon name `liora`; tray via the mono symbol or PNG theme sizes.
- Fonts: bundle Sora, Manrope, and JetBrains Mono (OFL 1.1) in the app; keep the license files in `fonts/OFL-*.txt` and surface them in About → Licenses. JetBrains Mono is used for codes, byte counts, and monospace UI.

**Generator sources:** `tools/src/Sora-600.ttf`, `tools/src/Manrope-600.ttf`, and `tools/opentype.min.js` are vendored solely for reproducible wordmark outlining/tagline generation; they are not required at runtime.

---

## 4. Token usage

`tokens.json` is the single source of truth. Generate platform constants instead of hand-copying values:

- Android → `tokens.g.dart`
- Desktop (Rust/egui) → `tokens.rs`

Key groups: `brand` (names/tagline/developer), `color` (core palette, gradients, semantic dark/light), `typography` (families, weights, scale), `shape`, `spacing`, `logo` (construction, assets, don'ts), `motion` (tokens, easings, signatures A1–A8, rules), `accessibility`, `platform`, and `meta`/`project` (version, developer, update source, policy).

Never ship a build with values that disagree with `tokens.json`.

---

## 5. Licensing and credits

- **Brand identity, name, logo, and artwork:** © 2026 Ayush Gupta. Working identity pending trademark/domain clearance; all rights reserved until clearance and an explicit license decision (see `../docs/00-IMPLEMENTATION_PLAN.md` D-11).
- **Fonts:** Sora, Manrope, and JetBrains Mono are licensed under the SIL Open Font License 1.1; license texts are bundled in `fonts/OFL-Sora.txt`, `fonts/OFL-Manrope.txt`, and `fonts/OFL-JetBrainsMono.txt`.
- **Generator code** (`tools/*.cjs`) and the vendored `tools/opentype.min.js` are build-time helpers only. `opentype.js` is MIT-licensed (Copyright © 2020 Frederik De Bleser; license text in `tools/LICENSE-opentype.txt`).

For full brand rules, rationale, motion specifications, and accessibility requirements, see `../docs/02_BRAND_IDENTITY_AND_MOTION.md` and `../docs/03_UX_UI_SPECIFICATION.md`.
