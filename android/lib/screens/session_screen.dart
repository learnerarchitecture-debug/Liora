import 'package:flutter/material.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../engine/models.dart';
import '../platform/secure_screen.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import '../widgets/indicators.dart';

/// Route helper used by the home screen's active-session card.
Route<void> SessionRoute() => MaterialPageRoute<void>(
      builder: (_) => const SessionScreen(),
      fullscreenDialog: true,
    );

/// The live session flow: pairing offer, manifest review, transfer progress
/// and the terminal result. Rebuilds from the engine snapshot (250 ms poll).
class SessionScreen extends StatefulWidget {
  const SessionScreen({super.key});

  /// True while this screen is on the navigation stack (guards double-open).
  static bool isOpen = false;

  @override
  State<SessionScreen> createState() => _SessionScreenState();
}

class _SessionScreenState extends State<SessionScreen> {
  /// Capture shield (FLAG_SECURE) currently applied while the QR/code offer
  /// is on screen. Cleared as soon as pairing material is no longer shown.
  bool _secure = false;

  @override
  void initState() {
    super.initState();
    SessionScreen.isOpen = true;
  }

  @override
  void dispose() {
    SessionScreen.isOpen = false;
    if (_secure) {
      _secure = false;
      setSecureScreen(false);
    }
    super.dispose();
  }

