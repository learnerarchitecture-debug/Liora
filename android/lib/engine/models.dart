/// Data models for the JSON snapshot produced by the Rust engine
/// (`liora_engine_snapshot_json`) and consumed by the Flutter UI.
///
/// Every parser is defensive: missing or null fields fall back to safe
/// defaults so that a partial/older snapshot never crashes the UI.
library;

Map<String, dynamic>? jsonMap(dynamic value) {
  if (value is Map) {
    return value.map((key, val) => MapEntry(key.toString(), val));
  }
  return null;
}

List<dynamic> jsonList(dynamic value) => value is List ? value : const <dynamic>[];

String jsonString(dynamic value, [String fallback = '']) {
  if (value is String) return value;
  if (value == null) return fallback;
  return value.toString();
}

String? jsonStringOrNull(dynamic value) {
  if (value == null) return null;
  final text = value is String ? value : value.toString();
  return text.isEmpty ? null : text;
}

int jsonInt(dynamic value, [int fallback = 0]) {
  if (value is int) return value;
  if (value is num) return value.round();
  if (value is String) return int.tryParse(value) ?? fallback;
  return fallback;
}

/// Nullable integer: `null` stays `null` (used for optional probes such as the
/// destination free-space reading, where "unknown" must not collapse to 0).
int? jsonIntOrNull(dynamic value) {
  if (value is int) return value;
  if (value is num) return value.round();
  if (value is String) return int.tryParse(value);
  return null;
}

double jsonDouble(dynamic value, [double fallback = 0]) {
  if (value is num) return value.toDouble();
  if (value is String) return double.tryParse(value) ?? fallback;
  return fallback;
}

bool jsonBool(dynamic value, [bool fallback = false]) {
  if (value is bool) return value;
  if (value is num) return value != 0;
  return fallback;
}

List<String> jsonStringList(dynamic value) {
  if (value is! List) return const <String>[];
  return value.map((e) => e?.toString() ?? '').where((e) => e.isNotEmpty).toList(growable: false);
}

/// Pairing offer shown while `phase == "offer"`.
class OfferInfo {
  const OfferInfo({
    required this.uri,
    required this.code,
    required this.expiresInMs,
    required this.role,
    required this.port,
    required this.hosts,
    required this.locked,
  });

  final String uri;
  final String code;
  final int expiresInMs;
  final String role;
  final int port;
  final List<String> hosts;
  final bool locked;

  factory OfferInfo.fromJson(Map<String, dynamic> json) => OfferInfo(
        uri: jsonString(json['uri']),
        code: jsonString(json['code']),
        expiresInMs: jsonInt(json['expires_in_ms']),
        role: jsonString(json['role']),
        port: jsonInt(json['port']),
        hosts: jsonStringList(json['hosts']),
        locked: jsonBool(json['locked']),
      );
}

class ManifestEntry {
  const ManifestEntry({
    required this.index,
    required this.relativePath,
    required this.isDir,
    required this.size,
    required this.category,
    required this.mime,
    required this.dangerous,
  });

  final int index;
  final String relativePath;
  final bool isDir;
  final int size;
  final String category;
  final String mime;
  final bool dangerous;

  factory ManifestEntry.fromJson(Map<String, dynamic> json) => ManifestEntry(
        index: jsonInt(json['index']),
        relativePath: jsonString(json['relative_path']),
        isDir: jsonBool(json['is_dir']),
        size: jsonInt(json['size']),
        category: jsonString(json['category']),
        mime: jsonString(json['mime']),
        dangerous: jsonBool(json['dangerous']),
      );
}

class ManifestCategory {
  const ManifestCategory({
    required this.category,
    required this.categoryDir,
    required this.files,
    required this.bytes,
  });

  final String category;
  final String categoryDir;
  final int files;
  final int bytes;

  factory ManifestCategory.fromJson(Map<String, dynamic> json) => ManifestCategory(
        category: jsonString(json['category']),
        categoryDir: jsonString(json['category_dir']),
        files: jsonInt(json['files']),
        bytes: jsonInt(json['bytes']),
      );
}

