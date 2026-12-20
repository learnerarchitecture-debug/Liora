# Liora — Brand Identity and Motion System

| Field | Value |
|---|---|
| Document | `02_BRAND_IDENTITY_AND_MOTION.md` |
| Status | Draft v1.0 — working brand pending clearance |
| Date | 2026-12-19 |
| Related assets | `liora/brand/` — `liora-mark.svg`, `liora-mark-mono.svg`, `liora-wordmark.svg`, `liora-wordmark-dark.svg`, `liora-stacked.svg`, `liora-app-icon.svg`, `liora-app-icon-mono.svg`, `tokens.json`, `brand-board.html`, `fonts/`, `exports/`, `tools/`, `README.md` |

---

## 1. Name and Story

### 1.1 Name

**Liora** — pronounced **lee-OR-ah** (/liˈɔːrə/).

- **Root:** Hebrew *or* (אוֹר) — “light” — carried in the name *Liora* (ליאורה), “my light.”
- **Meaning for the product:** “the light that is yours alone” — your files travel as a direct beam between sender and receiver, owned by no one else.
- **Tagline:** **Yours alone. Nearby.**
- **Descriptor line:** *Private, direct file transfer for Android, Windows & Linux.*
- **Short store subtitle:** *Encrypted nearby file transfer. No cloud.*
- **Pronunciation guidance for voice/onboarding:** “lee-OR-ah — your own light, nearby.”

### 1.2 Why this name works

| Criterion | Fit |
|---|---|
| Short and memorable | Three light syllables, five letters, open vowel ending; easy to type and say across languages |
| Modern | Warm, human, contemporary tech cadence; reads as both a name and a product |
| Relevant | “My light” maps to a private personal beam: light travels directly, and only the paired device sees it |
| Extensible | Works as app name, protocol name “Liora Beam”, CLI `liora`, brand family |
| Not descriptive/literal | No generic transfer/cloud term; distinct from “send/share/drop” naming and open to a strong visual identity |

> **Clearance note (P0-02):** “Liora” is the working brand, not a legal guarantee. Before any public store listing or domain purchase, complete a trademark search in the relevant software classes (Nice 9 and 42) in target jurisdictions and check domain/handle availability. Internal development proceeds under this name. If clearance fails, the rename is a token/asset swap (see §8), not an architecture change. Brand token namespace is `liora.*`; no user-visible text or package ID is hard-coded outside the brand/config layer where practical.

### 1.3 Brand personality

**Quietly confident. Exact. Warm. Never alarmist.**

| We are | We are not |
|---|---|
| Calm and clear about security | Fear-mongering or paranoid |
| Fast and precise | Hyper-technical or cold |
| Private by default | Secretive or shady |
| Human and warm | Cute/childish or corporate-bland |
| Honest about limits | Claiming “unhackable” or “military-grade” |

**Voice rules**
- Say what happens and what to do next. Short sentences. Active voice.
- Name the protection plainly: “Encrypted and direct” / “Pairing code expired” — no jargon unless the user opens details.
- Never claim absolute security. Say “Only the paired device can join this transfer” rather than “100% unhackable”.
- No blame. Errors describe the state and the recovery action.

**Copy examples**

| Situation | Copy |
|---|---|
| Idle Home | **Send it. Nothing else leaves.** / “Direct, encrypted, device to device.” |
| Create offer | **Show this to the other device** / “Code works once and expires in 30 seconds.” |
| Expired | **Code expired** / “For your privacy, codes last 30 seconds. Generate a new one to continue.” |
| Consumed | **Code already used** / “This pairing has been claimed. Show a new code to connect another device.” |
| Rate limited | **Too many tries** / “This code is locked. Generate a new code — it only takes a second.” |
| Verify | **Check this matches on both devices** / “amber-fox-42” |
| Manifest accept (dangerous type) | **This file can run programs on Windows** / “Only accept `.exe` files from someone you trust. Liora won't open it.” |
| Success | **Delivered** / “12 files · 4.2 GB · Saved to Pictures, Documents, and 2 more.” |
| Radar notice | **Look, don’t touch.** / “Liora lists devices on this network. It never reads their data. Scan only networks you own or are allowed to check.” |

---

## 2. Logo System

### 2.1 Concept — “The Seal and the Spark”

