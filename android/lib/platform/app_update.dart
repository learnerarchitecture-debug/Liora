import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';

/// Public repository that hosts Liora releases and update metadata.
const String lioraRepoSlug = 'learnerarchitecture-debug/Liora';
const String lioraReleasesPageUrl = 'https://github.com/$lioraRepoSlug/releases';
const String _latestReleaseApiUrl =
    'https://api.github.com/repos/$lioraRepoSlug/releases/latest';

/// Must match `version:` in pubspec.yaml (kept as a fallback for the rare case
/// where the platform channel is unavailable, e.g. in widget previews).
const String lioraFallbackVersionName = '1.3.0';
const int lioraFallbackVersionCode = 14;

const MethodChannel _platformChannel = MethodChannel('app.liora/platform');

class AppVersionInfo {
  const AppVersionInfo({required this.name, required this.build});

  final String name;
  final int build;

  String get label => '$name ($build)';
}

class UpdateAsset {
  const UpdateAsset({
    required this.name,
    required this.url,
    required this.size,
    this.digest,
  });

  final String name;
  final String url;
  final int size;

  /// Raw GitHub `digest` field (e.g. `sha256:<64 hex chars>`), when published.
  final String? digest;

  /// Lowercase hex SHA-256 digest, or `null` when missing/malformed.
  /// Downloads fail closed unless this is non-null.
  String? get digestHex => parseSha256Digest(digest);
}

/// Parse GitHub's asset `digest` field (`sha256:<64 hex chars>`) into a
/// lowercase hex string. Anything else yields `null` so callers fail closed.
String? parseSha256Digest(String? raw) {
  if (raw == null) return null;
  final trimmed = raw.trim();
  final colon = trimmed.indexOf(':');
  if (colon <= 0) return null;
  final algorithm = trimmed.substring(0, colon).toLowerCase();
  if (algorithm != 'sha256') return null;
  final hex = trimmed.substring(colon + 1).trim();
  if (hex.length != 64 || !RegExp(r'^[0-9a-fA-F]{64}$').hasMatch(hex)) {
    return null;
  }
  return hex.toLowerCase();
}

class _DigestCollector implements Sink<Digest> {
  Digest? value;

  @override
  void add(Digest data) {
    value = data;
  }

  @override
  void close() {}
}

class UpdateRelease {
  const UpdateRelease({
    required this.tag,
    required this.version,
    required this.title,
    required this.notes,
    required this.htmlUrl,
    required this.assets,
  });

  final String tag;
  final String version;
  final String title;
  final String notes;
  final String htmlUrl;
  final List<UpdateAsset> assets;

  /// Pick the APK attached to the release. Prefers a universal APK, then one
  /// whose name matches the release version, then an arm64 build.
  UpdateAsset? get apkAsset {
    UpdateAsset? best;
    var bestScore = -1;
    final versionLower = version.toLowerCase();
    for (final asset in assets) {
      final lower = asset.name.toLowerCase();
      if (!lower.endsWith('.apk')) continue;
      var score = 0;
      if (lower.contains('universal')) score += 4;
      if (versionLower.isNotEmpty && lower.contains(versionLower)) score += 2;
      if (lower.contains('arm64') || lower.contains('aarch64')) score += 1;
      if (score > bestScore) {
        best = asset;
        bestScore = score;
      }
    }
    return best;
  }
}

enum UpdateCheckKind { upToDate, available, noReleases }

class UpdateCheckResult {
  const UpdateCheckResult.noReleases()
      : kind = UpdateCheckKind.noReleases,
        release = null,
        latestVersion = '';

  const UpdateCheckResult.upToDate(this.latestVersion)
      : kind = UpdateCheckKind.upToDate,
        release = null;

  const UpdateCheckResult.available(UpdateRelease this.release)
      : kind = UpdateCheckKind.available,
        latestVersion = '';

  final UpdateCheckKind kind;
  final UpdateRelease? release;
  final String latestVersion;
}

class UpdateException implements Exception {
  const UpdateException(this.message);

  final String message;

  @override
  String toString() => message;
}

class UpdateCancelled implements Exception {
  const UpdateCancelled();
}

/// SemVer parser/comparator shared by the updater. Accepts an optional leading
/// `v`, build metadata (`+N`), up to three numeric components and an optional
/// pre-release suffix (`-alpha.1`).
class LioraVersion implements Comparable<LioraVersion> {
  LioraVersion(this.parts, this.prerelease);

  final List<int> parts;
  final List<String>? prerelease;