class ManifestInfo {
  const ManifestInfo({
    required this.totalFiles,
    required this.totalDirs,
    required this.totalBytes,
    required this.entries,
    required this.dangerous,
    required this.dangerReasons,
    required this.categories,
    required this.destinationHint,
    this.freeBytes,
    this.insufficientSpace = false,
  });

  final int totalFiles;
  final int totalDirs;
  final int totalBytes;
  final List<ManifestEntry> entries;
  final bool dangerous;
  final List<String> dangerReasons;
  final List<ManifestCategory> categories;
  final String destinationHint;

  /// Free bytes on the destination filesystem at review time; `null` when the
  /// engine could not determine it (preflight then shows no warning).
  final int? freeBytes;

  /// True when the destination is known to lack space for [totalBytes].
  final bool insufficientSpace;

  factory ManifestInfo.fromJson(Map<String, dynamic> json) => ManifestInfo(
        totalFiles: jsonInt(json['total_files']),
        totalDirs: jsonInt(json['total_dirs']),
        totalBytes: jsonInt(json['total_bytes']),
        entries: jsonList(json['entries'])
            .map(jsonMap)
            .whereType<Map<String, dynamic>>()
            .map(ManifestEntry.fromJson)
            .toList(growable: false),
        dangerous: jsonBool(json['dangerous']),
        dangerReasons: jsonStringList(json['danger_reasons']),
        categories: jsonList(json['categories'])
            .map(jsonMap)
            .whereType<Map<String, dynamic>>()
            .map(ManifestCategory.fromJson)
            .toList(growable: false),
        destinationHint: jsonString(json['destination_hint']),
        freeBytes: jsonIntOrNull(json['free_bytes']),
        insufficientSpace: jsonBool(json['insufficient_space']),
      );
}

class ProgressInfo {
  const ProgressInfo({
    required this.totalBytes,
    required this.doneBytes,
    required this.filesTotal,
    required this.filesDone,
    required this.bytesPerSec,
    required this.currentFile,
    required this.percent,
    this.elapsedMs = 0,
    this.etaMs = 0,
  });

  final int totalBytes;
  final int doneBytes;
  final int filesTotal;
  final int filesDone;
  final double bytesPerSec;
  final String currentFile;
  final double percent;

  /// Milliseconds since the transfer session began.
  final int elapsedMs;

  /// Estimated milliseconds until completion; `0` when not yet estimable.
  final int etaMs;

  /// Byte-accurate fraction in 0..1. Falls back to `percent` when byte
  /// counters are not available yet.
  double get fraction {
    if (totalBytes > 0) {
      return (doneBytes / totalBytes).clamp(0.0, 1.0);
    }
    final p = percent > 1.0 ? percent / 100.0 : percent;
    return p.clamp(0.0, 1.0);
  }

  int get percentInt => (fraction * 100).round().clamp(0, 100);

  factory ProgressInfo.fromJson(Map<String, dynamic> json) => ProgressInfo(
        totalBytes: jsonInt(json['total_bytes']),
        doneBytes: jsonInt(json['done_bytes']),
        filesTotal: jsonInt(json['files_total']),
        filesDone: jsonInt(json['files_done']),
        bytesPerSec: jsonDouble(json['bytes_per_sec']),
        currentFile: jsonString(json['current_file']),
        percent: jsonDouble(json['percent']),
        elapsedMs: jsonInt(json['elapsed_ms']),
        etaMs: jsonInt(json['eta_ms']),
      );
}

class ResultFile {
  const ResultFile({
    required this.name,
    required this.relativePath,
    required this.category,
    required this.categoryDir,
    required this.size,
    required this.finalPath,
    required this.mime,
    required this.blocked,
    this.asShared = false,
  });

  final String name;
  final String relativePath;
  final String category;
  final String categoryDir;
  final int size;
  final String finalPath;
  final String mime;
  final bool blocked;

