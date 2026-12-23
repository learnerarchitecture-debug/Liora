import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'engine/engine_controller.dart';
import 'engine/engine_scope.dart';
import 'platform/shared_inbox.dart';
import 'screens/home_screen.dart';
import 'screens/send_screen.dart';
import 'theme/liora_theme.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  // Dark, edge-to-edge chrome to match the Liora ink theme.
  SystemChrome.setSystemUIOverlayStyle(
    const SystemUiOverlayStyle(
      statusBarColor: Colors.transparent,
      statusBarIconBrightness: Brightness.light,
      statusBarBrightness: Brightness.dark,
      systemNavigationBarColor: Color(0xFF070A14),
      systemNavigationBarIconBrightness: Brightness.light,
    ),
  );
  final controller = EngineController();
  runApp(LioraApp(controller: controller));
  // Load preferences + start the native engine in the background; the
  // controller notifies (via EngineScope) when it becomes ready/unavailable.
  controller.init();
}

class LioraApp extends StatelessWidget {
  const LioraApp({super.key, required this.controller});

  final EngineController controller;

  @override
  Widget build(BuildContext context) {
    return EngineScope(
      controller: controller,
      child: MaterialApp(
        title: 'Liora',
        debugShowCheckedModeBanner: false,
        theme: buildLioraTheme(),
        darkTheme: buildLioraTheme(),
        themeMode: ThemeMode.dark,
        home: const _ShareGate(child: HomeScreen()),
      ),
    );
  }
}

/// Watches for files shared into Liora from other apps (Share Sheet) and
/// queues them for sending as soon as the engine is ready, then opens Send.
class _ShareGate extends StatefulWidget {
  const _ShareGate({required this.child});

  final Widget child;

  @override
  State<_ShareGate> createState() => _ShareGateState();
}

class _ShareGateState extends State<_ShareGate> with WidgetsBindingObserver {
  final List<PickedFile> _pending = <PickedFile>[];
  EngineController? _engine;
  bool _pulling = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    WidgetsBinding.instance.addPostFrameCallback((_) => _pullShared());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final engine = EngineScope.of(context);
    if (!identical(engine, _engine)) {
      _engine?.removeListener(_onEngineChanged);
      _engine = engine;
      engine.addListener(_onEngineChanged);
      _onEngineChanged();
    }
  }

  @override
  void dispose() {
    _engine?.removeListener(_onEngineChanged);
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _pullShared();
  }

  Future<void> _pullShared() async {
    if (_pulling) return;
    _pulling = true;
    try {
      final files = await SharedInbox.takeSharedFiles();
      if (!mounted || files.isEmpty) return;
      _pending.addAll(
        files.map(
          (c) => PickedFile(
            path: c.path,
            name: c.name,
            size: c.size,
            isDirectory: c.isDirectory,
          ),
        ),
      );
      _onEngineChanged();
    } finally {
      _pulling = false;
    }
  }

  void _onEngineChanged() {
    final engine = _engine;
    if (engine == null || _pending.isEmpty) return;
    if (engine.status != EngineStatus.ready) return;
    final batch = List<PickedFile>.of(_pending);
    _pending.clear();
    unawaited(_deliver(engine, batch));
  }

  Future<void> _deliver(EngineController engine, List<PickedFile> batch) async {
    final error = await engine.addPickedFiles(batch);
    if (!mounted) return;
    if (error != null) {
      ScaffoldMessenger.maybeOf(context)?.showSnackBar(
        SnackBar(content: Text(error)),
      );
      return;
    }
    Navigator.of(context).push<void>(
      MaterialPageRoute<void>(builder: (_) => const SendScreen()),
    );
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
