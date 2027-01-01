import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'transport.dart';

/// In-app preview engine used only when the native library is not available
/// (or when the user explicitly chooses "Preview UI").
///
/// It speaks the exact same JSON snapshot/command contract as the Rust engine
/// so every screen can be exercised without `libliora_ffi.so`. No files are
/// transferred and no network sockets are opened.
class DemoEngine implements EngineTransport {
  DemoEngine({
    required String alias,
    required this.downloadRoot,
    math.Random? random,
  })  : _alias = alias.trim().isEmpty ? 'Android' : alias.trim(),
        _random = random ?? math.Random();

  static const String _codeAlphabet = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
  static const int _offerDurationMs = 30000;

  String _alias;
  final String downloadRoot;
  final math.Random _random;
  final Stopwatch _clock = Stopwatch()..start();

  String _phase = 'idle';
  String _localRole = '';
  String? _peerAlias;
  String? _phrase;
  String? _mode;
  String? _sessionIdShort;

  int _phaseSinceMs = 0;
  int _offerDeadlineMs = 0;
  String? _offerCode;
  String? _offerUri;
  bool _radarScanning = false;
  int _radarStartMs = 0;
  int _radarProbed = 0;
  final List<_DemoHost> _radarHosts = <_DemoHost>[];
  int _radarRevealed = 0;
  bool _radarScannedOnce = false;

  int? _transferStartMs;
  int _transferPausedTotalMs = 0;
  int? _pausedAtMs;

  final List<_DemoOutgoing> _outgoing = <_DemoOutgoing>[];
  _DemoManifest? _manifest;
  _DemoResult? _result;
  int _tick = 0;

  // Trust / security preview state.
  bool _trustedOnly = false;
  String? _trustWarning;
  String _storageLayout = 'categories';
  String? _storageRoot;
  String _demoFingerprint = '7c3a 91f0 4b28 e6d5 1a90 55ce 0b7f 2d43';
  final List<Map<String, dynamic>> _trustedDevices = <Map<String, dynamic>>[];
  String? _pendingTrustAlias;
  String? _pendingTrustPhrase;
  bool _demoSeeded = false;
  final List<Map<String, dynamic>> _activity = <Map<String, dynamic>>[];
  bool _trustedReceiveArmed = false;
  int _trustedReceiveDeadlineMs = 0;
  bool _trustedReceivePersistent = false;
  bool _trustedReceiveAlways = false;
  static const int _trustedReceivePort = 47825;

  // Reconnect preview state.
  bool _reconnecting = false;
  int _reconnectStartMs = 0;
  bool _reconnectRestored = false;
  bool _demoReconnectDone = false;
  bool _foreground = true;

  void _seedDemo() {
    if (_demoSeeded) return;
    _demoSeeded = true;
    final now = DateTime.now().millisecondsSinceEpoch;
    _trustedDevices.addAll(<Map<String, dynamic>>[
      <String, dynamic>{
        'id': 'demo-trust-1',
        'alias': "Aarav's Pixel",
        'phrase': 'amber-spark-42',
        'fingerprint': 'b81e 44c2 9f07 3ad6 1028 7cc5 54ea 9f11',
        'paired_at_ms': now - const Duration(days: 3).inMilliseconds,
        'last_seen_ms': now - const Duration(hours: 2).inMilliseconds,
        'protocol_version': 1,
      },
      <String, dynamic>{
        'id': 'demo-trust-2',
        'alias': 'Studio Laptop',
        'phrase': 'cobalt-harbor-17',
        'fingerprint': '0f6d 2be9 7a41 c853 e0b4 39a2 d5c7 1123',
        'paired_at_ms': now - const Duration(days: 11).inMilliseconds,
        'last_seen_ms': now - const Duration(days: 4).inMilliseconds,
        'protocol_version': 1,
      },
    ]);
    _activityPush('session', 'Preview session started.');
  }

  void _activityPush(String kind, String detail) {
    _activity.insert(0, <String, dynamic>{
      'at_ms': DateTime.now().millisecondsSinceEpoch,
      'kind': kind,
      'detail': detail,
    });
    if (_activity.length > 20) _activity.removeRange(20, _activity.length);
  }

  void _disarmTrustedReceive(String detail) {
    if (!_trustedReceiveArmed) return;
    _trustedReceiveArmed = false;
    _trustedReceiveDeadlineMs = 0;
    _trustedReceivePersistent = false;
    _activityPush('session', detail);
  }

  /// Always-receive: keep the (simulated) listener ready while foregrounded and
  /// idle, mirroring the engine's auto-arm. Manifest approval still applies.
  void _maybeAutoArmTrustedReceive() {
    if (!_trustedReceiveAlways || _trustedReceiveArmed) return;
    if (!_foreground || _phase != 'idle') return;
    if (_trustWarning != null || _trustedDevices.isEmpty) return;
    _trustedReceiveArmed = true;
    _trustedReceivePersistent = true;
    _trustedReceiveDeadlineMs = 0;
  }

  int get _nowMs => _clock.elapsedMilliseconds;

  void _setPhase(String phase) {
    _phase = phase;
    _phaseSinceMs = _nowMs;
  }

  @override
  void dispose() {}

  // ---------------------------------------------------------------------------
  // Snapshot
  // ---------------------------------------------------------------------------

  @override
  String snapshotJson() {
    _tick++;
    _advance();
    return jsonEncode(_snapshot());
  }