  /// True when the `as_shared` layout was used: the public Downloads import
  /// keeps the sender's folder structure instead of a category folder.
  final bool asShared;

  factory ResultFile.fromJson(Map<String, dynamic> json) => ResultFile(
        name: jsonString(json['name']),
        relativePath: jsonString(json['relative_path']),
        category: jsonString(json['category']),
        categoryDir: jsonString(json['category_dir']),
        size: jsonInt(json['size']),
        finalPath: jsonString(json['final_path']),
        mime: jsonString(json['mime']),
        blocked: jsonBool(json['blocked']),
        asShared: jsonBool(json['as_shared']),
      );
}

class ResultInfo {
  const ResultInfo({
    required this.kind,
    required this.title,
    required this.message,
    required this.reason,
    required this.files,
    required this.filesDelivered,
    required this.bytesDelivered,
  });

  final String kind;
  final String title;
  final String message;
  final String? reason;
  final List<ResultFile> files;
  final int filesDelivered;
  final int bytesDelivered;

  factory ResultInfo.fromJson(Map<String, dynamic> json) => ResultInfo(
        kind: jsonString(json['kind']),
        title: jsonString(json['title']),
        message: jsonString(json['message']),
        reason: jsonStringOrNull(json['reason']),
        files: jsonList(json['files'])
            .map(jsonMap)
            .whereType<Map<String, dynamic>>()
            .map(ResultFile.fromJson)
            .toList(growable: false),
        filesDelivered: jsonInt(json['files_delivered']),
        bytesDelivered: jsonInt(json['bytes_delivered']),
      );
}

class PeerInfo {
  const PeerInfo({
    required this.id,
    required this.name,
    required this.role,
    required this.offer,
    required this.canPair,
    required this.caps,
    required this.port,
    required this.addresses,
    required this.ageSecs,
    this.canTrustedReceive = false,
  });

  final String id;
  final String name;
  final String role;
  final bool offer;
  final bool canPair;
  final List<String> caps;
  final int port;
  final List<String> addresses;
  final int ageSecs;

  /// True when this peer is advertising armed trusted receive.
  final bool canTrustedReceive;

  factory PeerInfo.fromJson(Map<String, dynamic> json) => PeerInfo(
        id: jsonString(json['id']),
        name: jsonString(json['name']),
        role: jsonString(json['role']),
        offer: jsonBool(json['offer']),
        canPair: jsonBool(json['can_pair']),
        caps: jsonStringList(json['caps']),
        port: jsonInt(json['port']),
        addresses: jsonStringList(json['addresses']),
        ageSecs: jsonInt(json['age_secs']),
        canTrustedReceive: jsonBool(json['can_trusted_receive']),
      );
}

/// One locally trusted device.
class TrustedDevice {
  const TrustedDevice({
    required this.id,
    required this.alias,
    required this.phrase,
    required this.fingerprint,
    required this.pairedAtMs,
    required this.lastSeenMs,
    required this.protocolVersion,
    this.autoAccept = false,
  });

  final String id;
  final String alias;
  final String phrase;
  final String fingerprint;
  final int pairedAtMs;
  final int lastSeenMs;
  final int protocolVersion;

  /// When true, this device's incoming files are accepted automatically
  /// (no per-transfer Approve tap). Opt-in per device; default false.
  final bool autoAccept;

  factory TrustedDevice.fromJson(Map<String, dynamic> json) => TrustedDevice(
        id: jsonString(json['id']),
        alias: jsonString(json['alias']),
        phrase: jsonString(json['phrase']),
        fingerprint: jsonString(json['fingerprint']),
        pairedAtMs: jsonInt(json['paired_at_ms']),
        lastSeenMs: jsonInt(json['last_seen_ms']),
        protocolVersion: jsonInt(json['protocol_version']),
        autoAccept: jsonBool(json['auto_accept']),
      );
}

/// Armed trusted-receive window state.
class TrustedReceive {
  const TrustedReceive({
    this.armed = false,
    this.expiresInMs = 0,
    this.port = 0,
    this.persistent = false,
  });

