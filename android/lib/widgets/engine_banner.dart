import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../theme/liora_tokens.g.dart';
import 'buttons.dart';
import 'cards.dart';

/// Banner shown on Home when the native engine is missing/unavailable, when
/// preview mode is active, or while the engine is still starting.
class EngineBanner extends StatelessWidget {
  const EngineBanner({super.key, required this.controller});

  final EngineController controller;

  @override
  Widget build(BuildContext context) {
    if (controller.demoMode) {
      return InfoCard(
        icon: Icons.science_outlined,
        color: LioraColors.sky400,
        title: 'Preview mode — sample data only',
        message: 'The native engine is not running. Screens are interactive, but no files are sent or saved.',
        action: TextButton.icon(
          onPressed: () => controller.exitDemoMode(),
          icon: const Icon(Icons.close_rounded, size: 18),
          label: const Text('Exit preview'),
        ),
      );
    }

    switch (controller.status) {
      case EngineStatus.ready:
        return const SizedBox.shrink();
      case EngineStatus.loading:
        return InfoCard(
          icon: Icons.hourglass_top_rounded,
          color: LioraColors.iris400,
          title: 'Starting Liora engine…',
          message: 'Preparing encrypted nearby transfer on this device.',
        );
      case EngineStatus.unavailable:
        final detail = controller.engineDetail;
        return InfoCard(
          icon: Icons.extension_off_rounded,
          color: LioraColors.warning,
          title: 'Engine unavailable',
          message: controller.engineError ??
              'The native Liora engine could not be loaded. Transfers are disabled until it starts.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              if (detail != null && detail.isNotEmpty)
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: LioraColors.ink950.withValues(alpha: 0.55),
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: LioraColors.hairline),
                  ),
                  child: Text(
                    detail,
                    maxLines: 4,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 11,
                      height: 1.4,
                      color: LioraColors.textSecondary.withValues(alpha: 0.9),
                    ),
                  ),
                ),
              const SizedBox(height: 12),
              Wrap(
                spacing: 10,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: <Widget>[
                  SurfaceButton(
                    label: 'Retry',
                    icon: Icons.refresh_rounded,
                    expand: false,
                    height: 44,
                    onPressed: controller.retry,
                  ),
                  TextButton.icon(
                    onPressed: controller.enableDemoMode,
                    icon: const Icon(Icons.science_outlined, size: 18),
                    label: const Text('Preview UI (sample data)'),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Text(
                'The app still works for browsing. Build libliora_ffi.so with tool/build_native.ps1, reinstall, then tap Retry.',
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ],
          ),
        );
    }
  }
}