  void _advance() {
    _seedDemo();
    final now = _nowMs;
    if (_trustedReceiveArmed &&
        !_trustedReceivePersistent &&
        now >= _trustedReceiveDeadlineMs) {
      _disarmTrustedReceive('Trusted receive window expired.');
    }
    _maybeAutoArmTrustedReceive();
    switch (_phase) {
      case 'offer':
        if (_offerCode == null || now >= _offerDeadlineMs) {
          _clearOffer();
          _setPhase('idle');
        }
      case 'connecting':
        if (now - _phaseSinceMs >= 1400) {
          final root = _effectiveRoot;
          if (_localRole == 'receiver') {
            _manifest = _DemoManifest.incoming(root, layout: _storageLayout);
            _setPhase('manifest_review');
          } else {
            _manifest = _DemoManifest.outgoing(_outgoing, layout: _storageLayout, root: root);
            _setPhase('waiting_accept');
          }
          _activityPush('pairing', _mode == 'trusted' ? 'Trusted device reconnected.' : 'Devices paired and verified.');
        }
      case 'waiting_accept':
        if (now - _phaseSinceMs >= 2200) {
          _setPhase('preparing');
        }
      case 'preparing':
        if (now - _phaseSinceMs >= 900) {
          _transferStartMs = now;
          _transferPausedTotalMs = 0;
          _pausedAtMs = null;
          _reconnecting = false;
          _reconnectRestored = false;
          _demoReconnectDone = false;
          _setPhase('transferring');
        }
      case 'transferring':
        final elapsed = _elapsedTransferMs(now);
        if (!_demoReconnectDone && elapsed >= 2600 && elapsed < _totalTransferMs - 1800) {
          _demoReconnectDone = true;
          _reconnecting = true;
          _reconnectStartMs = now;
          _setPhase('reconnecting');
          _activityPush('session', 'Connection dropped; trying to resume.');
          break;
        }
        if (elapsed >= _totalTransferMs) {
          _finishTransfer();
        }
      case 'reconnecting':
        if (now - _reconnectStartMs >= 1400) {
          _transferPausedTotalMs += now - _reconnectStartMs;
          _reconnecting = false;
          _reconnectRestored = true;
          _setPhase('transferring');
          _activityPush('session', 'Transfer resumed where it left off.');
        }
    }
  }

  String get _effectiveRoot => _storageRoot ?? downloadRoot;

  int get _totalTransferMs => 6500;

  int _elapsedTransferMs(int now) {
    final start = _transferStartMs;
    if (start == null) return 0;
    return (now - start - _transferPausedTotalMs).clamp(0, 1 << 30);
  }

  void _finishTransfer() {
    final manifest = _manifest;
    final files = manifest?.resultFiles ?? const <Map<String, dynamic>>[];
    final totalBytes = manifest?.totalBytes ?? 0;
    _result = _DemoResult(
      kind: 'completed',
      title: _localRole == 'sender' ? 'Delivered' : 'Received',
      message: _localRole == 'sender'
          ? 'Your files reached ${_peerAlias ?? 'the receiver'}.'
          : '${files.length} files arrived safely and are ready to import.',
      files: files,
      filesDelivered: files.length,
      bytesDelivered: totalBytes,
    );
    _reconnecting = false;
    _setPhase('completed');
    _activityPush('transfer', 'Transfer completed.');
  }

  void _clearOffer() {
    _offerCode = null;
    _offerUri = null;
    _offerDeadlineMs = 0;
  }

  Map<String, dynamic> _snapshot() {
    _seedDemo();
    final now = _nowMs;
    final offer = _offerCode == null
        ? null
        : <String, dynamic>{
            'uri': _offerUri,
            'code': _offerCode,
            'expires_in_ms': math.max(0, _offerDeadlineMs - _nowMs),
            'role': _localRole,
            'port': 47823,
            'hosts': const <String>['192.168.1.42'],
            'locked': false,
          };

    final outgoingJson = _outgoing
        .map((f) => <String, dynamic>{'name': f.name, 'size': f.size})
        .toList(growable: false);
    final outgoingBytes = _outgoing.fold<int>(0, (sum, f) => sum + f.size);

    return <String, dynamic>{
      'phase': _phase,
      'local_alias': _alias,
      'local_role': _localRole,
      'peer_alias': _peerAlias,
      'phrase': _phrase,
      'mode': _mode,
      'session_id_short': _sessionIdShort,
      'download_root': _effectiveRoot,
      'offer_locked': offer?['locked'] == true,
      'discoverable': true,
      'error': null,
      'offer': offer,
      'manifest': _phase == 'manifest_review' ||
              _phase == 'waiting_accept' ||
              _phase == 'preparing' ||
              _phase == 'transferring' ||
              _phase == 'paused' ||
              _phase == 'reconnecting'
          ? _manifest?.toJson()
          : null,
      'progress': _phase == 'transferring' || _phase == 'paused' || _phase == 'reconnecting'
          ? _progressJson()
          : null,
      'result': _result?.toJson(),
      'peers': _peersJson(),
      'radar': _radarJson(),
      'outgoing': outgoingJson,
      'outgoing_bytes': outgoingBytes,
      'trusted_devices': _trustedDevices,
      'trusted_only': _trustedOnly,
      'trust_warning': _trustWarning,
      'trusted_receive': <String, dynamic>{
        'armed': _trustedReceiveArmed,
        'expires_in_ms': _trustedReceiveArmed && !_trustedReceivePersistent
            ? math.max(0, _trustedReceiveDeadlineMs - now)
            : 0,
        'port': _trustedReceiveArmed ? _trustedReceivePort : 0,
        'persistent': _trustedReceiveArmed && _trustedReceivePersistent,
      },
      'trusted_receive_always': _trustedReceiveAlways,
      'reconnecting': _reconnecting,
      'reconnect_deadline_ms': _reconnecting
          ? math.max(0, 600000 - (_nowMs - _reconnectStartMs))
          : (_reconnectRestored ? 600000 : 0),
      'reconnect_restored': _reconnectRestored,
      'storage_layout': _storageLayout,
      'can_trust_peer': _pendingTrustAlias != null && _mode != 'trusted',
      'security': <String, dynamic>{
        'protocol_version': 1,
        'suite': 'TLS 1.3 · X25519MLKEM768 · Ed25519 + ML-DSA-65',
        'trusted_count': _trustedDevices.length,
        'trusted_only': _trustedOnly,
        'trust_warning': _trustWarning,
        'identity_fingerprint': _demoFingerprint,
        'storage_root': _effectiveRoot,
        'download_root': _effectiveRoot,
        'storage_layout': _storageLayout,
        'in_memory_only': true,
        'activity': _activity.take(20).toList(growable: false),
      },
    };
  }