  final bool armed;
  final int expiresInMs;
  final int port;

  /// True when armed in "always receive" mode (no expiry; re-arms itself while
  /// the app is foregrounded). Manifest approval still applies.
  final bool persistent;

  factory TrustedReceive.fromJson(Map<String, dynamic> json) => TrustedReceive(
        armed: jsonBool(json['armed']),
        expiresInMs: jsonInt(json['expires_in_ms']),
        port: jsonInt(json['port']),
        persistent: jsonBool(json['persistent']),
      );
}

/// One in-memory security activity entry.
class SecurityActivity {
  const SecurityActivity({
    required this.atMs,
    required this.kind,
    required this.detail,
  });

  final int atMs;
  final String kind;
  final String detail;

  factory SecurityActivity.fromJson(Map<String, dynamic> json) => SecurityActivity(
        atMs: jsonInt(json['at_ms']),
        kind: jsonString(json['kind']),
        detail: jsonString(json['detail']),
      );
}

/// Security Center summary.
class SecurityInfo {
  const SecurityInfo({
    this.protocolVersion = 0,
    this.suite = '',
    this.trustedCount = 0,
    this.trustedOnly = false,
    this.trustWarning,
    this.identityFingerprint = '',
    this.storageLayout = 'categories',
    this.downloadRoot = '',
    this.inMemoryOnly = true,
    this.activity = const <SecurityActivity>[],
  });

  final int protocolVersion;
  final String suite;
  final int trustedCount;
  final bool trustedOnly;
  final String? trustWarning;
  final String identityFingerprint;
  final String storageLayout;
  final String downloadRoot;
  final bool inMemoryOnly;
  final List<SecurityActivity> activity;

  factory SecurityInfo.fromJson(Map<String, dynamic> json) => SecurityInfo(
        protocolVersion: jsonInt(json['protocol_version']),
        suite: jsonString(json['suite']),
        trustedCount: jsonInt(json['trusted_count']),
        trustedOnly: jsonBool(json['trusted_only']),
        trustWarning: jsonStringOrNull(json['trust_warning']),
        identityFingerprint: jsonString(json['identity_fingerprint']),
        storageLayout: jsonString(json['storage_layout'], 'categories'),
        downloadRoot: jsonString(json['download_root']),
        inMemoryOnly: jsonBool(json['in_memory_only'], true),
        activity: jsonList(json['activity'])
            .map(jsonMap)
            .whereType<Map<String, dynamic>>()
            .map(SecurityActivity.fromJson)
            .toList(growable: false),
      );
}

class RadarHost {
  const RadarHost({
    required this.ip,
    required this.openPorts,
    required this.hints,
  });

  final String ip;
  final List<int> openPorts;
  final List<String> hints;

  factory RadarHost.fromJson(Map<String, dynamic> json) => RadarHost(
        ip: jsonString(json['ip']),
        openPorts: jsonList(json['open_ports']).map((e) => jsonInt(e)).toList(growable: false),
        hints: jsonStringList(json['hints']),
      );
}

class RadarInfo {
  const RadarInfo({
    required this.scanning,
    required this.iface,
    required this.cidr,
    required this.total,
    required this.probed,
    required this.hosts,
    required this.error,
  });

  final bool scanning;
  final String iface;
  final String cidr;
  final int total;
  final int probed;
  final List<RadarHost> hosts;
  final String? error;

  double get fraction => total > 0 ? (probed / total).clamp(0.0, 1.0) : 0.0;

  factory RadarInfo.fromJson(Map<String, dynamic> json) => RadarInfo(
        scanning: jsonBool(json['scanning']),
        iface: jsonString(json['iface']),
        cidr: jsonString(json['cidr']),
        total: jsonInt(json['total']),
        probed: jsonInt(json['probed']),
        hosts: jsonList(json['hosts'])
            .map(jsonMap)
            .whereType<Map<String, dynamic>>()
            .map(RadarHost.fromJson)
            .toList(growable: false),
        error: jsonStringOrNull(json['error']),
      );
}

