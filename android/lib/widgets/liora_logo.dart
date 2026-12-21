import 'package:flutter/material.dart';

import '../theme/liora_tokens.g.dart';

/// The Liora symbol ("The Seal and the Spark") with an optional iris glow.
class LioraMark extends StatelessWidget {
  const LioraMark({super.key, this.size = 64, this.glow = true});

  final double size;
  final bool glow;

  @override
  Widget build(BuildContext context) {
    final image = Image.asset(
      'assets/brand/liora-mark.png',
      width: size,
      height: size,
      fit: BoxFit.contain,
      semanticLabel: 'Liora',
      filterQuality: FilterQuality.medium,
    );
    if (!glow) return image;
    return SizedBox(
      width: size * 1.5,
      height: size * 1.5,
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: RadialGradient(
            colors: <Color>[
              LioraColors.iris500.withValues(alpha: 0.34),
              LioraColors.sky400.withValues(alpha: 0.10),
              LioraColors.iris500.withValues(alpha: 0),
            ],
            stops: const <double>[0.0, 0.45, 1.0],
          ),
        ),
        child: Center(child: image),
      ),
    );
  }
}

/// Brand wordmark image (`liora`, light-on-dark export).
class LioraWordmark extends StatelessWidget {
  const LioraWordmark({super.key, this.height = 48});

  final double height;

  @override
  Widget build(BuildContext context) {
    return Image.asset(
      'assets/brand/liora-wordmark.png',
      height: height,
      fit: BoxFit.contain,
      semanticLabel: 'liora',
      filterQuality: FilterQuality.medium,
    );
  }
}
