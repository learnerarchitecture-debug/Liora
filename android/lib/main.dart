import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'engine/app_update_controller.dart';
import 'engine/engine_controller.dart';
import 'engine/engine_scope.dart';
import 'l10n/gen/app_localizations.dart';
import 'platform/launch_action.dart';
import 'platform/shared_inbox.dart';
import 'screens/home_screen.dart';
import 'screens/radar_screen.dart';
import 'screens/receive_screen.dart';
import 'screens/send_screen.dart';
import 'screens/trusted_screen.dart';
import 'theme/liora_theme.dart';
import 'theme/liora_tokens.g.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  _applySystemChrome(Brightness.dark);
  final controller = EngineController();
  runApp(LioraApp(controller: controller));
  // Load preferences + start the native engine in the background; the
  // controller notifies (via EngineScope) when it becomes ready/unavailable.
  controller.init();
}

void _applySystemChrome(Brightness brightness) {
  final light = brightness == Brightness.light;
  SystemChrome.setSystemUIOverlayStyle(
    SystemUiOverlayStyle(
      statusBarColor: Colors.transparent,
      statusBarIconBrightness: light ? Brightness.dark : Brightness.light,
      statusBarBrightness: light ? Brightness.light : Brightness.dark,
      systemNavigationBarColor: light ? const Color(0xFFF3F5FB) : const Color(0xFF070A14),
      systemNavigationBarIconBrightness: light ? Brightness.dark : Brightness.light,
    ),
  );
}

class LioraApp extends StatefulWidget {
  const LioraApp({super.key, required this.controller});

  final EngineController controller;

  @override
  State<LioraApp> createState() => _LioraAppState();
}

class _LioraAppState extends State<LioraApp> with WidgetsBindingObserver {
  Brightness _platformBrightness = WidgetsBinding.instance.platformDispatcher.platformBrightness;
  String _themeMode = 'system';
  bool _reducedMotion = false;
  String _language = 'en';

  /// Launch-time update check + home-screen badge state. Created once per app
  /// run; the silent check is kicked off after the first frame.
  final AppUpdateController _updateController = AppUpdateController();

  EngineController get _controller => widget.controller;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _controller.addListener(_onControllerChanged);
    // Silent, foreground-only update check so the home badge can surface a newer
    // release. A failed check is invisible (see AppUpdateController).
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _updateController.checkForUpdate(silent: true);
    });
  }

  @override
  void dispose() {
    _controller.removeListener(_onControllerChanged);
    WidgetsBinding.instance.removeObserver(this);
    _updateController.dispose();
    super.dispose();
  }

  @override
  void didChangePlatformBrightness() {
    setState(() {
      _platformBrightness = WidgetsBinding.instance.platformDispatcher.platformBrightness;
    });
  }

  void _onControllerChanged() {
    final mode = _controller.themeMode;
    final motion = _controller.reducedMotion;
    final language = _controller.language;
    if (mode == _themeMode && motion == _reducedMotion && language == _language) return;
    _themeMode = mode;
    _reducedMotion = motion;
    _language = language;
    if (mounted) setState(() {});
  }

  Brightness get _resolvedBrightness {
    switch (_controller.themeMode) {
      case 'light':
        return Brightness.light;
      case 'dark':
        return Brightness.dark;
      default:
        return _platformBrightness;
    }
  }

  @override
  Widget build(BuildContext context) {
    final brightness = _resolvedBrightness;
    // Shared widgets read the active palette from LioraColors; set it before
    // building the Material theme and screens.
    LioraColors.applyBrightness(brightness);
    _applySystemChrome(brightness);
    final theme = buildLioraTheme(brightness: brightness);
    final requested = Locale(_controller.language);
    final locale = AppLocalizations.supportedLocales.any((l) => l.languageCode == requested.languageCode)
        ? requested
        : const Locale('en');
    return EngineScope(
      controller: _controller,
      child: MaterialApp(
        onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
        debugShowCheckedModeBanner: false,
        theme: theme,
        darkTheme: theme,
        themeMode: brightness == Brightness.light ? ThemeMode.light : ThemeMode.dark,
        locale: locale,
        supportedLocales: AppLocalizations.supportedLocales,
        localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        builder: (context, child) {
          final data = MediaQuery.of(context);
          return MediaQuery(
            data: _controller.reducedMotion ? data.copyWith(disableAnimations: true) : data,
            child: child ?? const SizedBox.shrink(),
          );
        },
        home: UpdateScope(
          controller: _updateController,
          child: const _ShareGate(child: HomeScreen()),
        ),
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
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _pullShared();
      _pullLaunchAction();
    });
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
    if (state == AppLifecycleState.resumed) {
      _pullShared();
      _pullLaunchAction();
    }
  }

  /// Consume a one-shot shortcut / Quick Settings deep-link action and open the
  /// matching screen. Fail-safe by design: a missing, malformed, or unknown
  /// action leaves the app on its normal screen (never throws). The native side
  /// clears the action on read, so this can't double-push for one launch.
  Future<void> _pullLaunchAction() async {
    final action = await LaunchAction.consume();
    if (!mounted || action == null || action.isEmpty) return;
    final Widget? screen = switch (action) {
      'send' => const SendScreen(),
      'receive' => const ReceiveScreen(),
      'radar' => const RadarScreen(),
      'trusted' => const TrustedScreen(),
      _ => null,
    };
    if (screen == null) return;
    Navigator.of(context).push<void>(
      MaterialPageRoute<void>(builder: (_) => screen),
    );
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