class OutgoingFile {
  const OutgoingFile({required this.name, required this.size});

  final String name;
  final int size;

  factory OutgoingFile.fromJson(Map<String, dynamic> json) => OutgoingFile(
        name: jsonString(json['name']),
        size: jsonInt(json['size']),
      );
}

/// The complete engine snapshot.
class LioraSnapshot {
  const LioraSnapshot({
    required this.phase,
    required this.localAlias,
    required this.localRole,
    required this.peerAlias,
    this.peerFingerprint,
    required this.phrase,
    required this.mode,
    required this.sessionIdShort,
    required this.downloadRoot,
    required this.offerLocked,
    required this.discoverable,
    required this.error,
    required this.offer,
    required this.manifest,
    required this.progress,
    required this.result,
    required this.peers,
    required this.radar,
    required this.outgoing,
    required this.outgoingBytes,
    this.trustedDevices = const <TrustedDevice>[],
    this.trustedOnly = false,
    this.trustWarning,
    this.trustedReceive = const TrustedReceive(),
    this.trustedReceiveAlways = false,
    this.reconnecting = false,
    this.reconnectDeadlineMs = 0,
    this.reconnectRestored = false,
    this.storageLayout = 'categories',
    this.bandwidthLimitBps = 0,
    this.canTrustPeer = false,
    this.security = const SecurityInfo(),
  });

  final String phase;
  final String localAlias;
  final String localRole; // "", "sender", "receiver"
  final String? peerAlias;

  /// Short fingerprint of the peer's hybrid identity for out-of-band
  /// verification; `null` before a peer identity is established.
  final String? peerFingerprint;
  final String? phrase;
  final String? mode; // "qr" | "code"
  final String? sessionIdShort;
  final String downloadRoot;
  final bool offerLocked;
  final bool discoverable;
  final String? error;
  final OfferInfo? offer;
  final ManifestInfo? manifest;
  final ProgressInfo? progress;
  final ResultInfo? result;
  final List<PeerInfo> peers;
  final RadarInfo radar;
  final List<OutgoingFile> outgoing;
  final int outgoingBytes;
  final List<TrustedDevice> trustedDevices;
  final bool trustedOnly;
  final String? trustWarning;
  final TrustedReceive trustedReceive;

  /// The persisted "always receive from trusted devices" mode (independent of
  /// whether the listener is currently armed).
  final bool trustedReceiveAlways;
  final bool reconnecting;
  final int reconnectDeadlineMs;
  final bool reconnectRestored;
  final String storageLayout; // "categories" | "single_folder"
  /// Sender bandwidth cap in bytes/sec (0 = unlimited).
  final int bandwidthLimitBps;
  final bool canTrustPeer;
  final SecurityInfo security;

  bool get hasTrustedDevices => trustedDevices.isNotEmpty;
  bool get isReconnecting => reconnecting || phase == 'reconnecting';
  bool get isActiveSession => !isIdle && !isTerminal;
  bool get isSingleFolder => storageLayout == 'single_folder';

  factory LioraSnapshot.empty({String localAlias = 'Android', String downloadRoot = ''}) => LioraSnapshot(
        phase: 'idle',
        localAlias: localAlias,
        localRole: '',
        peerAlias: null,
        phrase: null,
        mode: null,
        sessionIdShort: null,
        downloadRoot: downloadRoot,
        offerLocked: false,
        discoverable: false,
        error: null,
        offer: null,
        manifest: null,
        progress: null,
        result: null,
        peers: const <PeerInfo>[],
        radar: const RadarInfo(
          scanning: false,
          iface: '',
          cidr: '',
          total: 0,
          probed: 0,
          hosts: <RadarHost>[],
          error: null,
        ),
        outgoing: const <OutgoingFile>[],
        outgoingBytes: 0,
      );