  List<Map<String, dynamic>> _peersJson() {
    if (_phase != 'idle') return const <Map<String, dynamic>>[];
    return <Map<String, dynamic>>[
      <String, dynamic>{
        'id': 'demo-peer-1',
        'name': "Aarav's Pixel",
        'role': 'receiving',
        'offer': false,
        'can_pair': false,
        'can_trusted_receive': true,
        'caps': const <String>['receive', 'trusted'],
        'port': 47825,
        'addresses': const <String>['192.168.1.23'],
        'age_secs': 2 + (_tick ~/ 12) % 28,
      },
      <String, dynamic>{
        'id': 'demo-peer-2',
        'name': 'Studio Laptop',
        'role': 'receiver',
        'offer': true,
        'can_pair': true,
        'can_trusted_receive': false,
        'caps': const <String>['receive'],
        'port': 47823,
        'addresses': const <String>['192.168.1.77'],
        'age_secs': 9 + (_tick ~/ 12) % 40,
      },
    ];
  }

  List<Map<String, dynamic>> get _radarCatalog => const <Map<String, dynamic>>[
        <String, dynamic>{
          'ip': '192.168.1.1',
          'open_ports': <int>[80, 443],
          'hints': <String>['Gateway', 'Web interface'],
        },
        <String, dynamic>{
          'ip': '192.168.1.23',
          'open_ports': <int>[5353],
          'hints': <String>['Phone', 'Liora ready'],
        },
        <String, dynamic>{
          'ip': '192.168.1.77',
          'open_ports': <int>[9100, 631],
          'hints': <String>['Printer hints'],
        },
        <String, dynamic>{
          'ip': '192.168.1.86',
          'open_ports': <int>[8009, 7000],
          'hints': <String>['Media / TV'],
        },
        <String, dynamic>{
          'ip': '192.168.1.104',
          'open_ports': <int>[445],
          'hints': <String>['File sharing hints', 'Desktop'],
        },
      ];

  Map<String, dynamic> _radarJson() {
    if (_radarScanning) {
      final elapsed = _nowMs - _radarStartMs;
      const total = 254;
      final progress = (elapsed / 2600).clamp(0.0, 1.0);
      _radarProbed = math.min(total, (progress * total).round());
      final catalog = _radarCatalog;
      final reveal = math.min(catalog.length, (progress * (catalog.length + 1)).floor());
      while (_radarRevealed < reveal) {
        final host = catalog[_radarRevealed];
        _radarHosts.add(_DemoHost(
          ip: host['ip'] as String,
          openPorts: (host['open_ports'] as List).cast<int>(),
          hints: (host['hints'] as List).cast<String>(),
        ));
        _radarRevealed++;
      }
      if (elapsed >= 2600) {
        _radarScanning = false;
        _radarProbed = total;
        _radarScannedOnce = true;
      }
    }
    return <String, dynamic>{
      'scanning': _radarScanning,
      'iface': _radarScannedOnce || _radarScanning ? 'Wi-Fi (wlan0)' : '',
      'cidr': _radarScannedOnce || _radarScanning ? '192.168.1.0/24' : '',
      'total': _radarScannedOnce || _radarScanning ? 254 : 0,
      'probed': _radarProbed,
      'hosts': _radarHosts.map((h) => h.toJson()).toList(growable: false),
      'error': null,
    };
  }

  Map<String, dynamic>? _progressJson() {
    final manifest = _manifest;
    if (manifest == null) return null;
    final totalBytes = manifest.totalBytes;
    final totalFiles = manifest.entryCount;
    final elapsed = _elapsedTransferMs(_nowMs);
    final fraction = (elapsed / _totalTransferMs).clamp(0.0, 1.0);
    final doneBytes = (totalBytes * fraction).round();
    final filesDone = math.min(totalFiles, (fraction * totalFiles).floor());
    final currentIndex = math.min(totalFiles - 1, filesDone);
    final currentFile = totalFiles > 0 ? manifest.entryNames[currentIndex] : '';
    final baseSpeed = totalBytes / (_totalTransferMs / 1000);
    final speed = _phase == 'paused'
        ? 0.0
        : baseSpeed * (0.96 + 0.06 * math.sin(elapsed / 700));
    final etaMs = (_phase == 'paused' || fraction >= 1.0)
        ? 0
        : (_totalTransferMs - elapsed).round().clamp(0, _totalTransferMs);
    return <String, dynamic>{
      'total_bytes': totalBytes,
      'done_bytes': doneBytes,
      'files_total': totalFiles,
      'files_done': filesDone,
      'bytes_per_sec': speed,
      'current_file': currentFile,
      'percent': fraction * 100,
      'elapsed_ms': elapsed,
      'eta_ms': etaMs,
    };
  }