  static LioraVersion? parse(String raw) {
    var text = raw.trim();
    if (text.startsWith('v') || text.startsWith('V')) {
      text = text.substring(1);
    }
    text = text.split('+').first;
    var core = text;
    List<String>? pre;
    final dash = text.indexOf('-');
    if (dash >= 0) {
      core = text.substring(0, dash);
      final preText = text.substring(dash + 1);
      if (preText.isNotEmpty) pre = preText.split('.');
    }
    final bits = core.split('.');
    if (bits.isEmpty || bits.length > 3) return null;
    final parsed = <int>[];
    for (final bit in bits) {
      final value = int.tryParse(bit);
      if (value == null || value < 0) return null;
      parsed.add(value);
    }
    while (parsed.length < 3) {
      parsed.add(0);
    }
    return LioraVersion(parsed, pre);
  }

  @override
  int compareTo(LioraVersion other) {
    for (var i = 0; i < 3; i++) {
      final order = parts[i].compareTo(other.parts[i]);
      if (order != 0) return order;
    }
    final left = prerelease;
    final right = other.prerelease;
    if (left == null && right == null) return 0;
    if (left == null) return 1;
    if (right == null) return -1;
    final length = left.length > right.length ? left.length : right.length;
    for (var i = 0; i < length; i++) {
      if (i >= left.length) return -1;
      if (i >= right.length) return 1;
      final leftNumber = int.tryParse(left[i]);
      final rightNumber = int.tryParse(right[i]);
      int order;
      if (leftNumber != null && rightNumber != null) {
        order = leftNumber.compareTo(rightNumber);
      } else if (leftNumber != null) {
        order = -1;
      } else if (rightNumber != null) {
        order = 1;
      } else {
        order = left[i].toLowerCase().compareTo(right[i].toLowerCase());
      }
      if (order != 0) return order;
    }
    return 0;
  }
}

bool isNewerLioraVersion(String candidate, String current) {
  final latest = LioraVersion.parse(candidate);
  final running = LioraVersion.parse(current);
  if (latest == null || running == null) return false;
  return latest.compareTo(running) > 0;
}

/// Check GitHub Releases for a newer release (one foreground check when the
/// app opens, plus the explicit "Check for updates" action). Returns normally
/// for "up to date", "update available" and "no releases yet"; throws
/// [UpdateException] for network/API failures.
Future<UpdateCheckResult> checkForLioraUpdate(String currentVersion) async {
  final client = HttpClient()
    ..connectionTimeout = const Duration(seconds: 12);
  try {
    final request = await client
        .getUrl(Uri.parse(_latestReleaseApiUrl))
        .timeout(const Duration(seconds: 12));
    request.headers.set(HttpHeaders.userAgentHeader, 'Liora/$currentVersion');
    request.headers.set(HttpHeaders.acceptHeader, 'application/vnd.github+json');
    request.headers.set('X-GitHub-Api-Version', '2022-11-28');
    final response =
        await request.close().timeout(const Duration(seconds: 20));
    final body = await response
        .transform(utf8.decoder)
        .join()
        .timeout(const Duration(seconds: 20));
    if (response.statusCode == 404) {
      return const UpdateCheckResult.noReleases();
    }
    if (response.statusCode != 200) {
      String? apiMessage;
      try {
        final decoded = jsonDecode(body);
        if (decoded is Map && decoded['message'] is String) {
          apiMessage = (decoded['message'] as String).trim();
        }
      } catch (_) {
        // Use the HTTP status fallback below.
      }
      if ((response.statusCode == 403 || response.statusCode == 429) &&
          apiMessage != null &&
          apiMessage.toLowerCase().contains('rate limit')) {
        throw const UpdateException(
          "GitHub's rate limit was reached. Try again in a little while.",
        );
      }
      throw UpdateException(
        apiMessage != null && apiMessage.isNotEmpty
            ? 'GitHub returned HTTP ${response.statusCode}: $apiMessage'
            : 'GitHub returned HTTP ${response.statusCode}.',
      );
    }
    final decoded = jsonDecode(body);
    if (decoded is! Map) {
      throw const UpdateException('GitHub returned an unexpected response.');
    }
    final release = _parseRelease(decoded);
    if (isNewerLioraVersion(release.tag, currentVersion)) {
      return UpdateCheckResult.available(release);
    }
    return UpdateCheckResult.upToDate(release.version);
  } on UpdateException {
    rethrow;
  } on TimeoutException {
    throw const UpdateException(
      "Couldn't reach GitHub. Check your internet connection and try again.",
    );
  } on SocketException {
    throw const UpdateException(
      "Couldn't reach GitHub. Check your internet connection and try again.",
    );
  } on HandshakeException {
    throw const UpdateException(
      "Couldn't establish a secure connection to GitHub.",
    );
  } on HttpException {
    throw const UpdateException(
      "Couldn't reach GitHub. Check your internet connection and try again.",
    );
  } on FormatException {
    throw const UpdateException('GitHub returned an unexpected response.');
  } finally {
    client.close(force: true);
  }
}

