import 'package:flutter/material.dart';

import '../engine/engine_scope.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import 'pairing_actions.dart';
import 'session_screen.dart';
import 'trusted_screen.dart';
import 'widgets/code_entry_sheet.dart';

/// Receiver entry point: show your code/QR, or join the sender's offer.
class ReceiveScreen extends StatefulWidget {
  const ReceiveScreen({super.key});

  @override
  State<ReceiveScreen> createState() => _ReceiveScreenState();
}

class _ReceiveScreenState extends State<ReceiveScreen> {
  bool _working = false;
  bool _trustedWorking = false;

  Future<void> _toggleTrusted(bool arm) async {
    if (_trustedWorking) return;
    setState(() => _trustedWorking = true);
    final engine = EngineScope.of(context);
    final error = arm ? await engine.armTrustedReceive() : await engine.stopTrustedReceive();
    if (!mounted) return;
    setState(() => _trustedWorking = false);
    if (error != null) {
      showLioraSnack(context, error, error: true);
    } else {
      showLioraSnack(context, arm ? 'Trusted receive is armed for 5 minutes.' : 'Trusted receive stopped.');
    }
  }

  Future<void> _showOffer() async {
    if (_working) return;
    setState(() => _working = true);
    final engine = EngineScope.of(context);
    final error = await engine.startOffer('receiver');
    if (!mounted) return;
    setState(() => _working = false);
    if (error != null) {
      showLioraSnack(context, error, error: true);
      return;
    }
    Navigator.of(context).push<void>(SessionRoute());
  }

  Future<void> _joinSender({required bool scan}) async {
    if (_working) return;
    setState(() => _working = true);
    final engine = EngineScope.of(context);
    if (scan) {
      await scanAndJoin(context, hostRole: 'sender');
    } else {
      await showCodeEntrySheet(context, hostRole: 'sender');
    }
    if (!mounted) return;
    setState(() => _working = false);
    final snap = engine.snapshot;
    if (!snap.isIdle && !snap.isOffer) {
      Navigator.of(context).push<void>(SessionRoute());
    }
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snap = engine.snapshot;
    final armed = snap.trustedReceive.armed;
    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              const ScreenHeader(
                title: 'Receive files',
                subtitle: 'Show your code, or scan the sender',
              ),
              Expanded(
                child: SingleChildScrollView(
                  physics: const BouncingScrollPhysics(),
                  padding: const EdgeInsets.fromLTRB(
                      LioraSpacing.screen, 8, LioraSpacing.screen, 32),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      const SizedBox(height: 8),
                      BeamButton(
                        label: 'Show my QR & code',
                        icon: Icons.qr_code_2_rounded,
                        busy: _working,
                        onPressed: _showOffer,
                      ),
                      const SizedBox(height: 12),
                      SurfaceButton(
                        label: 'Scan sender’s QR',
                        icon: Icons.qr_code_scanner_rounded,
                        onPressed: _working ? null : () => _joinSender(scan: true),
                      ),
                      const SizedBox(height: 6),
                      Center(
                        child: TextButton(
                          onPressed: _working ? null : () => _joinSender(scan: false),
                          child: const Text('Enter the sender’s code instead'),
                        ),
                      ),
                      const SizedBox(height: 24),
                      LioraCard(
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
                                  size: 40,
                                ),
                                const SizedBox(width: 12),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text('Ready for trusted senders',
                                          style: LioraText.label.copyWith(fontSize: 15)),
                                      const SizedBox(height: 3),
                                      Text(
                                        snap.trustedReceive.persistent
                                            ? 'Always on — listening on port ${snap.trustedReceive.port} for devices you '
                                                'already trust. You still approve every transfer.'
                                            : armed
                                                ? 'Armed for ${(snap.trustedReceive.expiresInMs / 1000).ceil()}s on port '
                                                    '${snap.trustedReceive.port}. Turns off if Liora leaves the foreground.'
                                                : 'Open a 5-minute window for devices you already trust — no code needed.',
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
                            if (armed)
                              SurfaceButton(
                                label: 'Stop trusted receive',
                                icon: Icons.stop_circle_outlined,
                                height: 48,
                                busy: _trustedWorking,
                                onPressed: () => _toggleTrusted(false),
                              )
                            else
                              SurfaceButton(
                                label: 'Arm trusted receive',
                                icon: Icons.sensors_rounded,
                                height: 48,
                                busy: _trustedWorking,
                                onPressed: snap.hasTrustedDevices && snap.trustWarning == null
                                    ? () => _toggleTrusted(true)
                                    : null,
                              ),
                            const SizedBox(height: 6),
                            Align(
                              alignment: Alignment.centerRight,
                              child: TextButton(
                                onPressed: () => Navigator.of(context).push<void>(
                                  MaterialPageRoute<void>(builder: (_) => const TrustedScreen()),
                                ),
                                child: const Text('Manage trusted'),
                              ),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 16),
                      InfoCard(
                        icon: Icons.lock_outline_rounded,
                        title: 'You are the consent gate',
                        message: snap.isSingleFolder
                            ? 'Nothing is written until you review the file list and tap Accept. '
                                'Single-folder layout is on; files are never opened automatically.'
                            : 'Nothing is written until you review the file list and tap Accept. '
                                'Received files are sorted into category folders and never opened automatically.',
                        color: LioraColors.ion400,
                      ),
                      const SizedBox(height: 16),
                      const TrustStrip(),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}