  // ---------------------------------------------------------------------------
  // Commands
  // ---------------------------------------------------------------------------

  @override
  String commandJson(String commandJson) {
    _advance();
    Map<String, dynamic> cmd;
    try {
      final decoded = jsonDecode(commandJson);
      if (decoded is! Map) return _fail('Invalid command');
      cmd = decoded.map((k, v) => MapEntry(k.toString(), v));
    } catch (_) {
      return _fail('Invalid command JSON');
    }
    final name = cmd['cmd']?.toString() ?? '';
    switch (name) {
      case 'set_alias':
        final alias = (cmd['alias'] ?? '').toString().trim();
        if (alias.isEmpty || alias.length > 32) return _fail('Alias must be 1-32 characters');
        _alias = alias;
        return _ok();
      case 'add_outgoing':
        return _addOutgoing(cmd['paths']);
      case 'clear_outgoing':
        _outgoing.clear();
        return _ok();
      case 'start_offer':
        return _startOffer((cmd['role'] ?? '').toString());
      case 'cancel_offer':
        _clearOffer();
        if (_phase == 'offer') {
          _localRole = '';
          _setPhase('idle');
        }
        return _ok();
      case 'join_qr':
        return _join((cmd['uri'] ?? '').toString(), 'qr');
      case 'join_code':
        return _join((cmd['code'] ?? '').toString(), 'code', hostRole: (cmd['host_role'] ?? '').toString());
      case 'accept_manifest':
        if (_phase != 'manifest_review') return _fail('No manifest is waiting for review');
        _setPhase('preparing');
        return _ok();
      case 'decline_manifest':
        if (_phase != 'manifest_review') return _fail('No manifest is waiting for review');
        _result = const _DemoResult(
          kind: 'declined',
          title: 'Transfer declined',
          message: 'No files were saved. The sender was told you declined.',
          files: <Map<String, dynamic>>[],
          filesDelivered: 0,
          bytesDelivered: 0,
        );
        _setPhase('declined');
        return _ok();
      case 'pause_transfer':
        if (_phase == 'transferring') {
          _pausedAtMs = _nowMs;
          _setPhase('paused');
        }
        return _ok();
      case 'resume_transfer':
        if (_phase == 'paused') {
          final pausedAt = _pausedAtMs;
          if (pausedAt != null) _transferPausedTotalMs += _nowMs - pausedAt;
          _pausedAtMs = null;
          _setPhase('transferring');
        }
        return _ok();
      case 'cancel_session':
        return _cancelSession();
      case 'dismiss_result':
        _result = null;
        _manifest = null;
        _localRole = '';
        _peerAlias = null;
        _phrase = null;
        _mode = null;
        _sessionIdShort = null;
        _pendingTrustAlias = null;
        _pendingTrustPhrase = null;
        _reconnecting = false;
        _reconnectRestored = false;
        _demoReconnectDone = false;
        _clearOffer();
        _setPhase('idle');
        return _ok();
      case 'radar_scan':
        _radarScanning = true;
        _radarStartMs = _nowMs;
        _radarProbed = 0;
        _radarHosts.clear();
        _radarRevealed = 0;
        return _ok();
      case 'set_foreground':
        final active = cmd['active'] != false;
        _foreground = active;
        if (!active) _disarmTrustedReceive('Trusted receive was disarmed when the app left the foreground.');
        return _ok();
      case 'trust_peer':
        return _trustPeer();
      case 'forget_peer':
        return _forgetPeer((cmd['id'] ?? '').toString());
      case 'set_trusted_only':
        return _setTrustedOnly(cmd['enabled'] == true);
      case 'arm_trusted_receive':
        return _armTrustedReceive();
      case 'set_trusted_receive_always':
        return _setTrustedReceiveAlways(cmd['enabled'] == true);
      case 'set_device_auto_accept':
        return _setDeviceAutoAccept(
          (cmd['device_id'] ?? '').toString(),
          cmd['enabled'] == true,
        );
      case 'stop_trusted_receive':
        if (!_trustedReceiveArmed) return _fail('Trusted receive is not armed.');
        _trustedReceiveAlways = false;
        _disarmTrustedReceive('Trusted receive was stopped.');
        return _ok();
      case 'join_trusted':
        return _joinTrusted(cmd['targets']);
      case 'reset_identity':
        return _resetIdentity();
      case 'set_storage':
        return _setStorage(cmd);
      case 'disconnect_all':
        return _disconnectAll();
      default:
        return _fail('Unknown command: $name');
    }
  }

