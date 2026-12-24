import 'package:flutter/material.dart';

import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';
import '../utils/format.dart';
import 'buttons.dart';

/// Standard raised card: navy surface, 24 dp radius, hairline border.
class LioraCard extends StatelessWidget {
  const LioraCard({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(20),
    this.radius = LioraRadii.lg,
    this.color,
    this.borderColor,
    this.gradient,
    this.onTap,
    this.semanticLabel,
  });

  final Widget child;
  final EdgeInsetsGeometry padding;
  final double radius;
  final Color? color;
  final Color? borderColor;
  final Gradient? gradient;
  final VoidCallback? onTap;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    final decoration = BoxDecoration(
      color: gradient == null ? (color ?? LioraColors.ink800.withValues(alpha: 0.78)) : null,
      gradient: gradient,
      borderRadius: BorderRadius.circular(radius),
      border: Border.all(color: borderColor ?? LioraColors.hairline),
    );
    final content = Container(
      decoration: decoration,
      padding: padding,
      child: child,
    );
    if (onTap == null) return content;
    return Pressable(
      onTap: onTap,
      scale: 0.985,
      semanticLabel: semanticLabel,
      child: content,
    );
  }
}

/// Compact status/category pill with icon + text (never color alone).
class Pill extends StatelessWidget {
  const Pill({
    super.key,
    required this.label,
    this.icon,
    this.color,
    this.dense = false,
    this.filled = true,
  });

  final String label;
  final IconData? icon;
  final Color? color;
  final bool dense;
  final bool filled;

  @override
  Widget build(BuildContext context) {
    final color = this.color ?? LioraColors.textSecondary;
    return Container(
      padding: EdgeInsets.symmetric(horizontal: dense ? 9 : 11, vertical: dense ? 5 : 6),
      decoration: BoxDecoration(
        color: filled ? color.withValues(alpha: 0.11) : Colors.transparent,
        borderRadius: BorderRadius.circular(LioraRadii.pill),
        border: Border.all(color: color.withValues(alpha: filled ? 0.30 : 0.22)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          if (icon != null) ...<Widget>[
            Icon(icon, size: dense ? 13 : 15, color: color),
            const SizedBox(width: 5),
          ],
          Text(
            label,
            style: LioraText.caption.copyWith(
              color: color,
              fontSize: dense ? 11.5 : 12.5,
              fontWeight: FontWeight.w700,
              height: 1.25,
            ),
          ),
        ],
      ),
    );
  }
}

/// Tonal callout / warning / info card with icon, title, body and optional child/action.
class InfoCard extends StatelessWidget {
  const InfoCard({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    this.color = LioraColors.sky400,
    this.child,
    this.action,
  });

  final IconData icon;
  final String title;
  final String message;
  final Color color;
  final Widget? child;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.09),
        borderRadius: BorderRadius.circular(20),
        border: Border.all(color: color.withValues(alpha: 0.30)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Container(
                width: 36,
                height: 36,
                decoration: BoxDecoration(
                  color: color.withValues(alpha: 0.16),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: Icon(icon, color: color, size: 20),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(title, style: LioraText.label.copyWith(color: color, fontSize: 15)),
                    const SizedBox(height: 3),
                    Text(
                      message,
                      style: LioraText.body.copyWith(color: LioraColors.textPrimary.withValues(alpha: 0.86)),
                    ),
                  ],
                ),
              ),
            ],
          ),
          if (child != null) ...<Widget>[const SizedBox(height: 12), child!],
          if (action != null) ...<Widget>[const SizedBox(height: 10), Align(alignment: Alignment.centerLeft, child: action!)],
        ],
      ),
    );
  }
}

class SectionHeader extends StatelessWidget {
  const SectionHeader({super.key, required this.title, this.trailing, this.subtitle});

  final String title;
  final String? subtitle;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: <Widget>[
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(title, style: LioraText.h3.copyWith(fontSize: 17)),
              if (subtitle != null) ...<Widget>[
                const SizedBox(height: 2),
                Text(subtitle!, style: LioraText.caption),
              ],
            ],
          ),
        ),
        ?trailing,
      ],
    );
  }
}

