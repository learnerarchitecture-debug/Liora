import 'package:flutter/material.dart';

import '../theme/liora_tokens.g.dart';

/// Shows a branded floating snackbar. Set [error] for failures.
void showLioraSnack(BuildContext context, String message, {bool error = false}) {
  final messenger = ScaffoldMessenger.maybeOf(context);
  if (messenger == null) return;
  messenger.hideCurrentSnackBar();
  messenger.showSnackBar(
    SnackBar(
      duration: Duration(seconds: error ? 5 : 3),
      content: Row(
        children: <Widget>[
          Icon(
            error ? Icons.error_outline_rounded : Icons.check_circle_outline_rounded,
            color: error ? LioraColors.rose500 : LioraColors.ion400,
            size: 20,
          ),
          const SizedBox(width: 10),
          Expanded(child: Text(message)),
        ],
      ),
    ),
  );
}

/// Confirmation dialog with a safe default (Cancel) and optional destructive confirm.
Future<bool> showLioraConfirm(
  BuildContext context, {
  required String title,
  required String message,
  String cancelLabel = 'Keep going',
  String confirmLabel = 'Confirm',
  bool destructive = false,
  IconData? icon,
}) async {
  final result = await showDialog<bool>(
    context: context,
    builder: (dialogContext) {
      return AlertDialog(
        icon: icon == null
            ? null
            : Icon(icon, color: destructive ? LioraColors.rose500 : LioraColors.iris400, size: 28),
        title: Text(title, textAlign: icon == null ? TextAlign.start : TextAlign.center),
        content: Text(message, style: Theme.of(dialogContext).textTheme.bodyMedium, textAlign: icon == null ? TextAlign.start : TextAlign.center),
        actionsAlignment: MainAxisAlignment.end,
        actions: <Widget>[
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: Text(cancelLabel, style: TextStyle(color: LioraColors.textSecondary)),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: destructive ? LioraColors.rose500 : LioraColors.iris500,
              foregroundColor: destructive ? LioraColors.white : LioraColors.primaryForeground,
              minimumSize: const Size(48, 44),
              padding: const EdgeInsets.symmetric(horizontal: 18),
            ),
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: Text(confirmLabel),
          ),
        ],
      );
    },
  );
  return result ?? false;
}