- **Two arcs** form a protective seal/bracket around the center: the **sender and receiver**, facing each other, enclosing the channel.
- The **four-point spark** at the center is the **encrypted beam** — a single, private signal moving directly between two points.
- The open gaps at top and bottom keep the mark light and imply “open only by pairing”, not a padlock cliché.
- The mark is geometric, renders sharply from 16 px to billboard size, and animates naturally: arcs draw in, spark ignites.

### 2.2 Lockups

| Lockup | Use |
|---|---|
| **Symbol** | App icon, favicon, tray icon, avatar, small spaces |
| **Horizontal lockup** | Wordmark left, symbol right (or symbol left, wordmark right) — headers, website, store banner. In RTL contexts, mirror order. |
| **Stacked lockup** | Symbol above wordmark + tagline — splash, launch screens, posters |
| **Wordmark only** | When symbol has appeared adjacent in the same view; never below 96 px width |

**Wordmark:** lowercase **liora** set in Sora SemiBold, tracked −2%, with the dot of the **i** replaced by a mini four-point spark. Final release wordmark is converted to outlines; the SVG in `brand/` is the reference implementation.

### 2.3 Construction and clear space

- Symbol canvas: 512 × 512 units; core mark occupies 384 units centered.
- **Clear space:** minimum 25% of symbol height on all sides (for the app icon, the adaptive-icon safe zone governs).
- **Minimum sizes:** symbol 16 px (simplified monochrome at 16–24 px), horizontal lockup 96 px wide, stacked lockup 120 px wide.
- **App icon tile:** rounded square 22.4% radius (platform masks may apply). Background Ink 900 `#0B1020` with subtle Iris/Ion radial glow; arcs in Beam gradient; spark in white→Ion 300.
- **Android adaptive icon:** foreground 108 dp canvas with mark inside 66 dp safe zone; background solid Ink 900 with gradient glow; monochrome layer uses single-color mark on transparent. Themed icon (Android 13+) supported.
- **Windows icon:** `.ico` with 16, 20, 24, 32, 40, 48, 64, 128, 256 px; small sizes use the simplified mark.
- **Tray/menu bar:** 16 and 32 px monochrome/duotone variants; states are indicated by a small badge dot (Ion = active, Solar = attention, Rose = error), never by animating the tray icon continuously.

### 2.4 Don'ts

- Don't stretch, rotate (outside the defined ignition animation), outline, add drop shadows to, or recolor the spark with non-brand colors.
- Don't place the logo on busy photography without a scrim.
- Don't use a padlock, key, cloud, or Wi-Fi icon as the brand mark.
- Don't write the name as “LIORA”, “liora.”, or “LioRa” in running text; the wordmark is lowercase and body copy is “Liora”.

---

## 3. Color System

### 3.1 Core palette

| Token | Hex | Role |
|---|---|---|
| `ink.950` | `#070A14` | Deepest background, Android splash, OLED |
| `ink.900` | `#0B1020` | Primary dark background / icon tile |
| `ink.800` | `#121A2E` | Raised dark surface |
| `ink.700` | `#1C2740` | Dark borders, secondary buttons |
| `iris.600` | `#5646E5` | Primary text/icon accent on light surfaces; focus ring on light |
| `iris.500` | `#6E5BFF` | Primary brand action in dark UI, gradient start |
| `iris.400` | `#8B7CFF` | Hover/illuminated iris, focus ring on dark |
| `sky.400` | `#5B8CFF` | Gradient midpoint, informational accent |
| `ion.500` | `#14C9A3` | Success text/icons on light; success on dark when paired with dark text |
| `ion.400` | `#3DF5C5` | Primary action foreground on dark, success glow, gradient end |
| `ion.300` | `#7BF9DA` | Spark highlight, hover glow |
| `solar.400` | `#FFB454` | Warnings, countdown under 10 s, attention badges |
| `rose.500` | `#FF5C7A` | Errors, destructive actions, countdown under 5 s |
| `mist.050` | `#F7F8FC` | Light background |
| `mist.100` | `#EEF1F8` | Light raised surface |
| `slate.500` | `#5B6478` | Secondary text on light |
| `slate.300` | `#9AA4BE` | Secondary text on dark |
| `white` | `#FFFFFF` | Cards/high-contrast text |

### 3.2 Brand gradients

