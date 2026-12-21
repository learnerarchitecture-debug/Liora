import 'dart:ui' show FontVariation;

import 'package:flutter/material.dart';

import 'liora_tokens.g.dart';

TextStyle _font({
  required String family,
  required double size,
  required double lineHeight,
  required int weight,
  required Color color,
  double letterSpacing = 0,
}) {
  return TextStyle(
    fontFamily: family,
    fontSize: size,
    height: lineHeight / size,
    fontWeight: FontWeight.values[(weight ~/ 100 - 1).clamp(0, 8)],
    fontVariations: <FontVariation>[FontVariation('wght', weight.toDouble())],
    color: color,
    letterSpacing: letterSpacing,
    decoration: TextDecoration.none,
  );
}

/// Brand typography scale (Sora display, Manrope UI, JetBrains Mono codes).
abstract final class LioraText {
  static final TextStyle display = _font(
    family: LioraFonts.display,
    size: 34,
    lineHeight: 40,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: -0.7,
  );
  static final TextStyle h1 = _font(
    family: LioraFonts.display,
    size: 28,
    lineHeight: 36,
    weight: 600,
    color: LioraColors.textPrimary,
    letterSpacing: -0.4,
  );
  static final TextStyle h2 = _font(
    family: LioraFonts.display,
    size: 23,
    lineHeight: 30,
    weight: 600,
    color: LioraColors.textPrimary,
    letterSpacing: -0.2,
  );
  static final TextStyle h3 = _font(
    family: LioraFonts.ui,
    size: 19,
    lineHeight: 26,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: -0.1,
  );
  static final TextStyle bodyL = _font(
    family: LioraFonts.ui,
    size: 16,
    lineHeight: 24,
    weight: 500,
    color: LioraColors.textPrimary,
  );
  static final TextStyle body = _font(
    family: LioraFonts.ui,
    size: 14,
    lineHeight: 22,
    weight: 500,
    color: LioraColors.textSecondary,
  );
  static final TextStyle label = _font(
    family: LioraFonts.ui,
    size: 14,
    lineHeight: 20,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: 0.1,
  );
  static final TextStyle labelSmall = _font(
    family: LioraFonts.ui,
    size: 13,
    lineHeight: 18,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: 0.1,
  );
  static final TextStyle caption = _font(
    family: LioraFonts.ui,
    size: 12,
    lineHeight: 17,
    weight: 600,
    color: LioraColors.textSecondary,
    letterSpacing: 0.1,
  );
  static final TextStyle mono = _font(
    family: LioraFonts.mono,
    size: 13,
    lineHeight: 19,
    weight: 500,
    color: LioraColors.textSecondary,
    letterSpacing: 0.2,
  );
  static final TextStyle monoStrong = _font(
    family: LioraFonts.mono,
    size: 15,
    lineHeight: 20,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: 0.4,
  );
  static final TextStyle code = _font(
    family: LioraFonts.mono,
    size: 34,
    lineHeight: 42,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: 4.5,
  );
  static final TextStyle percent = _font(
    family: LioraFonts.display,
    size: 64,
    lineHeight: 70,
    weight: 700,
    color: LioraColors.textPrimary,
    letterSpacing: -2,
  );
}

