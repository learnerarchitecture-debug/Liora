import 'package:flutter/material.dart';

import '../engine/app_update_controller.dart';
import '../engine/engine_controller.dart';
import '../engine/engine_scope.dart';
import '../engine/models.dart';
import '../platform/app_update.dart';
import '../l10n/gen/app_localizations.dart';
import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import '../widgets/ambient_background.dart';
import '../widgets/buttons.dart';
import '../widgets/cards.dart';
import '../widgets/engine_banner.dart';
import '../widgets/feedback.dart';
import '../widgets/liora_logo.dart';
import 'radar_screen.dart';
import 'receive_screen.dart';
import 'security_screen.dart';
import 'send_screen.dart';
import 'session_screen.dart';
import 'settings_screen.dart';
import 'trusted_screen.dart';

class HomeScreen extends StatelessWidget {
  const HomeScreen({super.key});

  void _push(BuildContext context, Widget screen) {
    Navigator.of(context).push<void>(MaterialPageRoute<void>(builder: (_) => screen));
  }

  Future<void> _refresh(BuildContext context) async {
    final engine = EngineScope.of(context);
    final error = await engine.refreshNow();
    if (error != null && context.mounted) {
      showLioraSnack(context, error, error: true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final engine = EngineScope.of(context);
    final snapshot = engine.snapshot;
    final l10n = AppLocalizations.of(context);
    final showBanner = engine.status != EngineStatus.ready || engine.demoMode;

    return Scaffold(
      body: AmbientBackground(
        child: SafeArea(
          bottom: false,
          child: RefreshIndicator(
            onRefresh: () => _refresh(context),
            color: LioraColors.inkNavy,
            backgroundColor: LioraColors.ion400,
            child: CustomScrollView(
              physics: const AlwaysScrollableScrollPhysics(parent: BouncingScrollPhysics()),
              slivers: <Widget>[
                SliverPadding(
                  padding: const EdgeInsets.fromLTRB(LioraSpacing.screen, 8, LioraSpacing.screen, 40),
                  sliver: SliverList(
                    delegate: SliverChildListDelegate(
                      <Widget>[
                        _HomeHeader(alias: engine.localAlias, onSettings: () => _push(context, const SettingsScreen()), onRadar: () => _push(context, const RadarScreen())),
                        const SizedBox(height: 8),
                        const _Hero(),
                        if (showBanner) ...<Widget>[
                          const SizedBox(height: 20),
                          EngineBanner(controller: engine),
                        ],
                        const _UpdateBadge(),
                        if (!snapshot.isIdle) ...<Widget>[
                          const SizedBox(height: 20),
                          _ActiveSessionCard(snapshot: snapshot),
                        ],
                        const SizedBox(height: 24),
                        _ActionCard(
                          title: l10n.sendFiles,
                          subtitle: 'Choose files, then show a code or scan the receiver',
                          icon: Icons.arrow_upward_rounded,
                          primary: true,
                          onTap: () => _push(context, const SendScreen()),
                        ),
                        const SizedBox(height: 12),
                        _ActionCard(
                          title: l10n.receiveFiles,
                          subtitle: 'Show your code, or scan the sender’s',
                          icon: Icons.arrow_downward_rounded,
                          primary: false,
                          accent: LioraColors.ion400,
                          onTap: () => _push(context, const ReceiveScreen()),
                        ),
                        if (snapshot.trustedReceive.armed) ...<Widget>[
                          const SizedBox(height: 12),
                          InfoCard(
                            icon: Icons.verified_user_outlined,
                            title: snapshot.trustedReceive.persistent
                                ? 'Trusted receive is always on'
                                : 'Trusted receive is armed',
                            message: snapshot.trustedReceive.persistent
                                ? 'Trusted devices on this network can send anytime while Liora is open. '
                                    'You still approve every transfer.'
                                : 'Trusted devices on this network can send for '
                                    '${(snapshot.trustedReceive.expiresInMs / 1000).ceil()}s. '
                                    'It turns off automatically when the app leaves the foreground.',
                            color: LioraColors.ion400,
                            action: TextButton(
                              onPressed: () => _push(context, const TrustedScreen()),
                              child: const Text('Manage trusted'),
                            ),
                          ),
                        ],
                        const SizedBox(height: 16),
                        Row(
                          children: <Widget>[
                            Expanded(
                              child: _QuickLink(
                                title: l10n.quickTrusted,
                                subtitle: snapshot.trustedOnly
                                    ? l10n.trustedOnlyOn
                                    : '${snapshot.trustedDevices.length} device${snapshot.trustedDevices.length == 1 ? '' : 's'}',
                                icon: Icons.verified_user_outlined,
                                tone: LioraColors.ion400,
                                onTap: () => _push(context, const TrustedScreen()),
                              ),
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              child: _QuickLink(
                                title: l10n.quickSecurity,
                                subtitle: l10n.quickSecuritySubtitle,
                                icon: Icons.shield_outlined,
                                tone: LioraColors.iris400,
                                onTap: () => _push(context, const SecurityScreen()),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 28),
                        _PeersSection(peers: snapshot.peers, live: engine.status == EngineStatus.ready),
                        const SizedBox(height: 24),
                        _RadarEntry(onTap: () => _push(context, const RadarScreen())),
                        const SizedBox(height: 30),
                        const TrustStrip(),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _HomeHeader extends StatelessWidget {
  const _HomeHeader({required this.alias, required this.onSettings, required this.onRadar});

  final String alias;
  final VoidCallback onSettings;
  final VoidCallback onRadar;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: <Widget>[
        Flexible(
          child: Align(
            alignment: Alignment.centerLeft,
            child: Tooltip(
              message: 'Edit alias in Settings',
              child: Pressable(
                onTap: onSettings,
                semanticLabel: 'Alias $alias. Opens Settings',
                child: Container(
                  height: 46,
                  padding: const EdgeInsets.fromLTRB(6, 6, 12, 6),
                  decoration: BoxDecoration(
                    color: LioraColors.ink800.withValues(alpha: 0.85),
                    borderRadius: BorderRadius.circular(LioraRadii.pill),
                    border: Border.all(color: LioraColors.hairline),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Container(
                        width: 32,
                        height: 32,
                        decoration: const BoxDecoration(
                          shape: BoxShape.circle,
                          gradient: LioraGradients.beam,
                        ),
                        child: const Icon(Icons.person_rounded, size: 18, color: LioraColors.inkNavy),
                      ),
                      const SizedBox(width: 9),
                      Flexible(
                        child: Text(
                          alias,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: LioraText.label.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Icon(Icons.edit_rounded, size: 14, color: LioraColors.textSecondary),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
        const SizedBox(width: 8),
        RoundIconButton(icon: Icons.radar_rounded, tooltip: 'LAN Radar', onPressed: onRadar),
        const SizedBox(width: 8),
        RoundIconButton(icon: Icons.settings_outlined, tooltip: 'Settings', onPressed: onSettings),
      ],
    );
  }
}

class _Hero extends StatelessWidget {
  const _Hero();

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final parts = l10n.tagline.split('. ');
    final firstPart = parts.length > 1 ? '${parts.first}. ' : l10n.tagline;
    final secondPart = parts.length > 1 ? parts.sublist(1).join('. ') : '';
    return Column(
      children: <Widget>[
        const SizedBox(height: 6),
        const LioraMark(size: 92),
        Transform.translate(
          offset: const Offset(0, -10),
          child: const LioraWordmark(height: 50),
        ),
        Transform.translate(
          offset: const Offset(0, -4),
          child: Column(
            children: <Widget>[
              Text.rich(
                TextSpan(
                  style: LioraText.h2.copyWith(fontSize: 21),
                  children: <InlineSpan>[
                    TextSpan(text: firstPart),
                    if (secondPart.isNotEmpty)
                      TextSpan(text: secondPart, style: const TextStyle(color: LioraColors.ion400)),
                  ],
                ),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 6),
              Text(
                l10n.homeSubtitle,
                textAlign: TextAlign.center,
                style: LioraText.body.copyWith(color: LioraColors.textSecondary),
              ),
              const SizedBox(height: 14),
              const Wrap(
                alignment: WrapAlignment.center,
                spacing: 8,
                runSpacing: 8,
                children: <Widget>[
                  Pill(label: 'Encrypted end to end', icon: Icons.lock_outline_rounded, color: LioraColors.ion400, dense: true),
                  Pill(label: 'Direct over LAN', icon: Icons.wifi_tethering_rounded, color: LioraColors.iris400, dense: true),
                  Pill(label: 'No account', icon: Icons.person_off_outlined, color: LioraColors.sky400, dense: true),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _ActionCard extends StatelessWidget {
  const _ActionCard({
    required this.title,
    required this.subtitle,
    required this.icon,
    required this.primary,
    required this.onTap,
    this.accent,
  });

  final String title;
  final String subtitle;
  final IconData icon;
  final bool primary;
  final VoidCallback onTap;
  final Color? accent;

  @override
  Widget build(BuildContext context) {
    final tone = accent ?? LioraColors.iris400;
    final inner = Container(
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(primary ? 25 : 24),
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: primary
              ? <Color>[
                  LioraColors.iris500.withValues(alpha: 0.20),
                  LioraColors.ink800.withValues(alpha: 0.96),
                  LioraColors.ink900.withValues(alpha: 0.96),
                ]
              : <Color>[
                  LioraColors.ink800.withValues(alpha: 0.88),
                  LioraColors.ink900.withValues(alpha: 0.86),
                ],
        ),
      ),
      child: Row(
        children: <Widget>[
          Container(
            width: 56,
            height: 56,
            decoration: BoxDecoration(
              gradient: primary ? LioraGradients.beam : null,
              color: primary ? null : tone.withValues(alpha: 0.14),
              borderRadius: BorderRadius.circular(18),
              border: Border.all(color: primary ? const Color(0x47FFFFFF) : tone.withValues(alpha: 0.30)),
              boxShadow: primary
                  ? <BoxShadow>[
                      BoxShadow(
                        color: LioraColors.iris500.withValues(alpha: 0.45),
                        blurRadius: 22,
                        spreadRadius: -4,
                        offset: const Offset(0, 8),
                      ),
                    ]
                  : null,
            ),
            child: Icon(icon, size: 28, color: primary ? LioraColors.inkNavy : tone),
          ),
          const SizedBox(width: 15),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(title, style: LioraText.h2.copyWith(fontSize: 21)),
                const SizedBox(height: 3),
                Text(subtitle, style: LioraText.body.copyWith(fontSize: 13.5, height: 1.35)),
              ],
            ),
          ),
          const SizedBox(width: 8),
          Container(
            width: 34,
            height: 34,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: primary ? LioraColors.white.withValues(alpha: 0.10) : LioraColors.white.withValues(alpha: 0.05),
              border: Border.all(color: LioraColors.hairline),
            ),
            child: Icon(Icons.arrow_forward_rounded,
                size: 18,
                color: primary ? LioraColors.inkNavy : LioraColors.textSecondary),
          ),
        ],
      ),
    );

    return Pressable(
      onTap: onTap,
      scale: 0.975,
      semanticLabel: '$title. $subtitle',
      child: primary
          ? Container(
              padding: const EdgeInsets.all(1.3),
              decoration: BoxDecoration(
                gradient: LioraGradients.beam,
                borderRadius: BorderRadius.circular(26.3),
                boxShadow: <BoxShadow>[
                  BoxShadow(
                    color: LioraColors.iris500.withValues(alpha: 0.26),
                    blurRadius: 30,
                    spreadRadius: -8,
                    offset: const Offset(0, 12),
                  ),
                ],
              ),
              child: inner,
            )
          : Container(
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(24),
                border: Border.all(color: LioraColors.hairline),
              ),
              child: inner,
            ),
    );
  }
}

class _ActiveSessionCard extends StatelessWidget {
  const _ActiveSessionCard({required this.snapshot});

  final LioraSnapshot snapshot;

  @override
  Widget build(BuildContext context) {
    final phase = snapshot.phase;
    final IconData icon;
    final String title;
    final String subtitle;
    Color tone = LioraColors.iris400;
    switch (phase) {
      case 'offer':
        icon = Icons.qr_code_2_rounded;
        title = 'Pairing code open';
        subtitle = 'Tap to show your QR and code again';
      case 'manifest_review':
        icon = Icons.fact_check_outlined;
        title = 'Review incoming files';
        subtitle = 'Accept or decline the transfer';
        tone = LioraColors.ion400;
      case 'waiting_accept':
        icon = Icons.hourglass_top_rounded;
        title = 'Waiting for ${snapshot.peerAlias ?? 'the receiver'}';
        subtitle = 'They are reviewing your files';
        tone = LioraColors.sky400;
      case 'transferring':
        icon = Icons.bolt_rounded;
        title = 'Transferring — ${snapshot.progress?.percentInt ?? 0}%';
        subtitle = 'Tap to view live progress';
        tone = LioraColors.ion400;
      case 'paused':
        icon = Icons.pause_circle_outline_rounded;
        title = 'Transfer paused';
        subtitle = 'Tap to resume or cancel';
        tone = LioraColors.solar400;
      case 'reconnecting':
        icon = Icons.sync_rounded;
        title = 'Reconnecting…';
        subtitle = snapshot.reconnectDeadlineMs > 0
            ? 'Resuming where it left off · up to ${(snapshot.reconnectDeadlineMs / 1000).ceil()}s left'
            : 'Resuming where it left off';
        tone = LioraColors.sky400;
      case 'completed':
      case 'declined':
      case 'cancelled':
      case 'failed':
        icon = Icons.task_alt_rounded;
        title = 'Transfer finished';
        subtitle = 'Tap to see the result';
        tone = phase == 'completed' ? LioraColors.ion400 : LioraColors.solar400;
      default:
        icon = Icons.sync_rounded;
        title = 'Connecting…';
        subtitle = 'Securing a direct encrypted channel';
    }

    return Pressable(
      onTap: () {
        if (!SessionScreen.isOpen) {
          Navigator.of(context).push<void>(SessionRoute());
        }
      },
      scale: 0.985,
      semanticLabel: '$title. $subtitle',
      child: LioraCard(
        padding: const EdgeInsets.all(14),
        radius: 22,
        borderColor: tone.withValues(alpha: 0.35),
        child: Row(
          children: <Widget>[
            FileGlyph(icon: icon, color: tone, size: 44),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(title, style: LioraText.label.copyWith(fontSize: 15)),
                  const SizedBox(height: 2),
                  Text(subtitle, style: LioraText.caption),
                ],
              ),
            ),
            Icon(Icons.chevron_right_rounded, color: LioraColors.textSecondary),
          ],
        ),
      ),
    );
  }
}

class _QuickLink extends StatelessWidget {
  const _QuickLink({
    required this.title,
    required this.subtitle,
    required this.icon,
    required this.tone,
    required this.onTap,
  });

  final String title;
  final String subtitle;
  final IconData icon;
  final Color tone;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return LioraCard(
      onTap: onTap,
      padding: const EdgeInsets.all(13),
      radius: 20,
      semanticLabel: '$title. $subtitle',
      child: Row(
        children: <Widget>[
          FileGlyph(icon: icon, color: tone, size: 38),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(title, style: LioraText.label.copyWith(fontSize: 14.5)),
                const SizedBox(height: 2),
                Text(subtitle,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: LioraText.caption),
              ],
            ),
          ),
          Icon(Icons.chevron_right_rounded, size: 18, color: LioraColors.textSecondary),
        ],
      ),
    );
  }
}

class _PeersSection extends StatelessWidget {
  const _PeersSection({required this.peers, required this.live});

  final List<PeerInfo> peers;
  final bool live;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SectionHeader(
          title: 'Nearby devices',
          subtitle: peers.isEmpty ? 'Listening on this network' : '${peers.length} discovered nearby',
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Container(
                width: 8,
                height: 8,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: live ? LioraColors.ion400 : LioraColors.slate500,
                  boxShadow: live
                      ? <BoxShadow>[
                          BoxShadow(color: LioraColors.ion400.withValues(alpha: 0.6), blurRadius: 8, spreadRadius: 1),
                        ]
                      : null,
                ),
              ),
              const SizedBox(width: 6),
              Text(live ? 'Live' : 'Idle', style: LioraText.caption.copyWith(color: live ? LioraColors.ion400 : LioraColors.slate500)),
            ],
          ),
        ),
        const SizedBox(height: 12),
        if (peers.isEmpty)
          const LioraCard(
            padding: EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            child: EmptyState(
              compact: true,
              icon: Icons.wifi_tethering_rounded,
              title: 'No nearby devices yet',
              message: 'Open Liora on another device on the same Wi-Fi or hotspot. It will show up here automatically.',
            ),
          )
        else
          ...peers.map((peer) => Padding(
                padding: const EdgeInsets.only(bottom: 10),
                child: _PeerCard(peer: peer),
              )),
      ],
    );
  }
}

class _PeerCard extends StatelessWidget {
  const _PeerCard({required this.peer});

  final PeerInfo peer;

  @override
  Widget build(BuildContext context) {
    final name = sanitizeDisplayName(peer.name).isEmpty ? 'Liora device' : sanitizeDisplayName(peer.name);
    final initials = name.characters.take(1).toString().toUpperCase();
    final roleLabel = switch (peer.role) {
      'receiver' || 'receiving' => 'Receiving',
      'sender' || 'sending' => 'Sending',
      'pairing' => 'Pairing',
      'available' => 'Available',
      _ => 'Liora device',
    };
    final detailParts = <String>[
      roleLabel,
      if (peer.addresses.isNotEmpty) peer.addresses.first,
      if (peer.ageSecs > 0) 'seen ${peer.ageSecs}s ago',
    ];
    final ready = peer.offer && peer.canPair;
    return LioraCard(
      padding: const EdgeInsets.all(13),
      radius: 20,
      child: Row(
        children: <Widget>[
          Container(
            width: 42,
            height: 42,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(14),
              color: LioraColors.iris500.withValues(alpha: 0.14),
              border: Border.all(color: LioraColors.iris500.withValues(alpha: 0.28)),
            ),
            child: Text(
              initials,
              style: LioraText.h3.copyWith(color: LioraColors.iris400, fontSize: 17),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: LioraText.label.copyWith(fontSize: 15)),
                const SizedBox(height: 2),
                Text(detailParts.join('  ·  '), maxLines: 1, overflow: TextOverflow.ellipsis, style: LioraText.caption),
              ],
            ),
          ),
          const SizedBox(width: 8),
          if (ready)
            const Pill(label: 'Ready with code', icon: Icons.bolt_rounded, color: LioraColors.ion400, dense: true)
          else if (peer.canTrustedReceive)
            const Pill(label: 'Trusted receive', icon: Icons.verified_user_outlined, color: LioraColors.ion400, dense: true)
          else
            Pill(label: roleLabel, color: LioraColors.textSecondary, dense: true),
        ],
      ),
    );
  }
}

class _RadarEntry extends StatelessWidget {
  const _RadarEntry({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return LioraCard(
      onTap: onTap,
      padding: const EdgeInsets.all(15),
      radius: 22,
      semanticLabel: 'LAN Radar. Look, don’t touch. See what is reachable on this network.',
      child: Row(
        children: <Widget>[
          const FileGlyph(icon: Icons.radar_rounded, color: LioraColors.sky400, size: 46),
          const SizedBox(width: 13),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text('LAN Radar', style: LioraText.label.copyWith(fontSize: 15.5)),
                const SizedBox(height: 2),
                Text(
                  'Look, don’t touch. See what’s reachable on this network.',
                  style: LioraText.caption.copyWith(height: 1.35),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          Icon(Icons.chevron_right_rounded, color: LioraColors.textSecondary),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Update available - home badge + one-tap download/install sheet
// ---------------------------------------------------------------------------

/// Home badge shown when the launch check finds a newer release. Rebuilds only
/// itself as the [AppUpdateController] notifies; invisible otherwise.
class _UpdateBadge extends StatelessWidget {
  const _UpdateBadge();

  @override
  Widget build(BuildContext context) {
    final controller = UpdateScope.of(context);
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) {
        final release = controller.release;
        if (!controller.hasUpdate || release == null) return const SizedBox.shrink();
        return Padding(
          padding: const EdgeInsets.only(top: 20),
          child: _UpdateCard(controller: controller, release: release),
        );
      },
    );
  }
}

class _UpdateCard extends StatelessWidget {
  const _UpdateCard({required this.controller, required this.release});

  final AppUpdateController controller;
  final UpdateRelease release;

  @override
  Widget build(BuildContext context) {
    final subtitle = release.title.trim().isEmpty
        ? 'Liora ${release.version} is available'
        : 'Liora ${release.version} - ${release.title}';
    return LioraCard(
      padding: const EdgeInsets.fromLTRB(16, 14, 8, 14),
      color: LioraColors.ion400.withValues(alpha: 0.10),
      borderColor: LioraColors.ion400.withValues(alpha: 0.32),
      onTap: () => showUpdateSheet(context, controller),
      child: Row(
        children: <Widget>[
          const FileGlyph(icon: Icons.system_update_alt_rounded, color: LioraColors.ion400, size: 40),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text('Update available',
                    style: LioraText.label.copyWith(fontSize: 14.5, color: LioraColors.ion300)),
                const SizedBox(height: 2),
                Text(subtitle,
                    style: LioraText.body.copyWith(color: LioraColors.textPrimary),
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis),
              ],
            ),
          ),
          IconButton(
            tooltip: 'Later',
            icon: const Icon(Icons.close_rounded, size: 20),
            color: LioraColors.textSecondary,
            onPressed: controller.dismiss,
          ),
          Icon(Icons.chevron_right_rounded, color: LioraColors.textSecondary),
        ],
      ),
    );
  }
}

/// Opens the release-details sheet with the one-tap download + install action.
void showUpdateSheet(BuildContext context, AppUpdateController controller) {
  showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Colors.transparent,
    builder: (sheetContext) => _UpdateSheet(controller: controller),
  );
}

class _UpdateSheet extends StatelessWidget {
  const _UpdateSheet({required this.controller});

  final AppUpdateController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        color: LioraColors.ink950,
        borderRadius: const BorderRadius.vertical(top: Radius.circular(24)),
      ),
      padding: const EdgeInsets.fromLTRB(20, 18, 20, 18),
      child: SafeArea(
        child: ListenableBuilder(
          listenable: controller,
          builder: (context, _) {
            final release = controller.release;
            final downloading = controller.isDownloading;
            final ready = controller.phase == AppUpdatePhase.readyToInstall;
            final busy = downloading || ready;
            return Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    const FileGlyph(icon: Icons.system_update_alt_rounded, color: LioraColors.ion400, size: 40),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text('Update available',
                              style: LioraText.caption.copyWith(color: LioraColors.ion300)),
                          Text(
                            release == null ? 'New release' : 'Liora ${release.version}',
                            style: LioraText.h3.copyWith(fontSize: 20),
                          ),
                        ],
                      ),
                    ),
                    IconButton(
                      icon: const Icon(Icons.close_rounded),
                      onPressed: busy ? null : () => Navigator.of(context).pop(),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                if (release != null && release.notes.trim().isNotEmpty) ...<Widget>[
                  Container(
                    constraints: const BoxConstraints(maxHeight: 220),
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: LioraColors.ink900.withValues(alpha: 0.6),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: SingleChildScrollView(
                      child: Text(release.notes,
                          style: LioraText.body.copyWith(fontSize: 13, height: 1.45)),
                    ),
                  ),
                  const SizedBox(height: 14),
                ],
                if (controller.errorMessage.isNotEmpty) ...<Widget>[
                  Text(controller.errorMessage,
                      style: LioraText.caption.copyWith(color: LioraColors.solar400)),
                  const SizedBox(height: 10),
                ],
                if (downloading) ...<Widget>[
                  ClipRRect(
                    borderRadius: BorderRadius.circular(8),
                    child: LinearProgressIndicator(
                      value: controller.downloadProgress > 0 ? controller.downloadProgress : null,
                      minHeight: 8,
                      color: LioraColors.ion400,
                      backgroundColor: LioraColors.ink900,
                    ),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    controller.downloadProgress > 0
                        ? 'Downloading... ${(controller.downloadProgress * 100).round()}%'
                        : 'Downloading...',
                    style: LioraText.caption,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 12),
                  SurfaceButton(
                    label: 'Cancel',
                    icon: Icons.close_rounded,
                    onPressed: controller.cancelDownload,
                  ),
                ] else ...<Widget>[
                  BeamButton(
                    label: ready ? 'Opening installer...' : 'Download & install',
                    icon: Icons.download_rounded,
                    busy: ready,
                    onPressed: busy ? null : () => controller.downloadAndInstall(),
                  ),
                ],
                const SizedBox(height: 10),
                Text(
                  'Liora verifies the download with SHA-256 before Android opens its installer; you confirm the install on-device.',
                  style: LioraText.caption.copyWith(height: 1.35),
                  textAlign: TextAlign.center,
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}