| Name | Definition | Use |
|---|---|---|
| **Beam** | Linear 135°: `#6E5BFF → #5B8CFF (48%) → #3DF5C5` | Symbol arcs, primary CTA, progress beam, highlight strokes |
| **Halo** | Radial: `rgba(110,91,255,0.35) → transparent 70%` | Background ambience behind hero areas; static in reduced motion |
| **Shimmer** | Linear 100°: transparent → `rgba(255,255,255,0.28)` → transparent | Moving highlight across active progress bar/QR frame; disabled in reduced motion |

### 3.3 Semantic tokens

| Semantic | Dark theme | Light theme | Notes |
|---|---|---|---|
| Background | `ink.950` / `ink.900` | `mist.050` / white | Layered surfaces |
| Surface / Surface raised | `ink.800` / `ink.700` | white / `mist.100` | 1 px hairline borders at 8–12% opacity |
| Text primary | `#F2F5FF` | `ink.900` | Contrast ≥ 12:1 |
| Text secondary | `slate.300` | `slate.500` | ≥ 4.5:1 on surfaces |
| Primary action | Beam fill with `ink.950` text on Ion end / white on Iris end | `iris.600` fill, white text | Min 4.5:1 label contrast; test gradient midpoint |
| Success | `ion.400` | `ion.500` | Never color-only; pair with icon + text |
| Warning | `solar.400` | `#9A5B00` for text on light / `solar.400` fill | Test contrast; countdown ring color shift always accompanied by seconds text |
| Danger | `rose.500` | `#C92A4C` for text on light / `rose.500` fill | Never color-only |
| Focus ring | `iris.400` 2 px + 2 px offset | `iris.600` | Visible on all interactive controls |
| Disabled | 38% text/surface | 38% | Distinct from read-only |

**Contrast rule:** body text ≥ 4.5:1, large text ≥ 3:1, UI components/borders ≥ 3:1 against adjacent color. Min font size 12 sp/dp. Verify every token pair with automated contrast tests in both themes before lock.

### 3.4 Color usage ratio (60/30/10)

- 60% calm neutrals (Ink / Mist).
- 30% secondary surface and text.
- 10% Beam accents: one primary action per view, transfer beam, success moments. Never flood a whole screen with gradient except small icon/brand moments.

---

## 4. Typography

All three families are open source under the SIL Open Font License; bundle license files and font binaries in each platform artifact. No CDN or network font loading.

| Family | Source | Use | Weights bundled |
|---|---|---|---|
| **Sora** | Google Fonts / OFL | Display headings, hero numbers, wordmark reference | SemiBold 600, Bold 700 |
| **Manrope** | Google Fonts / OFL | UI labels, body, buttons, settings | Regular 400, Medium 500, SemiBold 600, Bold 700 |
| **JetBrains Mono** | JetBrains / OFL | Pairing codes, fingerprints, technical values, speed/ETA readouts toggle | Medium 500, Bold 700 |

### 4.1 Type scale

| Token | Size/Line (sp or dp at 100%) | Weight | Family | Usage |
|---|---|---|---|---|
| Display | 40/48 | 700 | Sora | Splash, success hero (mobile 32/40) |
| H1 | 32/40 | 600 | Sora | Screen titles on desktop (mobile 28/36) |
| H2 | 24/32 | 600 | Sora | Section titles, pairing headline |
| H3 | 20/28 | 600 | Manrope | Card titles |
| Body L | 16/24 | 400/500 | Manrope | Primary body, manifest summaries |
| Body | 14/22 | 400/500 | Manrope | Secondary text, lists |
| Label | 13/18 | 600 | Manrope | Buttons, tabs, chips; +0.01em |
| Caption | 12/16 | 500 | Manrope | Helper text, metadata |
| Code L | 32/40 | 700 | JetBrains Mono | Pairing code on mobile (28/36) / desktop (36/44), tracking 0.14em |

- Body line length ≤ 72 characters on desktop.
- Never below 12 sp/dp. Support Android font scale 200% and desktop UI scale 100–200% with reflow/truncation rules; pairing code wraps as `XXXX` + `XXXX` on narrow widths.
- Numerals: tabular figures for progress, speed, ETA, and countdown.

---

## 5. Iconography, Shape, and Imagery

