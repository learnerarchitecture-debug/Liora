import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../engine/models.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/engine_banner.dart';
import '../widgets/feedback.dart';
import '../widgets/indicators.dart';
import 'send_screen.dart';

/// LAN Radar: passive reachability view of the local network. "Look, don't touch."
class RadarScreen extends StatefulWidget {
  const RadarScreen({super.key});

  @override
  State<RadarScreen> createState() => _RadarScreenState();
}

class _RadarScreenState extends State<RadarScreen> {
  bool _starting = false;

  Future<void> _startScan() async {
    if (_starting) return;
    final engine = EngineScope.of(context);
    setState(() => _starting = true);
    final error = await engine.radarScan();
    if (!mounted) return;
    setState(() => _starting = false);
    if (error != null) showLioraSnack(context, error, error: true);
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final radar = engine.snapshot.radar;
    final ready = engine.status == EngineStatus.ready;
    final scanning = radar.scanning || _starting;
    final started = radar.total > 0 || radar.hosts.isNotEmpty || radar.probed > 0;
    // Discovered Liora devices advertise an alias + LAN addresses; map each
    // address to its name so reachable devices can be labelled in the scan.
    final peerNames = <String, String>{
      for (final p in engine.snapshot.peers)
        for (final a in p.addresses) a: p.name,
    };
    final lioraPeers = engine.snapshot.peers;

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          child: Column(
            children: <Widget>[
              const ScreenHeader(title: 'LAN Radar', subtitle: 'See what is nearby — without touching it'),
              Expanded(
                child: ListView(
                  padding: const EdgeInsets.fromLTRB(LioraSpacing.screen, 8, LioraSpacing.screen, 36),
                  children: <Widget>[
                    const InfoCard(
                      icon: Icons.visibility_outlined,
                      color: LioraColors.ion400,
                      title: 'Look, don’t touch.',
                      message: 'Liora only checks whether devices on this network are reachable. It reads nothing — no files, names, or data. Scan only networks you own or are allowed to check.',
                    ),
                    if (engine.status != EngineStatus.ready) ...<Widget>[
                      const SizedBox(height: 12),
                      EngineBanner(controller: engine),
                    ],
                    const SizedBox(height: 16),
                    _RadarCanvas(radar: radar, scanning: scanning && ready),
                    const SizedBox(height: 16),

                    // Interface + progress
                    if (radar.iface.isNotEmpty || radar.cidr.isNotEmpty)
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: <Widget>[
                          if (radar.iface.isNotEmpty)
                            Pill(icon: Icons.wifi_rounded, label: sanitizeDisplayName(radar.iface), color: LioraColors.sky400),
                          if (radar.cidr.isNotEmpty)
                            Pill(icon: Icons.lan_outlined, label: radar.cidr, color: LioraColors.iris400),
                        ],
                      ),
                    if (radar.iface.isNotEmpty || radar.cidr.isNotEmpty) const SizedBox(height: 14),
                    if (started) ...<Widget>[
                      BeamProgressBar(
                        value: radar.fraction,
                        active: scanning,
                        semanticLabel: 'Radar scan progress',
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: <Widget>[
                          Expanded(
                            child: Text(
                              scanning
                                  ? 'Checking ${formatCount(radar.probed)} of ${formatCount(radar.total)} addresses…'
                                  : 'Checked ${formatCount(radar.probed)} of ${formatCount(radar.total)} addresses',
                              style: LioraText.caption,
                            ),
                          ),
                          Text(
                            '${(radar.fraction * 100).round()}%',
                            style: LioraText.monoStrong.copyWith(fontSize: 12, color: LioraColors.ion400),
                          ),
                        ],
                      ),
                      const SizedBox(height: 14),
                    ],
                    BeamButton(
                      label: scanning ? 'Scanning…' : (started ? 'Scan again' : 'Scan network'),
                      icon: Icons.radar_rounded,
                      busy: scanning,
                      onPressed: ready ? _startScan : null,
                    ),
                    const SizedBox(height: 10),
                    Text(
                      'Liora sends a few tiny connection probes and waits for answers. Nothing is downloaded, opened or exploited.',
                      textAlign: TextAlign.center,
                      style: LioraText.caption,
                    ),
                    const SizedBox(height: 22),

                    // Nearby Liora devices (discovered via LAN broadcasts). These
                    // advertise an alias + LAN address, so name + IP are shown.
                    if (lioraPeers.isNotEmpty) ...<Widget>[
                      SectionHeader(
                        title: 'Liora devices nearby',
                        subtitle: '${lioraPeers.length} running Liora on this network',
                      ),
                      const SizedBox(height: 12),
                      ...lioraPeers.map((p) => Padding(
                            padding: const EdgeInsets.only(bottom: 10),
                            child: LioraCard(
                              padding: const EdgeInsets.all(14),
                              radius: 20,
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: <Widget>[
                                  Row(
                                    children: <Widget>[
                                      FileGlyph(
                                          icon: Icons.bolt_rounded,
                                          color: LioraColors.ion400,
                                          size: 40),
                                      const SizedBox(width: 12),
                                      Expanded(
                                        child: Column(
                                          crossAxisAlignment: CrossAxisAlignment.start,
                                          children: <Widget>[
                                            Text(sanitizeDisplayName(p.name),
                                                style: LioraText.label.copyWith(fontSize: 15)),
                                            const SizedBox(height: 2),
                                            Text(
                                              p.addresses.isEmpty
                                                  ? 'Address hidden'
                                                  : '${p.addresses.join(' · ')}  ·  port ${p.port}',
                                              style: LioraText.caption,
                                              maxLines: 2,
                                              overflow: TextOverflow.ellipsis,
                                            ),
                                          ],
                                        ),
                                      ),
                                      if (p.canTrustedReceive)
                                        const Pill(
                                            label: 'Ready',
                                            icon: Icons.verified_user_outlined,
                                            color: LioraColors.ion400,
                                            dense: true),
                                    ],
                                  ),
                                  const SizedBox(height: 10),
                                  // Quick connect: jump straight to the send flow
                                  // for this device (pick files, then it joins this
                                  // peer over trusted/QR — no need to find it first).
                                  SurfaceButton(
                                    label: p.canTrustedReceive
                                        ? 'Send files to this device'
                                        : 'Send files',
                                    icon: Icons.send_rounded,
                                    height: 44,
                                    onPressed: () => Navigator.of(context).push<void>(
                                      MaterialPageRoute<void>(
                                          builder: (_) => const SendScreen()),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          )),
                      const SizedBox(height: 22),
                    ],

                    if (radar.error != null && radar.error!.trim().isNotEmpty) ...<Widget>[
                      InfoCard(
                        icon: Icons.info_outline_rounded,
                        color: LioraColors.warning,
                        title: 'Some addresses did not respond',
                        message: radar.error!,
                      ),
                      const SizedBox(height: 16),
                    ],

                    // Hosts
                    if (radar.hosts.isNotEmpty) ...<Widget>[
                      SectionHeader(
                        title: 'Reachable devices',
                        subtitle: '${radar.hosts.length} responded on this network',
                        trailing: scanning
                            ? const SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(strokeWidth: 2.2),
                              )
                            : null,
                      ),
                      const SizedBox(height: 12),
                      ...radar.hosts.map((host) => Padding(
                            padding: const EdgeInsets.only(bottom: 10),
                            child: _HostCard(host: host, lioraName: peerNames[host.ip]),
                          )),
                    ] else if (!scanning)
                      EmptyState(
                        icon: Icons.radar_rounded,
                        title: started ? 'No devices answered' : 'Nothing scanned yet',
                        message: started
                            ? 'Only this device is visible. Your Wi-Fi may block device-to-device traffic (guest network or AP isolation). Try a hotspot or another network.'
                            : 'Tap “Scan network” to see which devices are reachable on your Wi-Fi or hotspot.',
                      )
                    else
                      Padding(
                        padding: const EdgeInsets.symmetric(vertical: 18),
                        child: Column(
                          children: <Widget>[
                            const BeamDots(color: LioraColors.ion400),
                            const SizedBox(height: 10),
                            Text('Probing the local network…', style: TextStyle(color: LioraColors.textSecondary, fontSize: 13)),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _HostCard extends StatelessWidget {
  const _HostCard({required this.host, this.lioraName});

  final RadarHost host;

  /// Alias advertised by this device when it runs Liora (matched by IP).
  final String? lioraName;

  IconData get _icon {
    final hints = host.hints.join(' ').toLowerCase();
    if (hints.contains('gateway') || hints.contains('router')) return Icons.router_outlined;
    if (hints.contains('phone') || hints.contains('mobile')) return Icons.smartphone_outlined;
    if (hints.contains('printer')) return Icons.print_outlined;
    if (hints.contains('tv') || hints.contains('media') || hints.contains('cast')) return Icons.tv_outlined;
    if (hints.contains('desktop') || hints.contains('file') || hints.contains('computer') || hints.contains('laptop')) {
      return Icons.computer_outlined;
    }
    return Icons.devices_other_outlined;
  }

  bool get _lioraReady => host.hints.any((h) => h.toLowerCase().contains('liora'));

  @override
  Widget build(BuildContext context) {
    final accent = _lioraReady ? LioraColors.ion400 : LioraColors.sky400;
    return LioraCard(
      padding: const EdgeInsets.all(14),
      radius: 20,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              FileGlyph(icon: _icon, color: accent, size: 40),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    if (lioraName != null && lioraName!.isNotEmpty)
                      Text(sanitizeDisplayName(lioraName!),
                          style: LioraText.label.copyWith(fontSize: 15))
                    else
                      Text(sanitizeDisplayName(host.ip), style: LioraText.monoStrong.copyWith(fontSize: 15)),
                    const SizedBox(height: 2),
                    Text(
                      lioraName != null && lioraName!.isNotEmpty
                          ? '${host.ip}${host.hints.isEmpty ? '' : ' · ${host.hints.map(sanitizeDisplayName).join(' · ')}'}'
                          : (host.hints.isEmpty ? 'Unknown device' : host.hints.map(sanitizeDisplayName).join(' · ')),
                      style: LioraText.caption,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ],
                ),
              ),
              if (_lioraReady || (lioraName != null && lioraName!.isNotEmpty))
                const Pill(label: 'Liora', icon: Icons.bolt_rounded, color: LioraColors.ion400, dense: true),
            ],
          ),
          if (host.openPorts.isNotEmpty) ...<Widget>[
            const SizedBox(height: 10),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              children: host.openPorts
                  .map((port) => Pill(label: 'Port $port', color: LioraColors.textSecondary, dense: true))
                  .toList(growable: false),
            ),
          ],
        ],
      ),
    );
  }
}

class _RadarCanvas extends StatefulWidget {
  const _RadarCanvas({required this.radar, required this.scanning});

  final RadarInfo radar;
  final bool scanning;

  @override
  State<_RadarCanvas> createState() => _RadarCanvasState();
}

class _RadarCanvasState extends State<_RadarCanvas> with SingleTickerProviderStateMixin {
  late final AnimationController _sweep = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 2400),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(covariant _RadarCanvas oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.scanning != widget.scanning) _sync();
  }

  void _sync() {
    final reduceMotion = MediaQuery.disableAnimationsOf(context);
    if (widget.scanning && !reduceMotion) {
      if (!_sweep.isAnimating) _sweep.repeat();
    } else {
      _sweep.stop();
      _sweep.value = 0;
    }
  }

  @override
  void dispose() {
    _sweep.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ExcludeSemantics(
      child: Container(
        height: 252,
        decoration: BoxDecoration(
          color: LioraColors.ink900.withValues(alpha: 0.66),
          borderRadius: BorderRadius.circular(24),
          border: Border.all(color: LioraColors.hairline),
        ),
        clipBehavior: Clip.antiAlias,
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            AnimatedBuilder(
              animation: _sweep,
              builder: (context, _) {
                return CustomPaint(
                  painter: _RadarPainter(
                    hosts: widget.radar.hosts,
                    scanning: widget.scanning,
                    sweepAngle: _sweep.value * math.pi * 2,
                  ),
                );
              },
            ),
            Positioned(
              left: 0,
              right: 0,
              bottom: 12,
              child: Center(
                child: Pill(
                  label: widget.radar.hosts.isEmpty
                      ? 'This device'
                      : 'This device  ·  ${widget.radar.hosts.length} reachable',
                  icon: Icons.my_location_rounded,
                  color: LioraColors.iris400,
                  dense: true,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _RadarPainter extends CustomPainter {
  _RadarPainter({required this.hosts, required this.scanning, required this.sweepAngle});

  final List<RadarHost> hosts;
  final bool scanning;
  final double sweepAngle;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2 - 8);
    final maxRadius = math.min(size.width, size.height) / 2 - 22;
    if (maxRadius <= 0) return;

    // Concentric range rings.
    final ringPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.1
      ..color = LioraColors.white.withValues(alpha: 0.08);
    for (final factor in const <double>[0.36, 0.66, 1.0]) {
      canvas.drawCircle(center, maxRadius * factor, ringPaint);
    }
    final crossPaint = Paint()
      ..strokeWidth = 1
      ..color = LioraColors.white.withValues(alpha: 0.045);
    canvas.drawLine(Offset(center.dx - maxRadius, center.dy), Offset(center.dx + maxRadius, center.dy), crossPaint);
    canvas.drawLine(Offset(center.dx, center.dy - maxRadius), Offset(center.dx, center.dy + maxRadius), crossPaint);

    // Sweep wedge (only while scanning).
    if (scanning) {
      final rect = Rect.fromCircle(center: center, radius: maxRadius);
      final sweepPaint = Paint()
        ..shader = SweepGradient(
          colors: <Color>[
            LioraColors.ion400.withValues(alpha: 0.0),
            LioraColors.ion400.withValues(alpha: 0.0),
            LioraColors.ion400.withValues(alpha: 0.26),
          ],
          stops: const <double>[0.0, 0.72, 1.0],
          transform: GradientRotation(sweepAngle),
        ).createShader(rect);
      canvas.drawCircle(center, maxRadius, sweepPaint);
      final edge = Offset(
        center.dx + math.cos(sweepAngle) * maxRadius,
        center.dy + math.sin(sweepAngle) * maxRadius,
      );
      final edgePaint = Paint()
        ..color = LioraColors.ion400.withValues(alpha: 0.65)
        ..strokeWidth = 1.6
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(center, edge, edgePaint);
    }

    // Host nodes placed deterministically by IP hash (decorative, not geolocation).
    for (var i = 0; i < hosts.length; i++) {
      final host = hosts[i];
      final hash = _stableHash(host.ip) + i * 97;
      final angle = (hash % 360) * math.pi / 180;
      final ringFactor = const <double>[0.42, 0.72, 0.95][hash % 3];
      final radius = maxRadius * ringFactor;
      final position = Offset(center.dx + math.cos(angle) * radius, center.dy + math.sin(angle) * radius);
      final liora = host.hints.any((h) => h.toLowerCase().contains('liora'));
      final color = liora ? LioraColors.ion400 : LioraColors.sky400;
      canvas.drawCircle(position, 11, Paint()..color = color.withValues(alpha: 0.16));
      canvas.drawCircle(position, 6.5, Paint()..color = color.withValues(alpha: 0.28));
      canvas.drawCircle(position, 3.6, Paint()..color = color);
    }

    // Center: "this device" seal.
    canvas.drawCircle(center, 19, Paint()..color = LioraColors.iris500.withValues(alpha: 0.22));
    final arcPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.6
      ..strokeCap = StrokeCap.round
      ..color = LioraColors.iris400;
    canvas.drawArc(Rect.fromCircle(center: center, radius: 12), -math.pi * 0.62, math.pi * 0.82, false, arcPaint);
    canvas.drawArc(Rect.fromCircle(center: center, radius: 12), math.pi * 0.38, math.pi * 0.82, false, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.6
      ..strokeCap = StrokeCap.round
      ..color = LioraColors.ion400);
    // Four-point spark.
    final spark = Path();
    const outer = 7.0;
    const inner = 2.2;
    for (var i = 0; i < 8; i++) {
      final r = i.isEven ? outer : inner;
      final a = -math.pi / 2 + i * math.pi / 4;
      final p = Offset(center.dx + math.cos(a) * r, center.dy + math.sin(a) * r);
      if (i == 0) {
        spark.moveTo(p.dx, p.dy);
      } else {
        spark.lineTo(p.dx, p.dy);
      }
    }
    spark.close();
    canvas.drawPath(spark, Paint()..color = LioraColors.white);
  }

  int _stableHash(String value) {
    var hash = 2166136261;
    for (final unit in value.codeUnits) {
      hash ^= unit;
      hash = (hash * 16777619) & 0x7fffffff;
    }
    return hash;
  }

  @override
  bool shouldRepaint(covariant _RadarPainter oldDelegate) =>
      oldDelegate.scanning != scanning ||
      oldDelegate.sweepAngle != sweepAngle ||
      oldDelegate.hosts.length != hosts.length;
}
