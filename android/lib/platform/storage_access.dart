import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Capability/result info for the opt-in "write received files straight to
/// Downloads" mode (All Files Access, Android 11+).
@immutable
class DirectDownloadInfo {
  const DirectDownloadInfo({
    required this.available,
    required this.granted,
    this.root,
  });

  /// True on Android 11+ (API 30), where All Files Access exists.
  final bool available;

  /// True when the user has granted Liora "All files access".
  final bool granted;

  /// The public `Download/Liora` directory to use as the receive root, or null
  /// when unavailable.
  final String? root;
}

/// Bridge to MainActivity's All-Files-Access helpers on `app.liora/platform`.
///
/// The direct-to-Downloads mode is strictly opt-in: [info] only reports
/// capability/grant state, and [requestAllFilesAccess] merely opens the system
/// page for the user to decide. Nothing here grants or assumes access.
class StorageAccess {
  const StorageAccess._();

  static const MethodChannel _channel = MethodChannel('app.liora/platform');

  static Future<DirectDownloadInfo> info() async {
    try {
      final result =
          await _channel.invokeMapMethod<String, dynamic>('getDirectDownloadInfo');
      if (result == null) {
        return const DirectDownloadInfo(available: false, granted: false);
      }
      final root = result['root'] as String?;
      return DirectDownloadInfo(
        available: result['available'] == true,
        granted: result['granted'] == true,
        root: (root == null || root.isEmpty) ? null : root,
      );
    } catch (_) {
      return const DirectDownloadInfo(available: false, granted: false);
    }
  }

  /// Open the system "All files access" page for Liora. True if it launched.
  static Future<bool> requestAllFilesAccess() async {
    try {
      return await _channel.invokeMethod<bool>('requestAllFilesAccess') ?? false;
    } catch (_) {
      return false;
    }
  }
}