- **Icon style:** 1.75 px (24 grid) rounded stroke icons, geometric, 2 px corner radius, filled variants only for active states. Bundle a single open icon set (e.g., Lucide, ISC license) and redraw any missing icons in the same style. No emoji as UI icons.
- **Shape language:** rounded rectangles (radius 24 large cards, 16 medium, 12 inputs/buttons, full pills for chips). Hairline borders at 8–12% contrast; soft inner glow only on active/primary elements.
- **Elevation:** dark theme uses glow/border more than shadow; light theme uses low soft shadows (y=2–12, blur 16–32, 6–10% alpha).
- **Illustration:** none required at v1; use real UI fragments, the mark, and abstract beam/aperture geometry. Avoid stock photos of “hackers” or padlocks.
- **Photography (store/marketing only):** real devices on warm desks or in hands, natural light, calm; overlay only on scrims.
- **Data visualization:** transfer graph = 2 px Ion line with 10% gradient fill under it; no 3D charts; Radar nodes use distinct shapes + labels, not color alone.

---

## 6. Motion System — “Beam Motion”

Motion makes Liora feel fast, quiet, and alive. It is **functional first**: every animation explains direction, state, or causality. Motion never delays interaction and never hides required information.

### 6.1 Motion tokens

| Token | Value | Use |
|---|---|---|
| `motion.instant` | 80 ms linear | Press feedback, ripples |
| `motion.micro` | 120–160 ms | Hover, toggle, chip, focus |
| `motion.standard` | 200–260 ms | Screen transitions, sheets, cards |
| `motion.emphasized` | 360–480 ms | Success seal, pairing start, manifest reveal |
| `motion.ambient` | 2.4–12 s loop | Radar sweep, background halo drift (paused offscreen/reduced motion) |
| `ease.out` | `cubic-bezier(0.16, 1, 0.3, 1)` | Entering elements, reveal |
| `ease.inout` | `cubic-bezier(0.65, 0, 0.35, 1)` | State morphs, panel transitions |
| `ease.beam` | `cubic-bezier(0.22, 0.9, 0.24, 1)` | Progress beam, transfer particles |
| `spring.snap` | stiffness 420, damping 30, mass 0.9 | Spark ignition, success pop, node discovery |

### 6.2 Signature animations

| # | Name | When | Choreography | Duration | Reduced motion |
|---|---|---|---|---|---|
| A1 | **Ignite** (logo intro) | Android splash/first launch in-app, Windows/Linux first launch + About | Tile fades in 120 ms → arcs draw from bottom to top (stagger 60 ms) 520 ms → spark scales 0.4→1, rotates −45°→0° with `spring.snap` and glow bloom → wordmark letters rise 12 dp and fade in (24 ms stagger) → tagline fades 240 ms | ≤ 900 ms | Static final logo crossfade 120 ms; no draw/scale |
| A2 | **Seal** (pairing countdown) | Pairing sheet while offer is open | Circular ring depletes linearly over 30.0 s around QR/avatar; color Ion → Solar at 10 s → Rose at 5 s; seconds number ticks once per second; code remains legible; subtle spark pulse every 5 s; at expiry QR blurs to 8 px and desaturates, ring collapses into a closed bracket, “Expired” stamp appears; “New code” button draws focus | Run 30 s; expiry transition 260 ms | Ring becomes static numeric countdown + progress bar (1 Hz updates); expiry is a 120 ms crossfade |
| A3 | **Scan** | QR scanner | Viewfinder brackets breathe (scale 1.00↔1.015, 2.4 s) while searching; scan line sweeps top→bottom 1.6 s with `ease.beam`; on decode, brackets snap inward 40 ms and a check pops with `spring.snap` + light haptic; on invalid QR, single 6 dp horizontal shake 180 ms + error caption | Loop while scanning | No breathing/scan line; static frame + “Scanning…” label; 120 ms result state |
| A4 | **Beam** | Active transfer | A 3 px Beam-gradient line fills along the active progress bar; 6–10 small particles travel sender→receiver icon along the fill (speed proportional to throughput, capped for GPU); progress bar has subtle Shimmer during active state; file rows slide in 160 ms as they start; pause freezes particles with a soft dim | Continuous 60 fps while active; ≤1.8 s per particle traverse | Static progress bar with percentage text; updates ≤4 Hz; no particles/shimmer |
| A5 | **Deliver** (success) | Transfer completes | Spark pulses 1.0→1.25→1.0; two thin Ion rings expand 0→160% and fade (stagger 80 ms); file rows settle into category chips; “Delivered” title rises 8 dp + fades; optional light haptic (Android) | 720 ms, plays once | Single 120 ms crossfade to final state; no rings/haptic |
| A6 | **Sweep** (LAN Radar) | Radar scanning | Sweep line rotates clockwise 2.4 s per revolution with a 60° Ion→transparent trailing gradient; dots pop in as hosts appear (scale 0.6→1 + fade + 24 ms stagger, max 6 simultaneous); “This device” pulses gently; sweep stops and UI settles when scan completes or is cancelled | Sweep active only while scanning | Static ring + determinate scan progress bar + list updates; no rotation/pulse |
| A7 | **Drift** (ambient halo) | Home/Onboarding background | Large Iris/Ion radial glows drift ≤ 24 dp on 12 s sine loop, opacity ≤ 0.18 | 12 s loop, paused when window/tab inactive | Fully static |
| A8 | **Shield** (capture block cue) | Pairing screen entering protected mode | Small shield/lock glyph morphs from open to closed 200 ms and “Screen capture blocked” caption fades in | 200 ms | Static caption |

