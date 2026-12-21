import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'engine/engine_controller.dart';
import 'engine/engine_scope.dart';
import 'screens/home_screen.dart';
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
        home: const HomeScreen(),
      ),
    );
  }
}