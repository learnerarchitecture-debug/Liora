import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../engine/models.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import 'send_screen.dart';

/// Trusted: locally trusted devices, trusted-only mode, trusted receive and
/// nearby armed trusted peers (doc 03 §2.1, doc 06 §6.4).
class TrustedScreen extends StatefulWidget {
  const TrustedScreen({super.key});

  @override
  State<TrustedScreen> createState() => _TrustedScreenState();
}

class _TrustedScreenState extends State<TrustedScreen> {
  bool _busy = false;

  Future<void> _run(Future<String?> Function(EngineController) action) async {
    if (_busy) return;
    setState(() => _busy = true);
    final engine = EngineScope.of(context);
    final error = await action(engine);
    if (!mounted) return;
    setState(() => _busy = false);
    if (error != null) showLioraSnack(context, error, error: true);
  }

  Future<void> _forget(TrustedDevice device) async {
    final confirmed = await showLioraConfirm(
      context,
      title: 'Forget ${sanitizeDisplayName(device.alias)}?',
      message: 'It will need a new QR code or 8-character code to connect again. '
          'Any active session with this device ends.',
      cancelLabel: 'Cancel',
      confirmLabel: 'Forget',
      destructive: true,
      icon: Icons.person_remove_outlined,
    );
    if (!confirmed || !mounted) return;
    await _run((e) => e.forgetPeer(device.id));
  }

