import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:path_provider/path_provider.dart';

import '../platform/file_cache.dart';
import '../platform/media_import.dart';
import '../platform/storage_access.dart';
import '../platform/transfer_notification.dart';
import 'demo_transport.dart';
import 'models.dart';
import 'transport.dart';

enum EngineStatus { loading, ready, unavailable }

/// A file or folder picked by the user on this device. [path] is the
/// cached/local path handed to the engine via `add_outgoing`. Folders are
/// walked by the engine with their structure preserved.
@immutable
class PickedFile {
  const PickedFile({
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

enum ImportPhase { none, importing, done, fallback }

@immutable
class ImportStatus {
  const ImportStatus({
    this.phase = ImportPhase.none,
    this.imported = 0,
    this.failed = const <String>[],
    this.saved = const <ImportedFile>[],
    this.message,
    this.key,
  });

  final ImportPhase phase;
  final int imported;
  final List<String> failed;
  final List<ImportedFile> saved;
  final String? message;
  final String? key;
}

/// Owns the native engine (or the preview stand-in), polls its snapshot every
/// 250 ms while the app is in the foreground, sends JSON commands, and runs
/// the Android MediaStore import when a receive completes.
class EngineController extends ChangeNotifier with WidgetsBindingObserver {
  EngineController();

  static const Duration pollInterval = Duration(milliseconds: 250);

  EngineStatus _status = EngineStatus.loading;
  String? _engineError;
  String? _engineDetail;
  bool _demo = false;
  bool _disposed = false;
  bool _observerAdded = false;
  AppLifecycleState _lifecycle = AppLifecycleState.resumed;
  int _attempt = 0;

  LioraSnapshot _snapshot = LioraSnapshot.empty();
  ImportStatus _import = const ImportStatus();
  final List<PickedFile> _picked = <PickedFile>[];
  String _alias = 'Android';
  String _prefsPath = '';
  String _expectedDownloadRoot = '';
  String _themeMode = 'system'; // "system" | "light" | "dark"
  bool _reducedMotion = false;
  String _language = 'en';

  /// Opt-in preference: write received files straight into public
  /// Download/Liora (All Files Access) instead of staging + MediaStore import.
  bool _directDownloads = false;

  /// True while the running engine is actually using the direct receive root
  /// (preference set AND permission granted). Decided at engine start.
  bool _directModeActive = false;

  EngineTransport? _transport;
  Timer? _pollTimer;
  String? _lastRaw;
  int _importSeq = 0;

  EngineStatus get status => _status;
  String? get engineError => _engineError;
  String? get engineDetail => _engineDetail;
  bool get demoMode => _demo;
  LioraSnapshot get snapshot => _snapshot;
  ImportStatus get importStatus => _import;
  List<PickedFile> get pickedFiles => List<PickedFile>.unmodifiable(_picked);
  String get expectedDownloadRoot => _expectedDownloadRoot;
  String get themeMode => _themeMode;
  bool get reducedMotion => _reducedMotion;
  String get language => _language;

  /// The user's direct-to-Downloads preference (may be off if the permission is
  /// not granted yet).
  bool get directDownloads => _directDownloads;

  /// True when the running engine is actually writing receives straight to
  /// public Download/Liora (preference on AND All Files Access granted).
  bool get directModeActive => _directModeActive;

  /// Alias currently shown in the UI (engine value once running, local
  /// preference otherwise).
  String get localAlias {
    final fromEngine = _snapshot.localAlias.trim();
    return fromEngine.isNotEmpty ? fromEngine : _alias;
  }

  // ---------------------------------------------------------------------------
  // Lifecycle
  // ---------------------------------------------------------------------------

  Future<void> init() async {
    if (!_observerAdded) {
      WidgetsBinding.instance.addObserver(this);
      _observerAdded = true;
    }
    await _loadPrefs();
    await _startEngine();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _lifecycle = state;
    if (state == AppLifecycleState.resumed) {
      // Returning to the foreground: allow trusted receive again and refresh.
      if (_transport != null) {
        unawaited(command(<String, dynamic>{'cmd': 'set_foreground', 'active': true}, refresh: false));
      }
      _refresh(force: true);
    } else if (state == AppLifecycleState.inactive ||
        state == AppLifecycleState.hidden ||
        state == AppLifecycleState.paused ||
        state == AppLifecycleState.detached) {
      // Leaving the foreground auto-disarms trusted receive (no background
      // trusted listeners, doc 06 §6.4).
      if (_transport != null) {
        unawaited(command(<String, dynamic>{'cmd': 'set_foreground', 'active': false}, refresh: false));
      }
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _attempt++;
    _stopPolling();
    if (_observerAdded) {
      WidgetsBinding.instance.removeObserver(this);
      _observerAdded = false;
    }
    _transport?.dispose();
    _transport = null;
    super.dispose();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  // ---------------------------------------------------------------------------
  // Preferences (alias survives restarts)
  // ---------------------------------------------------------------------------

  Directory? _supportDir;

  Future<Directory?> _resolveSupportDir() async {
    if (_supportDir != null) return _supportDir;
    try {
      _supportDir = await getApplicationSupportDirectory();
    } catch (error) {
      if (kDebugMode) debugPrint('Liora: app support directory unavailable: $error');
      _supportDir = null;
    }
    return _supportDir;
  }

  Future<void> _loadPrefs() async {
    try {
      final support = await _resolveSupportDir();
      if (support == null) return;
      final sep = Platform.pathSeparator;
      _prefsPath = '${support.path}${sep}liora_prefs.json';
      final expectedRoot = '${support.path}${sep}liora${sep}inbox';
      if (_expectedDownloadRoot.isEmpty) _expectedDownloadRoot = expectedRoot;
      final file = File(_prefsPath);
      if (!file.existsSync()) return;
      final decoded = jsonDecode(await file.readAsString());
      if (decoded is Map) {
        final alias = decoded['alias'];
        if (alias is String && alias.trim().isNotEmpty && alias.trim().runes.length <= 32) {
          _alias = alias.trim();
        }
        final theme = decoded['theme_mode'];
        if (theme is String && const <String>{'system', 'light', 'dark'}.contains(theme)) {
          _themeMode = theme;
        }
        _reducedMotion = decoded['reduced_motion'] == true;
        final language = decoded['language'];
        if (language is String && language.trim().isNotEmpty && language.length <= 16) {
          _language = language.trim();
        }
        _directDownloads = decoded['direct_downloads'] == true;
      }
    } catch (error) {
      if (kDebugMode) debugPrint('Liora: could not read preferences: $error');
    }
  }

  Future<void> _savePrefs() async {
    try {
      if (_prefsPath.isEmpty) {
        final support = await _resolveSupportDir();
        if (support == null) return;
        _prefsPath = '${support.path}${Platform.pathSeparator}liora_prefs.json';
      }
      await File(_prefsPath).writeAsString(jsonEncode(<String, dynamic>{
        'alias': _alias,
        'theme_mode': _themeMode,
        'reduced_motion': _reducedMotion,
        'language': _language,
        'direct_downloads': _directDownloads,
      }));
    } catch (error) {
      if (kDebugMode) debugPrint('Liora: could not save preferences: $error');
    }
  }

  Future<String?> setThemeMode(String mode) async {
    if (!const <String>{'system', 'light', 'dark'}.contains(mode)) {
      return 'Unsupported theme mode.';
    }
    if (_themeMode == mode) return null;
    _themeMode = mode;
    await _savePrefs();
    _notify();
    return null;
  }

  Future<void> setReducedMotion(bool value) async {
    if (_reducedMotion == value) return;
    _reducedMotion = value;
    await _savePrefs();
    _notify();
  }

  Future<String?> setLanguage(String language) async {
    final value = language.trim();
    if (value.isEmpty || value.length > 16) return 'Unsupported language.';
    if (_language == value) return null;
    _language = value;
    await _savePrefs();
    _notify();
    return null;
  }

  /// Toggle the opt-in direct-to-Downloads receive mode (All Files Access).
  ///
  /// When on (and granted), received files are written straight into public
  /// Download/Liora with no staging copy — useful for very large transfers where
  /// the staging + import step would need roughly double the free space. Requires
  /// Android 11+ and the "All files access" permission; enabling without it opens
  /// the system page. Applies by restarting the engine, so it declines while a
  /// transfer is active.
  Future<String?> setDirectDownloads(bool enabled) async {
    if (!Platform.isAndroid) {
      return 'Direct-to-Downloads is only available on Android.';
    }
    if (_directDownloads == enabled) return null;
    final info = await StorageAccess.info();
    if (enabled && !info.available) {
      return 'This feature needs Android 11 or newer.';
    }
    final phase = _snapshot.phase;
    final sessionActive = phase != 'idle' && phase != 'offer' && !_snapshot.isTerminal;
    if (sessionActive) {
      return 'Finish or cancel the current transfer first.';
    }
    if (enabled && !info.granted) {
      await StorageAccess.requestAllFilesAccess();
      return 'Allow "All files access" for Liora on the next screen, then turn this on again.';
    }
    _directDownloads = enabled;
    await _savePrefs();
    // Restart the engine so the new receive root takes effect cleanly.
    await _startEngine();
    _notify();
    return null;
  }

  // ---------------------------------------------------------------------------
  // Engine startup
  // ---------------------------------------------------------------------------

  Future<void> _startEngine() async {
    final attempt = ++_attempt;
    _stopPolling();
    _status = EngineStatus.loading;
    _notify();

    String? failureMessage;
    String? failureDetail;
    try {
      final support = await _resolveSupportDir();
      if (support == null) {
        throw EngineLoadException('App storage is unavailable on this device.');
      }
      final sep = Platform.pathSeparator;
      final dataDir = Directory('${support.path}${sep}liora');
      final inboxDir = Directory('${dataDir.path}${sep}inbox');
      await dataDir.create(recursive: true);
      await inboxDir.create(recursive: true);

      // Choose the receive root. The opt-in direct-to-Downloads mode (All Files
      // Access, Android 11+) points the engine straight at public
      // Download/Liora so received files land there with no staging copy; the
      // default stages in the app-private inbox and imports to Downloads after.
      String downloadRoot = inboxDir.path;
      _directModeActive = false;
      if (_directDownloads && Platform.isAndroid) {
        final info = await StorageAccess.info();
        if (info.available && info.granted && info.root != null) {
          downloadRoot = info.root!;
          _directModeActive = true;
        }
      }
      _expectedDownloadRoot = downloadRoot;

      final config = <String, dynamic>{
        'data_dir': dataDir.path,
        'download_root': downloadRoot,
        'alias': _alias,
        'discovery': true,
        'listen_port': 0,
        'allow_loopback_join': false,
      };
      if (_directModeActive) {
        // Direct-to-Downloads mode must force the public Download/Liora
        // folder, even when a custom root was persisted in settings.json.
        config['root_override'] = downloadRoot;
      }
      final transport = FfiEngineTransport.open(jsonEncode(config));
      if (_disposed || attempt != _attempt) {
        transport.dispose();
        return;
      }
      _transport?.dispose();
      _transport = transport;
      _demo = false;
      _lastRaw = null;
      _engineError = null;
      _engineDetail = null;
      _resetImport();
      _status = EngineStatus.ready;
      unawaited(command(
        <String, dynamic>{'cmd': 'set_foreground', 'active': _lifecycle == AppLifecycleState.resumed},
        refresh: false,
      ));
      _refresh(force: true);
      _startPolling();
      if (_picked.isNotEmpty) {
        // Restore the sender's selection after a retry/reload.
        unawaited(_pushOutgoing());
      }
    } catch (error) {
      if (_disposed || attempt != _attempt) return;
      if (error is EngineLoadException) {
        failureMessage = error.message;
        failureDetail = error.detail;
      } else {
        failureMessage = 'The Liora engine could not start on this device.';
        failureDetail = error.toString();
      }
      _transport?.dispose();
      _transport = null;
      _demo = false;
      _lastRaw = null;
      _snapshot = LioraSnapshot.empty(localAlias: _alias, downloadRoot: _expectedDownloadRoot);
      _resetImport();
      _engineError = failureMessage;
      _engineDetail = failureDetail;
      _status = EngineStatus.unavailable;
      _notify();
    }
  }

  /// Retry loading the native engine.
  Future<void> retry() async {
    if (_status == EngineStatus.loading) return;
    await _startEngine();
  }

  /// Switch to the clearly-labelled, in-app preview engine (sample data only).
  /// Useful for checking every screen when `libliora_ffi.so` is not bundled.
  Future<void> enableDemoMode() async {
    _attempt++;
    _stopPolling();
    _transport?.dispose();
    _demo = true;
    _engineError = null;
    _engineDetail = null;
    _lastRaw = null;
    _resetImport();
    final sep = Platform.pathSeparator;
    final root = _expectedDownloadRoot.isNotEmpty
        ? _expectedDownloadRoot
        : '${Platform.isAndroid ? '/data/user/0/app.liora/files' : Directory.systemTemp.path}${sep}liora${sep}inbox';
    _snapshot = LioraSnapshot.empty(localAlias: _alias, downloadRoot: root);
    _transport = DemoEngine(alias: _alias, downloadRoot: root);
    _status = EngineStatus.ready;
    _refresh(force: true);
    _startPolling();
    _notify();
  }

  /// Leave preview mode and try to load the real engine again.
  Future<void> exitDemoMode() async {
    _demo = false;
    _transport?.dispose();
    _transport = null;
    await _startEngine();
  }

  void _startPolling() {
    _pollTimer?.cancel();
    _pollTimer = Timer.periodic(pollInterval, (_) {
      // Keep polling while a session is active even if the screen is off /
      // app is backgrounded, so the foreground notification stays current.
      final activeSession = !_snapshot.isIdle && !_snapshot.isTerminal;
      if (_lifecycle == AppLifecycleState.resumed || activeSession) _refresh();
    });
  }

  void _stopPolling() {
    _pollTimer?.cancel();
    _pollTimer = null;
  }

  // ---------------------------------------------------------------------------
  // Snapshot polling
  // ---------------------------------------------------------------------------

  void _refresh({bool force = false}) {
    final transport = _transport;
    if (transport == null) return;
    final String raw;
    try {
      raw = transport.snapshotJson();
    } catch (error) {
      if (kDebugMode) debugPrint('Liora: snapshot failed: $error');
      return;
    }
    if (!force && raw == _lastRaw) return;
    _lastRaw = raw;
    final LioraSnapshot next;
    try {
      final decoded = jsonDecode(raw);
      if (decoded is! Map) return;
      next = LioraSnapshot.fromJson(decoded.map((k, v) => MapEntry(k.toString(), v)));
    } catch (error) {
      if (kDebugMode) debugPrint('Liora: could not decode snapshot: $error');
      return;
    }
    _applySnapshot(next);
  }

  void _applySnapshot(LioraSnapshot next) {
    final previous = _snapshot;
    _snapshot = next;
    if (next.isIdle && (!previous.isIdle || _import.phase != ImportPhase.none || _import.key != null)) {
      _resetImport();
    }
    if (next.phase == 'completed' && next.localRole == 'receiver') {
      _maybeImport(next);
    }
    if (!_demo) TransferNotifications.sync(next);
    _notify();
  }

  /// Force an immediate snapshot refresh (pull-to-refresh, screen entry).
  Future<String?> refreshNow() async {
    if (_transport == null) return 'Engine unavailable.';
    _refresh(force: true);
    return null;
  }

  // ---------------------------------------------------------------------------
  // Commands
  // ---------------------------------------------------------------------------

  /// Sends a JSON command to the engine. Returns `null` on `{"ok":true}` or a
  /// human-readable error string (also refreshed into the snapshot).
  Future<String?> command(Map<String, dynamic> cmd, {bool refresh = true}) async {
    final transport = _transport;
    if (transport == null) return 'Engine unavailable — retry loading the engine first.';
    String? error;
    try {
      final raw = transport.commandJson(jsonEncode(cmd));
      try {
        final decoded = jsonDecode(raw);
        if (decoded is Map) {
          if (decoded['ok'] != true) {
            final message = decoded['error'];
            error = (message == null || message.toString().trim().isEmpty)
                ? 'The engine rejected that request.'
                : message.toString();
          }
        } else {
          error = 'Unexpected response from the engine.';
        }
      } catch (_) {
        error = 'Unexpected response from the engine.';
      }
    } catch (exception) {
      error = 'Engine error: $exception';
    }
    if (refresh) _refresh(force: true);
    return error;
  }

  /// Starts a fresh pairing offer. If an offer is already open it is cancelled
  /// first so "New code" always produces fresh QR/code material.
  Future<String?> startOffer(String role, {bool replaceExisting = false}) async {
    if (replaceExisting) {
      await command(<String, dynamic>{'cmd': 'cancel_offer'}, refresh: false);
    }
    return command(<String, dynamic>{'cmd': 'start_offer', 'role': role});
  }

  Future<String?> joinQr(String uri) => command(<String, dynamic>{'cmd': 'join_qr', 'uri': uri});

  Future<String?> joinCode(String code, {required String hostRole}) =>
      command(<String, dynamic>{'cmd': 'join_code', 'code': code, 'host_role': hostRole});

  Future<String?> cancelOffer() => command(<String, dynamic>{'cmd': 'cancel_offer'});

  Future<String?> cancelSession() => command(<String, dynamic>{'cmd': 'cancel_session'});

  Future<String?> pauseTransfer() => command(<String, dynamic>{'cmd': 'pause_transfer'});

  Future<String?> resumeTransfer() => command(<String, dynamic>{'cmd': 'resume_transfer'});

  Future<String?> acceptManifest() => command(<String, dynamic>{'cmd': 'accept_manifest'});

  Future<String?> declineManifest() => command(<String, dynamic>{'cmd': 'decline_manifest'});

  Future<String?> dismissResult() => command(<String, dynamic>{'cmd': 'dismiss_result'});

  Future<String?> radarScan() => command(<String, dynamic>{'cmd': 'radar_scan'});

  // ---- Trusted devices, trusted receive, Security Center -------------------

  Future<String?> trustPeer() => command(<String, dynamic>{'cmd': 'trust_peer'});

  Future<String?> forgetPeer(String id) =>
      command(<String, dynamic>{'cmd': 'forget_peer', 'id': id});

  Future<String?> setTrustedOnly(bool enabled) =>
      command(<String, dynamic>{'cmd': 'set_trusted_only', 'enabled': enabled});

  Future<String?> armTrustedReceive() => command(<String, dynamic>{'cmd': 'arm_trusted_receive'});

  Future<String?> stopTrustedReceive() => command(<String, dynamic>{'cmd': 'stop_trusted_receive'});

  /// Toggle "always receive from trusted devices" (persisted). When on, the
  /// trusted listener stays armed while the app is foregrounded and re-arms
  /// itself after sessions/network changes. Manifest approval still applies.
  Future<String?> setTrustedReceiveAlways(bool enabled) => command(<String, dynamic>{
        'cmd': 'set_trusted_receive_always',
        'enabled': enabled,
      });

  /// Opt a trusted device in/out of automatic file acceptance. When on, that
  /// device's transfers are accepted without the per-transfer Approve tap
  /// (manifest validation + the dangerous-content gate still run). Default off.
  Future<String?> setDeviceAutoAccept(String deviceId, bool enabled) => command(<String, dynamic>{
        'cmd': 'set_device_auto_accept',
        'device_id': deviceId,
        'enabled': enabled,
      });

  /// Reconnect in TRUSTED mode to an armed trusted receiver. When [targets] is
  /// omitted the engine uses every discovered armed trusted peer.
  Future<String?> joinTrusted({List<Map<String, dynamic>>? targets}) => command(<String, dynamic>{
        'cmd': 'join_trusted',
        'targets': ?targets,
      });

  Future<String?> resetIdentity() => command(<String, dynamic>{'cmd': 'reset_identity'});

  Future<String?> setStorage({required String layout, String? root}) => command(<String, dynamic>{
        'cmd': 'set_storage',
        'layout': layout,
        if (root != null && root.isNotEmpty) 'root': root,
      });

  /// Cap the sender bandwidth. [bytesPerSec] of `0` clears the limit (unlimited).
  /// Applied live to an active transfer and persisted across restarts.
  Future<String?> setBandwidthLimit(int bytesPerSec) => command(<String, dynamic>{
        'cmd': 'set_bandwidth_limit',
        'bytes_per_sec': bytesPerSec,
      });

  Future<String?> disconnectAll() => command(<String, dynamic>{'cmd': 'disconnect_all'});

  // ---------------------------------------------------------------------------
  // Outgoing selection (sender)
  // ---------------------------------------------------------------------------

  Future<String?> addPickedFiles(List<PickedFile> files) async {
    if (files.isEmpty) return null;
    final known = _picked.map((f) => f.path).toSet();
    for (final file in files) {
      if (known.add(file.path)) _picked.add(file);
    }
    _notify();
    return _pushOutgoing();
  }

  Future<String?> removeOutgoingAt(int index, String name) async {
    var localIndex = _picked.indexWhere((f) => f.name == name);
    if (localIndex < 0) localIndex = index;
    String? removedPath;
    if (localIndex >= 0 && localIndex < _picked.length) {
      removedPath = _picked.removeAt(localIndex).path;
    }
    _notify();
    if (_picked.isEmpty) return clearOutgoing();
    final error = await _pushOutgoing();
    if (removedPath != null) {
      // Free the outbox copy once the engine no longer tracks the selection.
      unawaited(FileCache.deletePaths(<String>[removedPath]));
    }
    return error;
  }

  Future<String?> clearOutgoing() async {
    final paths = _picked.map((f) => f.path).toList(growable: false);
    _picked.clear();
    _notify();
    final error = await command(<String, dynamic>{'cmd': 'clear_outgoing'});
    if (paths.isNotEmpty) {
      // Free cached outbox copies (large picks can be tens of GB).
      unawaited(FileCache.deletePaths(paths));
    }
    return error;
  }

  Future<String?> _pushOutgoing() => command(<String, dynamic>{
        'cmd': 'add_outgoing',
        'paths': _picked.map((f) => f.path).toList(growable: false),
      });

  // ---------------------------------------------------------------------------
  // Alias
  // ---------------------------------------------------------------------------

  Future<String?> setAlias(String raw) async {
    final alias = raw.trim();
    if (alias.isEmpty) return 'Alias cannot be empty.';
    if (alias.runes.length > 32) return 'Alias must be 32 characters or fewer.';
    if (_transport == null) {
      // Remember it for the next engine start; UI updates immediately.
      _alias = alias;
      _snapshot = LioraSnapshot.empty(localAlias: alias, downloadRoot: _expectedDownloadRoot);
      await _savePrefs();
      _notify();
      return null;
    }
    final error = await command(<String, dynamic>{'cmd': 'set_alias', 'alias': alias});
    if (error == null) {
      _alias = alias;
      await _savePrefs();
      _notify();
    }
    return error;
  }

  // ---------------------------------------------------------------------------
  // Android Downloads import after a completed receive
  // ---------------------------------------------------------------------------

  void _resetImport() {
    _importSeq++;
    _import = const ImportStatus();
  }

  void _maybeImport(LioraSnapshot snap) {
    final result = snap.result;
    if (result == null) return;
    final files = result.files;
    final first = files.isEmpty ? '' : files.first.finalPath;
    final last = files.isEmpty ? '' : files.last.finalPath;
    final key = '${snap.sessionIdShort ?? ''}|${result.kind}|${result.filesDelivered}|${files.length}|$first|$last';
    if (_import.key == key) return;

    final items = <Map<String, dynamic>>[];
    for (final file in files) {
      if (file.blocked || file.finalPath.trim().isEmpty) continue;
      items.add(<String, dynamic>{
        'final_path': file.finalPath,
        'name': file.name,
        'relative_path': file.relativePath,
        'category_dir': file.categoryDir,
        'mime': file.mime,
        'as_shared': file.asShared,
      });
    }
    if (items.isEmpty) {
      _import = ImportStatus(phase: ImportPhase.none, key: key);
      return;
    }
    if (_demo) {
      _import = ImportStatus(
        phase: ImportPhase.fallback,
        key: key,
        message: 'Preview mode — sample files are not written to disk.',
      );
      return;
    }
    // Direct-to-Downloads mode: the engine already wrote the files into public
    // Download/Liora, so there is nothing to import — report them as saved.
    if (_directModeActive) {
      _import = ImportStatus(
        phase: ImportPhase.done,
        key: key,
        imported: items.length,
      );
      _notify();
      return;
    }
    final seq = ++_importSeq;
    _import = ImportStatus(phase: ImportPhase.importing, key: key);
    unawaited(_runImport(seq, key, items));
  }

  Future<void> _runImport(int seq, String key, List<Map<String, dynamic>> items) async {
    final outcome = await MediaImporter.importFiles(items);
    if (_disposed || seq != _importSeq) return;
    if (outcome.channelFailed) {
      _import = ImportStatus(phase: ImportPhase.fallback, key: key, message: outcome.channelError);
    } else {
      _import = ImportStatus(
        phase: ImportPhase.done,
        key: key,
        imported: outcome.imported,
        failed: outcome.failed,
        saved: outcome.saved,
      );
    }
    _notify();
  }
}
