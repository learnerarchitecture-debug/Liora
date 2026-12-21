import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../widgets/buttons.dart';

/// What the scanner returns to the caller.
class ScanOutcome {
  const ScanOutcome.uri(this.uri) : enterCodeInstead = false;
  const ScanOutcome.enterCodeInstead()
      : uri = null,
        enterCodeInstead = true;

  final String? uri;
  final bool enterCodeInstead;
}

/// Full-screen QR scanner. Only `liora://` payloads are accepted; camera
/// permission is handled by mobile_scanner and failures fall back to manual
/// code entry.
class ScannerScreen extends StatefulWidget {
  const ScannerScreen({super.key});

  @override
  State<ScannerScreen> createState() => _ScannerScreenState();
}

class _ScannerScreenState extends State<ScannerScreen> {
  late final MobileScannerController _controller = MobileScannerController(
    formats: const <BarcodeFormat>[BarcodeFormat.qrCode],
    detectionSpeed: DetectionSpeed.normal,
    torchEnabled: false,
  );

  bool _handled = false;
  String? _hint;
  Timer? _hintTimer;

  @override
  void dispose() {
    _hintTimer?.cancel();
    _controller.dispose();
    super.dispose();
  }

  Future<void> _finish(ScanOutcome outcome) async {
    if (_handled || !mounted) return;
    setState(() => _handled = true);
    _hintTimer?.cancel();
    try {
      await _controller.stop();
    } catch (_) {
      // The controller may not have started (e.g. camera denied); popping still works.
    }
    if (mounted) Navigator.of(context).pop(outcome);
  }

  void _onDetect(BarcodeCapture capture) {
    if (_handled) return;
    for (final barcode in capture.barcodes) {
      final raw = barcode.rawValue?.trim();
      if (raw == null || raw.isEmpty) continue;
      if (raw.toLowerCase().startsWith('liora://')) {
        HapticFeedback.lightImpact();
        _finish(ScanOutcome.uri(raw));
        return;
      }
      _showInvalidHint();
    }
  }

  void _showInvalidHint() {
    if (_hint != null) return;
    setState(() => _hint = 'That isn’t a Liora pairing code.');
    _hintTimer?.cancel();
    _hintTimer = Timer(const Duration(milliseconds: 2600), () {
      if (mounted) setState(() => _hint = null);
    });
  }

  void _enterCodeInstead() => _finish(const ScanOutcome.enterCodeInstead());