  String _trustPeer() {
    final alias = _pendingTrustAlias;
    if (alias == null) return _fail('No device is waiting to be trusted.');
    if (_mode == 'trusted') return _fail('This device is already trusted.');
    final phrase = _pendingTrustPhrase ?? 'amber-spark-42';
    final now = DateTime.now().millisecondsSinceEpoch;
    final existing = _trustedDevices.indexWhere((d) => d['alias'] == alias);
    final fingerprint = existing >= 0
        ? _trustedDevices[existing]['fingerprint'] as String
        : '${_demoFingerprint.split(' ').reversed.take(4).join(' ')} ${(_trustedDevices.length + 1).toRadixString(16)}a2c 91de';
    final entry = <String, dynamic>{
      'id': existing >= 0 ? _trustedDevices[existing]['id'] : 'demo-trust-${DateTime.now().microsecondsSinceEpoch}',
      'alias': alias,
      'phrase': phrase,
      'fingerprint': fingerprint,
      'paired_at_ms': existing >= 0 ? _trustedDevices[existing]['paired_at_ms'] : now,
      'last_seen_ms': now,
      'protocol_version': 1,
    };
    if (existing >= 0) {
      _trustedDevices[existing] = entry;
    } else {
      _trustedDevices.add(entry);
    }
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _activityPush('trust', existing >= 0 ? 'A trusted device was refreshed.' : 'A device was added to your trusted list.');
    return _ok();
  }

  String _forgetPeer(String id) {
    if (id.isEmpty) return _fail('Missing device id.');
    final index = _trustedDevices.indexWhere((d) => d['id'] == id);
    if (index < 0) return _fail('That device is not in your trusted list.');
    final alias = _trustedDevices[index]['alias']?.toString() ?? 'Device';
    _trustedDevices.removeAt(index);
    _activityPush('trust', '$alias was removed from your trusted list.');
    if (_trustedReceiveArmed) _disarmTrustedReceive('Trusted receive was stopped because a device was forgotten.');
    if (_phase != 'idle' && _phase != 'offer' && !_phaseIsTerminal && _peerAlias == alias) {
      _result = _DemoResult(
        kind: 'cancelled',
        title: 'Transfer cancelled',
        message: 'The trusted device was forgotten, so the session ended.',
        files: const <Map<String, dynamic>>[],
        filesDelivered: 0,
        bytesDelivered: 0,
      );
      _reconnecting = false;
      _setPhase('cancelled');
    }
    return _ok();
  }

  bool get _phaseIsTerminal =>
      _phase == 'completed' || _phase == 'declined' || _phase == 'cancelled' || _phase == 'failed';

  String _setTrustedOnly(bool enabled) {
    if (_trustedOnly != enabled) {
      _trustedOnly = enabled;
      _activityPush('trust', enabled ? 'Trusted-only mode was turned on.' : 'Trusted-only mode was turned off.');
    }
    if (enabled && _phase == 'offer') {
      _clearOffer();
      _localRole = '';
      _setPhase('idle');
    }
    return _ok();
  }

  String _armTrustedReceive() {
    if (!_foreground) return _fail('Bring Liora to the foreground before arming trusted receive.');
    if (_phase != 'idle' && _phase != 'offer') return _fail('A session is already active.');
    if (_trustWarning != null) {
      return _fail('The trusted-device list failed its integrity check. Re-pair a device first.');
    }
    if (_trustedDevices.isEmpty) return _fail('Trust a device before arming trusted receive.');
    if (_phase == 'offer') {
      _clearOffer();
      _localRole = '';
      _setPhase('idle');
    }
    _trustedReceiveArmed = true;
    _trustedReceivePersistent = false;
    _trustedReceiveDeadlineMs = _nowMs + 300000;
    _activityPush('session', 'Trusted receive was armed.');
    return _ok();
  }

  String _setTrustedReceiveAlways(bool enabled) {
    _trustedReceiveAlways = enabled;
    if (enabled) {
      _maybeAutoArmTrustedReceive();
      _activityPush('session', 'Always-receive from trusted devices was turned on.');
    } else {
      if (_trustedReceivePersistent) {
        _disarmTrustedReceive('Always-receive from trusted devices was turned off.');
      }
      _activityPush('session', 'Always-receive from trusted devices was turned off.');
    }
    return _ok();
  }

  String _setDeviceAutoAccept(String deviceId, bool enabled) {
    final idx = _trustedDevices.indexWhere((d) => d['id'] == deviceId);
    if (idx < 0) return _fail('That device is not in your trusted list.');
    final alias = '${_trustedDevices[idx]['alias']}';
    _trustedDevices[idx]['auto_accept'] = enabled;
    _activityPush(
      'trust',
      enabled
          ? 'Auto-accept turned ON for $alias — its files arrive without a tap.'
          : 'Auto-accept turned OFF for $alias.',
    );
    return _ok();
  }

  String _joinTrusted(dynamic targetsRaw) {
    if (!_foreground) return _fail('Bring Liora to the foreground before connecting.');
    if (_phase != 'idle') return _fail('A session is already active.');
    if (_trustWarning != null) return _fail('The trusted-device list failed its integrity check.');
    if (_trustedDevices.isEmpty) return _fail('No trusted devices yet.');
    if (_outgoing.isEmpty) return _fail('Choose at least one file before connecting.');
    String? host;
    var port = 0;
    if (targetsRaw is List && targetsRaw.isNotEmpty) {
      final first = targetsRaw.first;
      if (first is Map) {
        host = first['host']?.toString();
        port = (first['port'] as num?)?.toInt() ?? 0;
      }
    }
    if (host != null && host.isNotEmpty && port == 0) {
      return _fail('No trusted device is reachable right now.');
    }
    // The preview always advertises one armed trusted receiver.
    final targetName = "Aarav's Pixel";
    final trusted = _trustedDevices.where((d) => d['alias'] == targetName).toList();
    _clearOffer();
    _localRole = 'sender';
    _peerAlias = targetName;
    _phrase = trusted.isNotEmpty ? trusted.first['phrase']?.toString() : null;
    _mode = 'trusted';
    _sessionIdShort = 'demo-${(_random.nextInt(0xFFFF)).toRadixString(16).padLeft(4, '0')}';
    _result = null;
    _manifest = null;
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _reconnecting = false;
    _reconnectRestored = false;
    _demoReconnectDone = false;
    _disarmTrustedReceive('Trusted receive was armed and used by a trusted sender.');
    _setPhase('connecting');
    return _ok();
  }

