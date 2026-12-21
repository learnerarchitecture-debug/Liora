import 'package:flutter/material.dart';

import '../engine/engine_scope.dart';
import '../widgets/feedback.dart';
import 'scanner_screen.dart';
import 'widgets/code_entry_sheet.dart';

/// Opens the QR scanner and joins the scanned offer.
///
/// [hostRole] is the role of the device that created the offer and is used if
/// the user chooses "Enter code instead" inside the scanner:
///   * Sender scanning a receiver's QR  → `receiver`
///   * Receiver scanning a sender's QR  → `sender`
Future<void> scanAndJoin(BuildContext context, {required String hostRole}) async {
  final engine = EngineScope.of(context);
  final outcome = await Navigator.of(context).push<ScanOutcome>(
    MaterialPageRoute<ScanOutcome>(
      builder: (_) => const ScannerScreen(),
      fullscreenDialog: true,
    ),
  );
  if (!context.mounted || outcome == null) return;
  if (outcome.enterCodeInstead || outcome.uri == null) {
    await showCodeEntrySheet(context, hostRole: hostRole);
    return;
  }
  final error = await engine.joinQr(outcome.uri!);
  if (error != null && context.mounted) {
    showLioraSnack(context, error, error: true);
  }
}