**Choreography rule:** one hero motion per screen at a time. A1 never plays at the same time as A2; A4 yields to A5 on completion. Animations must be interruptible — navigation or cancel takes effect immediately without waiting for an animation to finish.

### 6.3 Platform implementation

| Platform | UI / renderer | Motion implementation | Platform-specific notes |
|---|---|---|---|
| **Android** | Flutter 3.50+ / Impeller | Pure Flutter `AnimationController` + `CustomPainter`/vector shaders for mark, ring, beam, radar; no heavy Lottie/Rive runtime dependency required | Android 12+ splash icon uses static brand mark on Ink; in-app **Ignite** on first launch/onboarding; predictive-back and shared-axis transitions 220 ms; haptics: light on scan, medium on Accept/success, never on errors beyond standard; respect `MediaQuery.disableAnimations` + system animator scale; pause tickers when app backgrounded |
| **Windows** | Native Rust: `egui`/`eframe` 0.38+ on `wgpu` (DX12) | Custom `egui::Painter`/mesh shaders driven by a single animation clock; request repaint only while an animation is active; `spring.snap` integrated analytically | No blocking splash; app window appears instantly with 420 ms Home reveal. **Ignite** plays on first launch onboarding and in About. Optional Mica/Acrylic window backdrop behind content with solid Ink fallback; custom title bar; OS minimize/maximize animations untouched; taskbar progress via `ITaskbarList3`; toasts for background events; respect Windows “Show animations” setting + in-app Reduced motion |
| **Linux** (M5) | Same Rust `egui`/`eframe` app, `wgpu` (Vulkan/GL fallback) | Same motion engine as Windows | Respect desktop reduced-motion/animation setting where exposed; 60 fps target; disable ambient drift when compositor reports low-power/offscreen; software/GL fallback keeps UI usable |

**Performance budgets**
- Pairing sheet: ≤ 2% CPU on mid-range Android (A2 ring updates only when seconds change; QR is a static cached texture).
- Radar sweep: 60 fps GPU only while actively scanning; stop timer when idle or screen hidden.
- Transfer screen: graph refreshes at 2–4 Hz, not every frame; beam particles capped; no per-byte rebuilds.
- App startup: interactive ≤ 1.2 s on mid-range Android, ≤ 600 ms Windows cold start to interactive shell; first-run Ignite must not extend startup beyond 900 ms.

### 6.4 Reduced motion and accessibility

- Honor OS setting and an in-app **Reduce motion** toggle (default follows system). Reduced motion = crossfades ≤ 120 ms, no loops, no parallax, no particles, no sweep, no haptics from animation.
- Never rely on motion/color alone: every state has text/icon/ARIA/semantic label (“Code expires in 12 seconds”, “Transfer 64 percent”).
- Pairing countdown additionally announces at 10 s, 5 s, and expiry via screen reader live region on Android and polite live region/UIA notification on Windows (without spamming every second).
- `egui` widgets must set AccessKit labels/roles; custom-painted controls get accessible names and keyboard focus. Flutter uses `Semantics` on all custom painters and buttons.
- Avoid rapid flashing (>3 flashes/second); entrances are gentle, no strobing.

---

## 7. Application of Brand Across Surfaces

