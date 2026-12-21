import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// A file copied into the app-private outbox, ready for the engine to send.
@immutable
class CachedFile {
  const CachedFile({required this.path, required this.name, required this.size});

  final String path;
  final String name;
  final int size;
}

/// Bridge to `MainActivity.cacheFiles` on the `app.liora/media` channel.
///
/// The Rust engine reads real filesystem paths, but Android's picker hands out
/// SAF `content://` URIs. This copies each pick into a private outbox directory
/// (streaming, 64 KiB chunks — never whole-file in memory) and returns the
/// resulting paths for [`EngineController.addPickedFiles`].
class FileCache {
  const FileCache._();

  static const MethodChannel _channel = MethodChannel('app.liora/media');

  /// Copy [picks] (uri + display name) into the outbox. Returns the cached
  /// files; entries that could not be read are omitted.
  static Future<List<CachedFile>> cacheFiles(
    List<({String uri, String name})> picks,
  ) async {
    if (picks.isEmpty) return const <CachedFile>[];
    final payload = jsonEncode(<Map<String, String>>[
      for (final p in picks) <String, String>{'uri': p.uri, 'name': p.name},
    ]);
    final String? raw;
    try {
      raw = await _channel.invokeMethod<String>('cacheFiles', payload);
    } on PlatformException {
      return const <CachedFile>[];
    } on MissingPluginException {
      return const <CachedFile>[];
    }
    if (raw == null || raw.isEmpty) return const <CachedFile>[];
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
          ));
        }
      }
    }
    return out;
  }
}