import 'package:flutter/services.dart';

/// Bridge to `MainActivity.consumeLaunchAction` on the `app.liora/platform`
/// channel. Returns the pending shortcut / Quick Settings deep-link action
/// exactly once (the native side clears it on read), or `null` when nothing is
/// pending or the call fails. Every failure path yields `null` so a missing or
/// broken bridge can never break a normal launch — the app simply opens as usual.
class LaunchAction {
  const LaunchAction._();

  static const MethodChannel _channel = MethodChannel('app.liora/platform');

  static Future<String?> consume() async {
    try {
      final value = await _channel.invokeMethod<Object?>('consumeLaunchAction');
      return value is String ? value : null;
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    } catch (_) {
      return null;
    }
  }
}
