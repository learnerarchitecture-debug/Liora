import 'package:flutter/material.dart';

import '../theme/liora_theme.dart';
import '../theme/liora_tokens.g.dart';

/// Adds a subtle press-scale + semantics to any tappable surface.
class Pressable extends StatefulWidget {
  const Pressable({
    super.key,
    required this.child,
    this.onTap,
    this.onLongPress,
    this.scale = 0.97,
    this.semanticLabel,
    this.button = true,
    this.enabled = true,
  });

  final Widget child;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final double scale;
  final String? semanticLabel;
  final bool button;
  final bool enabled;

  @override
  State<Pressable> createState() => _PressableState();
}

class _PressableState extends State<Pressable> {
  bool _down = false;

  void _setDown(bool value) {
    if (_down == value || !mounted) return;
    setState(() => _down = value);
  }

  @override
  Widget build(BuildContext context) {
    final interactive = widget.enabled && widget.onTap != null;
    return Semantics(
      button: widget.button,
      enabled: interactive,
      label: widget.semanticLabel,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: interactive ? (_) => _setDown(true) : null,
        onTapUp: interactive ? (_) => _setDown(false) : null,
        onTapCancel: interactive ? () => _setDown(false) : null,
        onTap: interactive ? widget.onTap : null,
        onLongPress: interactive ? widget.onLongPress : null,
        child: AnimatedScale(
          scale: _down ? widget.scale : 1.0,
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          child: widget.child,
        ),
      ),
    );
  }
}

/// Primary action: Beam gradient fill with ink foreground and a soft iris glow.
class BeamButton extends StatelessWidget {
  const BeamButton({
    super.key,
    required this.label,
    this.icon,
    this.onPressed,
    this.busy = false,
    this.expand = true,
    this.height = 56,
    this.trailing,
  });

  final String label;
  final IconData? icon;
  final VoidCallback? onPressed;
  final bool busy;
  final bool expand;
  final double height;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null && !busy;
    const foreground = LioraColors.primaryForeground;
    final content = Row(
      mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: <Widget>[
        if (busy)
          const SizedBox(
            width: 18,
            height: 18,
            child: CircularProgressIndicator(strokeWidth: 2.2, color: foreground),
          )
        else if (icon != null)
          Icon(icon, size: 21, color: enabled ? foreground : LioraColors.textDisabled),
        if (busy || icon != null) const SizedBox(width: 10),
        Flexible(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: LioraText.label.copyWith(
              fontSize: 15,
              color: enabled ? foreground : LioraColors.textDisabled,
            ),
          ),
        ),
        if (trailing != null) ...<Widget>[const SizedBox(width: 8), trailing!],
      ],
    );

    final box = AnimatedContainer(
      duration: const Duration(milliseconds: 180),
      height: height,
      width: expand ? double.infinity : null,
      padding: const EdgeInsets.symmetric(horizontal: 22),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        gradient: enabled ? LioraGradients.beam : null,
        color: enabled ? null : const Color(0x14FFFFFF),
        borderRadius: BorderRadius.circular(18),
        border: Border.all(
          color: enabled ? const Color(0x47FFFFFF) : LioraColors.hairline,
        ),
        boxShadow: enabled
            ? <BoxShadow>[
                BoxShadow(
                  color: LioraColors.iris500.withValues(alpha: 0.38),
                  blurRadius: 26,
                  spreadRadius: -6,
                  offset: const Offset(0, 10),
                ),
                BoxShadow(
                  color: LioraColors.ion500.withValues(alpha: 0.16),
                  blurRadius: 22,
                  spreadRadius: -8,
                  offset: const Offset(0, 6),
                ),
              ]
            : null,
      ),
      child: content,
    );

    return Pressable(
      onTap: enabled ? onPressed : null,
      enabled: enabled,
      semanticLabel: label,
      scale: 0.975,
      child: box,
    );
  }
}

/// Secondary action: raised navy surface with a hairline border.
class SurfaceButton extends StatelessWidget {
  const SurfaceButton({
    super.key,
    required this.label,
    this.icon,
    this.onPressed,
    this.expand = true,
    this.height = 54,
    this.foreground,
    this.iconColor,
    this.borderColor,
    this.background,
    this.busy = false,
    this.trailing,
  });

  final String label;
  final IconData? icon;
  final VoidCallback? onPressed;
  final bool expand;
  final double height;
  final Color? foreground;
  final Color? iconColor;
  final Color? borderColor;
  final Color? background;
  final bool busy;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null && !busy;
    final fg = enabled ? (foreground ?? LioraColors.textPrimary) : LioraColors.textDisabled;
    final content = Row(
      mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: <Widget>[
        if (busy)
          SizedBox(
            width: 17,
            height: 17,
            child: CircularProgressIndicator(strokeWidth: 2.1, color: fg),
          )
        else if (icon != null)
          Icon(icon, size: 20, color: enabled ? (iconColor ?? fg) : LioraColors.textDisabled),
        if (busy || icon != null) const SizedBox(width: 9),
        Flexible(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: LioraText.label.copyWith(fontSize: 14.5, color: fg),
          ),
        ),
        if (trailing != null) ...<Widget>[const SizedBox(width: 8), trailing!],
      ],
    );

    final box = Container(
      height: height,
      width: expand ? double.infinity : null,
      padding: const EdgeInsets.symmetric(horizontal: 20),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: enabled ? (background ?? LioraColors.ink800.withValues(alpha: 0.92)) : const Color(0x0AFFFFFF),
        borderRadius: BorderRadius.circular(18),
        border: Border.all(color: enabled ? (borderColor ?? LioraColors.hairlineStrong) : LioraColors.hairline),
      ),
      child: content,
    );

    return Pressable(
      onTap: enabled ? onPressed : null,
      enabled: enabled,
      semanticLabel: label,
      scale: 0.975,
      child: box,
    );
  }
}

/// Circular icon button (44–46 dp) with tooltip + accessible label.
class RoundIconButton extends StatelessWidget {
  const RoundIconButton({
    super.key,
    required this.icon,
    required this.tooltip,
    this.onPressed,
    this.size = 46,
    this.iconColor,
    this.filled = true,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final double size;
  final Color? iconColor;
  final bool filled;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null;
    final button = Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: filled ? LioraColors.ink800.withValues(alpha: 0.85) : Colors.transparent,
        shape: BoxShape.circle,
        border: filled ? Border.all(color: LioraColors.hairline) : null,
      ),
      child: Icon(
        icon,
        size: size * 0.46,
        color: enabled ? (iconColor ?? LioraColors.textPrimary) : LioraColors.textDisabled,
      ),
    );
    return Tooltip(
      message: tooltip,
      child: Pressable(
        onTap: onPressed,
        enabled: enabled,
        semanticLabel: tooltip,
        scale: 0.92,
        child: SizedBox(width: size, height: size, child: Center(child: button)),
      ),
    );
  }
}

/// Compact tonal icon button used in dense rows.
class MiniIconButton extends StatelessWidget {
  const MiniIconButton({
    super.key,
    required this.icon,
    required this.tooltip,
    this.onPressed,
    this.color,
    this.size = 40,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final Color? color;
  final double size;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Pressable(
        onTap: onPressed,
        enabled: onPressed != null,
        semanticLabel: tooltip,
        scale: 0.9,
        child: SizedBox(
          width: size,
          height: size,
          child: Center(
            child: Icon(icon, size: 21, color: onPressed == null ? LioraColors.textDisabled : (color ?? LioraColors.textSecondary)),
          ),
        ),
      ),
    );
  }
}
