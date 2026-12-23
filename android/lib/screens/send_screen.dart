import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../engine/models.dart';
import '../platform/file_cache.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/feedback.dart';
import 'pairing_actions.dart';
import 'session_screen.dart';
import 'widgets/code_entry_sheet.dart';

/// Sender entry point: choose files or folders, then show a QR/code or join
/// the receiver.
class SendScreen extends StatefulWidget {
  const SendScreen({super.key});

  @override
  State<SendScreen> createState() => _SendScreenState();
}

class _SendScreenState extends State<SendScreen> {
  bool _picking = false;
  bool _filesBusy = false;
  bool _folderBusy = false;
  bool _working = false;

  Future<void> _pickFiles() async {
    if (_picking) return;
    final engine = EngineScope.of(context);
    setState(() {
      _picking = true;
      _filesBusy = true;
    });
    try {
      // file_picker 13.x: static `FilePicker.pickFiles()` returns the list
      // directly; on Android the entries are SAF `content://` URIs, so use
      // `uri` (PlatformFile.path is null for non-file schemes).
      final files = await FilePicker.pickFiles();
      if (files.isEmpty) return;
      final picks = <({String uri, String name})>[
        for (final f in files)
          if (f.uri.toString().isNotEmpty) (uri: f.uri.toString(), name: f.name),
      ];
      if (picks.isEmpty) {
        if (mounted) {
          showLioraSnack(context, 'Could not read the selected files.', error: true);
        }
        return;
      }
      if (!mounted) return;
      setState(() => _working = true);
      final cached = await FileCache.cacheFiles(picks);
      if (!mounted) return;
      if (cached.isEmpty) {
        showLioraSnack(context, 'Could not prepare the selected files.', error: true);
        return;
      }
      final error = await engine.addPickedFiles(<PickedFile>[
        for (final c in cached)
          PickedFile(
            path: c.path,
            name: c.name,
            size: c.size,
            isDirectory: c.isDirectory,
          ),
      ]);
      if (!mounted) return;
      if (error != null) showLioraSnack(context, error, error: true);
    } catch (_) {
      if (mounted) showLioraSnack(context, 'File selection failed.', error: true);
    } finally {
      if (mounted) {
        setState(() {
          _picking = false;
          _filesBusy = false;
          _working = false;
        });
      }
    }
  }

  /// Pick a folder through Android's directory picker, copy its tree into the
  /// private outbox (structure preserved), and queue the folder for sending.
  Future<void> _pickFolder() async {
    if (_picking) return;
    final engine = EngineScope.of(context);
    setState(() {
      _picking = true;
      _folderBusy = true;
    });
    try {
      final uri = await FilePicker.pickDirectory(
        dialogTitle: 'Choose a folder to send',
      );
      if (uri == null) return;
      if (!mounted) return;
      setState(() => _working = true);
      final cached = await FileCache.cacheDirectory(uri: uri.toString());
      if (!mounted) return;
      if (cached == null) {
        showLioraSnack(context, 'Could not prepare the selected folder.', error: true);
        return;
      }
      final error = await engine.addPickedFiles(<PickedFile>[
        PickedFile(
          path: cached.path,
          name: cached.name,
          size: cached.size,
          isDirectory: true,
        ),
      ]);
      if (!mounted) return;
      if (error != null) showLioraSnack(context, error, error: true);
    } catch (_) {
      if (mounted) showLioraSnack(context, 'Folder selection failed.', error: true);
    } finally {
      if (mounted) {
        setState(() {
          _picking = false;
          _folderBusy = false;
          _working = false;
        });
      }
    }
  }

  Future<void> _showOffer() async {
    if (_working) return;
    setState(() => _working = true);
    final engine = EngineScope.of(context);
    final error = await engine.startOffer('sender');
    if (!mounted) return;
    setState(() => _working = false);
    if (error != null) {
      showLioraSnack(context, error, error: true);
      return;
    }
    Navigator.of(context).push<void>(SessionRoute());
  }