  Future<void> _joinTrusted(EngineController engine, PeerInfo peer) async {
    if (engine.pickedFiles.isEmpty) {
      showLioraSnack(context, 'Choose files first in Send, then come back to reconnect.', error: true);
      return;
    }
    final host = peer.addresses.isNotEmpty ? peer.addresses.first : '';
    if (host.isEmpty || peer.port <= 0) {
      showLioraSnack(context, 'No reachable address for this device.', error: true);
      return;
    }
    final error = await engine.joinTrusted(targets: <Map<String, dynamic>>[
      <String, dynamic>{'host': host, 'port': peer.port},
    ]);
    if (!mounted) return;
    if (error != null) {
      showLioraSnack(context, error, error: true);
    } else {
      showLioraSnack(context, 'Connecting to trusted device.');
    }
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snap = engine.snapshot;
    final armed = snap.trustedReceive.armed;
    final armedPeers = snap.peers.where((p) => p.canTrustedReceive).toList(growable: false);
    final warning = snap.trustWarning ?? snap.security.trustWarning;

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              const ScreenHeader(
                title: 'Trusted',
                subtitle: 'Paired devices can reconnect without a new code',
              ),
              Expanded(
                child: ListView(
                  padding: const EdgeInsets.fromLTRB(
                      LioraSpacing.screen, 8, LioraSpacing.screen, 36),
                  children: <Widget>[
                    if (warning != null) ...<Widget>[
                      InfoCard(
                        icon: Icons.warning_amber_rounded,
                        title: 'Trusted list reset',
                        message: warning,
                        color: LioraColors.solar400,
                      ),
                      const SizedBox(height: 14),
                    ],
                    if (snap.canTrustPeer) ...<Widget>[
                      LioraCard(
                        padding: const EdgeInsets.all(16),
                        borderColor: LioraColors.ion400.withValues(alpha: 0.35),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Row(
                              children: <Widget>[
                                const FileGlyph(
                                    icon: Icons.add_moderator_outlined, color: LioraColors.ion400, size: 42),
                                const SizedBox(width: 12),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text('Trust the device you just paired?',
                                          style: LioraText.label.copyWith(fontSize: 15)),
                                      const SizedBox(height: 3),
                                      Text(
                                        'It can reconnect later without a QR code or 8-character code. You can revoke it any time.',
                                        style: LioraText.caption.copyWith(height: 1.4),
                                      ),
                                    ],
                                  ),
                                ),
                              ],
                            ),
                            const SizedBox(height: 12),
                            BeamButton(
                              label: 'Trust this device',
                              icon: Icons.verified_user_outlined,
                              height: 50,
                              busy: _busy,
                              onPressed: () => _run((e) => e.trustPeer()),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 14),
                    ],

                    // ---- Trusted-only mode -----------------------------------
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Row(
                        children: <Widget>[
                          const FileGlyph(icon: Icons.shield_outlined, color: LioraColors.iris400, size: 42),
                          const SizedBox(width: 12),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text('Trusted-only mode', style: LioraText.label.copyWith(fontSize: 15)),
                                const SizedBox(height: 3),
                                Text(
                                  'Block new QR/code pairing. Only devices on your trusted list can connect.',
                                  style: LioraText.caption.copyWith(height: 1.4),
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 8),
                          Switch.adaptive(
                            value: snap.trustedOnly,
                            onChanged: _busy
                                ? null
                                : (value) => _run((e) => e.setTrustedOnly(value)),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 14),

                    // ---- Trusted receive --------------------------------------
                    Builder(builder: (context) {
                      final always = snap.trustedReceiveAlways;
                      final persistent = snap.trustedReceive.persistent;
                      final disabled = !snap.hasTrustedDevices || warning != null;
                      return LioraCard(
                        padding: const EdgeInsets.all(16),
                        borderColor: armed ? LioraColors.ion400.withValues(alpha: 0.4) : null,
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                FileGlyph(
                                  icon: Icons.sensors_rounded,
                                  color: armed ? LioraColors.ion400 : LioraColors.textSecondary,
                                  size: 42,
                                ),
                                const SizedBox(width: 12),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text('Trusted receive', style: LioraText.label.copyWith(fontSize: 15)),
                                      const SizedBox(height: 3),
                                      Text(
                                        persistent
                                            ? 'Always on — listening on port ${snap.trustedReceive.port}. You still approve every transfer.'
                                            : armed
                                                ? 'Armed — listening on port ${snap.trustedReceive.port} for '
                                                    '${(snap.trustedReceive.expiresInMs / 1000).ceil()}s. Only trusted devices can connect.'
                                                : 'Let trusted devices reconnect to you without a code. You still approve every transfer.',
                                        style: LioraText.caption.copyWith(
                                          height: 1.4,
                                          color: armed ? LioraColors.ion400 : LioraColors.textSecondary,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ],
                            ),
                            const SizedBox(height: 12),
                            // Always-receive switch (the smooth, persistent mode).
                            Row(
                              children: <Widget>[
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text('Always receive',
                                          style: LioraText.body.copyWith(fontSize: 14)),
                                      const SizedBox(height: 2),
                                      Text(
                                        'Stay ready without re-arming. Pauses when Liora leaves the '
                                        'foreground; you still approve each transfer.',
                                        style: LioraText.caption.copyWith(height: 1.35),
                                      ),
                                    ],
                                  ),
                                ),
                                Switch(
                                  value: always,
                                  onChanged: disabled || _busy
                                      ? null
                                      : (v) => _run((e) => e.setTrustedReceiveAlways(v)),
                                ),
                              ],
                            ),
                            if (disabled) ...<Widget>[
                              const SizedBox(height: 6),
                              Text(
                                warning != null ? 'Re-pair a device first.' : 'Trust a device first.',
                                style: LioraText.caption,
                              ),
                            ],
                            const SizedBox(height: 12),
                            if (armed && !always)
                              SurfaceButton(
                                label: 'Stop trusted receive',
                                icon: Icons.stop_circle_outlined,
                                height: 50,
                                busy: _busy,
                                onPressed: () => _run((e) => e.stopTrustedReceive()),
                              )
                            else if (!armed && !always)
                              BeamButton(
                                label: 'Arm for 5 minutes',
                                icon: Icons.sensors_rounded,
                                height: 50,
                                busy: _busy,
                                onPressed: disabled ? null : () => _run((e) => e.armTrustedReceive()),
                              ),
                          ],
                        ),
                      );
                    }),

                    // ---- Nearby armed trusted peers ---------------------------
                    if (armedPeers.isNotEmpty) ...<Widget>[
                      const SizedBox(height: 24),
                      const SectionHeader(
                        title: 'Nearby, ready to receive',
                        subtitle: 'Armed for trusted reconnect on this network',
                      ),
                      const SizedBox(height: 10),
                      if (engine.pickedFiles.isEmpty) ...<Widget>[
                        LioraCard(
                          padding: const EdgeInsets.fromLTRB(14, 10, 8, 10),
                          child: Row(
                            children: <Widget>[
                              Expanded(
                                child: Text(
                                  'Select files in Send first, then come back to reconnect.',
                                  style: LioraText.caption.copyWith(height: 1.4),
                                ),
                              ),
                              TextButton(
                                onPressed: () => Navigator.of(context).push<void>(
                                  MaterialPageRoute<void>(builder: (_) => const SendScreen()),
                                ),
                                child: const Text('Choose files'),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 10),
                      ],
                      for (final peer in armedPeers)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 10),
                          child: LioraCard(
                            padding: const EdgeInsets.all(14),
                            child: Row(
                              children: <Widget>[
                                const FileGlyph(
                                    icon: Icons.sensors_rounded, color: LioraColors.ion400, size: 42),
                                const SizedBox(width: 12),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text(
                                        sanitizeDisplayName(peer.name).isEmpty
                                            ? 'Liora device'
                                            : sanitizeDisplayName(peer.name),
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: LioraText.label.copyWith(fontSize: 15),
                                      ),
                                      const SizedBox(height: 2),
                                      Text(
                                        'Armed for trusted receive · ${peer.addresses.join(', ')}',
                                        maxLines: 2,
                                        overflow: TextOverflow.ellipsis,
                                        style: LioraText.caption.copyWith(height: 1.35),
                                      ),
                                    ],
                                  ),
                                ),
                                const SizedBox(width: 8),
                                SurfaceButton(
                                  label: 'Send',
                                  icon: Icons.arrow_upward_rounded,
                                  expand: false,
                                  height: 44,
                                  busy: _busy,
                                  onPressed: () => _joinTrusted(engine, peer),
                                ),
                              ],
                            ),
                          ),
                        ),
                    ],

                    // ---- Trusted device list ----------------------------------
                    const SizedBox(height: 24),
                    const SectionHeader(title: 'Trusted devices'),
                    const SizedBox(height: 10),
                    if (snap.trustedDevices.isEmpty)
                      const LioraCard(
                        padding: EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                        child: EmptyState(
                          compact: true,
                          icon: Icons.verified_user_outlined,
                          title: 'No trusted devices yet',
                          message: 'Pair once with a QR code or 8-character code, then choose “Trust this device.”',
                        ),
                      )
                    else
                      for (final device in snap.trustedDevices)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 10),
                          child: LioraCard(
                            padding: const EdgeInsets.all(15),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Row(
                                  children: <Widget>[
                                    const FileGlyph(
                                        icon: Icons.verified_user_outlined,
                                        color: LioraColors.ion400,
                                        size: 40),
                                    const SizedBox(width: 12),
                                    Expanded(
                                      child: Text(
                                        sanitizeDisplayName(device.alias).isEmpty
                                            ? 'Liora device'
                                            : sanitizeDisplayName(device.alias),
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: LioraText.label.copyWith(fontSize: 15),
                                      ),
                                    ),
                                    TextButton(
                                      onPressed: _busy ? null : () => _forget(device),
                                      style: TextButton.styleFrom(foregroundColor: LioraColors.rose500),
                                      child: const Text('Forget'),
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 8),
                                SelectableText(
                                  'Fingerprint  ${device.fingerprint}',
                                  style: LioraText.mono.copyWith(fontSize: 11.5, height: 1.5),
                                ),
                                const SizedBox(height: 2),
                                Text('Phrase  ${device.phrase}',
                                    style: LioraText.mono.copyWith(fontSize: 11.5)),
                                const SizedBox(height: 6),
                                Text(
                                  'Trusted ${formatTimestamp(device.pairedAtMs)} · last used ${formatTimestamp(device.lastSeenMs)}',
                                  style: LioraText.caption.copyWith(height: 1.4),
                                ),
                                const SizedBox(height: 10),
                                Row(
                                  children: <Widget>[
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: <Widget>[
                                          Text('Auto-accept files',
                                              style: LioraText.body.copyWith(fontSize: 13.5)),
                                          const SizedBox(height: 2),
                                          Text(
                                            device.autoAccept
                                                ? 'On — files from this device arrive without an Approve tap. The dangerous-file gate still runs.'
                                                : 'Off — you review and approve each transfer from this device.',
                                            style: LioraText.caption.copyWith(height: 1.35),
                                          ),
                                        ],
                                      ),
                                    ),
                                    Switch.adaptive(
                                      value: device.autoAccept,
                                      onChanged: _busy
                                          ? null
                                          : (v) => _run(
                                              (e) => e.setDeviceAutoAccept(device.id, v)),
                                    ),
                                  ],
                                ),
                              ],
                            ),
                          ),
                        ),
                    const SizedBox(height: 8),
                    Text(
                      'Trust entries store only public keys, an alias and the verification phrase — never session keys or files. '
                      'Forgetting a device ends any active session with it.',
                      style: LioraText.caption.copyWith(height: 1.5),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