ThemeData buildLioraTheme() {
  const scheme = ColorScheme.dark(
    primary: LioraColors.iris500,
    onPrimary: LioraColors.ink950,
    primaryContainer: LioraColors.iris600,
    onPrimaryContainer: LioraColors.white,
    secondary: LioraColors.ion400,
    onSecondary: LioraColors.ink950,
    secondaryContainer: Color(0xFF123A38),
    onSecondaryContainer: LioraColors.ion300,
    tertiary: LioraColors.sky400,
    onTertiary: LioraColors.ink950,
    error: LioraColors.rose500,
    onError: LioraColors.white,
    errorContainer: Color(0xFF4A1727),
    onErrorContainer: Color(0xFFFFC2CE),
    surface: LioraColors.ink900,
    onSurface: LioraColors.textPrimary,
    surfaceContainerLowest: LioraColors.ink950,
    surfaceContainerLow: LioraColors.ink900,
    surfaceContainer: LioraColors.ink800,
    surfaceContainerHigh: LioraColors.ink800,
    surfaceContainerHighest: LioraColors.ink700,
    onSurfaceVariant: LioraColors.textSecondary,
    outline: Color(0x33FFFFFF),
    outlineVariant: LioraColors.hairline,
    scrim: Color(0xCC070A14),
    shadow: Color(0xFF000000),
    inverseSurface: LioraColors.mist050,
    onInverseSurface: LioraColors.ink900,
    inversePrimary: LioraColors.iris500,
    surfaceTint: Colors.transparent,
  );

  final textTheme = TextTheme(
    displayLarge: LioraText.display,
    displayMedium: LioraText.display,
    displaySmall: LioraText.h1,
    headlineLarge: LioraText.h1,
    headlineMedium: LioraText.h2,
    headlineSmall: LioraText.h3,
    titleLarge: LioraText.h3,
    titleMedium: LioraText.label.copyWith(fontSize: 16, height: 22 / 16),
    titleSmall: LioraText.label,
    bodyLarge: LioraText.bodyL,
    bodyMedium: LioraText.body,
    bodySmall: LioraText.caption,
    labelLarge: LioraText.label,
    labelMedium: LioraText.labelSmall,
    labelSmall: LioraText.caption,
  );

  return ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    colorScheme: scheme,
    scaffoldBackgroundColor: LioraColors.bgBase,
    canvasColor: LioraColors.bgBase,
    textTheme: textTheme,
    primaryTextTheme: textTheme,
    iconTheme: const IconThemeData(color: LioraColors.textPrimary, size: 24),
    dividerTheme: const DividerThemeData(color: LioraColors.hairline, thickness: 1, space: 1),
    appBarTheme: AppBarTheme(
      backgroundColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      surfaceTintColor: Colors.transparent,
      foregroundColor: LioraColors.textPrimary,
      centerTitle: false,
      titleTextStyle: LioraText.h3,
      iconTheme: const IconThemeData(color: LioraColors.textPrimary),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: LioraColors.iris500,
        foregroundColor: LioraColors.ink950,
        disabledBackgroundColor: Color(0x14FFFFFF),
        disabledForegroundColor: LioraColors.textDisabled,
        minimumSize: const Size(48, 52),
        padding: const EdgeInsets.symmetric(horizontal: 22, vertical: 14),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18)),
        textStyle: LioraText.label,
        elevation: 0,
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: LioraColors.textPrimary,
        disabledForegroundColor: LioraColors.textDisabled,
        minimumSize: const Size(48, 52),
        padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
        side: const BorderSide(color: LioraColors.hairlineStrong),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18)),
        textStyle: LioraText.label,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: LioraColors.iris400,
        disabledForegroundColor: LioraColors.textDisabled,
        minimumSize: const Size(48, 44),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
        textStyle: LioraText.labelSmall,
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: Color(0x990B1020),
      hintStyle: LioraText.body.copyWith(color: Color(0x8C9AA4BE)),
      labelStyle: LioraText.caption.copyWith(color: LioraColors.textSecondary),
      floatingLabelStyle: LioraText.caption.copyWith(color: LioraColors.iris400),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 16),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(16),
        borderSide: const BorderSide(color: LioraColors.hairline),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(16),
        borderSide: const BorderSide(color: LioraColors.hairline),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(16),
        borderSide: const BorderSide(color: LioraColors.iris400, width: 1.6),
      ),
      errorBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(16),
        borderSide: const BorderSide(color: LioraColors.rose500),
      ),
      focusedErrorBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(16),
        borderSide: const BorderSide(color: LioraColors.rose500, width: 1.6),
      ),
      errorStyle: LioraText.caption.copyWith(color: LioraColors.rose500),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: LioraColors.ion400,
      selectionColor: LioraColors.iris500.withValues(alpha: 0.35),
      selectionHandleColor: LioraColors.ion400,
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: LioraColors.ink700,
      contentTextStyle: LioraText.bodyL.copyWith(color: LioraColors.textPrimary, fontSize: 14),
      actionTextColor: LioraColors.ion400,
      elevation: 0,
      insetPadding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: const BorderSide(color: LioraColors.hairline),
      ),
    ),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: LioraColors.ink900,
      modalBackgroundColor: LioraColors.ink900,
      surfaceTintColor: Colors.transparent,
      showDragHandle: true,
      dragHandleColor: Color(0x33FFFFFF),
      elevation: 0,
      modalElevation: 0,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(28)),
      ),
      clipBehavior: Clip.antiAlias,
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: LioraColors.ink900,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(24),
        side: const BorderSide(color: LioraColors.hairline),
      ),
      titleTextStyle: LioraText.h3,
      contentTextStyle: LioraText.body,
    ),
    progressIndicatorTheme: const ProgressIndicatorThemeData(
      color: LioraColors.ion400,
      linearTrackColor: Color(0x14FFFFFF),
      circularTrackColor: Colors.transparent,
    ),
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: LioraColors.ink700,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: LioraColors.hairline),
      ),
      textStyle: LioraText.caption.copyWith(color: LioraColors.textPrimary),
      waitDuration: const Duration(milliseconds: 500),
    ),
    splashFactory: InkSparkle.splashFactory,
  );
}
