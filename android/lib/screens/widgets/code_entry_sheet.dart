import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../engine/engine_scope.dart';
import '../../platform/secure_screen.dart';
import '../../theme/liora_theme.dart';
import '../../theme/liora_tokens.g.dart';
import '../../utils/format.dart';
import '../../widgets/buttons.dart';

const String kCodeFailureCopy =
    'That code didn’t work or is no longer valid. Check the 8 characters or ask the other device for a new code.';

/// Opens the code-entry bottom sheet.
///
/// [hostRole] is the role of the device that created the offer: when you are
/// the sender joining a receiver's code it is `receiver`; when you are the
/// receiver joining a sender's code it is `sender`.
Future<void> showCodeEntrySheet(BuildContext context, {required String hostRole}) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (sheetContext) {
      return Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(sheetContext).bottom),
        child: _CodeEntrySheet(hostRole: hostRole),
      );
    },
  );
}

class _CodeEntrySheet extends StatefulWidget {
  const _CodeEntrySheet({required this.hostRole});

  final String hostRole;

  @override
  State<_CodeEntrySheet> createState() => _CodeEntrySheetState();
}

class _CodeEntrySheetState extends State<_CodeEntrySheet> {
  final TextEditingController _code = TextEditingController();
  final FocusNode _focus = FocusNode();
  bool _busy = false;
  String? _error;
  String? _detail;

  bool get _ready => rawCode(_code.text).length == 8;

  @override
  void initState() {
    super.initState();
    // Hide the one-time code from screenshots/recording while being typed.
    setSecureScreen(true);
  }

  @override
  void dispose() {
    setSecureScreen(false);
    _code.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_busy || !_ready) return;
    final raw = rawCode(_code.text);
    final formatted = '${raw.substring(0, 4)}-${raw.substring(4)}';
    final engine = EngineScope.of(context);
    setState(() {
      _busy = true;
      _error = null;
      _detail = null;
    });
    final error = await engine.joinCode(formatted, hostRole: widget.hostRole);
    if (!mounted) return;
    if (error == null) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _busy = false;
      _error = kCodeFailureCopy;
      _detail = error;
      _code.clear();
    });
    _focus.requestFocus();
  }

  String get _target {
    if (widget.hostRole == 'receiver') return 'Enter the code shown on the receiving device.';
    return 'Enter the code shown on the sending device.';
  }

  @override
  Widget build(BuildContext context) {
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(22, 4, 22, 22),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Container(
                width: 42,
                height: 42,
                decoration: BoxDecoration(
                  color: LioraColors.iris500.withValues(alpha: 0.16),
                  borderRadius: BorderRadius.circular(14),
                ),
                child: const Icon(Icons.dialpad_rounded, color: LioraColors.iris400, size: 22),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text('Enter code', style: LioraText.h2.copyWith(fontSize: 22)),
                    Text(_target, style: LioraText.caption),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 18),
          TextField(
            controller: _code,
            focusNode: _focus,
            autofocus: true,
            enabled: !_busy,
            textAlign: TextAlign.center,
            textInputAction: TextInputAction.done,
            keyboardType: TextInputType.visiblePassword,
            autocorrect: false,
            enableSuggestions: false,
            textCapitalization: TextCapitalization.characters,
            style: LioraText.code.copyWith(fontSize: 30, height: 1.25, letterSpacing: 4),
            inputFormatters: <TextInputFormatter>[
              LengthLimitingTextInputFormatter(9),
              TextInputFormatter.withFunction((oldValue, newValue) {
                final formatted = normalizeCodeInput(newValue.text);
                return TextEditingValue(
                  text: formatted,
                  selection: TextSelection.collapsed(offset: formatted.length),
                );
              }),
            ],
            decoration: InputDecoration(
              hintText: 'XXXX-XXXX',
              hintStyle: LioraText.code.copyWith(
                fontSize: 30,
                height: 1.25,
                letterSpacing: 4,
                color: LioraColors.slate500.withValues(alpha: 0.55),
              ),
              contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 18),
              errorText: _error == null ? null : '',
              errorStyle: const TextStyle(height: 0, fontSize: 0),
            ),
            onChanged: (_) => setState(() {
              if (_error != null) {
                _error = null;
                _detail = null;
              }
            }),
            onSubmitted: (_) => _submit(),
          ),
          const SizedBox(height: 8),
          Text(
            'Type the 8-character code, letters and numbers only. Dashes are added for you. Codes work once and expire after 30 seconds.',
            style: LioraText.caption,
          ),
          if (_error != null) ...<Widget>[
            const SizedBox(height: 12),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: LioraColors.rose500.withValues(alpha: 0.10),
                borderRadius: BorderRadius.circular(14),
                border: Border.all(color: LioraColors.rose500.withValues(alpha: 0.35)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      const Padding(
                        padding: EdgeInsets.only(top: 1),
                        child: Icon(Icons.error_outline_rounded, size: 17, color: LioraColors.rose500),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          _error!,
                          style: LioraText.caption.copyWith(color: LioraColors.textPrimary, height: 1.4),
                        ),
                      ),
                    ],
                  ),
                  if (_detail != null && _detail!.trim().isNotEmpty && _detail != _error) ...<Widget>[
                    const SizedBox(height: 6),
                    Text(
                      'Details: ${_detail!.trim()}',
                      style: LioraText.mono.copyWith(fontSize: 11, color: LioraColors.textSecondary, height: 1.4),
                    ),
                  ],
                ],
              ),
            ),
          ],
          const SizedBox(height: 18),
          BeamButton(
            label: 'Connect',
            icon: Icons.link_rounded,
            busy: _busy,
            onPressed: _ready ? _submit : null,
          ),
        ],
      ),
    );
  }
}
