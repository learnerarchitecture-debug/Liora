import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import 'pairing_actions.dart';
import 'session_screen.dart';
import 'widgets/code_entry_sheet.dart';

/// Receiver entry point: show your code/QR, or join the sender's offer.
class ReceiveScreen extends StatefulWidget {
  const ReceiveScreen({super.key});

  @override
  State<ReceiveScreen> createState() => _ReceiveScreenState();
}

class _ReceiveScreenState extends State<ReceiveScreen> {
  bool _working = false;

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
                      const InfoCard(
                        icon: Icons.lock_outline_rounded,
                        title: 'You are the consent gate',
                        message: 'Nothing is written until you review the file list and tap Accept. '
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