  Future<void> _retryCamera() async {
    try {
      await _controller.start();
    } catch (_) {
      // The error builder stays visible and manual code entry remains available.
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          MobileScanner(
            controller: _controller,
            onDetect: _onDetect,
            fit: BoxFit.cover,
            placeholderBuilder: (context) => const ColoredBox(
              color: Color(0xFF03050B),
              child: Center(
                child: SizedBox(
                  width: 28,
                  height: 28,
                  child: CircularProgressIndicator(strokeWidth: 2.4, color: LioraColors.ion400),
                ),
              ),
            ),
            errorBuilder: (context, error) => _CameraErrorView(
              error: error,
              onEnterCode: _enterCodeInstead,
              onRetry: _retryCamera,
              onClose: () => Navigator.of(context).maybePop(),
            ),
          ),
          if (!_handled)
            _ScannerOverlay(
              hint: _hint,
              onEnterCode: _enterCodeInstead,
            ),
          // Top bar
          Positioned(
            top: 0,
            left: 0,
            right: 0,
            child: DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: <Color>[Colors.black.withValues(alpha: 0.72), Colors.black.withValues(alpha: 0)],
                ),
              ),
              child: SafeArea(
                bottom: false,
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
                  child: Row(
                    children: <Widget>[
                      RoundIconButton(
                        icon: Icons.close_rounded,
                        tooltip: 'Close scanner',
                        onPressed: () => Navigator.of(context).maybePop(),
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Text('Scan QR code', style: LioraText.h3.copyWith(color: LioraColors.white)),
                      ),
                      ValueListenableBuilder<MobileScannerState>(
                        valueListenable: _controller,
                        builder: (context, state, _) {
                          final on = state.torchState == TorchState.on;
                          final unavailable = state.torchState == TorchState.unavailable;
                          return RoundIconButton(
                            icon: on ? Icons.flash_on_rounded : Icons.flash_off_rounded,
                            iconColor: on ? LioraColors.ion400 : LioraColors.textPrimary,
                            tooltip: on ? 'Turn torch off' : 'Turn torch on',
                            onPressed: unavailable ? null : () => _controller.toggleTorch(),
                          );
                        },
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ScannerOverlay extends StatefulWidget {
  const _ScannerOverlay({required this.hint, required this.onEnterCode});

  final String? hint;
  final VoidCallback onEnterCode;

  @override
  State<_ScannerOverlay> createState() => _ScannerOverlayState();
}

class _ScannerOverlayState extends State<_ScannerOverlay> with SingleTickerProviderStateMixin {
  late final AnimationController _line = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1600),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _line.stop();
      _line.value = 0.5;
    } else if (!_line.isAnimating) {
      _line.repeat();
    }
  }

  @override
  void dispose() {
    _line.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = constraints.maxWidth;
        final height = constraints.maxHeight;
        final frameSize = math.min(width * 0.72, 268.0);
        final frame = Rect.fromCenter(
          center: Offset(width / 2, height * 0.40),
          width: frameSize,
          height: frameSize,
        );
        return Stack(
          children: <Widget>[
            Positioned.fill(
              child: AnimatedBuilder(
                animation: _line,
                builder: (context, _) {
                  return CustomPaint(
                    painter: _ScanMaskPainter(
                      frame: frame,
                      lineProgress: _line.value,
                      reduceMotion: MediaQuery.disableAnimationsOf(context),
                    ),
                  );
                },
              ),
            ),
            Positioned(
              top: frame.top - 48,
              left: 20,
              right: 20,
              child: Center(
                child: AnimatedSlide(
                  offset: widget.hint == null ? const Offset(0, 0.2) : Offset.zero,
                  duration: const Duration(milliseconds: 180),
                  child: AnimatedOpacity(
                    opacity: widget.hint == null ? 0 : 1,
                    duration: const Duration(milliseconds: 180),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
                      decoration: BoxDecoration(
                        color: LioraColors.ink900.withValues(alpha: 0.92),
                        borderRadius: BorderRadius.circular(999),
                        border: Border.all(color: LioraColors.warning.withValues(alpha: 0.5)),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          const Icon(Icons.error_outline_rounded, size: 16, color: LioraColors.warning),
                          const SizedBox(width: 7),
                          Flexible(
                            child: Text(
                              widget.hint ?? '',
                              style: LioraText.caption.copyWith(color: LioraColors.textPrimary),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: Container(
                margin: const EdgeInsets.fromLTRB(14, 0, 14, 14),
                padding: const EdgeInsets.fromLTRB(18, 16, 18, 14),
                decoration: BoxDecoration(
                  color: LioraColors.ink900.withValues(alpha: 0.94),
                  borderRadius: BorderRadius.circular(24),
                  border: Border.all(color: LioraColors.hairline),
                ),
                child: SafeArea(
                  top: false,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Row(
                        children: <Widget>[
                          Container(
                            width: 36,
                            height: 36,
                            decoration: BoxDecoration(
                              color: LioraColors.iris500.withValues(alpha: 0.16),
                              borderRadius: BorderRadius.circular(12),
                            ),
                            child: const Icon(Icons.qr_code_scanner_rounded, color: LioraColors.iris400, size: 20),
                          ),
                          const SizedBox(width: 12),
                          Expanded(
                            child: Text('Scan the code on the other device', style: LioraText.h3.copyWith(fontSize: 16)),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Text(
                        'Open Liora on the other device and show its QR. Only Liora pairing codes are accepted.',
                        style: LioraText.body.copyWith(fontSize: 13.5, height: 1.4),
                      ),
                      const SizedBox(height: 14),
                      SurfaceButton(
                        label: 'Enter code instead',
                        icon: Icons.keyboard_alt_outlined,
                        height: 48,
                        onPressed: widget.onEnterCode,
                      ),
                      const SizedBox(height: 10),
                      Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: <Widget>[
                          const Icon(Icons.lock_outline_rounded, size: 13, color: LioraColors.slate500),
                          const SizedBox(width: 5),
                          Flexible(
                            child: Text(
                              'Frames are read on this device and never saved.',
                              style: LioraText.caption.copyWith(color: LioraColors.slate500),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _ScanMaskPainter extends CustomPainter {
  _ScanMaskPainter({required this.frame, required this.lineProgress, required this.reduceMotion});

  final Rect frame;
  final double lineProgress;
  final bool reduceMotion;

  @override
  void paint(Canvas canvas, Size size) {
    final rrect = RRect.fromRectAndRadius(frame, const Radius.circular(26));
    // Dim everything outside the rounded cutout.
    final overlay = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()..addRRect(rrect),
    );
    canvas.drawPath(overlay, Paint()..color = Colors.black.withValues(alpha: 0.56));

    // Soft frame border.
    canvas.drawRRect(
      rrect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2
        ..color = LioraColors.white.withValues(alpha: 0.22),
    );

    // Corner brackets.
    const bracket = 30.0;
    final gradient = const LinearGradient(
      begin: Alignment.topLeft,
      end: Alignment.bottomRight,
      colors: <Color>[LioraColors.iris400, LioraColors.sky400, LioraColors.ion400],
    );
    final bracketPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3.6
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..shader = gradient.createShader(frame);
    final r = frame;
    final path = Path()
      // top-left
      ..moveTo(r.left, r.top + bracket)
      ..lineTo(r.left, r.top + 14)
      ..arcToPoint(Offset(r.left + 14, r.top), radius: const Radius.circular(14))
      ..lineTo(r.left + bracket, r.top)
      // top-right
      ..moveTo(r.right - bracket, r.top)
      ..lineTo(r.right - 14, r.top)
      ..arcToPoint(Offset(r.right, r.top + 14), radius: const Radius.circular(14))
      ..lineTo(r.right, r.top + bracket)
      // bottom-right
      ..moveTo(r.right, r.bottom - bracket)
      ..lineTo(r.right, r.bottom - 14)
      ..arcToPoint(Offset(r.right - 14, r.bottom), radius: const Radius.circular(14))
      ..lineTo(r.right - bracket, r.bottom)
      // bottom-left
      ..moveTo(r.left + bracket, r.bottom)
      ..lineTo(r.left + 14, r.bottom)
      ..arcToPoint(Offset(r.left, r.bottom - 14), radius: const Radius.circular(14))
      ..lineTo(r.left, r.bottom - bracket);
    canvas.drawPath(path, bracketPaint);

    // Animated scan line, clipped to the frame.
    final travel = reduceMotion ? 0.5 : Curves.easeInOut.transform(lineProgress);
    final y = frame.top + 18 + (frame.height - 36) * travel;
    canvas.save();
    canvas.clipRRect(rrect);
    final lineRect = Rect.fromLTWH(frame.left + 12, y - 28, frame.width - 24, 56);
    canvas.drawRect(
      lineRect,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[
            LioraColors.ion400.withValues(alpha: 0),
            LioraColors.ion400.withValues(alpha: 0.22),
            LioraColors.ion400.withValues(alpha: 0),
          ],
        ).createShader(lineRect),
    );
    final line = Rect.fromLTWH(frame.left + 22, y - 1.25, frame.width - 44, 2.5);
    canvas.drawRRect(
      RRect.fromRectAndRadius(line, const Radius.circular(2)),
      Paint()
        ..shader = const LinearGradient(
          colors: <Color>[LioraColors.iris500, LioraColors.sky400, LioraColors.ion400],
        ).createShader(line),
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _ScanMaskPainter oldDelegate) =>
      oldDelegate.frame != frame ||
      oldDelegate.lineProgress != lineProgress ||
      oldDelegate.reduceMotion != reduceMotion;
}

class _CameraErrorView extends StatelessWidget {
  const _CameraErrorView({
    required this.error,
    required this.onEnterCode,
    required this.onRetry,
    required this.onClose,
  });

  final MobileScannerException error;
  final VoidCallback onEnterCode;
  final VoidCallback onRetry;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    final denied = error.errorCode == MobileScannerErrorCode.permissionDenied;
    final detail = error.errorDetails?.message;
    return ColoredBox(
      color: const Color(0xFF03050B),
      child: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(24, 72, 24, 24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Container(
                  width: 72,
                  height: 72,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: LioraColors.warning.withValues(alpha: 0.12),
                    border: Border.all(color: LioraColors.warning.withValues(alpha: 0.3)),
                  ),
                  child: Icon(
                    denied ? Icons.no_photography_outlined : Icons.videocam_off_outlined,
                    color: LioraColors.warning,
                    size: 32,
                  ),
                ),
                const SizedBox(height: 18),
                Text(
                  denied ? 'Camera access needed' : 'Camera unavailable',
                  textAlign: TextAlign.center,
                  style: LioraText.h2,
                ),
                const SizedBox(height: 8),
                Text(
                  denied
                      ? 'Allow camera access in system settings to scan QR codes — or type the 8-character code shown on the other device instead.'
                      : 'The camera could not be started on this device. You can still pair by typing the 8-character code shown on the other device.',
                  textAlign: TextAlign.center,
                  style: LioraText.body,
                ),
                if (detail != null && detail.trim().isNotEmpty) ...<Widget>[
                  const SizedBox(height: 8),
                  Text(detail, textAlign: TextAlign.center, style: LioraText.mono.copyWith(fontSize: 11)),
                ],
                const SizedBox(height: 22),
                BeamButton(
                  label: 'Enter code instead',
                  icon: Icons.keyboard_alt_outlined,
                  onPressed: onEnterCode,
                ),
                const SizedBox(height: 10),
                Row(
                  children: <Widget>[
                    Expanded(
                      child: SurfaceButton(
                        label: 'Try camera again',
                        icon: Icons.refresh_rounded,
                        onPressed: onRetry,
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: SurfaceButton(
                        label: 'Close',
                        icon: Icons.close_rounded,
                        onPressed: onClose,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