  String _resetIdentity() {
    if (_phase != 'offer' && !_phaseIsTerminal && _phase != 'idle') {
      _result = _DemoResult(
        kind: 'cancelled',
        title: 'Transfer cancelled',
        message: 'This device identity was reset, so the session ended.',
        files: const <Map<String, dynamic>>[],
        filesDelivered: 0,
        bytesDelivered: 0,
      );
      _reconnecting = false;
      _setPhase('cancelled');
    } else if (_phase == 'offer') {
      _clearOffer();
      _localRole = '';
      _setPhase('idle');
    }
    _disarmTrustedReceive('Trusted receive was disarmed because the identity was reset.');
    _trustedDevices.clear();
    _trustedOnly = false;
    _trustWarning = null;
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _demoFingerprint = List<String>.generate(
      8,
      (_) => _random.nextInt(0x10000).toRadixString(16).padLeft(4, '0'),
    ).join(' ');
    _activityPush('session', 'This device\'s identity was reset.');
    return _ok();
  }

  String _setStorage(Map<String, dynamic> cmd) {
    final layout = (cmd['layout'] ?? '').toString();
    if (layout != 'categories' && layout != 'single_folder' && layout != 'as_shared') {
      return _fail("layout must be 'categories', 'single_folder' or 'as_shared'");
    }
    if (_phase != 'idle' && _phase != 'offer' && !_phaseIsTerminal) {
      return _fail('A session is already active.');
    }
    final root = (cmd['root'] ?? '').toString().trim();
    if (root.isNotEmpty) _storageRoot = root;
    _storageLayout = layout;
    _activityPush('session', 'Storage layout was changed.');
    return _ok();
  }

  String _disconnectAll() {
    if (_phase == 'offer') _clearOffer();
    if (_phase != 'idle' && !_phaseIsTerminal) {
      // Cancel the active session's worker quietly, then clear all state.
    }
    _result = null;
    _manifest = null;
    _localRole = '';
    _peerAlias = null;
    _phrase = null;
    _mode = null;
    _sessionIdShort = null;
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _reconnecting = false;
    _reconnectRestored = false;
    _demoReconnectDone = false;
    _disarmTrustedReceive('Trusted receive was stopped by Disconnect all.');
    _setPhase('idle');
    _activityPush('session', 'All connections were disconnected.');
    return _ok();
  }

  String _ok() => '{"ok":true}';

  String _fail(String error) => jsonEncode(<String, dynamic>{'ok': false, 'error': error});

  String _addOutgoing(dynamic pathsRaw) {
    if (pathsRaw is! List) return _fail('paths must be an array');
    final next = <_DemoOutgoing>[];
    for (final raw in pathsRaw) {
      final path = raw.toString();
      if (path.isEmpty) continue;
      final file = File(path);
      var name = path.split(RegExp(r'[\\/]')).where((p) => p.isNotEmpty).lastOrNull ?? 'file';
      var size = 0;
      try {
        if (file.existsSync()) {
          size = file.lengthSync();
          name = file.uri.pathSegments.where((p) => p.isNotEmpty).lastOrNull ?? name;
        }
      } catch (_) {
        size = 0;
      }
      next.add(_DemoOutgoing(path: path, name: name, size: size > 0 ? size : 1024 * 1024));
    }
    _outgoing
      ..clear()
      ..addAll(next);
    return _ok();
  }

  String _startOffer(String role) {
    if (role != 'sender' && role != 'receiver') return _fail('role must be sender or receiver');
    if (_trustedOnly) {
      return _fail('Trusted-only mode is on. Turn it off in Trusted to pair with a new code.');
    }
    if (_phase != 'idle' && _phase != 'offer') return _fail('Finish the current session first');
    if (role == 'sender' && _outgoing.isEmpty) return _fail('Add at least one file before sharing');
    _disarmTrustedReceive('Trusted receive was stopped because a pairing offer was opened.');
    final raw = List<String>.generate(8, (_) => _codeAlphabet[_random.nextInt(_codeAlphabet.length)]).join();
    final code = '${raw.substring(0, 4)}-${raw.substring(4)}';
    _localRole = role;
    _offerCode = code;
    _offerUri = 'liora://pair?code=${raw.toLowerCase()}&port=47823&host=192.168.1.42&role=$role';
    _offerDeadlineMs = _nowMs + _offerDurationMs;
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _result = null;
    _manifest = null;
    _reconnecting = false;
    _reconnectRestored = false;
    _demoReconnectDone = false;
    _setPhase('offer');
    return _ok();
  }