UpdateRelease _parseRelease(Map<dynamic, dynamic> map) {
  final tagRaw = map['tag_name'];
  final tag = tagRaw is String ? tagRaw.trim() : '';
  if (tag.isEmpty) {
    throw const UpdateException('GitHub returned a release without a version tag.');
  }
  final version = tag.startsWith('v') || tag.startsWith('V') ? tag.substring(1) : tag;
  final nameRaw = map['name'];
  final title =
      nameRaw is String && nameRaw.trim().isNotEmpty ? nameRaw.trim() : tag;
  final htmlRaw = map['html_url'];
  final htmlUrl = htmlRaw is String && htmlRaw.startsWith('https://')
      ? htmlRaw
      : lioraReleasesPageUrl;
  final notesRaw = map['body'];
  final notes = notesRaw is String ? notesRaw.trim() : '';
  final assets = <UpdateAsset>[];
  final list = map['assets'];
  if (list is List) {
    for (final item in list) {
      if (item is! Map) continue;
      final name = item['name'];
      final url = item['browser_download_url'];
      final size = item['size'];
      final digest = item['digest'];
      if (name is String &&
          url is String &&
          url.startsWith('https://') &&
          name.toLowerCase().endsWith('.apk')) {
        assets.add(
          UpdateAsset(
            name: name,
            url: url,
            size: size is num ? size.toInt() : 0,
            digest: digest is String ? digest.trim() : null,
          ),
        );
      }
    }
  }
  return UpdateRelease(
    tag: tag,
    version: version,
    title: title,
    notes: notes,
    htmlUrl: htmlUrl,
    assets: assets,
  );
}

/// One in-flight APK download. Streams straight to the app's private update
/// folder in the cache directory (never loaded into memory) and verifies the
/// received length before exposing the file.
class UpdateDownloadTask {
  HttpClient? _client;
  bool _cancelled = false;

  bool get isCancelled => _cancelled;

  void cancel() {
    _cancelled = true;
    _client?.close(force: true);
  }

