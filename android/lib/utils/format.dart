import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

/// Formats a byte count using binary units: `0 B`, `512 B`, `1.5 KB`, `12.4 MB`, `1.2 GB`.
String formatBytes(num bytes, {int decimals = 1}) {
  if (bytes.isNaN || bytes.isInfinite) return '—';
  final value = bytes < 0 ? 0 : bytes;
  if (value < 1024) return '${value.round()} B';
  const units = <String>['KB', 'MB', 'GB', 'TB'];
  var scaled = value / 1024.0;
  var unit = 0;
  while (scaled >= 1024 && unit < units.length - 1) {
    scaled /= 1024.0;
    unit++;
  }
  final digits = scaled >= 100 ? 0 : decimals;
  return '${scaled.toStringAsFixed(digits)} ${units[unit]}';
}

/// Formats a transfer rate (`bytes_per_sec`) as e.g. `12.4 MB/s` or `0 B/s`.
String formatSpeed(num bytesPerSecond) {
  if (bytesPerSecond.isNaN || bytesPerSecond.isInfinite || bytesPerSecond <= 0) return '0 B/s';
  return '${formatBytes(bytesPerSecond, decimals: bytesPerSecond >= 1024 * 1024 ? 1 : 0)}/s';
}

/// Formats a duration in milliseconds as `m:ss` (or `h:mm:ss` past an hour),
/// e.g. `4:32` or `1:05:03`. Returns an em dash for negative/unknown values.
String formatDuration(int ms) {
  if (ms.isNaN || ms.isInfinite || ms < 0) return '—';
  final totalSeconds = ms ~/ 1000;
  final hours = totalSeconds ~/ 3600;
  final minutes = (totalSeconds % 3600) ~/ 60;
  final seconds = totalSeconds % 60;
  final mm = minutes.toString().padLeft(hours > 0 ? 2 : 1, '0');
  final ss = seconds.toString().padLeft(2, '0');
  return hours > 0 ? '$hours:$mm:$ss' : '$mm:$ss';
}

/// Formats an estimated-remaining duration. Returns `—` when not yet known
/// (`etaMs <= 0`), otherwise e.g. `~4:32 left`.
String formatEta(int etaMs) {
  if (etaMs <= 0) return '—';
  return '~${formatDuration(etaMs)} left';
}

/// Groups thousands with commas: `12345` → `12,345`.
String formatCount(int value) {
  final negative = value < 0;
  final digits = value.abs().toString();
  final buffer = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) buffer.write(',');
    buffer.write(digits[i]);
  }
  return negative ? '-$buffer' : buffer.toString();
}

/// Formats a pairing code as `XXXX-XXXX` (inserts the dash when missing).
String formatCode(String raw) {
  var clean = raw.toUpperCase().replaceAll(RegExp(r'[^A-Z0-9]'), '');
  if (clean.isEmpty) return '••••-••••';
  if (clean.length > 8) clean = clean.substring(0, 8);
  if (clean.length <= 4) return clean;
  return '${clean.substring(0, 4)}-${clean.substring(4)}';
}

/// Normalizes typed code input: uppercase, Crockford-style fold (I/L→1, O→0),
/// strips separators, caps at 8 characters and inserts the `XXXX-XXXX` dash.
String normalizeCodeInput(String raw) {
  var clean = raw
      .toUpperCase()
      .replaceAll('I', '1')
      .replaceAll('L', '1')
      .replaceAll('O', '0')
      .replaceAll(RegExp(r'[^A-Z0-9]'), '');
  if (clean.length > 8) clean = clean.substring(0, 8);
  if (clean.length <= 4) return clean;
  return '${clean.substring(0, 4)}-${clean.substring(4)}';
}

/// Raw 8 characters of a formatted code (no dash).
String rawCode(String formatted) => formatted.toUpperCase().replaceAll(RegExp(r'[^A-Z0-9]'), '');

/// Strips bidi override/isolate and control characters from untrusted names.
String sanitizeDisplayName(String name) {
  return name.replaceAll(RegExp(r'[\u0000-\u001F\u007F\u202A-\u202E\u2066-\u2069]'), '').trim();
}

String baseName(String path) {
  final parts = path.split(RegExp(r'[\\/]')).where((p) => p.isNotEmpty).toList();
  return parts.isEmpty ? path : parts.last;
}