  Future<void> _joinReceiver({required bool scan}) async {
    if (_working) return;
    setState(() => _working = true);
    final engine = EngineScope.of(context);
    if (scan) {
      await scanAndJoin(context, hostRole: 'receiver');
    } else {
      await showCodeEntrySheet(context, hostRole: 'receiver');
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
    final picked = engine.pickedFiles;
    final hasSelection = picked.isNotEmpty || snap.outgoing.isNotEmpty;
    final itemCount = picked.isNotEmpty ? picked.length : snap.outgoing.length;

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              ScreenHeader(
                title: 'Send files',
                subtitle: hasSelection
                    ? '$itemCount selected · ${formatBytes(snap.outgoingBytes)}'
                    : 'Choose what to send',
                onBack: () => Navigator.of(context).maybePop(),
              ),
              Expanded(
                child: SingleChildScrollView(
                  physics: const BouncingScrollPhysics(),
                  padding: const EdgeInsets.fromLTRB(
                      LioraSpacing.screen, 8, LioraSpacing.screen, 32),
                  child: hasSelection ? _selection(context, engine, snap) : _empty(context),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _empty(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 24),
      child: EmptyState(
        icon: Icons.arrow_upward_rounded,
        title: 'No files selected',
        message:
            'Pick photos, documents or a whole folder to send. Folders keep their structure. Everything stays on your LAN — nothing is uploaded.',
        action: Column(
          children: <Widget>[
            BeamButton(
              label: 'Choose files',
              icon: Icons.add_photo_alternate_outlined,
              busy: _picking && _filesBusy,
              onPressed: _pickFiles,
            ),
            const SizedBox(height: 12),
            SurfaceButton(
              label: 'Choose folder',
              icon: Icons.folder_outlined,
              busy: _picking && _folderBusy,
              onPressed: _pickFolder,
            ),
          ],
        ),
      ),
    );
  }

  Widget _selection(BuildContext context, EngineController engine, LioraSnapshot snap) {
    final picked = engine.pickedFiles;
    // Show the top-level picks (files/folders) so a folder is one removable
    // row; fall back to the engine's expanded list if local picks are empty.
    final rows = picked.isNotEmpty
        ? <({int index, String name, int size, bool isDir})>[
            for (var i = 0; i < picked.length; i++)
              (
                index: i,
                name: picked[i].name,
                size: picked[i].size,
                isDir: picked[i].isDirectory,
              ),
          ]
        : <({int index, String name, int size, bool isDir})>[
            for (var i = 0; i < snap.outgoing.length; i++)
              (
                index: i,
                name: snap.outgoing[i].name,
                size: snap.outgoing[i].size,
                isDir: false,
              ),
          ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        LioraCard(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: Column(
            children: <Widget>[
              for (final row in rows)
                FileTile(
                  name: row.name,
                  icon: row.isDir
                      ? Icons.folder_rounded
                      : iconForCategory('', name: row.name),
                  meta: row.isDir
                      ? (row.size > 0
                          ? 'Folder · ${formatBytes(row.size)}'
                          : 'Folder')
                      : formatBytes(row.size),
                  trailing: MiniIconButton(
                    icon: Icons.close_rounded,
                    tooltip: 'Remove',
                    onPressed: () => engine.removeOutgoingAt(
                      row.index,
                      row.name,
                    ),
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: 14),
        SurfaceButton(
          label: 'Add more files',
          icon: Icons.add_photo_alternate_outlined,
          busy: _picking && _filesBusy,
          onPressed: _pickFiles,
        ),
        const SizedBox(height: 10),
        SurfaceButton(
          label: 'Add folder',
          icon: Icons.folder_outlined,
          busy: _picking && _folderBusy,
          onPressed: _pickFolder,
        ),
        const SizedBox(height: 24),
        BeamButton(
          label: 'Show QR & code',
          icon: Icons.qr_code_2_rounded,
          busy: _working,
          onPressed: _showOffer,
        ),
        const SizedBox(height: 12),
        SurfaceButton(
          label: 'Scan receiver’s QR',
          icon: Icons.qr_code_scanner_rounded,
          onPressed: _working ? null : () => _joinReceiver(scan: true),
        ),
        const SizedBox(height: 6),
        Center(
          child: TextButton(
            onPressed: _working ? null : () => _joinReceiver(scan: false),
            child: const Text('Enter the receiver’s code instead'),
          ),
        ),
      ],
    );
  }
}
