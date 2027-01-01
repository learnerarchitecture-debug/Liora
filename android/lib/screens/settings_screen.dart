import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../platform/app_update.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import '../widgets/liora_logo.dart';
import 'security_screen.dart';
import 'trusted_screen.dart';

enum _UpdatePhase { idle, checking, upToDate, available, noReleases, downloading, downloaded, failed }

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

  // ---- On-demand updates ---------------------------------------------------
  AppVersionInfo _version = const AppVersionInfo(
    name: lioraFallbackVersionName,
    build: lioraFallbackVersionCode,
  );
  _UpdatePhase _updatePhase = _UpdatePhase.idle;
  String? _updateMessage;
  String? _latestVersion;
  UpdateRelease? _availableRelease;
  UpdateDownloadTask? _downloadTask;
  int _downloadReceived = 0;
  int _downloadTotal = 0;
  String? _downloadedApkPath;
  bool _installerOpened = false;
  bool _startingInstall = false;

  bool get _updateBusy =>
      _updatePhase == _UpdatePhase.checking || _updatePhase == _UpdatePhase.downloading;

  @override
  void initState() {
    super.initState();
    _loadVersion();
  }

  Future<void> _loadVersion() async {
    final info = await getAppVersionInfo();
    if (!mounted) return;
    setState(() => _version = info);
  }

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
    _downloadTask?.cancel();
    _aliasController.dispose();
    _aliasFocus.dispose();
    super.dispose();
  }

  Future<void> _checkForUpdates() async {
    if (_updateBusy) return;
    setState(() {
      _updatePhase = _UpdatePhase.checking;
      _updateMessage = null;
      _latestVersion = null;
      _availableRelease = null;
      _downloadedApkPath = null;
      _installerOpened = false;
      _downloadReceived = 0;
      _downloadTotal = 0;
    });
    try {
      final result = await checkForLioraUpdate(_version.name);
      if (!mounted) return;
      setState(() {
        if (result.kind == UpdateCheckKind.upToDate) {
          _updatePhase = _UpdatePhase.upToDate;
          _latestVersion = result.latestVersion;
        } else if (result.kind == UpdateCheckKind.available) {
          _updatePhase = _UpdatePhase.available;
          _availableRelease = result.release;
        } else {
          _updatePhase = _UpdatePhase.noReleases;
        }
      });
    } on UpdateException catch (error) {
      if (!mounted) return;
      setState(() {
        _updatePhase = _UpdatePhase.failed;
        _updateMessage = error.message;
      });
    } catch (_) {
      if (!mounted) return;
      setState(() {
        _updatePhase = _UpdatePhase.failed;
        _updateMessage = 'Something went wrong while checking GitHub. Try again.';
      });
    }
  }

  Future<void> _downloadUpdate() async {
    final release = _availableRelease;
    final asset = release?.apkAsset;
    if (release == null || asset == null || _updateBusy) return;
    if (asset.digestHex == null) {
      setState(() {
        _updateMessage =
            "This release doesn't publish a SHA-256 digest for the APK, so Liora won't download it automatically. Use the release page instead.";
      });
      return;
    }
    final task = UpdateDownloadTask();
    setState(() {
      _downloadTask = task;
      _updatePhase = _UpdatePhase.downloading;
      _updateMessage = null;
      _installerOpened = false;
      _downloadReceived = 0;
      _downloadTotal = asset.size;
    });
    try {
      final file = await task.download(
        asset,
        currentVersion: _version.name,
        onProgress: (received, total) {
          if (!mounted) return;
          setState(() {
            _downloadReceived = received;
            if (total > 0) _downloadTotal = total;
          });
        },
      );
      if (!mounted) return;
      setState(() {
        _downloadTask = null;
        _downloadedApkPath = file.path;
        _updatePhase = _UpdatePhase.downloaded;
        _installerOpened = false;
        _updateMessage = null;
      });
      await _installDownloadedApk();
    } on UpdateCancelled {
      if (!mounted) return;
      setState(() {
        _downloadTask = null;
        _updatePhase = _UpdatePhase.available;
        _downloadReceived = 0;
        _updateMessage = 'Download cancelled.';
      });
    } on UpdateException catch (error) {
      if (!mounted) return;
      setState(() {
        _downloadTask = null;
        _updatePhase = _UpdatePhase.failed;
        _updateMessage = error.message;
      });
    } catch (_) {
      if (!mounted) return;
      setState(() {
        _downloadTask = null;
        _updatePhase = _UpdatePhase.failed;
        _updateMessage = "Couldn't download the update. Try again.";
      });
    }
  }

  Future<void> _installDownloadedApk() async {
    final path = _downloadedApkPath;
    if (path == null || _startingInstall) return;
    _startingInstall = true;
    ApkInstallOutcome outcome;
    try {
      outcome = await launchApkInstaller(path);
    } catch (_) {
      outcome = ApkInstallOutcome.failed;
    } finally {
      _startingInstall = false;
    }
    if (!mounted) return;
    setState(() {
      if (outcome == ApkInstallOutcome.started) {
        _installerOpened = true;
        _updateMessage = 'Installer opened. Follow the prompts to finish updating Liora.';
      } else if (outcome == ApkInstallOutcome.permissionRequired) {
        _installerOpened = false;
        _updateMessage =
            'Android needs permission to install updates from Liora. Enable "Allow from this source", then come back and tap Install update.';
      } else if (outcome == ApkInstallOutcome.signatureMismatch) {
        _installerOpened = false;
        _updateMessage =
            'This update is signed with a different key than the installed Liora app, so Android would reject it. Uninstall the old Liora once (your files stay in Downloads), then come back and tap Install update.';
      } else {
        _installerOpened = false;
        _updateMessage = "Couldn't open the Android installer. Tap Install update to try again.";
      }
    });
  }

  Future<void> _openUpdatePage() async {
    final url = _availableRelease?.htmlUrl ?? lioraReleasesPageUrl;
    final opened = await openExternalUrl(url);
    if (!mounted || opened) return;
    showLioraSnack(context, "Couldn't open the browser. Visit $lioraReleasesPageUrl", error: true);
  }

  String _releaseNotes(String notes) {
    final cleaned = notes.replaceAll('\r\n', '\n').trim();
    if (cleaned.length <= 700) return cleaned;
    return '${cleaned.substring(0, 700).trimRight()}…';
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

                    // ---- Appearance & language ---------------------------------
                    const SectionHeader(title: 'Appearance', subtitle: 'Theme and motion'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text('Theme', style: LioraText.label.copyWith(fontSize: 14.5)),
                          const SizedBox(height: 10),
                          SizedBox(
                            width: double.infinity,
                            child: SegmentedButton<String>(
                              showSelectedIcon: false,
                              segments: const <ButtonSegment<String>>[
                                ButtonSegment<String>(
                                  value: 'system',
                                  label: Text('System'),
                                  icon: Icon(Icons.brightness_auto_rounded, size: 18),
                                ),
                                ButtonSegment<String>(
                                  value: 'light',
                                  label: Text('Light'),
                                  icon: Icon(Icons.light_mode_outlined, size: 18),
                                ),
                                ButtonSegment<String>(
                                  value: 'dark',
                                  label: Text('Dark'),
                                  icon: Icon(Icons.dark_mode_outlined, size: 18),
                                ),
                              ],
                              selected: <String>{engine.themeMode},
                              onSelectionChanged: (selection) async {
                                final error = await engine.setThemeMode(selection.first);
                                if (error != null && context.mounted) {
                                  showLioraSnack(context, error, error: true);
                                }
                              },
                            ),
                          ),
                          const SizedBox(height: 6),
                          Text(
                            'System follows your device’s light or dark setting.',
                            style: LioraText.caption,
                          ),
                          const SizedBox(height: 14),
                          const Divider(),
                          const SizedBox(height: 8),
                          Row(
                            children: <Widget>[
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: <Widget>[
                                    Text('Reduce motion', style: LioraText.label.copyWith(fontSize: 14.5)),
                                    const SizedBox(height: 2),
                                    Text(
                                      'Freezes ambient drift and pulsing accents.',
                                      style: LioraText.caption,
                                    ),
                                  ],
                                ),
                              ),
                              Switch.adaptive(
                                value: engine.reducedMotion,
                                onChanged: (value) => engine.setReducedMotion(value),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),

                    // ---- Language ----------------------------------------------
                    const SectionHeader(title: 'Language', subtitle: 'More languages after v1.0'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
                      child: Column(
                        children: <Widget>[
                          _InfoRow(
                            icon: Icons.translate_rounded,
                            label: 'English',
                            value: 'Default',
                            valueColor: LioraColors.ion400,
                          ),
                          const Divider(),
                          _InfoRow(
                            icon: Icons.language_rounded,
                            label: 'हिन्दी (Hindi)',
                            value: 'Coming after v1.0',
                            valueColor: LioraColors.textSecondary,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),

                    // ---- Privacy & security ------------------------------------
                    const SectionHeader(title: 'Privacy & security'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
                      child: Column(
                        children: <Widget>[
                          _SettingsLink(
                            icon: Icons.verified_user_outlined,
                            title: 'Trusted devices',
                            subtitle: 'Trusted-only mode, trusted receive & reconnect',
                            onTap: () => Navigator.of(context).push<void>(
                              MaterialPageRoute<void>(builder: (_) => const TrustedScreen()),
                            ),
                          ),
                          const Divider(),
                          _SettingsLink(
                            icon: Icons.shield_outlined,
                            title: 'Security Center',
                            subtitle: 'Protection, device checks, activity & disconnect',
                            onTap: () => Navigator.of(context).push<void>(
                              MaterialPageRoute<void>(builder: (_) => const SecurityScreen()),
                            ),
                          ),
                        ],
                      ),
                    ),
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
                          Text('SAVE LAYOUT', style: LioraText.caption.copyWith(letterSpacing: 1.1, color: LioraColors.slate500)),
                          const SizedBox(height: 8),
                          SizedBox(
                            width: double.infinity,
                            child: SegmentedButton<String>(
                              showSelectedIcon: false,
                              segments: const <ButtonSegment<String>>[
                                ButtonSegment<String>(
                                  value: 'categories',
                                  label: Text('Categories'),
                                  icon: Icon(Icons.folder_copy_outlined, size: 18),
                                ),
                                ButtonSegment<String>(
                                  value: 'single_folder',
                                  label: Text('Single folder'),
                                  icon: Icon(Icons.folder_outlined, size: 18),
                                ),
                                ButtonSegment<String>(
                                  value: 'as_shared',
                                  label: Text('As shared'),
                                  icon: Icon(Icons.account_tree_outlined, size: 18),
                                ),
                              ],
                              selected: <String>{snapshot.storageLayout},
                              onSelectionChanged: (selection) async {
                                final error = await engine.setStorage(layout: selection.first);
                                if (error != null && context.mounted) {
                                  showLioraSnack(context, error, error: true);
                                } else if (context.mounted) {
                                  showLioraSnack(
                                    context,
                                    switch (selection.first) {
                                      'single_folder' => 'Single-folder layout saved.',
                                      'as_shared' => 'As-shared layout saved — folders keep their original structure.',
                                      _ => 'Category-folder layout saved.',
                                    },
                                  );
                                }
                              },
                            ),
                          ),
                          const SizedBox(height: 8),
                          Text(
                            snapshot.storageLayout == 'as_shared'
                                ? 'As shared recreates the sender\'s folders and file names exactly as they were shared — '
                                    'no category sorting. On Android, files are imported to Download/Liora/<original folders>/.'
                                : snapshot.isSingleFolder
                                    ? 'Single folder writes every category directly under the chosen root with no extra Liora level. '
                                        'On Android, files are imported to Download/Liora/<category>/ after completion.'
                                    : 'Category folders group files by type under the Liora folder.',
                            style: LioraText.caption.copyWith(height: 1.4),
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
                            snapshot.storageLayout == 'as_shared'
                                ? 'Download/Liora/<sender folders>/…  (exactly as shared)'
                                : 'Download/Liora/<category>/…  (e.g. Download/Liora/Documents)',
                            style: LioraText.monoStrong.copyWith(fontSize: 13, color: LioraColors.textPrimary),
                          ),
                           const SizedBox(height: 14),
                           const Divider(),
                           const SizedBox(height: 8),
                           Row(
                             children: <Widget>[
                               Expanded(
                                 child: Column(
                                   crossAxisAlignment: CrossAxisAlignment.start,
                                   children: <Widget>[
                                     Text('Write straight to Downloads',
                                         style: LioraText.label.copyWith(fontSize: 14.5)),
                                     const SizedBox(height: 2),
                                     Text(
                                       engine.directModeActive
                                           ? 'On — received files go directly into Download/Liora with no extra copy. Best for very large transfers.'
                                           : 'Off — files are staged privately, then copied into Download/Liora. Turn on (needs "All files access", Android 11+) to skip the copy and halve the space a large receive needs.',
                                       style: LioraText.caption,
                                     ),
                                   ],
                                 ),
                               ),
                               Switch.adaptive(
                                 value: engine.directDownloads,
                                 onChanged: (value) async {
                                   final error = await engine.setDirectDownloads(value);
                                   if (error != null && context.mounted) {
                                     showLioraSnack(context, error, error: true);
                                   }
                                 },
                               ),
                             ],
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

                    // ---- Transfer speed ----------------------------------------
                    const SectionHeader(
                      title: 'Transfer speed',
                      subtitle: 'Cap how fast Liora sends. Applies to the current transfer immediately.',
                    ),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            children: <Widget>[
                              const FileGlyph(icon: Icons.speed_outlined, color: LioraColors.ion400, size: 40),
                              const SizedBox(width: 12),
                              Expanded(
                                child: Text(
                                  snapshot.bandwidthLimitBps == 0
                                      ? 'Unlimited — Liora uses as much of the local link as it can.'
                                      : 'Capped at ${formatBytes(snapshot.bandwidthLimitBps)}/s.',
                                  style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.86)),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 14),
                          Text('LIMIT', style: LioraText.caption.copyWith(letterSpacing: 1.1, color: LioraColors.slate500)),
                          const SizedBox(height: 8),
                          Wrap(
                            spacing: 8,
                            runSpacing: 8,
                            children: <Widget>[
                              for (final preset in _bandwidthPresets)
                                _BandwidthChip(
                                  label: preset.$1,
                                  selected: snapshot.bandwidthLimitBps == preset.$2,
                                  onTap: () async {
                                    final error = await engine.setBandwidthLimit(preset.$2);
                                    if (!context.mounted) return;
                                    if (error != null) {
                                      showLioraSnack(context, error, error: true);
                                    } else {
                                      showLioraSnack(
                                        context,
                                        preset.$2 == 0
                                            ? 'Bandwidth limit cleared.'
                                            : 'Speed capped at ${preset.$1}.',
                                      );
                                    }
                                  },
                                ),
                            ],
                          ),
                          const SizedBox(height: 10),
                          Text(
                            'A lower limit keeps the device responsive and leaves room for other traffic on a crowded Wi-Fi network. The setting is remembered across restarts.',
                            style: LioraText.caption.copyWith(height: 1.4),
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
                              Text('${_version.label} · Liora Beam v1', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                          const SizedBox(height: 8),
                          Row(
                            children: <Widget>[
                              Expanded(child: Text('Fonts', style: LioraText.caption)),
                              Text('Sora · Manrope · JetBrains Mono (OFL)', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                          const SizedBox(height: 8),
                          Row(
                            children: <Widget>[
                              Expanded(child: Text('Author', style: LioraText.caption)),
                              Text('Ayush Gupta', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                          const SizedBox(height: 8),
                          Row(
                            children: <Widget>[
                              Expanded(child: Text('Copyright', style: LioraText.caption)),
                              Text('© 2026 Ayush Gupta', style: LioraText.mono.copyWith(fontSize: 12)),
                            ],
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 24),

                    // ---- Updates -----------------------------------------------
                    const SectionHeader(title: 'Updates', subtitle: 'Once when Liora opens, or when you ask'),
                    const SizedBox(height: 12),
                    LioraCard(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              const Icon(Icons.system_update_alt_rounded, size: 20, color: LioraColors.iris400),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Text(
                                  'Liora checks GitHub once when it opens in the foreground, and whenever you ask — never in the background. It contacts only the official GitHub repository — no account, no identifiers, no telemetry.',
                                  style: LioraText.caption.copyWith(color: LioraColors.textSecondary, height: 1.45),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 14),
                          _buildUpdateBody(context),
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

  Widget _buildUpdateBody(BuildContext context) {
    switch (_updatePhase) {
      case _UpdatePhase.idle:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Text(
              'You\'re running Liora ${_version.name}. Check GitHub Releases for a newer version.',
              style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.88), fontSize: 13.5),
            ),
            const SizedBox(height: 14),
            BeamButton(
              label: 'Check for updates',
              icon: Icons.system_update_alt_rounded,
              height: 50,
              onPressed: _checkForUpdates,
            ),
            const SizedBox(height: 4),
            Center(
              child: TextButton(
                onPressed: _openUpdatePage,
                child: const Text('View releases on GitHub'),
              ),
            ),
          ],
        );
      case _UpdatePhase.checking:
        return Row(
          children: <Widget>[
            const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2.2)),
            const SizedBox(width: 12),
            Expanded(
              child: Text(
                'Checking GitHub Releases…',
                style: LioraText.body.copyWith(color: LioraColors.textSecondary),
              ),
            ),
          ],
        );
      case _UpdatePhase.upToDate:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                const Icon(Icons.check_circle_outline_rounded, size: 20, color: LioraColors.success),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    'You\'re up to date — the latest release is v${_latestVersion ?? _version.name}.',
                    style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.9), fontSize: 13.5),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            SurfaceButton(
              label: 'Check again',
              icon: Icons.refresh_rounded,
              height: 48,
              onPressed: _checkForUpdates,
            ),
            const SizedBox(height: 4),
            Center(
              child: TextButton(
                onPressed: _openUpdatePage,
                child: const Text('View releases on GitHub'),
              ),
            ),
          ],
        );
      case _UpdatePhase.noReleases:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                const Icon(Icons.info_outline_rounded, size: 20, color: LioraColors.warning),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    'No GitHub releases have been published yet. You\'re running a test build — new versions will appear here once a release is published.',
                    style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.9), fontSize: 13.5),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            SurfaceButton(
              label: 'Check again',
              icon: Icons.refresh_rounded,
              height: 48,
              onPressed: _checkForUpdates,
            ),
            const SizedBox(height: 4),
            Center(
              child: TextButton(
                onPressed: _openUpdatePage,
                child: const Text('Open repository'),
              ),
            ),
          ],
        );
      case _UpdatePhase.available:
        final release = _availableRelease;
        if (release == null) return const SizedBox.shrink();
        final apk = release.apkAsset;
        final digestOk = apk?.digestHex != null;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Text('Liora ${release.version} is available', style: LioraText.h3.copyWith(fontSize: 17)),
            const SizedBox(height: 4),
            Text(
              'You\'re on ${_version.name}. Nothing is downloaded unless you choose to install it.',
              style: LioraText.caption,
            ),
            if (release.notes.isNotEmpty) ...<Widget>[
              const SizedBox(height: 12),
              Container(
                width: double.infinity,
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: LioraColors.ink950.withValues(alpha: 0.6),
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: LioraColors.hairline),
                ),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 150),
                  child: SingleChildScrollView(
                    child: SelectableText(
                      _releaseNotes(release.notes),
                      style: LioraText.body.copyWith(
                        color: LioraColors.textSecondary,
                        fontSize: 12.5,
                        height: 1.45,
                      ),
                    ),
                  ),
                ),
              ),
            ],
            if (_updateMessage != null) ...<Widget>[
              const SizedBox(height: 10),
              Text(
                _updateMessage!,
                style: LioraText.caption.copyWith(color: LioraColors.warning),
              ),
            ],
            const SizedBox(height: 14),
            if (apk != null && digestOk) ...<Widget>[
              BeamButton(
                label: 'Download & install update',
                icon: Icons.system_update_alt_rounded,
                height: 50,
                onPressed: _downloadUpdate,
                trailing: apk.size > 0 ? Text(formatBytes(apk.size), style: LioraText.mono.copyWith(fontSize: 11, color: LioraColors.inkNavy.withValues(alpha: 0.7))) : null,
              ),
              const SizedBox(height: 6),
              Text(
                'The APK is verified against the release\'s SHA-256 digest before the installer opens.',
                style: LioraText.caption.copyWith(color: LioraColors.ion400, fontSize: 11.5),
              ),
              const SizedBox(height: 8),
            ] else if (apk != null) ...<Widget>[
              Text(
                "This release doesn't publish a SHA-256 digest for the APK, so Liora won't download it automatically. Use the release page instead.",
                style: LioraText.caption.copyWith(color: LioraColors.warning, fontSize: 12),
              ),
              const SizedBox(height: 8),
            ],
            SurfaceButton(
              label: 'Open release page',
              icon: Icons.open_in_new_rounded,
              height: 48,
              onPressed: _openUpdatePage,
            ),
            const SizedBox(height: 4),
            Center(
              child: TextButton(
                onPressed: _checkForUpdates,
                child: const Text('Check again'),
              ),
            ),
          ],
        );
      case _UpdatePhase.downloading:
        final fraction = _downloadTotal > 0 ? (_downloadReceived / _downloadTotal).clamp(0.0, 1.0).toDouble() : null;
        final detail = _downloadTotal > 0
            ? '${formatBytes(_downloadReceived)} of ${formatBytes(_downloadTotal)}'
            : '${formatBytes(_downloadReceived)} downloaded';
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    'Downloading ${_availableRelease?.apkAsset?.name ?? 'update'}…',
                    style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.9), fontSize: 13.5),
                  ),
                ),
                TextButton(
                  onPressed: () => _downloadTask?.cancel(),
                  child: const Text('Cancel'),
                ),
              ],
            ),
            const SizedBox(height: 6),
            ClipRRect(
              borderRadius: BorderRadius.circular(99),
              child: LinearProgressIndicator(
                value: fraction,
                minHeight: 8,
                backgroundColor: LioraColors.ink700,
                color: LioraColors.ion400,
              ),
            ),
            const SizedBox(height: 8),
            Text(detail, style: LioraText.mono.copyWith(fontSize: 11.5, color: LioraColors.textSecondary)),
          ],
        );
      case _UpdatePhase.downloaded:
        final release = _availableRelease;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Icon(
                  _installerOpened ? Icons.check_circle_outline_rounded : Icons.download_done_rounded,
                  size: 20,
                  color: _installerOpened ? LioraColors.success : LioraColors.sky400,
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    _installerOpened ? 'Liora ${release?.version ?? ''} installer opened' : 'Update downloaded',
                    style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.9), fontSize: 13.5),
                  ),
                ),
              ],
            ),
            if (_updateMessage != null) ...<Widget>[
              const SizedBox(height: 8),
              Text(
                _updateMessage!,
                style: LioraText.body.copyWith(color: LioraColors.textSecondary, fontSize: 12.5, height: 1.4),
              ),
            ],
            const SizedBox(height: 14),
            BeamButton(
              label: 'Install update',
              icon: Icons.install_mobile_rounded,
              height: 50,
              onPressed: _installDownloadedApk,
            ),
            const SizedBox(height: 8),
            SurfaceButton(
              label: 'Open release page',
              icon: Icons.open_in_new_rounded,
              height: 48,
              onPressed: _openUpdatePage,
            ),
            const SizedBox(height: 4),
            Center(
              child: TextButton(
                onPressed: _checkForUpdates,
                child: const Text('Check again'),
              ),
            ),
          ],
        );
      case _UpdatePhase.failed:
        final canRetryDownload = _availableRelease?.apkAsset?.digestHex != null;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                const Icon(Icons.error_outline_rounded, size: 20, color: LioraColors.danger),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    _updateMessage ?? 'Something went wrong while contacting GitHub.',
                    style: LioraText.body.copyWith(color: LioraColors.danger, fontSize: 13.5),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            if (canRetryDownload)
              BeamButton(
                label: 'Retry download',
                icon: Icons.refresh_rounded,
                height: 50,
                onPressed: _downloadUpdate,
              )
            else
              BeamButton(
                label: 'Try again',
                icon: Icons.refresh_rounded,
                height: 50,
                onPressed: _checkForUpdates,
              ),
            const SizedBox(height: 8),
            SurfaceButton(
              label: 'Open releases page',
              icon: Icons.open_in_new_rounded,
              height: 48,
              onPressed: _openUpdatePage,
            ),
            const SizedBox(height: 4),
            if (canRetryDownload)
              Center(
                child: TextButton(
                  onPressed: _checkForUpdates,
                  child: const Text('Check again'),
                ),
              ),
          ],
        );
    }
  }
}

