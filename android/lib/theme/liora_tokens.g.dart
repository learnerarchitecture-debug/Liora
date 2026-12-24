// Liora brand tokens — light + dark palette.
// Generated from brand/tokens.json (v1.0.0). Keep values in sync with that file.
// ignore_for_file: constant_identifier_names

import 'dart:ui' show Brightness;

import 'package:flutter/painting.dart';

/// Brand hues and neutral ramps stay constant across themes. Surface, ink
/// and text roles resolve against the active theme brightness; the app sets
/// that brightness before building its widget tree (single-window app).
abstract final class LioraColors {
  static Brightness _brightness = Brightness.dark;

  static void applyBrightness(Brightness value) {
    _brightness = value;
  }

  static Brightness get brightness => _brightness;
  static bool get isLight => _brightness == Brightness.light;

  // Brand hues (constant in both themes)
  static const Color iris600 = Color(0xFF5646E5);
  static const Color iris500 = Color(0xFF6E5BFF);
  static const Color iris400 = Color(0xFF8B7CFF);
  static const Color sky400 = Color(0xFF5B8CFF);
  static const Color ion500 = Color(0xFF14C9A3);
  static const Color ion400 = Color(0xFF3DF5C5);
  static const Color ion300 = Color(0xFF7BF9DA);
  static const Color solar400 = Color(0xFFFFB454);
  static const Color rose500 = Color(0xFFFF5C7A);

  // Neutral constants
  static const Color mist050 = Color(0xFFF7F8FC);
  static const Color mist100 = Color(0xFFEEF1F8);
  static const Color slate300 = Color(0xFF9AA4BE);
  static const Color white = Color(0xFFFFFFFF);

  // Dark navy foreground used on bright beam accents (valid in both themes).
  static const Color inkNavy = Color(0xFF070A14);

  // Ink (navy in dark, soft paper in light)
  static Color get ink950 => isLight ? const Color(0xFFF3F5FB) : const Color(0xFF070A14);
  static Color get ink900 => isLight ? const Color(0xFFFFFFFF) : const Color(0xFF0B1020);
  static Color get ink800 => isLight ? const Color(0xFFFFFFFF) : const Color(0xFF121A2E);
  static Color get ink700 => isLight ? const Color(0xFFE5EAF5) : const Color(0xFF1C2740);
  static Color get slate500 => isLight ? const Color(0xFF6B7690) : const Color(0xFF5B6478);

  // Semantic roles
  static Color get bgBase => ink950;
  static Color get bgCanvas => ink900;
  static Color get bgRaised => ink800;
  static Color get surface => ink800;
  static Color get surfaceRaised => ink700;
  static Color get textPrimary => isLight ? const Color(0xFF0B1020) : const Color(0xFFF2F5FF);
  static Color get textSecondary => isLight ? const Color(0xFF4E5A75) : slate300;
  static Color get textDisabled => isLight ? const Color(0x610B1020) : const Color(0x61F2F5FF); // 38 %
  static const Color actionAccent = iris500;
  static const Color actionAccentHover = iris400;
  static const Color success = ion400;
  static const Color warning = solar400;
  static const Color danger = rose500;
  static const Color focusRing = iris400;
  static const Color primaryForeground = inkNavy;

  // Hairlines & tints
  static Color get hairline => isLight ? const Color(0x1A0B1020) : const Color(0x1AFFFFFF); // 10 %
  static Color get hairlineStrong => isLight ? const Color(0x330B1020) : const Color(0x33FFFFFF); // 20 %
  static Color get scrim => isLight ? const Color(0x990B1020) : const Color(0x99070A14); // 60 %
}

abstract final class LioraGradients {
  /// gradient.beam — 135°, #6E5BFF → #5B8CFF → #3DF5C5
  static const LinearGradient beam = LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [LioraColors.iris500, LioraColors.sky400, LioraColors.ion400],
    stops: [0.0, 0.48, 1.0],
  );

  /// Horizontal beam used for progress bars.
  static const LinearGradient beamHorizontal = LinearGradient(
    begin: Alignment.centerLeft,
    end: Alignment.centerRight,
    colors: [LioraColors.iris500, LioraColors.sky400, LioraColors.ion400],
    stops: [0.0, 0.48, 1.0],
  );

  /// gradient.spark — white → mint → ion.
  static const LinearGradient spark = LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [LioraColors.white, Color(0xFFE8FFF9), LioraColors.ion300],
    stops: [0.0, 0.52, 1.0],
  );
}

abstract final class LioraRadii {
  static const double xs = 8;
  static const double sm = 12;
  static const double md = 16;
  static const double lg = 24;
  static const double xl = 28;
  static const double pill = 9999;
}

abstract final class LioraSpacing {
  static const double x1 = 4;
  static const double x2 = 8;
  static const double x3 = 12;
  static const double x4 = 16;
  static const double x5 = 24;
  static const double x6 = 32;
  static const double x7 = 40;
  static const double x8 = 48;
  static const double x9 = 64;
  static const double screen = 20;
}

abstract final class LioraFonts {
  static const String display = 'Sora';
  static const String ui = 'Manrope';
  static const String mono = 'JetBrainsMono';
}
