import 'dart:async';

import 'package:flutter/services.dart';

import '../engine/models.dart';

const MethodChannel _platformChannel = MethodChannel('app.liora/platform');

/// Keeps a foreground-service notification alive while a pairing/transfer
/// session is in progress so screen-off backgrounding does not kill an
/// in-flight transfer. Only coarse progress text is shown; nothing leaves the
/// device. Sends a channel update only when the visible state changes.
class TransferNotifications {
  const TransferNotifications._();

  static bool _active = false;
  static String _signature = '';

  static bool _isActivePhase(String phase) {
    return phase == 'connecting' ||
        phase == 'selecting' ||
        phase == 'awaiting_manifest' ||
        phase == 'manifest_review' ||
        phase == 'waiting_accept' ||
        phase == 'preparing' ||
        phase == 'transferring' ||
        phase == 'paused';
  }

  static void sync(LioraSnapshot snapshot) {
    final phase = snapshot.phase;
    if (!_isActivePhase(phase)) {
      if (_active) {
        _active = false;
        _signature = '';
        unawaited(_invoke(<String, dynamic>{'active': false}));
      }
      return;
    }

    final progress = snapshot.progress;
    final percent = progress == null ? -1 : progress.percentInt;
    final file = progress?.currentFile ?? '';
    final paused = phase == 'paused';
    final title = paused ? 'Liora transfer paused' : 'Liora transfer in progress';
    final String text;
    if (phase == 'transferring') {
      text = file.isEmpty
          ? 'Transferring securely on your local network'
          : 'Receiving $file ($percent%)';
    } else if (paused) {
      text = 'Open Liora to resume the transfer';
    } else if (phase == 'manifest_review') {
      text = 'Review the incoming file list in Liora';
    } else if (phase == 'waiting_accept') {
      text = 'Waiting for the other device to accept';
    } else {
      text = 'Pairing securely on your local network';
    }

    final signature = '$phase|$percent|$file';
    if (_signature == signature) return;
    final wasActive = _active;
    _active = true;
    _signature = signature;
    unawaited(
      _invoke(<String, dynamic>{
        'active': true,
        'title': title,
        'text': text,
        'progress': phase == 'transferring' ? percent : -1,
        // Ask for notification permission only once per session start.
        'requestPermission': !wasActive,
      }),
    );
  }

  static Future<void> _invoke(Map<String, dynamic> args) async {
    try {
      await _platformChannel.invokeMethod<bool>(
        'updateTransferNotification',
        args,
      );
    } catch (_) {
      // Foreground-service notifications are best-effort; transfers still run.
    }
  }
}
