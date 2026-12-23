import 'dart:convert';

import 'package:flutter/services.dart';

import 'file_cache.dart';

/// Receives files shared into Liora from other Android apps
/// (Share Sheet: `ACTION_SEND` / `ACTION_SEND_MULTIPLE`).
///
/// `MainActivity.takeSharedFiles` copies the shared `content://` URIs into
/// the same private outbox used by the file picker and returns the cached
/// paths, so shared files can be queued for sending directly.
class SharedInbox {
  const SharedInbox._();

  static const MethodChannel _channel = MethodChannel('app.liora/media');

  static Future<List<CachedFile>> takeSharedFiles() async {
    final String? raw;
    try {
      raw = await _channel.invokeMethod<String>('takeSharedFiles');
    } on PlatformException {
      return const <CachedFile>[];
    } on MissingPluginException {
      return const <CachedFile>[];
    }
    if (raw == null || raw.isEmpty) return const <CachedFile>[];
    try {
      final decoded = jsonDecode(raw);
      if (decoded is! Map) return const <CachedFile>[];
      final out = <CachedFile>[];
      final files = decoded['files'];
      if (files is List) {
        for (final entry in files) {
          if (entry is Map) {
            final path = (entry['path'] ?? '').toString();
            if (path.isEmpty) continue;
            out.add(CachedFile(
              path: path,
              name: (entry['name'] ?? '').toString(),
              size: (entry['size'] as num?)?.toInt() ?? 0,
              isDirectory: entry['dir'] == true,
            ));
          }
        }
      }
      return out;
    } catch (_) {
      return const <CachedFile>[];
    }
  }
}