  Future<void> _run(Future<String?> Function(EngineController) action) async {
    final engine = EngineScope.of(context);
    final error = await action(engine);
    if (!mounted) return;
    if (error != null) {
      showLioraSnack(context, error, error: true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snap = engine.snapshot;
    final shouldSecure = snap.isOffer;
    if (shouldSecure != _secure) {
      _secure = shouldSecure;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) setSecureScreen(shouldSecure);
      });
    }
    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              ScreenHeader(
                title: _titleFor(snap),
                subtitle: _subtitleFor(snap),
                onBack: () => Navigator.of(context).maybePop(),
                trailing: snap.isTerminal
                    ? null
                    : RoundIconButton(
                        icon: Icons.close_rounded,
                        tooltip: 'Close',
                        onPressed: () => Navigator.of(context).maybePop(),
                      ),
              ),
              Expanded(
                child: SingleChildScrollView(
                  physics: const BouncingScrollPhysics(),
                  padding: const EdgeInsets.fromLTRB(
                      LioraSpacing.screen, 8, LioraSpacing.screen, 32),
                  child: _Body(snap: snap, engine: engine, run: _run),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  static String _titleFor(LioraSnapshot snap) {
    switch (snap.phase) {
      case 'offer':
        return 'Pairing';
      case 'manifest_review':
        return 'Review files';
      case 'waiting_accept':
        return 'Waiting for approval';
      case 'transferring':
        return snap.localRole == 'sender' ? 'Sending' : 'Receiving';
      case 'paused':
        return 'Paused';
      case 'reconnecting':
        return 'Reconnecting';
      case 'completed':
        return 'Completed';
      case 'declined':
        return 'Declined';
      case 'cancelled':
        return 'Cancelled';
      case 'failed':
        return 'Failed';
      default:
        return 'Connecting';
    }
  }

  static String _subtitleFor(LioraSnapshot snap) {
    final peer = snap.peerAlias;
    switch (snap.phase) {
      case 'offer':
        return snap.offerLocked
            ? 'This code is locked — create a new one'
            : 'Scan the QR or enter the code on the other device';
      case 'manifest_review':
        return 'Check what is arriving before you accept';
      case 'waiting_accept':
        return peer == null ? 'The receiver is reviewing your files' : 'Waiting for $peer';
      case 'transferring':
      case 'paused':
        return peer == null ? 'Direct · Encrypted' : 'With $peer · Direct · Encrypted';
      case 'reconnecting':
        final secs = (snap.reconnectDeadlineMs / 1000).ceil();
        return secs > 0
            ? 'Connection dropped — resuming, up to ${secs}s left'
            : 'Connection dropped — trying to resume';
      default:
        return 'Securing a direct encrypted channel';
    }
  }
}

class _Body extends StatelessWidget {
  const _Body({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  @override
  Widget build(BuildContext context) {
    final Widget main;
    if (snap.isOffer) {
      main = _OfferBody(snap: snap, engine: engine, run: run);
    } else if (snap.isManifestReview) {
      main = _ManifestReviewBody(snap: snap, engine: engine, run: run);
    } else if (snap.isTransferring || snap.isPaused || snap.isReconnectingPhase) {
      main = _TransferBody(snap: snap, engine: engine, run: run);
    } else if (snap.isTerminal) {
      main = _ResultBody(snap: snap, engine: engine, run: run);
    } else {
      main = _ConnectingBody(snap: snap, engine: engine, run: run);
    }
    if (!snap.canTrustPeer || snap.isTerminal) return main;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        main,
        const SizedBox(height: 16),
        LioraCard(
          padding: const EdgeInsets.all(14),
          borderColor: LioraColors.ion400.withValues(alpha: 0.3),
          child: Row(
            children: <Widget>[
              const FileGlyph(icon: Icons.verified_user_outlined, color: LioraColors.ion400, size: 40),
              const SizedBox(width: 11),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text('Trust this device?', style: LioraText.label.copyWith(fontSize: 14.5)),
                    const SizedBox(height: 2),
                    Text(
                      'Save its public key so it can reconnect later without a code. Revoke it any time in Trusted.',
                      style: LioraText.caption.copyWith(height: 1.35),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 8),
              SurfaceButton(
                label: 'Trust',
                expand: false,
                height: 42,
                onPressed: () => run((e) => e.trustPeer()),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Offer (QR + code)
// ---------------------------------------------------------------------------

class _OfferBody extends StatelessWidget {
  const _OfferBody({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  @override
  Widget build(BuildContext context) {
    final offer = snap.offer;
    if (offer == null) {
      return const Padding(
        padding: EdgeInsets.only(top: 40),
        child: Center(child: CircularProgressIndicator()),
      );
    }
    final isSender = offer.role == 'sender';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const SizedBox(height: 6),
        Center(
          child: Pill(
            label: isSender ? 'You are sending' : 'You are receiving',
            icon: isSender ? Icons.arrow_upward_rounded : Icons.arrow_downward_rounded,
            color: isSender ? LioraColors.iris400 : LioraColors.ion400,
          ),
        ),
        const SizedBox(height: 18),
        if (snap.offerLocked)
          InfoCard(
            icon: Icons.lock_outline_rounded,
            title: 'Too many tries',
            message: 'This code is locked. Generate a new code to continue.',
            color: LioraColors.solar400,
            action: BeamButton(
              label: 'New code',
              icon: Icons.refresh_rounded,
              onPressed: () => run((e) => e.startOffer(offer.role, replaceExisting: true)),
            ),
          )
        else ...<Widget>[
          Center(
            child: Container(
              padding: const EdgeInsets.all(18),
              decoration: BoxDecoration(
                color: Colors.white,
                borderRadius: BorderRadius.circular(24),
                border: Border.all(color: LioraColors.hairline),
                boxShadow: <BoxShadow>[
                  BoxShadow(
                    color: LioraColors.iris500.withValues(alpha: 0.25),
                    blurRadius: 30,
                    spreadRadius: -6,
                    offset: const Offset(0, 12),
                  ),
                ],
              ),
              child: QrImageView(
                data: offer.uri,
                size: 220,
                backgroundColor: Colors.white,
                errorCorrectionLevel: QrErrorCorrectLevel.M,
                // A real quiet zone keeps the finder patterns scannable even
                // when the white card has rounded corners.
                padding: const EdgeInsets.all(14),
              ),
            ),
          ),
          const SizedBox(height: 20),
          LioraCard(
            padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 16),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text('Or enter this code', style: LioraText.caption),
                      const SizedBox(height: 6),
                      Text(
                        offer.code.isEmpty ? '••••-••••' : offer.code,
                        style: LioraText.code,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 12),
                CountdownRing(remainingMs: offer.expiresInMs, totalMs: 30000),
              ],
            ),
          ),
          const SizedBox(height: 12),
          Text(
            'Codes work once and expire after 30 seconds.',
            textAlign: TextAlign.center,
            style: LioraText.caption.copyWith(height: 1.4),
          ),
        ],
        const SizedBox(height: 22),
        SurfaceButton(
          label: 'Cancel offer',
          icon: Icons.close_rounded,
          onPressed: () async {
            await run((e) => e.cancelOffer());
          },
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Connecting / waiting
// ---------------------------------------------------------------------------

class _ConnectingBody extends StatelessWidget {
  const _ConnectingBody({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  @override
  Widget build(BuildContext context) {
    final String message;
    switch (snap.phase) {
      case 'awaiting_manifest':
        message = 'Waiting for the file list…';
      case 'waiting_accept':
        message = 'Sent. Waiting for the receiver to approve…';
      case 'preparing':
        message = 'Preparing the encrypted data channels…';
      default:
        message = 'Securing a direct encrypted channel…';
    }
    final canCancel = snap.phase != 'connecting' && snap.phase != 'selecting';
    return Column(
      children: <Widget>[
        const SizedBox(height: 30),
        const PulsingMark(size: 96),
        const SizedBox(height: 24),
        Text(message, textAlign: TextAlign.center, style: LioraText.bodyL),
        const SizedBox(height: 16),
        const Center(child: BeamDots()),
        if (snap.phrase != null) ...<Widget>[
          const SizedBox(height: 24),
          LioraCard(
            padding: const EdgeInsets.all(16),
            child: Column(
              children: <Widget>[
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: <Widget>[
                    const Icon(Icons.verified_user_outlined,
                        size: 16, color: LioraColors.ion400),
                    const SizedBox(width: 6),
                    Text('Verify this phrase matches', style: LioraText.caption),
                  ],
                ),
                const SizedBox(height: 8),
                Text(
                  snap.phrase!,
                  textAlign: TextAlign.center,
                  style: LioraText.monoStrong.copyWith(fontSize: 16, letterSpacing: 1),
                ),
                if ((snap.peerFingerprint ?? '').isNotEmpty) ...<Widget>[
                  const SizedBox(height: 10),
                  Text(
                    'Device fingerprint',
                    style: LioraText.caption.copyWith(color: LioraColors.slate500),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    snap.peerFingerprint!,
                    textAlign: TextAlign.center,
                    style: LioraText.mono.copyWith(fontSize: 12, letterSpacing: 1),
                  ),
                ],
              ],
            ),
          ),
        ],
        const SizedBox(height: 28),
        if (canCancel)
          SurfaceButton(
            label: 'Cancel',
            icon: Icons.close_rounded,
            onPressed: () => run((e) => e.cancelSession()),
          ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Manifest review
// ---------------------------------------------------------------------------

class _ManifestReviewBody extends StatelessWidget {
  const _ManifestReviewBody({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  static const int _visibleCap = 60;

  @override
  Widget build(BuildContext context) {
    final manifest = snap.manifest;
    if (manifest == null) {
      return const Padding(
        padding: EdgeInsets.only(top: 40),
        child: Center(child: CircularProgressIndicator()),
      );
    }
    final entries = manifest.entries;
    final extra = entries.length - _visibleCap;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        LioraCard(
          padding: const EdgeInsets.all(18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Row(
                children: <Widget>[
                  const FileGlyph(icon: Icons.inventory_2_outlined, size: 46),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          '${formatCount(manifest.totalFiles)} file${manifest.totalFiles == 1 ? '' : 's'}'
                          '${manifest.totalDirs > 0 ? ' · ${manifest.totalDirs} folder${manifest.totalDirs == 1 ? '' : 's'}' : ''}',
                          style: LioraText.h3.copyWith(fontSize: 18),
                        ),
                        const SizedBox(height: 2),
                        Text(formatBytes(manifest.totalBytes), style: LioraText.body),
                      ],
                    ),
                  ),
                ],
              ),
              if (manifest.categories.isNotEmpty) ...<Widget>[
                const SizedBox(height: 14),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: manifest.categories
                      .map((c) => Pill(
                            label: '${categoryLabel(c.category)} · ${c.files}',
                            icon: iconForCategory(c.category),
                            color: LioraColors.sky400,
                            dense: true,
                          ))
                      .toList(growable: false),
                ),
              ],
              const SizedBox(height: 10),
              Text(manifest.destinationHint, style: LioraText.caption.copyWith(height: 1.4)),
            ],
          ),
        ),
        if (manifest.dangerous) ...<Widget>[
          const SizedBox(height: 14),
          InfoCard(
            icon: Icons.warning_amber_rounded,
            title: 'Some files may be risky',
            message: manifest.dangerReasons.isEmpty
                ? 'This transfer includes file types that can run code. They will be placed in the Apps folder and never opened automatically.'
                : 'Flagged: ${manifest.dangerReasons.join(', ')}. These go to the Apps folder and never open automatically.',
            color: LioraColors.solar400,
          ),
        ],
        if (manifest.insufficientSpace) ...<Widget>[
          const SizedBox(height: 14),
          InfoCard(
            icon: Icons.storage_rounded,
            title: 'Not enough free space',
            message: manifest.freeBytes == null
                ? 'This transfer needs ${formatBytes(manifest.totalBytes)}, which is more than the destination can hold. Free up space or choose a different folder before accepting.'
                : 'This transfer needs ${formatBytes(manifest.totalBytes)} but only ${formatBytes(manifest.freeBytes!)} is free on the destination. Free up space or choose a different folder before accepting.',
            color: LioraColors.solar400,
          ),
        ] else if (manifest.freeBytes != null) ...<Widget>[
          const SizedBox(height: 10),
          Text(
            '${formatBytes(manifest.freeBytes!)} free on the destination',
            style: LioraText.caption.copyWith(height: 1.4),
          ),
        ],
        const SizedBox(height: 14),
        SectionHeader(
          title: 'Contents',
          subtitle: 'Based on file names and sender hints — content is re-checked on arrival',
        ),
        const SizedBox(height: 10),
        LioraCard(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: Column(
            children: <Widget>[
              for (final entry in entries.take(_visibleCap))
                FileTile(
                  name: entry.relativePath,
                  icon: iconForCategory(entry.category, isDir: entry.isDir, name: entry.relativePath),
                  meta: entry.isDir
                      ? 'Folder'
                      : '${formatBytes(entry.size)} · ${categoryLabel(entry.category)}',
                  danger: entry.dangerous,
                  iconColor: entry.dangerous ? LioraColors.solar400 : LioraColors.iris400,
                ),
              if (extra > 0)
                Padding(
                  padding: const EdgeInsets.all(12),
                  child: Text('+ $extra more…', style: LioraText.caption),
                ),
            ],
          ),
        ),
        const SizedBox(height: 22),
        BeamButton(
          label: manifest.dangerous ? 'Accept anyway' : 'Accept',
          icon: Icons.check_rounded,
          onPressed: () => run((e) => e.acceptManifest()),
        ),
        const SizedBox(height: 12),
        SurfaceButton(
          label: 'Decline',
          icon: Icons.close_rounded,
          onPressed: () => run((e) => e.declineManifest()),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Transfer progress
// ---------------------------------------------------------------------------

class _TransferBody extends StatelessWidget {
  const _TransferBody({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  @override
  Widget build(BuildContext context) {
    final progress = snap.progress;
    final reconnecting = snap.isReconnectingPhase || snap.isReconnecting;
    final paused = snap.isPaused && !reconnecting;
    final fraction = progress?.fraction ?? 0.0;
    final secs = (snap.reconnectDeadlineMs / 1000).ceil();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (reconnecting) ...<Widget>[
          const SizedBox(height: 6),
          InfoCard(
            icon: Icons.sync_rounded,
            title: 'Connection dropped — reconnecting',
            message: secs > 0
                ? 'Trying to resume where it left off. Keep both devices on the same Wi-Fi or hotspot. Up to ${secs}s left.'
                : 'Trying to resume where it left off. Keep both devices on the same Wi-Fi or hotspot.',
            color: LioraColors.sky400,
          ),
        ] else if (snap.reconnectRestored) ...<Widget>[
          const SizedBox(height: 6),
          const InfoCard(
            icon: Icons.task_alt_rounded,
            title: 'Connection restored',
            message: 'The transfer resumed where it left off. Already-verified files are not sent again.',
            color: LioraColors.ion400,
          ),
        ],
        const SizedBox(height: 10),
        Center(
          child: Text(
            '${progress?.percentInt ?? 0}%',
            style: LioraText.percent,
          ),
        ),
        const SizedBox(height: 14),
        BeamProgressBar(value: fraction, active: !paused && !reconnecting),
        const SizedBox(height: 14),
        Center(
          child: Text(
            progress == null
                ? (reconnecting ? 'Waiting for the connection…' : 'Starting…')
                : '${formatBytes(progress.doneBytes)} of ${formatBytes(progress.totalBytes)}'
                    ' · ${formatSpeed(progress.bytesPerSec)}',
            style: LioraText.body,
          ),
        ),
        const SizedBox(height: 6),
        Center(
          child: Text(
            'File ${(progress?.filesDone ?? 0) + 1} of ${progress?.filesTotal ?? 0}'
                '${(progress?.currentFile ?? '').isEmpty ? '' : ' · ${progress!.currentFile}'}',
            style: LioraText.caption,
            textAlign: TextAlign.center,
          ),
        ),
        if (progress != null && !reconnecting) ...<Widget>[
          const SizedBox(height: 4),
          Center(
            child: Text(
              'Elapsed ${formatDuration(progress.elapsedMs)} · ${formatEta(progress.etaMs)}',
              style: LioraText.caption,
              textAlign: TextAlign.center,
            ),
          ),
        ],
        const SizedBox(height: 8),
        Center(
          child: Pill(
            label: reconnecting ? 'Reconnecting' : (paused ? 'Paused' : 'Transferring'),
            icon: reconnecting
                ? Icons.sync_rounded
                : (paused ? Icons.pause_circle_outline_rounded : Icons.bolt_rounded),
            color: reconnecting
                ? LioraColors.sky400
                : (paused ? LioraColors.solar400 : LioraColors.ion400),
            dense: true,
          ),
        ),
        const SizedBox(height: 26),
        if (paused)
          BeamButton(
            label: 'Resume',
            icon: Icons.play_arrow_rounded,
            onPressed: () => run((e) => e.resumeTransfer()),
          )
        else if (!reconnecting)
          SurfaceButton(
            label: 'Pause',
            icon: Icons.pause_rounded,
            onPressed: () => run((e) => e.pauseTransfer()),
          ),
        const SizedBox(height: 12),
        SurfaceButton(
          label: 'Cancel transfer',
          icon: Icons.stop_rounded,
          foreground: LioraColors.rose500,
          borderColor: LioraColors.rose500.withValues(alpha: 0.4),
          onPressed: () => run((e) => e.cancelSession()),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Terminal result
// ---------------------------------------------------------------------------

class _ResultBody extends StatelessWidget {
  const _ResultBody({required this.snap, required this.engine, required this.run});

  final LioraSnapshot snap;
  final EngineController engine;
  final Future<void> Function(Future<String?> Function(EngineController)) run;

  @override
  Widget build(BuildContext context) {
    final result = snap.result;
    final completed = snap.phase == 'completed';
    final tone = completed
        ? LioraColors.ion400
        : snap.phase == 'failed'
            ? LioraColors.rose500
            : LioraColors.solar400;
    final icon = completed
        ? Icons.check_circle_outline_rounded
        : snap.phase == 'cancelled'
            ? Icons.remove_circle_outline_rounded
            : Icons.error_outline_rounded;
    final files = result?.files ?? const <ResultFile>[];
    final import = engine.importStatus;
    final showImport = completed && snap.localRole == 'receiver' && files.isNotEmpty;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const SizedBox(height: 12),
        Center(
          child: Container(
            width: 84,
            height: 84,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: tone.withValues(alpha: 0.12),
              border: Border.all(color: tone.withValues(alpha: 0.3)),
            ),
            child: Icon(icon, size: 44, color: tone),
          ),
        ),
        const SizedBox(height: 18),
        Text(
          result?.title ?? (completed ? 'Completed' : 'Finished'),
          textAlign: TextAlign.center,
          style: LioraText.h1,
        ),
        const SizedBox(height: 6),
        Text(
          result?.message ?? '',
          textAlign: TextAlign.center,
          style: LioraText.body.copyWith(height: 1.45),
        ),
        if (result != null && (result.filesDelivered > 0 || result.bytesDelivered > 0)) ...<Widget>[
          const SizedBox(height: 16),
          Center(
            child: Wrap(
              spacing: 8,
              runSpacing: 8,
              alignment: WrapAlignment.center,
              children: <Widget>[
                Pill(
                  label: '${formatCount(result.filesDelivered.toInt())} delivered',
                  icon: Icons.inventory_2_outlined,
                  color: LioraColors.sky400,
                  dense: true,
                ),
                Pill(
                  label: formatBytes(result.bytesDelivered),
                  icon: Icons.speed_rounded,
                  color: LioraColors.iris400,
                  dense: true,
                ),
              ],
            ),
          ),
        ],
        if (showImport) ...<Widget>[
          const SizedBox(height: 18),
          _ImportStatusCard(import: import),
        ],
        if (files.isNotEmpty) ...<Widget>[
          const SizedBox(height: 18),
          SectionHeader(
            title: showImport && import.phase == ImportPhase.done
                ? 'Saved to Downloads'
                : 'Files',
            subtitle: showImport ? null : 'Received in your Liora folder',
          ),
          const SizedBox(height: 10),
          LioraCard(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Column(
              children: <Widget>[
                for (final file in files.take(60))
                  FileTile(
                    name: file.name,
                    icon: iconForCategory(file.category, name: file.name),
                    meta: showImport && import.phase == ImportPhase.done
                        ? categoryLabel(file.category)
                        : '${formatBytes(file.size)} · ${categoryLabel(file.category)}',
                    danger: file.blocked,
                  ),
                if (files.length > 60)
                  Padding(
                    padding: const EdgeInsets.all(12),
                    child: Text('+ ${files.length - 60} more…', style: LioraText.caption),
                  ),
              ],
            ),
          ),
        ],
        const SizedBox(height: 24),
        BeamButton(
          label: 'Done',
          icon: Icons.check_rounded,
          onPressed: () async {
            await run((e) => e.dismissResult());
            if (context.mounted) Navigator.of(context).maybePop();
          },
        ),
      ],
    );
  }
}

class _ImportStatusCard extends StatelessWidget {
  const _ImportStatusCard({required this.import});

  final ImportStatus import;

  @override
  Widget build(BuildContext context) {
    switch (import.phase) {
      case ImportPhase.importing:
        return const InfoCard(
          icon: Icons.downloading_rounded,
          title: 'Saving to Downloads',
          message: 'Copying the received files into your public Downloads…',
          color: LioraColors.sky400,
        );
      case ImportPhase.done:
        return InfoCard(
          icon: Icons.download_done_rounded,
          title: 'Saved to Downloads',
          message: '${import.imported} file${import.imported == 1 ? '' : 's'} are now in your '
              'Downloads folder.${import.failed.isEmpty ? '' : ' ${import.failed.length} could not be copied.'}',
          color: LioraColors.ion400,
        );
      case ImportPhase.fallback:
        return InfoCard(
          icon: Icons.info_outline_rounded,
          title: 'Saved in the Liora folder',
          message: import.message ?? 'Files are in your private Liora folder.',
          color: LioraColors.solar400,
        );
      case ImportPhase.none:
        return const SizedBox.shrink();
    }
  }
}