class _SettingsLink extends StatelessWidget {
  const _SettingsLink({
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Pressable(
      onTap: onTap,
      semanticLabel: '$title. $subtitle',
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 12),
        child: Row(
          children: <Widget>[
            FileGlyph(icon: icon, color: LioraColors.iris400, size: 40),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(title, style: LioraText.label.copyWith(fontSize: 14.5)),
                  const SizedBox(height: 2),
                  Text(subtitle, style: LioraText.caption.copyWith(height: 1.35)),
                ],
              ),
            ),
            Icon(Icons.chevron_right_rounded, color: LioraColors.textSecondary),
          ],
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

/// Bandwidth cap presets offered in Settings (label, bytes/sec). `0` = unlimited.
const List<(String, int)> _bandwidthPresets = <(String, int)>[
  ('Unlimited', 0),
  ('2 MB/s', 2 * 1024 * 1024),
  ('5 MB/s', 5 * 1024 * 1024),
  ('10 MB/s', 10 * 1024 * 1024),
  ('20 MB/s', 20 * 1024 * 1024),
  ('50 MB/s', 50 * 1024 * 1024),
];

/// A selectable bandwidth-limit chip in the Settings "Transfer speed" card.
class _BandwidthChip extends StatelessWidget {
  const _BandwidthChip({required this.label, required this.selected, required this.onTap});

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: selected ? LioraColors.ion500.withValues(alpha: 0.22) : LioraColors.ink900.withValues(alpha: 0.5),
      borderRadius: BorderRadius.circular(999),
      child: InkWell(
        borderRadius: BorderRadius.circular(999),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
          child: Text(
            label,
            style: LioraText.labelSmall.copyWith(
              color: selected ? LioraColors.ion300 : LioraColors.textSecondary,
              fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
            ),
          ),
        ),
      ),
    );
  }
}
