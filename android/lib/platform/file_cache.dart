import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// A file or folder copied into the app-private outbox, ready for the engine
/// to send.
@immutable
class CachedFile {
  const CachedFile({
    required this.path,
    required this.name,
    required this.size,
    this.isDirectory = false,
  });

  final String path;
  final String name;
  final int size;
  final bool isDirectory;
}

/// Bridge to `MainActivity.cacheFiles` / `cacheDirectory` on the
/// `app.liora/media` channel.
///
/// The Rust engine reads real filesystem paths, but Android's picker hands out
/// SAF `content://` URIs. This copies each pick into a private outbox directory
/// (streaming, 64 KiB chunks — never whole-file in memory) and returns the
/// resulting paths for [`EngineController.addPickedFiles`]. Folders are copied
/// recursively with their structure preserved.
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
    return _parseCached(raw);
  }

  /// Opens the system folder picker with multi-select and returns the chosen
  /// SAF directory-tree URIs (empty when the user cancels). Each URI can be
  /// handed to [cacheDirectory] to copy the folder into the outbox.
  static Future<List<String>> pickMultipleDirectories() async {
    try {
      final raw = await _channel.invokeMethod<List<Object?>>('pickMultipleDirectories');
      if (raw == null) return const <String>[];
      return raw.whereType<String>().toList(growable: false);
    } on PlatformException {
      return const <String>[];
    } on MissingPluginException {
      return const <String>[];
    }
  }

  /// Copy a SAF directory tree ([uri] from `FilePicker.pickDirectory()`) into
  /// the outbox, preserving its structure, and return its root directory.
  /// Returns `null` when the folder could not be prepared.
  static Future<CachedFile?> cacheDirectory({
    required String uri,
    String? name,
  }) async {
    if (uri.isEmpty) return null;
    final payload = jsonEncode(<String, String>{
      'uri': uri,
      if (name != null && name.isNotEmpty) 'name': name,
    });
    final String? raw;
    try {
      raw = await _channel.invokeMethod<String>('cacheDirectory', payload);
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
    final parsed = _parseCached(raw);
    return parsed.isEmpty ? null : parsed.first;
  }

  /// Delete outbox copies from the app cache once the user removes them from
  /// the outgoing selection (best effort; the native side only deletes paths
  /// inside its own `liora_outbox` directory).
  static Future<void> deletePaths(List<String> paths) async {
    if (paths.isEmpty) return;
    try {
      await _channel.invokeMethod<String>(
        'deleteCachedPaths',
        jsonEncode(paths),
      );
    } on PlatformException {
      // Space cleanup is best effort.
    } on MissingPluginException {
      // Not running on Android (tests, preview).
    }
  }

  static List<CachedFile> _parseCached(String? raw) {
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
            isDirectory: entry['dir'] == true,
          ));
        }
      }
    }
    return out;
  }
}