  factory LioraSnapshot.fromJson(Map<String, dynamic> json) {
    final offer = jsonMap(json['offer']);
    final manifest = jsonMap(json['manifest']);
    final progress = jsonMap(json['progress']);
    final result = jsonMap(json['result']);
    final radar = jsonMap(json['radar']);
    return LioraSnapshot(
      phase: jsonString(json['phase'], 'idle').isEmpty ? 'idle' : jsonString(json['phase'], 'idle'),
      localAlias: jsonString(json['local_alias']),
      localRole: jsonString(json['local_role']),
      peerAlias: jsonStringOrNull(json['peer_alias']),
      peerFingerprint: jsonStringOrNull(json['peer_fingerprint']),
      phrase: jsonStringOrNull(json['phrase']),
      mode: jsonStringOrNull(json['mode']),
      sessionIdShort: jsonStringOrNull(json['session_id_short']),
      downloadRoot: jsonString(json['download_root']),
      offerLocked: jsonBool(json['offer_locked']),
      discoverable: jsonBool(json['discoverable']),
      error: jsonStringOrNull(json['error']),
      offer: offer == null ? null : OfferInfo.fromJson(offer),
      manifest: manifest == null ? null : ManifestInfo.fromJson(manifest),
      progress: progress == null ? null : ProgressInfo.fromJson(progress),
      result: result == null ? null : ResultInfo.fromJson(result),
      peers: jsonList(json['peers'])
          .map(jsonMap)
          .whereType<Map<String, dynamic>>()
          .map(PeerInfo.fromJson)
          .toList(growable: false),
      radar: radar == null
          ? const RadarInfo(
              scanning: false,
              iface: '',
              cidr: '',
              total: 0,
              probed: 0,
              hosts: <RadarHost>[],
              error: null,
            )
          : RadarInfo.fromJson(radar),
      outgoing: jsonList(json['outgoing'])
          .map(jsonMap)
          .whereType<Map<String, dynamic>>()
          .map(OutgoingFile.fromJson)
          .toList(growable: false),
      outgoingBytes: jsonInt(json['outgoing_bytes']),
      trustedDevices: jsonList(json['trusted_devices'])
          .map(jsonMap)
          .whereType<Map<String, dynamic>>()
          .map(TrustedDevice.fromJson)
          .toList(growable: false),
      trustedOnly: jsonBool(json['trusted_only']),
      trustWarning: jsonStringOrNull(json['trust_warning']),
      trustedReceive: TrustedReceive.fromJson(jsonMap(json['trusted_receive']) ?? const <String, dynamic>{}),
      trustedReceiveAlways: jsonBool(json['trusted_receive_always']),
      reconnecting: jsonBool(json['reconnecting']),
      reconnectDeadlineMs: jsonInt(json['reconnect_deadline_ms']),
      reconnectRestored: jsonBool(json['reconnect_restored']),
      storageLayout: jsonString(json['storage_layout'], 'categories').isEmpty
          ? 'categories'
          : jsonString(json['storage_layout'], 'categories'),
      bandwidthLimitBps: jsonInt(json['bandwidth_limit_bps']),
      canTrustPeer: jsonBool(json['can_trust_peer']),
      security: SecurityInfo.fromJson(jsonMap(json['security']) ?? const <String, dynamic>{}),
    );
  }

  bool get isIdle => phase == 'idle';
  bool get isOffer => phase == 'offer';
  bool get isConnecting =>
      phase == 'connecting' || phase == 'selecting' || phase == 'awaiting_manifest' || phase == 'preparing';
  bool get isReconnectingPhase => phase == 'reconnecting';
  bool get isManifestReview => phase == 'manifest_review';
  bool get isWaitingAccept => phase == 'waiting_accept';
  bool get isTransferring => phase == 'transferring';
  bool get isPaused => phase == 'paused';
  bool get isTerminal =>
      phase == 'completed' || phase == 'declined' || phase == 'cancelled' || phase == 'failed';

  String get roleLabel {
    if (localRole == 'sender') return 'sender';
    if (localRole == 'receiver') return 'receiver';
    if (offer?.role == 'sender') return 'sender';
    if (offer?.role == 'receiver') return 'receiver';
    return '';
  }
}
