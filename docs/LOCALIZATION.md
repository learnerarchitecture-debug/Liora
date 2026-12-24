# Liora localization readiness

Liora ships **English** in v1.0 (`docs/03_UX_UI_SPECIFICATION.md`,
`docs/10_AUTOMATION_AND_FEATURES.md` §3.3: Hindi is the planned first
additional locale). This document records what is localized today, what is
still hard-coded, and the concrete steps to add a locale. It is intentionally
honest: localization **infrastructure** is in place on Android, not a finished
Hindi translation.

## Android (Flutter)

### Infrastructure in place

- `android/l10n.yaml` configures `flutter gen-l10n` with
  `arb-dir: lib/l10n`, `template-arb-file: app_en.arb`, and
  `output-dir: lib/l10n/gen`.
- `android/lib/l10n/app_en.arb` is the English ARB catalog. Generated Dart
  bindings live in `android/lib/l10n/gen/app_localizations.dart` (+ locale
  files) and are imported through `package:flutter_gen`-free relative imports
  from `lib/main.dart`.
- `android/lib/main.dart` wires `AppLocalizations.delegate`,
  `GlobalMaterialLocalizations.delegate`, `GlobalWidgetsLocalizations.delegate`
  and `GlobalCupertinoLocalizations.delegate` into `MaterialApp`, and resolves
  `locale` from the `language` UI preference (falling back to English when the
  requested locale is not compiled in).
- `MaterialApp.onGenerateTitle` uses the localized `appTitle`.
- `HomeScreen` (title, tagline, subtitle, Receive/Send cards, Trusted,
  Security, Settings, trusted-only chip) reads localized strings.
- `android/lib/utils/format.dart` exposes `formatTimestamp(context, ...)` using
  `MaterialLocalizations`/`intl` date formatting so timestamps follow the
  active locale; older hard-coded `toLocal()` formatting remains only as a
  fallback.

### Still hard-coded (tracked follow-up)

Most strings outside the Home screen are still inline English literals in
`lib/screens/*.dart`, `lib/widgets/*.dart`, and `lib/engine/demo_transport.dart`:
pairing/scanner copy, session/manifest review, Trusted devices, Security
Center, Settings labels beyond the storage segmented control, Receive
armed-state copy, and most error/snackbar messages. The Settings **Language**
control offers English and marks Hindi as coming after v1.0; no partial Hindi
catalog is shipped.

### Adding Hindi (or another locale)

1. Copy `lib/l10n/app_en.arb` to `lib/l10n/app_hi.arb` and translate values
   (keep keys and placeholders).
2. Bundle a Devanagari-capable font (e.g. Noto Sans Devanagari) in
   `android/assets/fonts/` and add it as a fallback in the `LioraText` theme;
   Sora/Manrope do not cover Devanagari.
3. Run `flutter gen-l10n` (or `flutter pub get`).
4. Register the language in the Settings language list and in
   `AppLocalizations.supportedLocales` (generated automatically from the ARB
   files).
5. Extract the remaining inline strings listed above into the ARB catalogs;
   enable `synthetic-package: false` output as already configured.
6. Check RTL-safe widgets if adding an RTL locale: prefer `EdgeInsetsDirectional`
   / `AlignmentDirectional` and avoid hard-coded left/right offsets. Existing
   widgets mostly use `EdgeInsets` symmetric padding; an RTL pass is still
   required before shipping an RTL locale.

## Windows / Linux desktop (Rust egui)

- The desktop UI is **English-only** today. Strings live in the screen modules
  under `desktop/src/screens/` (Settings, Session, Trusted, Security, About,
  etc.) and are not yet backed by a message catalog.
- Tokens and layout use the bundled Sora/Manrope/JetBrains Mono fonts; adding
  a locale requires extracting strings to a catalog keyed by message ID,
  bundling fallback fonts for non-Latin scripts, and adding a font fallback
  list in `desktop/src/theme.rs`.
- The Settings **Language** row shows English and a "Hindi coming after v1.0"
  note; no additional desktop locale is selectable.
- Existing layouts use horizontal `right_to_left`-agnostic egui coordinates
  with some manual `rect` placement. An RTL audit is required before enabling
  an RTL locale.

## Testing

- `android/test/trust_theme_models_test.dart` covers the theme palette switch
  and the locale-aware timestamp helper path.
- `flutter analyze --no-fatal-infos --no-fatal-warnings` and `flutter test`
  run in CI on every push.
