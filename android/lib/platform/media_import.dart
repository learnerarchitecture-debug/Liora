import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Result of an attempt to publish received files into public Downloads.
@immutable
class ImportOutcome {
  const ImportOutcome({
    required this.imported,
    required this.failed,
    required this.saved,
    this.channelError,
  });

  final int imported;
  final List<String> failed;
  final List<ImportedFile> saved;
  final String? channelError;

  bool get channelFailed => channelError != null;
}

@immutable
class ImportedFile {
  const ImportedFile({required this.name, required this.location});

  final String name;
  final String location;
}

/// Bridge to `MainActivity.importFiles` on the `app.liora/media` channel.
///
/// Contract (Kotlin side):
///   method  : `importFiles`
///   args    : JSON **string** — array of
///             `{final_path, name, relative_path, category_dir, mime}`
///   returns : JSON **string** —
///             `{imported: int, failed: [name...], saved: [{name, location}...]}`
///
/// The Kotlin side copies each internal file into
/// `Download/Liora/<category_dir>/<parent dirs of relative_path>/<name>` via
/// MediaStore (API 29+) or the legacy public Downloads directory (API < 29),
/// de-duplicating names with " (1)", " (2)", ….
///
/// Fallback: any platform/channel failure is reported through
/// [ImportOutcome.channelError] so the UI can show the internal final paths
/// instead of failing.
class MediaImporter {
  const MediaImporter._();

  static const MethodChannel _channel = MethodChannel('app.liora/media');

  static Future<ImportOutcome> importFiles(List<Map<String, dynamic>> items) async {
    if (items.isEmpty) {
      return const ImportOutcome(imported: 0, failed: <String>[], saved: <ImportedFile>[]);
    }
    if (!Platform.isAndroid) {
      return const ImportOutcome(
        imported: 0,
        failed: <String>[],
        saved: <ImportedFile>[],
        channelError: 'Public Downloads import is only available on Android.',
      );
    }
    try {
      final raw = await _channel.invokeMethod<String>('importFiles', jsonEncode(items));
      if (raw == null || raw.isEmpty) {
        return const ImportOutcome(
          imported: 0,
          failed: <String>[],
          saved: <ImportedFile>[],
          channelError: 'The importer returned an empty response.',
        );
      }
      final decoded = jsonDecode(raw);
      if (decoded is! Map) {
        return const ImportOutcome(
          imported: 0,
          failed: <String>[],
          saved: <ImportedFile>[],
          channelError: 'The importer returned an unexpected response.',
        );
      }
      final saved = <ImportedFile>[];
      final savedRaw = decoded['saved'];
      if (savedRaw is List) {
        for (final entry in savedRaw) {
          if (entry is Map) {
            saved.add(ImportedFile(
              name: (entry['name'] ?? '').toString(),
              location: (entry['location'] ?? '').toString(),
            ));
          }
        }
      }
      final failed = <String>[];
      final failedRaw = decoded['failed'];
      if (failedRaw is List) {
        for (final entry in failedRaw) {
          failed.add(entry.toString());
        }
      }
      return ImportOutcome(
        imported: (decoded['imported'] as num?)?.toInt() ?? 0,
        failed: failed,
        saved: saved,
      );
    } on MissingPluginException catch (error) {
      return ImportOutcome(
        imported: 0,
        failed: const <String>[],
        saved: const <ImportedFile>[],
        channelError: 'Importer unavailable: ${error.message ?? 'missing platform channel'}',
      );
    } on PlatformException catch (error) {
      return ImportOutcome(
        imported: 0,
        failed: const <String>[],
        saved: const <ImportedFile>[],
        channelError: error.message ?? error.code,
      );
    } catch (error) {
      return ImportOutcome(
        imported: 0,
        failed: const <String>[],
        saved: const <ImportedFile>[],
        channelError: error.toString(),
      );
    }
  }
}
