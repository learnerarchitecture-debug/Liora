import 'package:flutter/material.dart';

import '../theme/liora_tokens.g.dart';

/// Navy canvas with soft brand glows and a slow ambient drift (Drift A7).
/// Honours the system "reduce motion" setting by freezing the drift.
class AmbientBackground extends StatefulWidget {
  const AmbientBackground({super.key, required this.child, this.drift = true});

  final Widget child;
  final bool drift;

  @override
  State<AmbientBackground> createState() => _AmbientBackgroundState();
}

class _AmbientBackgroundState extends State<AmbientBackground> with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(seconds: 12),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncMotion();
  }

  void _syncMotion() {
    final reduceMotion = !widget.drift || MediaQuery.disableAnimationsOf(context);
    if (reduceMotion) {
      _controller.stop();
      _controller.value = 0.5;
    } else if (!_controller.isAnimating) {
      _controller.repeat(reverse: true);
    }
  }

  @override
  void didUpdateWidget(covariant AmbientBackground oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.drift != widget.drift) _syncMotion();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      color: LioraColors.bgBase,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          IgnorePointer(
            child: AnimatedBuilder(
              animation: _controller,
              builder: (context, _) {
                final t = Curves.easeInOut.transform(_controller.value);
                return Stack(
                  fit: StackFit.expand,
                  children: <Widget>[
                    Positioned(
                      top: -170 + t * 24,
                      left: -150 + t * 18,
                      child: _Glow(
                        size: 460,
                        color: LioraColors.iris500.withValues(alpha: 0.30),
                      ),
                    ),
                    Positioned(
                      bottom: -200 - t * 24,
                      right: -160 - t * 14,
                      child: _Glow(
                        size: 480,
                        color: LioraColors.ion500.withValues(alpha: 0.17),
                      ),
                    ),
                    Positioned(
                      top: 200 - t * 16,
                      right: -180,
                      child: _Glow(
                        size: 420,
                        color: LioraColors.sky400.withValues(alpha: 0.12),
                      ),
                    ),
                  ],
                );
              },
            ),
          ),
          // Subtle vignette toward the bottom so content stays readable.
          const IgnorePointer(
            child: DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: <Color>[Color(0x00070A14), Color(0x00070A14), Color(0x99070A14)],
                  stops: <double>[0.0, 0.55, 1.0],
                ),
              ),
            ),
          ),
          widget.child,
        ],
      ),
    );
  }
}

class _Glow extends StatelessWidget {
  const _Glow({required this.size, required this.color});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: RadialGradient(
            colors: <Color>[color, color.withValues(alpha: 0)],
            stops: const <double>[0.0, 1.0],
          ),
        ),
      ),
    );
  }
}
