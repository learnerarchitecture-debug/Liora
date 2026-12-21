import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../widgets/ambient_background.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import '../widgets/liora_logo.dart';

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  final TextEditingController _aliasController = TextEditingController();
  final FocusNode _aliasFocus = FocusNode();
  bool _seeded = false;
  bool _saving = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_seeded) {
      _seeded = true;
      _aliasController.text = EngineScope.of(context).localAlias;
    }
  }

  @override
  void dispose() {
    _aliasController.dispose();
    _aliasFocus.dispose();
    super.dispose();
  }

  Future<void> _saveAlias() async {
    if (_saving) return;
    final engine = EngineScope.of(context);
    final value = _aliasController.text.trim();
    if (value.isEmpty) {
      showLioraSnack(context, 'Alias cannot be empty.', error: true);
      return;
    }
    setState(() => _saving = true);
    final error = await engine.setAlias(value);
    if (!mounted) return;
    setState(() => _saving = false);
    if (error != null) {
      showLioraSnack(context, error, error: true);
      return;
    }
    _aliasController.text = value;
    _aliasFocus.unfocus();
    showLioraSnack(
      context,
      engine.status == EngineStatus.ready ? 'Alias updated to "$value".' : 'Alias saved — it will apply when the engine starts.',
    );
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snapshot = engine.snapshot;
    final downloadRoot = snapshot.downloadRoot.isNotEmpty ? snapshot.downloadRoot : engine.expectedDownloadRoot;
    final engineLabel = switch (engine.status) {
      EngineStatus.ready => engine.demoMode ? 'Preview mode (sample data)' : 'Running · native engine',
      EngineStatus.loading => 'Starting…',
      EngineStatus.unavailable => 'Unavailable',
    };
    final engineColor = switch (engine.status) {
      EngineStatus.ready => engine.demoMode ? LioraColors.sky400 : LioraColors.ion400,
      EngineStatus.loading => LioraColors.iris400,
      EngineStatus.unavailable => LioraColors.warning,
    };

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              const ScreenHeader(title: 'Settings', subtitle: 'Device, storage & about'),
              Expanded(
                child: ListView(
                  padding: const EdgeInsets.fromLTRB(LioraSpacing.screen, 8, LioraSpacing.screen, 36),
                  children: <Widget>[
                    // ---- Alias -------------------------------------------------
                    const SectionHeader(title: 'Device alias', subtitle: 'Shown to the other device while pairing'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          TextField(
                            controller: _aliasController,
                            focusNode: _aliasFocus,
                            maxLength: 32,
                            textInputAction: TextInputAction.done,
                            textCapitalization: TextCapitalization.words,
                            autofillHints: const <String>[],
                            enableSuggestions: false,
                            inputFormatters: <TextInputFormatter>[LengthLimitingTextInputFormatter(32)],
                            style: LioraText.bodyL,
                            decoration: InputDecoration(
                              labelText: 'Alias',
                              counterText: '',
                              prefixIcon: const Icon(Icons.person_outline_rounded, size: 21),
                              suffixIcon: Padding(
                                padding: const EdgeInsets.only(right: 6),
                                child: TextButton(
                                  onPressed: _saving ? null : _saveAlias,
                                  child: _saving
                                      ? const SizedBox(
                                          width: 16,
                                          height: 16,
                                          child: CircularProgressIndicator(strokeWidth: 2),
                                        )
                                      : const Text('Save'),
                                ),
                              ),
                            ),
                            onSubmitted: (_) => _saveAlias(),
                          ),
                          const SizedBox(height: 10),
                          Text(
                            '1–32 characters. Nearby devices see this name only while Liora is open.',
                            style: LioraText.caption,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),

                    // ---- Status ------------------------------------------------
                    const SectionHeader(title: 'Status'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
                      child: Column(
                        children: <Widget>[
                          _InfoRow(
                            icon: Icons.memory_rounded,
                            label: 'Engine',
                            value: engineLabel,
                            valueColor: engineColor,
                          ),
                          const Divider(),
                          _InfoRow(
                            icon: Icons.wifi_tethering_rounded,
                            label: 'Discovery',
                            value: snapshot.discoverable ? 'Visible on this network' : 'Not advertising yet',
                            valueColor: snapshot.discoverable ? LioraColors.ion400 : LioraColors.textSecondary,
                          ),
                          const Divider(),
                          const _InfoRow(
                            icon: Icons.lock_outline_rounded,
                            label: 'Pairing',
                            value: 'Single-use code · expires in 30 s',
                          ),
                        ],
                      ),
                    ),
                    if (engine.demoMode) ...<Widget>[
                      const SizedBox(height: 12),
                      LioraCard(
                        padding: const EdgeInsets.fromLTRB(16, 10, 10, 10),
                        child: Row(
                          children: <Widget>[
                            const Icon(Icons.science_outlined, color: LioraColors.sky400, size: 20),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                'Preview mode uses sample data. No files leave this device.',
                                style: LioraText.caption.copyWith(color: LioraColors.textPrimary),
                              ),
                            ),
                            TextButton(
                              onPressed: engine.exitDemoMode,
                              child: const Text('Exit preview'),
                            ),
                          ],
                        ),
                      ),
                    ],
                    const SizedBox(height: 24),

                    // ---- Storage -----------------------------------------------
                    const SectionHeader(title: 'Storage & data location'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              const FileGlyph(icon: Icons.folder_outlined, color: LioraColors.ion400, size: 40),
                              const SizedBox(width: 12),
                              Expanded(
                                child: Text(
                                  'Received files are staged privately in Liora\'s app storage, then imported into public Downloads under Liora/<category>/ folders when a transfer completes.',
                                  style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.86)),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 14),
                          Text('APP STAGING FOLDER', style: LioraText.caption.copyWith(letterSpacing: 1.1, color: LioraColors.slate500)),
                          const SizedBox(height: 6),
                          Container(
                            width: double.infinity,
                            padding: const EdgeInsets.all(12),
                            decoration: BoxDecoration(
                              color: LioraColors.ink950.withValues(alpha: 0.6),
                              borderRadius: BorderRadius.circular(12),
                              border: Border.all(color: LioraColors.hairline),
                            ),
                            child: SelectableText(
                              downloadRoot.isEmpty ? 'Available when the engine starts' : downloadRoot,
                              style: LioraText.mono.copyWith(color: LioraColors.textSecondary, height: 1.45),
                            ),
                          ),
                          const SizedBox(height: 12),
                          Text('PUBLIC DESTINATION', style: LioraText.caption.copyWith(letterSpacing: 1.1, color: LioraColors.slate500)),
                          const SizedBox(height: 6),
                          Text(
                            'Download/Liora/<category>/…  (e.g. Download/Liora/Documents)',
                            style: LioraText.monoStrong.copyWith(fontSize: 13, color: LioraColors.textPrimary),
                          ),
                          const SizedBox(height: 8),
                          Text(
                            'Liora keeps no file history, no accounts and no cloud copy. Removing the app removes its private staging folder.',
                            style: LioraText.caption,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),

                    // ---- About -------------------------------------------------
                    const SectionHeader(title: 'About'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(20),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            children: <Widget>[
                              const LioraMark(size: 46, glow: false),
                              const SizedBox(width: 12),
                              const LioraWordmark(height: 30),
                            ],
                          ),
                          const SizedBox(height: 14),
                          Text('Liora — Yours alone. Nearby.', style: LioraText.h3.copyWith(fontSize: 17)),
                          const SizedBox(height: 6),
                          Text(
                            'Private by design. No account, no cloud, no tracking.',
                            style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.86)),
                          ),
                          const SizedBox(height: 14),
                          Wrap(
                            spacing: 8,
                            runSpacing: 8,
                            children: const <Widget>[
                              Pill(icon: Icons.shield_outlined, label: 'Direct over LAN', color: LioraColors.iris400),
                              Pill(icon: Icons.lock_outline_rounded, label: 'Encrypted end to end', color: LioraColors.ion400),
                              Pill(icon: Icons.cloud_off_outlined, label: 'No cloud', color: LioraColors.sky400),
                            ],
                          ),
                          const SizedBox(height: 16),
                          const Divider(),
                          const SizedBox(height: 12),
                          Row(
                            children: <Widget>[
                              Expanded(child: Text('Version', style: LioraText.caption)),
                              Text('1.0.0 (1) · Liora Beam v1', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                          const SizedBox(height: 8),
                          Row(
                            children: <Widget>[
                              Expanded(child: Text('Fonts', style: LioraText.caption)),
                              Text('Sora · Manrope · JetBrains Mono (OFL)', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),
                    const TrustStrip(),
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

class _InfoRow extends StatelessWidget {
  const _InfoRow({
    required this.icon,
    required this.label,
    required this.value,
    this.valueColor,
  });

  final IconData icon;
  final String label;
  final String value;
  final Color? valueColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 13),
      child: Row(
        children: <Widget>[
          Icon(icon, size: 19, color: LioraColors.textSecondary),
          const SizedBox(width: 12),
          Expanded(child: Text(label, style: LioraText.body.copyWith(color: LioraColors.textSecondary))),
          const SizedBox(width: 10),
          Flexible(
            child: Text(
              value,
              textAlign: TextAlign.end,
              style: LioraText.labelSmall.copyWith(color: valueColor ?? LioraColors.textPrimary, fontWeight: FontWeight.w700),
            ),
          ),
        ],
      ),
    );
  }
}