  Future<File> download(
    UpdateAsset asset, {
    required String currentVersion,
    required void Function(int received, int total) onProgress,
  }) async {
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 12);
    _client = client;
    IOSink? sink;
    File? part;
    try {
      if (_cancelled) throw const UpdateCancelled();
      final expectedDigest = asset.digestHex;
      if (expectedDigest == null) {
        throw const UpdateException(
          "This release doesn't publish a SHA-256 digest for the update, so Liora won't download it automatically. Use the release page instead.",
        );
      }
      final directory = await getTemporaryDirectory();
      final updatesDir = Directory(
        '${directory.path}${Platform.pathSeparator}updates',
      );
      await updatesDir.create(recursive: true);
      final safeName = _safeApkName(asset.name);
      final target = File('${updatesDir.path}${Platform.pathSeparator}$safeName');
      final partFile = File('${target.path}.part');
      part = partFile;
      if (await partFile.exists()) await partFile.delete();

      final request = await client
          .getUrl(Uri.parse(asset.url))
          .timeout(const Duration(seconds: 20));
      request.headers.set(HttpHeaders.userAgentHeader, 'Liora/$currentVersion');
      request.headers.set(HttpHeaders.acceptHeader, 'application/octet-stream');
      final response =
          await request.close().timeout(const Duration(seconds: 30));
      if (response.statusCode != 200) {
        await response.drain<void>().catchError((_) {});
        throw UpdateException(
          'GitHub returned HTTP ${response.statusCode} while downloading the update.',
        );
      }
      final expected = response.contentLength > 0
          ? response.contentLength
          : (asset.size > 0 ? asset.size : 0);
      sink = partFile.openWrite();
      var received = 0;
      final digestCollector = _DigestCollector();
      final hashSink = sha256.startChunkedConversion(digestCollector);
      final stopwatch = Stopwatch()..start();
      var lastReportedMs = -1000;
      await for (final chunk in response.timeout(const Duration(seconds: 30))) {
        if (_cancelled) throw const UpdateCancelled();
        hashSink.add(chunk);
        sink.add(chunk);
        received += chunk.length;
        final elapsed = stopwatch.elapsedMilliseconds;
        if (elapsed - lastReportedMs >= 120 ||
            (expected > 0 && received >= expected)) {
          lastReportedMs = elapsed;
          onProgress(received, expected);
        }
      }
      await sink.flush();
      await sink.close();
      sink = null;
      hashSink.close();
      if (_cancelled) throw const UpdateCancelled();
      if (expected > 0 && received != expected) {
        throw UpdateException(
          'The update download was incomplete ($received of $expected bytes).',
        );
      }
      final actualDigest = digestCollector.value?.toString();
      if (actualDigest == null || actualDigest != expectedDigest) {
        throw const UpdateException(
          'The update failed its SHA-256 check and was discarded. Try again, or download it from the release page.',
        );
      }
      if (await target.exists()) await target.delete();
      await partFile.rename(target.path);
      part = null;
      onProgress(received, received);
      return target;
    } on UpdateCancelled {
      rethrow;
    } on UpdateException {
      rethrow;
    } on TimeoutException {
      if (_cancelled) throw const UpdateCancelled();
      throw const UpdateException(
        'The update download timed out. Check your connection and try again.',
      );
    } on SocketException {
      if (_cancelled) throw const UpdateCancelled();
      throw const UpdateException(
        "Couldn't reach GitHub to download the update. Check your connection and try again.",
      );
    } on HandshakeException {
      if (_cancelled) throw const UpdateCancelled();
      throw const UpdateException(
        "Couldn't establish a secure connection to GitHub.",
      );
    } on HttpException {
      if (_cancelled) throw const UpdateCancelled();
      throw const UpdateException('The update download was interrupted. Try again.');
    } on FileSystemException {
      throw const UpdateException(
        "Couldn't save the update on this device. Free up a little storage and try again.",
      );
    } finally {
      try {
        await sink?.close();
      } catch (_) {}
      _client = null;
      client.close(force: true);
      final leftover = part;
      if (leftover != null) {
        try {
          if (await leftover.exists()) await leftover.delete();
        } catch (_) {}
      }
    }
  }
}

String _safeApkName(String raw) {
  final base = raw.split(RegExp(r'[\\/]')).last;
  final cleaned = base
      .replaceAll(RegExp(r'[^A-Za-z0-9._ -]'), '')
      .trim()
      .replaceAll(RegExp(r'^\.+'), '');
  final name = cleaned.isEmpty ? 'Liora-update' : cleaned;
  return name.toLowerCase().endsWith('.apk') ? name : '$name.apk';
}

Future<AppVersionInfo> getAppVersionInfo() async {
  try {
    final result =
        await _platformChannel.invokeMapMethod<String, dynamic>('getVersion');
    if (result != null) {
      final name = (result['versionName'] as String?)?.trim() ?? '';
      final build = (result['versionCode'] as num?)?.toInt() ??
          lioraFallbackVersionCode;
      if (name.isNotEmpty) {
        return AppVersionInfo(name: name, build: build);
      }
    }
  } catch (_) {
    // Fall through to the compile-time fallback.
  }
  return const AppVersionInfo(
    name: lioraFallbackVersionName,
    build: lioraFallbackVersionCode,
  );
}

/// Open an https release page in the system browser.
Future<bool> openExternalUrl(String url) async {
  if (!url.startsWith('https://')) return false;
  try {
    return await _platformChannel
            .invokeMethod<bool>('openUrl', <String, String>{'url': url}) ??
        false;
  } catch (_) {
    return false;
  }
}

/// Ask Android to open its package installer for a downloaded APK. Returns
/// whether the installer opened, the user must first grant "install unknown
/// apps" for Liora, or the install intent failed.
Future<ApkInstallOutcome> launchApkInstaller(String path) async {
  try {
    final result = await _platformChannel.invokeMethod<String>(
      'installApk',
      <String, String>{'path': path},
    );
    switch (result) {
      case 'started':
        return ApkInstallOutcome.started;
      case 'permission_required':
        return ApkInstallOutcome.permissionRequired;
      case 'signature_mismatch':
        return ApkInstallOutcome.signatureMismatch;
      default:
        return ApkInstallOutcome.failed;
    }
  } catch (_) {
    return ApkInstallOutcome.failed;
  }
}

enum ApkInstallOutcome { started, permissionRequired, signatureMismatch, failed }