| Surface | Brand expression |
|---|---|
| App icon | Ink tile, Beam arcs, Ion/white spark; adaptive + monochrome |
| Android splash | Android 12 SplashScreen API: Ink 900 background, centered icon, no custom animation outside OS; in-app Ignite follows |
| Onboarding | Three calm panels: promise (Send it. Nothing else leaves.), pairing ritual (Show → Scan → Accept), privacy boundaries (what stays on device) with A6/A7 ambience |
| Home | Hero spark + “Send” / “Receive” dual actions; one-line trust strip: “Direct • Encrypted • No cloud” (plain text, no fake badges) |
| Pairing sheet | Dark elevated sheet, large QR with rounded quiet-zone card, code in JetBrains Mono, A2 ring, capture-block caption |
| Transfer | A4 beam, speed/ETA in tabular numerals, category chips, verification phrase |
| Completion | A5 Deliver moment + destination summary |
| Radar | Dark canvas, concentric grid rings, Ion Liora nodes, slate Other nodes, gateway diamond, A6 sweep |
| Security Center | Seal/spark motif, status rows with icon+text, “Disconnect & revoke all” in danger styling |
| Installer / store | Ink background, hero lockup, real screenshots framed in device chrome; feature graphic uses arcs/beam only |
| Notifications | Monochrome small icon; title “Liora”; body minimal (“Ready to receive”, “Transfer 64%”); no file names by default on lock screen |

---

## 8. Brand Asset Management and Rename Plan

- **Token source of truth:** `brand/tokens.json` holds colors, gradients, semantic tokens, typography, shape, spacing, logo geometry, motion durations/easings/signatures, accessibility rules, platform notes, and developer/update metadata (`meta`, `project`). Generate Android (`tokens.g.dart`) and desktop (`tokens.rs`) constants from it; never hand-copy values so both UIs match.
- **Source assets (all in `brand/`):**
  - SVGs: `liora-mark.svg` (primary gradient symbol), `liora-mark-mono.svg` (currentColor symbol), `liora-wordmark.svg` (horizontal lockup for light backgrounds), `liora-wordmark-dark.svg` (horizontal lockup for dark backgrounds), `liora-stacked.svg` (stacked lockup), `liora-app-icon.svg` (rounded tile app icon), `liora-app-icon-mono.svg` (currentColor thematic icon).
  - Reference and tokens: `tokens.json`, `brand-board.html` (single-file offline animated brand board; System/Full/Reduced motion), `README.md` (asset guide, export manifest, regeneration, licensing).
  - Fonts: `fonts/Sora-Variable.woff2`, `fonts/Manrope-Variable.woff2`, `fonts/JetBrainsMono-Variable.woff2`, with `fonts/OFL-*.txt` license texts (SIL OFL 1.1).
  - Tools and vendored sources: `tools/build-brand.cjs` + `tools/src/{Sora-600,Manrope-600}.ttf` + `tools/opentype.min.js` (MIT, `tools/LICENSE-opentype.txt`) regenerate the SVGs; `tools/export-assets.cjs` regenerates raster/platform exports.
  - Exports (`brand/exports/`): `png/` transparent PNGs (512 app icon, 512 mark, wordmark dark/light 1100×360, stacked 760×740, navy mono mark and icon); `windows/` multi-size `liora.ico` (16–256) + `icon-<size>.png`; `linux/hicolor/<N>x<N>/apps/liora.png` (16–512); `android/` Play icon 512, adaptive foreground/background/monochrome layers 432×432 (108 dp @ xxxhdpi; foreground/monochrome content within the 66 dp safe zone).
- **Re-export pipeline:** run `node brand/tools/build-brand.cjs` after geometry/token changes, then `node brand/tools/export-assets.cjs` (requires a local Edge/Chrome/Chromium or `BROWSER_PATH`) to refresh `brand/exports/`. In app builds, wire Android adaptive layers into `mipmap-anydpi-v26`, Windows `.ico` into installer/executable/tray, Linux hicolor into the desktop package, and bundle the fonts with their OFL texts.
- **Ownership and credit:** the Liora brand identity, logo, motion system, and app are designed, developed, and maintained by **Ayush Gupta** (developer and maintainer). Official source, releases, and updates are published only in the project's public GitHub repository (https://github.com/learnerarchitecture-debug/Liora); the app has no update checker and makes no automatic network contact.
- **Rename procedure if “Liora” fails clearance:** change `brand/name` config and `brand/tokens.json` identity fields (`brand`, `project`, `meta`), regenerate wordmark/icon with the same mark and motion system, then update application IDs, repository/release names, and copy through the localization layer before public release. The mark (“Seal and Spark”) is designed to survive a name change. “Liora” is a working name pending trademark and domain clearance.

---

*End of `02_BRAND_IDENTITY_AND_MOTION.md`.*
