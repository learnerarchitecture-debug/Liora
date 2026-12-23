import 'package:flutter/services.dart';

const MethodChannel _platformChannel = MethodChannel('app.liora/platform');

/// Enable/disable the Android capture shield (`FLAG_SECURE`) while one-time
/// pairing material (QR code, 8-character code) is visible. Prevents
/// screenshots, screen recording and thumbnails in the recent-apps switcher.
/// No-op when the platform channel is unavailable (tests/previews).
Future<void> setSecureScreen(bool enabled) async {
  try {
    await _platformChannel.invokeMethod<bool>(
      'setSecureScreen',
      <String, dynamic>{'enabled': enabled},
    );
  } catch (_) {
    // Best-effort: pairing still works if the platform refuses.
  }
}