  String _join(String value, String mode, {String? hostRole}) {
    if (_trustedOnly) {
      return _fail('Trusted-only mode is on. Turn it off in Trusted to pair with a new code.');
    }
    if (_phase != 'idle') return _fail('Finish the current session first');
    String role;
    if (mode == 'code') {
      if (hostRole != 'sender' && hostRole != 'receiver') return _fail('host_role must be sender or receiver');
      role = hostRole == 'receiver' ? 'sender' : 'receiver';
    } else {
      final uri = value.trim();
      if (!uri.toLowerCase().startsWith('liora://')) return _fail("That isn't a Liora pairing code.");
      role = _outgoing.isNotEmpty ? 'sender' : 'receiver';
    }
    if (role == 'sender' && _outgoing.isEmpty) {
      return _fail('Add at least one file before connecting to a receiver');
    }
    if (mode == 'code') {
      final normalized = value.replaceAll(RegExp(r'[^A-Za-z0-9]'), '');
      if (normalized.length != 8) {
        return _fail("That code didn't work or is no longer valid. Check the 8 characters and try again.");
      }
    }
    _disarmTrustedReceive('Trusted receive was stopped because a pairing session started.');
    _localRole = role;
    _peerAlias = role == 'sender' ? "Aarav's Pixel" : 'Studio Laptop';
    _phrase = 'amber-spark-42';
    _mode = mode;
    _sessionIdShort = 'demo-${(_random.nextInt(0xFFFF)).toRadixString(16).padLeft(4, '0')}';
    _result = null;
    _manifest = null;
    _reconnecting = false;
    _reconnectRestored = false;
    _demoReconnectDone = false;
    _pendingTrustAlias = _peerAlias;
    _pendingTrustPhrase = _phrase;
    _setPhase('connecting');
    return _ok();
  }

  String _cancelSession() {
    if (_phase == 'offer') {
      _clearOffer();
      _localRole = '';
      _setPhase('idle');
      return _ok();
    }
    if (_phase == 'idle' || _phase == 'completed' || _phase == 'declined' || _phase == 'cancelled' || _phase == 'failed') {
      return _ok();
    }
    _result = _DemoResult(
      kind: 'cancelled',
      title: 'Transfer cancelled',
      message: _localRole == 'receiver'
          ? 'No files were saved. Partial files were removed.'
          : 'Your files were not sent. Partial files were removed.',
      files: const <Map<String, dynamic>>[],
      filesDelivered: 0,
      bytesDelivered: 0,
    );
    _reconnecting = false;
    _reconnectRestored = false;
    _pendingTrustAlias = null;
    _pendingTrustPhrase = null;
    _setPhase('cancelled');
    _activityPush('session', 'Transfer cancelled.');
    return _ok();
  }
}

class _DemoOutgoing {
  _DemoOutgoing({required this.path, required this.name, required this.size});

  final String path;
  final String name;
  final int size;
}

class _DemoHost {
  _DemoHost({required this.ip, required this.openPorts, required this.hints});

  final String ip;
  final List<int> openPorts;
  final List<String> hints;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'ip': ip,
        'open_ports': openPorts,
        'hints': hints,
      };
}

class _DemoResult {
  const _DemoResult({
    required this.kind,
    required this.title,
    required this.message,
    required this.files,
    required this.filesDelivered,
    required this.bytesDelivered,
  });

  final String kind;
  final String title;
  final String message;
  final List<Map<String, dynamic>> files;
  final int filesDelivered;
  final int bytesDelivered;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'kind': kind,
        'title': title,
        'message': message,
        'reason': null,
        'files': files,
        'files_delivered': filesDelivered,
        'bytes_delivered': bytesDelivered,
      };
}

class _DemoManifest {
  _DemoManifest({
    required this.entries,
    required this.totalDirs,
    required this.dangerReasons,
    required this.destinationHint,
    required this.resultFiles,
  });

  final List<Map<String, dynamic>> entries;
  final int totalDirs;
  final List<String> dangerReasons;
  final String destinationHint;
  final List<Map<String, dynamic>> resultFiles;

  int get totalBytes => entries.fold<int>(0, (sum, e) => sum + ((e['size'] as int?) ?? 0));
  int get entryCount => entries.where((e) => e['is_dir'] != true).length;
  List<String> get entryNames =>
      entries.where((e) => e['is_dir'] != true).map((e) => e['relative_path'] as String).toList(growable: false);

  bool get dangerous => dangerReasons.isNotEmpty;

  Map<String, dynamic> toJson() {
    final categories = <String, Map<String, dynamic>>{};
    for (final entry in entries) {
      if (entry['is_dir'] == true) continue;
      final category = entry['category'] as String;
      final bucket = categories.putIfAbsent(
        category,
        () => <String, dynamic>{
          'category': category,
          'category_dir': _categoryDir(category),
          'files': 0,
          'bytes': 0,
        },
      );
      bucket['files'] = (bucket['files'] as int) + 1;
      bucket['bytes'] = (bucket['bytes'] as int) + (entry['size'] as int);
    }
    return <String, dynamic>{
      'total_files': entryCount,
      'total_dirs': totalDirs,
      'total_bytes': totalBytes,
      'entries': entries,
      'dangerous': dangerous,
      'danger_reasons': dangerReasons,
      'categories': categories.values.toList(growable: false),
      'destination_hint': destinationHint,
    };
  }

  static String _categoryDir(String category) {
    switch (category) {
      case 'images':
        return 'Images';
      case 'videos':
        return 'Videos';
      case 'audio':
        return 'Audio';
      case 'documents':
        return 'Documents';
      case 'archives':
        return 'Archives';
      case 'apps':
        return 'Apps';
      default:
        return 'Other';
    }
  }

