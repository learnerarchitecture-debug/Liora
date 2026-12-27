import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';

/// Security Center: session protection facts, device checks, in-memory
/// activity and the disconnect/reset danger zone (doc 03 §4.11).
class SecurityScreen extends StatefulWidget {
  const SecurityScreen({super.key});

  @override
  State<SecurityScreen> createState() => _SecurityScreenState();
}

class _SecurityScreenState extends State<SecurityScreen> {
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

  Future<void> _disconnectAll() async {
    final confirmed = await showLioraConfirm(
      context,
      title: 'Disconnect everything?',
      message: 'Closes the active transfer, revokes offers and tickets, and clears session keys.',
      cancelLabel: 'Cancel',
      confirmLabel: 'Disconnect all',
      destructive: true,
      icon: Icons.link_off_rounded,
    );
    if (!confirmed || !mounted) return;
    await _run((e) => e.disconnectAll());
    if (mounted) showLioraSnack(context, 'All connections disconnected.');
  }

  Future<void> _resetIdentity() async {
    final confirmed = await showLioraConfirm(
      context,
      title: 'Reset this device’s identity?',
      message: 'Generates a new identity and clears the trusted list. Every device must re-pair with you.',
      cancelLabel: 'Cancel',
      confirmLabel: 'Reset identity',
      destructive: true,
      icon: Icons.restart_alt_rounded,
    );
    if (!confirmed || !mounted) return;
    await _run((e) => e.resetIdentity());
    if (mounted) showLioraSnack(context, 'Identity reset. Trusted devices were cleared.');
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snap = engine.snapshot;
    final sec = snap.security;
    final activity = sec.activity;

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              const ScreenHeader(
                title: 'Security',
                subtitle: 'Protection, memory-only data & disconnect controls',
              ),
              Expanded(
                child: ListView(
                  padding: const EdgeInsets.fromLTRB(
                      LioraSpacing.screen, 8, LioraSpacing.screen, 36),
                  children: <Widget>[
                    // ---- Session protection --------------------------------
                    const SectionHeader(title: 'Session protection'),
                    const SizedBox(height: 10),
                    const LioraCard(
                      padding: EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                      child: Column(
                        children: <Widget>[
                          _FactRow(label: 'Transport', value: 'TLS 1.3 · hybrid post-quantum'),
                          _FactRow(label: 'Identity', value: 'Ed25519 + ML-DSA-65'),
                          _FactRow(label: 'Pairing', value: 'Single-use · 30 s expiry'),
                          _FactRow(label: 'Cloud dependency', value: 'None'),
                          _FactRow(label: 'Telemetry', value: 'None · no background checks'),
                        ],
                      ),
                    ),
                    const SizedBox(height: 22),

                    // ---- This device ---------------------------------------
                    const SectionHeader(title: 'This device'),
                    const SizedBox(height: 10),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          _KvRow(label: 'Identity fingerprint', value: sec.identityFingerprint, mono: true),
                          _KvRow(
                            label: 'Protocol',
                            value: 'liora/${sec.protocolVersion > 0 ? sec.protocolVersion : 1}',
                          ),
                          _KvRow(label: 'Transfer engine', value: 'Beam'),
                          _KvRow(label: 'Trusted devices', value: '${sec.trustedCount}'),
                          _KvRow(label: 'Trusted-only mode', value: sec.trustedOnly ? 'On' : 'Off'),
                          _KvRow(
                            label: 'Storage',
                            value: sec.storageLayout == 'single_folder' ? 'Single folder' : 'Category folders',
                          ),
                          _KvRow(
                            label: 'Save location',
                            value: sec.downloadRoot.isNotEmpty ? sec.downloadRoot : snap.downloadRoot,
                            mono: true,
                          ),
                          const SizedBox(height: 10),
                          Text(
                            'Session keys, tickets, resume tokens and the activity feed below live only in memory and are cleared when Liora closes.',
                            style: LioraText.caption.copyWith(height: 1.5),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 22),

                    // ---- Device checks -------------------------------------
                    const SectionHeader(title: 'Device checks'),
                    const SizedBox(height: 10),
                    const LioraCard(
                      padding: EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                      child: Column(
                        children: <Widget>[
                          _FactRow(label: 'Network', value: 'Local LAN only · no inbound from internet'),
                          _FactRow(
                            label: 'Firewall',
                            value: 'Allow Liora on private Wi-Fi when prompted',
                          ),
                          _FactRow(label: 'Screen capture shield', value: 'On while pairing material is visible'),
                          _FactRow(label: 'Clipboard', value: 'Codes are never copied automatically'),
                        ],
                      ),
                    ),
                    const SizedBox(height: 22),

                    // ---- Activity ------------------------------------------
                    const SectionHeader(
                      title: 'Activity — this session only',
                      subtitle: 'Newest first · never includes file names or codes',
                    ),
                    const SizedBox(height: 10),
                    if (activity.isEmpty)
                      LioraCard(
                        padding: const EdgeInsets.all(16),
                        child: Row(
                          children: <Widget>[
                            Icon(Icons.history_rounded, size: 20, color: LioraColors.textSecondary),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text('No security activity yet.',
                                  style: LioraText.body.copyWith(color: LioraColors.textSecondary)),
                            ),
                          ],
                        ),
                      )
                    else
                      LioraCard(
                        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
                        child: Column(
                          children: <Widget>[
                            for (final event in activity.take(20))
                              Padding(
                                padding: const EdgeInsets.symmetric(vertical: 9),
                                child: Row(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: <Widget>[
                                    SizedBox(
                                      width: 70,
                                      child: Text(
                                        event.kind.toUpperCase(),
                                        style: LioraText.mono.copyWith(
                                            fontSize: 10.5, color: LioraColors.sky400),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: <Widget>[
                                          Text(event.detail,
                                              style: LioraText.body.copyWith(fontSize: 13)),
                                          if (event.atMs > 0)
                                            Text(formatTimestamp(event.atMs), style: LioraText.caption),
                                        ],
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                          ],
                        ),
                      ),
                    const SizedBox(height: 8),
                    Text(
                      'Cleared when you close Liora. No file names or codes are recorded.',
                      style: LioraText.caption.copyWith(height: 1.4),
                    ),
                    const SizedBox(height: 22),

                    // ---- Danger zone ---------------------------------------
                    const SectionHeader(title: 'Danger zone'),
                    const SizedBox(height: 10),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text('Disconnect & revoke all', style: LioraText.label.copyWith(fontSize: 15)),
                          const SizedBox(height: 3),
                          Text(
                            'Closes the active transfer, revokes offers and tickets, and clears session keys.',
                            style: LioraText.caption.copyWith(height: 1.4),
                          ),
                          const SizedBox(height: 12),
                          SurfaceButton(
                            label: 'Disconnect all',
                            icon: Icons.link_off_rounded,
                            height: 48,
                            foreground: LioraColors.rose500,
                            borderColor: LioraColors.rose500.withValues(alpha: 0.4),
                            onPressed: _busy ? null : _disconnectAll,
                          ),
                          const SizedBox(height: 18),
                          const Divider(),
                          const SizedBox(height: 14),
                          Text('Reset this device’s identity', style: LioraText.label.copyWith(fontSize: 15)),
                          const SizedBox(height: 3),
                          Text(
                            'Generates a new identity and clears the trusted list. Every device must re-pair.',
                            style: LioraText.caption.copyWith(height: 1.4),
                          ),
                          const SizedBox(height: 12),
                          SurfaceButton(
                            label: 'Reset identity',
                            icon: Icons.restart_alt_rounded,
                            height: 48,
                            foreground: LioraColors.rose500,
                            borderColor: LioraColors.rose500.withValues(alpha: 0.4),
                            onPressed: _busy ? null : _resetIdentity,
                          ),
                        ],
                      ),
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

class _FactRow extends StatelessWidget {
  const _FactRow({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 9),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          const Padding(
            padding: EdgeInsets.only(top: 2),
            child: Icon(Icons.check_circle_outline_rounded, size: 17, color: LioraColors.ion400),
          ),
          const SizedBox(width: 9),
          Expanded(child: Text(label, style: LioraText.labelSmall.copyWith(fontSize: 13.5))),
          const SizedBox(width: 10),
          Flexible(
            child: Text(
              value,
              textAlign: TextAlign.end,
              style: LioraText.caption.copyWith(height: 1.35),
            ),
          ),
        ],
      ),
    );
  }
}

class _KvRow extends StatelessWidget {
  const _KvRow({required this.label, required this.value, this.mono = false});

  final String label;
  final String value;
  final bool mono;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Expanded(
            flex: 2,
            child: Text(label, style: LioraText.body.copyWith(color: LioraColors.textSecondary)),
          ),
          const SizedBox(width: 10),
          Expanded(
            flex: 3,
            child: SelectableText(
              value.isEmpty ? '—' : value,
              textAlign: TextAlign.end,
              style: (mono ? LioraText.mono : LioraText.labelSmall)
                  .copyWith(color: LioraColors.textPrimary, height: 1.4),
            ),
          ),
        ],
      ),
    );
  }
}