/// Parent folders of a relative path (`a/b/c.txt` → `a/b`), or empty.
String parentOfRelative(String relativePath) {
  final normalized = relativePath.replaceAll('\\', '/');
  final slash = normalized.lastIndexOf('/');
  if (slash <= 0) return '';
  return normalized.substring(0, slash);
}

String capitalizeFirst(String value) {
  if (value.isEmpty) return value;
  return value[0].toUpperCase() + value.substring(1);
}

/// Formats a Unix-milliseconds timestamp as a short local date and time using
/// the active locale. Returns an em dash for zero/unknown timestamps.
String formatTimestamp(int ms, {String? locale}) {
  if (ms <= 0) return '—';
  final dt = DateTime.fromMillisecondsSinceEpoch(ms).toLocal();
  try {
    return DateFormat.yMd(locale).add_Hm().format(dt);
  } catch (_) {
    return DateFormat.yMd().add_Hm().format(dt);
  }
}

/// Human-friendly category label from the engine's category key.
String categoryLabel(String category) {
  final key = category.trim().toLowerCase();
  if (key.isEmpty) return 'Files';
  switch (key) {
    case 'images':
    case 'image':
    case 'photos':
      return 'Images';
    case 'videos':
    case 'video':
    case 'movies':
      return 'Videos';
    case 'audio':
    case 'music':
      return 'Audio';
    case 'documents':
    case 'document':
    case 'docs':
      return 'Documents';
    case 'archives':
    case 'archive':
      return 'Archives';
    case 'apps':
    case 'app':
    case 'executables':
    case 'programs':
    case 'installers':
      return 'Apps & installers';
    default:
      return capitalizeFirst(key);
  }
}

IconData _iconForExtension(String name) {
  final lower = name.toLowerCase();
  final dot = lower.lastIndexOf('.');
  final ext = dot >= 0 ? lower.substring(dot + 1) : '';
  if (const {'jpg', 'jpeg', 'png', 'gif', 'webp', 'heic', 'heif', 'bmp', 'svg', 'tiff'}.contains(ext)) {
    return Icons.image_outlined;
  }
  if (const {'mp4', 'mov', 'mkv', 'avi', 'webm', 'm4v', '3gp'}.contains(ext)) return Icons.movie_outlined;
  if (const {'mp3', 'wav', 'flac', 'aac', 'ogg', 'm4a', 'opus'}.contains(ext)) return Icons.music_note_outlined;
  if (const {'zip', 'rar', '7z', 'tar', 'gz', 'bz2', 'xz', 'iso'}.contains(ext)) return Icons.folder_zip_outlined;
  if (const {'pdf'}.contains(ext)) return Icons.picture_as_pdf_outlined;
  if (const {'apk', 'exe', 'msi', 'bat', 'cmd', 'sh', 'ps1', 'jar', 'appimage', 'deb', 'rpm'}.contains(ext)) {
    return Icons.terminal_outlined;
  }
  if (const {'doc', 'docx', 'txt', 'md', 'rtf', 'odt', 'xls', 'xlsx', 'csv', 'ppt', 'pptx', 'json', 'xml', 'yaml', 'yml'}.contains(ext)) {
    return Icons.description_outlined;
  }
  if (const {'ttf', 'otf', 'woff', 'woff2'}.contains(ext)) return Icons.font_download_outlined;
  return Icons.insert_drive_file_outlined;
}

/// Picks a Material icon from the engine category, with a filename-extension
/// fallback when the category is missing or generic.
IconData iconForCategory(String category, {bool isDir = false, String? name}) {
  if (isDir) return Icons.folder_outlined;
  final key = category.trim().toLowerCase();
  if (key.contains('image') || key.contains('photo') || key.contains('picture')) return Icons.image_outlined;
  if (key.contains('video') || key.contains('movie')) return Icons.movie_outlined;
  if (key.contains('audio') || key.contains('music') || key.contains('sound')) return Icons.music_note_outlined;
  if (key.contains('archive') || key.contains('compress')) return Icons.folder_zip_outlined;
  if (key.contains('app') || key.contains('exec') || key.contains('program') || key.contains('install')) {
    return Icons.terminal_outlined;
  }
  if (key.contains('doc') || key.contains('text') || key.contains('pdf') || key.contains('office')) {
    return Icons.description_outlined;
  }
  if (name != null && name.isNotEmpty) return _iconForExtension(name);
  return Icons.insert_drive_file_outlined;
}
