import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import 'liora_logo.dart';

/// Determinate gradient progress bar with optional moving shimmer highlight
/// while data is actively flowing (the "Beam" A4 motif).
class BeamProgressBar extends StatefulWidget {
  const BeamProgressBar({
    super.key,
    required this.value,
    this.height = 10,
    this.active = false,
    this.trackColor,
    this.semanticLabel = 'Progress',
  });

  final double value;
  final double height;
  final bool active;
  final Color? trackColor;
  final String semanticLabel;

  @override
  State<BeamProgressBar> createState() => _BeamProgressBarState();
}

class _BeamProgressBarState extends State<BeamProgressBar> with SingleTickerProviderStateMixin {
  late final AnimationController _shimmer = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1600),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(covariant BeamProgressBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.active != widget.active) _sync();
  }

  void _sync() {
    final reduceMotion = MediaQuery.disableAnimationsOf(context);
    if (widget.active && !reduceMotion) {
      if (!_shimmer.isAnimating) _shimmer.repeat();
    } else {
      _shimmer.stop();
    }
  }

  @override
  void dispose() {
    _shimmer.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final value = widget.value.isFinite ? widget.value.clamp(0.0, 1.0) : 0.0;
    final radius = BorderRadius.circular(widget.height);
    return Semantics(
      label: widget.semanticLabel,
      value: '${(value * 100).round()}%',
      child: ExcludeSemantics(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final width = constraints.maxWidth.isFinite ? constraints.maxWidth : 240.0;
            final fill = value <= 0 ? 0.0 : math.max(widget.height, value * width);
            return ClipRRect(
              borderRadius: radius,
              child: SizedBox(
                height: widget.height,
                width: double.infinity,
                child: Stack(
                  children: <Widget>[
                    Positioned.fill(
                      child: ColoredBox(
                        color: widget.trackColor ?? LioraColors.white.withValues(alpha: 0.08),
                      ),
                    ),
                    if (fill > 0)
                      Positioned(
                        left: 0,
                        top: 0,
                        bottom: 0,
                        width: fill.clamp(0.0, width),
                        child: ClipRRect(
                          borderRadius: radius,
                          child: Stack(
                            children: <Widget>[
                              const Positioned.fill(
                                child: DecoratedBox(
                                  decoration: BoxDecoration(gradient: LioraGradients.beamHorizontal),
                                ),
                              ),
                              if (widget.active)
                                AnimatedBuilder(
                                  animation: _shimmer,
                                  builder: (context, _) {
                                    final travel = _shimmer.value * 3.4 - 1.2;
                                    return Positioned(
                                      left: fill * travel,
                                      top: 0,
                                      bottom: 0,
                                      width: fill * 0.42,
                                      child: DecoratedBox(
                                        decoration: BoxDecoration(
                                          gradient: LinearGradient(
                                            colors: <Color>[
                                              LioraColors.white.withValues(alpha: 0),
                                              LioraColors.white.withValues(alpha: 0.45),
                                              LioraColors.white.withValues(alpha: 0),
                                            ],
                                          ),
                                        ),
                                      ),
                                    );
                                  },
                                ),
                            ],
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}

/// Countdown ring for pairing offers: Ion → Solar at 10 s → Rose at 5 s.
class CountdownRing extends StatelessWidget {
  const CountdownRing({
    super.key,
    required this.remainingMs,
    this.totalMs = 30000,
    this.size = 66,
  });

  final int remainingMs;
  final int totalMs;
  final double size;

  @override
  Widget build(BuildContext context) {
    final remaining = remainingMs.clamp(0, totalMs);
    final seconds = (remaining / 1000).ceil();
    final fraction = totalMs <= 0 ? 0.0 : (remaining / totalMs).clamp(0.0, 1.0);
    final color = remaining <= 5000
        ? LioraColors.rose500
        : remaining <= 10000
            ? LioraColors.solar400
            : LioraColors.ion400;
    return Semantics(
      label: 'Code expires in $seconds seconds',
      child: ExcludeSemantics(
        child: SizedBox(
          width: size,
          height: size,
          child: CustomPaint(
            painter: _CountdownPainter(fraction: fraction, color: color),
            child: Center(
              child: Text(
                '$seconds',
                style: LioraText.monoStrong.copyWith(
                  fontSize: size * 0.33,
                  color: color,
                  height: 1,
                  letterSpacing: 0,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _CountdownPainter extends CustomPainter {
  _CountdownPainter({required this.fraction, required this.color});

  final double fraction;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final radius = (math.min(size.width, size.height) - 4) / 2;
    final track = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 4
      ..color = LioraColors.white.withValues(alpha: 0.10);
    canvas.drawCircle(center, radius, track);
    if (fraction <= 0) return;
    final arc = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 4
      ..strokeCap = StrokeCap.round
      ..color = color;
    canvas.drawArc(
      Rect.fromCircle(center: center, radius: radius),
      -math.pi / 2,
      2 * math.pi * fraction,
      false,
      arc,
    );
  }

  @override
  bool shouldRepaint(covariant _CountdownPainter oldDelegate) =>
      oldDelegate.fraction != fraction || oldDelegate.color != color;
}

/// Gently breathing brand mark used while connecting / waiting.
class PulsingMark extends StatefulWidget {
  const PulsingMark({super.key, this.size = 92});

  final double size;

  @override
  State<PulsingMark> createState() => _PulsingMarkState();
}

class _PulsingMarkState extends State<PulsingMark> with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1800),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  void _sync() {
    if (MediaQuery.disableAnimationsOf(context)) {
      _controller.stop();
      _controller.value = 0;
    } else if (!_controller.isAnimating) {
      _controller.repeat(reverse: true);
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _controller,
      builder: (context, child) {
        final t = Curves.easeInOut.transform(_controller.value);
        return Transform.scale(scale: 1.0 + 0.05 * t, child: Opacity(opacity: 0.82 + 0.18 * t, child: child));
      },
      child: LioraMark(size: widget.size),
    );
  }
}

/// Three animated beam dots (typing/waiting motif).
class BeamDots extends StatefulWidget {
  const BeamDots({super.key, this.color = LioraColors.ion400, this.size = 6});

  final Color color;
  final double size;

  @override
  State<BeamDots> createState() => _BeamDotsState();
}

class _BeamDotsState extends State<BeamDots> with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1100),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _controller.stop();
      _controller.value = 0;
    } else if (!_controller.isAnimating) {
      _controller.repeat();
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ExcludeSemantics(
      child: AnimatedBuilder(
        animation: _controller,
        builder: (context, _) {
          return Row(
            mainAxisSize: MainAxisSize.min,
            children: List<Widget>.generate(3, (index) {
              final phase = (_controller.value - index * 0.18) % 1.0;
              final wave = (math.sin(phase * math.pi * 2) + 1) / 2;
              return Padding(
                padding: EdgeInsets.symmetric(horizontal: widget.size * 0.4),
                child: Opacity(
                  opacity: 0.35 + 0.65 * wave,
                  child: Transform.translate(
                    offset: Offset(0, -widget.size * 0.5 * wave),
                    child: Container(
                      width: widget.size,
                      height: widget.size,
                      decoration: BoxDecoration(color: widget.color, shape: BoxShape.circle),
                    ),
                  ),
                ),
              );
            }),
          );
        },
      ),
    );
  }
}