/// Top bar for secondary screens: back button, title/subtitle, optional trailing.
class ScreenHeader extends StatelessWidget {
  const ScreenHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.trailing,
    this.onBack,
  });

  final String title;
  final String? subtitle;
  final Widget? trailing;
  final VoidCallback? onBack;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(LioraSpacing.screen, 8, LioraSpacing.screen, 8),
      child: Row(
        children: <Widget>[
          RoundIconButton(
            icon: Icons.arrow_back_rounded,
            tooltip: 'Back',
            onPressed: onBack ?? () => Navigator.of(context).maybePop(),
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(title, style: LioraText.h2, maxLines: 1, overflow: TextOverflow.ellipsis),
                if (subtitle != null)
                  Text(subtitle!, style: LioraText.caption, maxLines: 1, overflow: TextOverflow.ellipsis),
              ],
            ),
          ),
          if (trailing != null) ...<Widget>[const SizedBox(width: 8), trailing!],
        ],
      ),
    );
  }
}

/// Rounded category glyph used in file rows and result lists.
class FileGlyph extends StatelessWidget {
  const FileGlyph({
    super.key,
    required this.icon,
    this.color = LioraColors.iris400,
    this.size = 42,
    this.danger = false,
  });

  final IconData icon;
  final Color color;
  final double size;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final tone = danger ? LioraColors.warning : color;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: tone.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(size * 0.3),
        border: Border.all(color: tone.withValues(alpha: 0.22)),
      ),
      child: Icon(icon, size: size * 0.48, color: tone),
    );
  }
}

/// File row: category glyph, sanitized name, metadata line, optional trailing.
class FileTile extends StatelessWidget {
  const FileTile({
    super.key,
    required this.name,
    required this.icon,
    this.meta,
    this.metaColor,
    this.trailing,
    this.onTap,
    this.danger = false,
    this.iconColor = LioraColors.iris400,
    this.padding = const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
  });

  final String name;
  final IconData icon;
  final String? meta;
  final Color? metaColor;
  final Widget? trailing;
  final VoidCallback? onTap;
  final bool danger;
  final Color iconColor;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final row = Padding(
      padding: padding,
      child: Row(
        children: <Widget>[
          FileGlyph(icon: icon, color: iconColor, danger: danger),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  sanitizeDisplayName(name),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: LioraText.label.copyWith(fontWeight: FontWeight.w600, height: 1.3),
                ),
                if (meta != null && meta!.isNotEmpty) ...<Widget>[
                  const SizedBox(height: 2),
                  Text(
                    meta!,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: LioraText.caption.copyWith(color: metaColor, height: 1.35),
                  ),
                ],
              ],
            ),
          ),
          if (trailing != null) ...<Widget>[const SizedBox(width: 8), trailing!],
        ],
      ),
    );
    if (onTap == null) return row;
    return Pressable(onTap: onTap, scale: 0.99, child: row);
  }
}

/// Calm empty state: halo glyph + headline + body + optional action.
class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    this.action,
    this.compact = false,
  });

  final IconData icon;
  final String title;
  final String message;
  final Widget? action;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: EdgeInsets.symmetric(vertical: compact ? 14 : 22, horizontal: 12),
      child: Column(
        children: <Widget>[
          Container(
            width: compact ? 52 : 64,
            height: compact ? 52 : 64,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              gradient: RadialGradient(
                colors: <Color>[
                  LioraColors.iris500.withValues(alpha: 0.24),
                  LioraColors.iris500.withValues(alpha: 0.04),
                ],
              ),
              border: Border.all(color: LioraColors.iris500.withValues(alpha: 0.25)),
            ),
            child: Icon(icon, color: LioraColors.iris400, size: compact ? 24 : 28),
          ),
          const SizedBox(height: 12),
          Text(title, textAlign: TextAlign.center, style: LioraText.label.copyWith(fontSize: 15)),
          const SizedBox(height: 4),
          Text(
            message,
            textAlign: TextAlign.center,
            style: LioraText.body.copyWith(fontSize: 13.5, height: 1.45),
          ),
          if (action != null) ...<Widget>[const SizedBox(height: 14), action!],
        ],
      ),
    );
  }
}

/// One-line status strip: icon + flexible text (e.g. "Direct · Encrypted").
class TrustStrip extends StatelessWidget {
  const TrustStrip({super.key, this.text = 'No account  ·  No cloud  ·  No tracking', this.icon = Icons.verified_user_outlined});

  final String text;
  final IconData icon;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      children: <Widget>[
        Icon(icon, size: 14, color: LioraColors.slate500),
        const SizedBox(width: 6),
        Flexible(
          child: Text(
            text,
            textAlign: TextAlign.center,
            style: LioraText.caption.copyWith(color: LioraColors.slate500, fontWeight: FontWeight.w600, letterSpacing: 0.2),
          ),
        ),
      ],
    );
  }
}