  static String _categoryFor(String name) {
    final lower = name.toLowerCase();
    final ext = lower.contains('.') ? lower.split('.').last : '';
    if (const {'jpg', 'jpeg', 'png', 'gif', 'webp', 'heic', 'bmp', 'svg'}.contains(ext)) return 'images';
    if (const {'mp4', 'mov', 'mkv', 'avi', 'webm', 'm4v'}.contains(ext)) return 'videos';
    if (const {'mp3', 'wav', 'flac', 'aac', 'ogg', 'm4a'}.contains(ext)) return 'audio';
    if (const {'zip', 'rar', '7z', 'tar', 'gz', 'bz2', 'xz'}.contains(ext)) return 'archives';
    if (const {'apk', 'exe', 'msi', 'bat', 'cmd', 'sh', 'ps1', 'jar'}.contains(ext)) return 'apps';
    if (const {'pdf', 'doc', 'docx', 'txt', 'md', 'xls', 'xlsx', 'ppt', 'pptx', 'csv', 'json', 'xml'}.contains(ext)) {
      return 'documents';
    }
    return 'other';
  }

  static bool _isDangerous(String name) {
    final lower = name.toLowerCase();
    final ext = lower.contains('.') ? lower.split('.').last : '';
    return const {'apk', 'exe', 'msi', 'bat', 'cmd', 'sh', 'ps1', 'jar', 'scr', 'vbs'}.contains(ext);
  }

  static String _mimeFor(String name) {
    final ext = name.toLowerCase().contains('.') ? name.toLowerCase().split('.').last : '';
    switch (ext) {
      case 'jpg':
      case 'jpeg':
        return 'image/jpeg';
      case 'png':
        return 'image/png';
      case 'txt':
        return 'text/plain';
      case 'zip':
        return 'application/zip';
      case 'apk':
        return 'application/vnd.android.package-archive';
      case 'pdf':
        return 'application/pdf';
      default:
        return 'application/octet-stream';
    }
  }

  static _DemoManifest incoming(String downloadRoot, {String layout = 'categories'}) {
    const raw = <List<dynamic>>[
      <dynamic>['photos/sunset.jpg', 4404019],
      <dynamic>['photos/beach.png', 3250586],
      <dynamic>['docs/notes.txt', 12288],
      <dynamic>['docs/archive/project.zip', 8808038],
      <dynamic>['apps/liora-demo.apk', 2202010],
    ];
    final entries = <Map<String, dynamic>>[];
    final resultFiles = <Map<String, dynamic>>[];
    for (var i = 0; i < raw.length; i++) {
      final path = raw[i][0] as String;
      final size = raw[i][1] as int;
      final name = path.split('/').last;
      final category = _categoryFor(name);
      final dangerous = _isDangerous(name);
      entries.add(<String, dynamic>{
        'index': i,
        'relative_path': path,
        'is_dir': false,
        'size': size,
        'category': category,
        'mime': _mimeFor(name),
        'dangerous': dangerous,
      });
      final categoryDir = _categoryDir(category);
      resultFiles.add(<String, dynamic>{
        'name': name,
        'relative_path': path,
        'category': category,
        'category_dir': categoryDir,
        'size': size,
        'final_path': '$downloadRoot${Platform.pathSeparator}$categoryDir${Platform.pathSeparator}'
            '${path.replaceAll('/', Platform.pathSeparator)}',
        'mime': _mimeFor(name),
        'blocked': false,
      });
    }
    return _DemoManifest(
      entries: entries,
      totalDirs: 4,
      dangerReasons: const <String>['Executable or installer (.apk)'],
      destinationHint: layout == 'single_folder'
          ? 'Files are saved into category folders inside $downloadRoot'
          : 'Images → Pictures/Liora · Documents → Download/Liora/Documents · '
              'Archives → Download/Liora/Archives · Apps → Download/Liora/Apps',
      resultFiles: resultFiles,
    );
  }

  static _DemoManifest outgoing(List<_DemoOutgoing> outgoing, {String layout = 'categories', String root = ''}) {
    final entries = <Map<String, dynamic>>[];
    final resultFiles = <Map<String, dynamic>>[];
    for (var i = 0; i < outgoing.length; i++) {
      final file = outgoing[i];
      final category = _categoryFor(file.name);
      final dangerous = _isDangerous(file.name);
      entries.add(<String, dynamic>{
        'index': i,
        'relative_path': file.name,
        'is_dir': false,
        'size': file.size,
        'category': category,
        'mime': _mimeFor(file.name),
        'dangerous': dangerous,
      });
      resultFiles.add(<String, dynamic>{
        'name': file.name,
        'relative_path': file.name,
        'category': category,
        'category_dir': _categoryDir(category),
        'size': file.size,
        'final_path': '',
        'mime': _mimeFor(file.name),
        'blocked': false,
      });
    }
    final reasons = <String>[];
    if (outgoing.any((f) => _isDangerous(f.name))) {
      reasons.add('Executable or installer files detected');
    }
    return _DemoManifest(
      entries: entries,
      totalDirs: 0,
      dangerReasons: reasons,
      destinationHint: layout == 'single_folder'
          ? 'The receiver chooses where files land after reviewing the list. Their save root is $root/<Category>/.'
          : 'The receiver chooses where files land after reviewing the list.',
      resultFiles: resultFiles,
    );
  }
}
