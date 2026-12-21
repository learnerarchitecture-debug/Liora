// Liora brand tokens — dark theme subset.
// Generated from brand/tokens.json (v1.0.0). Keep values in sync with that file.
// ignore_for_file: constant_identifier_names

import 'package:flutter/painting.dart';

abstract final class LioraColors {
  // Ink (navy) scale
  static const Color ink950 = Color(0xFF070A14);
  static const Color ink900 = Color(0xFF0B1020);
  static const Color ink800 = Color(0xFF121A2E);
  static const Color ink700 = Color(0xFF1C2740);

  // Brand hues
  static const Color iris600 = Color(0xFF5646E5);
  static const Color iris500 = Color(0xFF6E5BFF);
  static const Color iris400 = Color(0xFF8B7CFF);
  static const Color sky400 = Color(0xFF5B8CFF);
  static const Color ion500 = Color(0xFF14C9A3);
  static const Color ion400 = Color(0xFF3DF5C5);
  static const Color ion300 = Color(0xFF7BF9DA);
  static const Color solar400 = Color(0xFFFFB454);
  static const Color rose500 = Color(0xFFFF5C7A);

  // Neutral
  static const Color mist050 = Color(0xFFF7F8FC);
  static const Color mist100 = Color(0xFFEEF1F8);
  static const Color slate500 = Color(0xFF5B6478);
  static const Color slate300 = Color(0xFF9AA4BE);
  static const Color white = Color(0xFFFFFFFF);

  // Semantic — dark
  static const Color bgBase = ink950;
  static const Color bgCanvas = ink900;
  static const Color bgRaised = ink800;
  static const Color surface = ink800;
  static const Color surfaceRaised = ink700;
  static const Color textPrimary = Color(0xFFF2F5FF);
  static const Color textSecondary = slate300;
  static const Color textDisabled = Color(0x61F2F5FF); // 38 %
  static const Color actionAccent = iris500;
  static const Color actionAccentHover = iris400;
  static const Color success = ion400;
  static const Color warning = solar400;
  static const Color danger = rose500;
  static const Color focusRing = iris400;
  static const Color primaryForeground = ink950;

  // Hairlines & tints
  static const Color hairline = Color(0x1AFFFFFF); // white 10 %
  static const Color hairlineStrong = Color(0x33FFFFFF); // white 20 %
  static const Color scrim = Color(0x99070A14); // 60 %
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
