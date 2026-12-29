import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/providers.dart';

const Color kBg = Color(0xFF0A101D);
const Color kSurface = Color(0xFF111A2C);
const Color kSurfaceRaised = Color(0xFF16233A);
const Color kBorder = Color(0xFF1E2E4A);
const Color kInk = Color(0xFFE8EEF7);
const Color kMuted = Color(0xFF93A6C4);
const Color kAccent = Color(0xFF5B9BF8);
const Color kOk = Color(0xFF43C59E);
const Color kSave = Color(0xFFF4B860);
const Color kDanger = Color(0xFFF27C8D);

String milestoneLabel(String step) {
  switch (step) {
    case 'PowerTo7Gadget':
      return 'Power 7 + Gadget';
    case 'PowerTo9StarPower':
      return 'Power 9 + Star Power';
    case 'PowerTo11HyperCharge':
      return 'Power 11 + Hypercharge';
    case 'MissingGadget':
      return 'Missing Gadget';
    case 'MissingStarPower':
      return 'Missing Star Power';
    case 'MissingGears':
      return 'Missing Gears';
    case 'MissingHyperCharge':
      return 'Missing Hypercharge';
    case 'Buffies':
      return 'Buffies';
    case 'RankedReady':
    case 'ranked_ready':
      return 'Ranked Ready (P11)';
    default:
      return step.isEmpty ? 'Upgrade' : step;
  }
}

String initialsFor(String name) {
  final parts = name
      .trim()
      .split(RegExp(r'[\s\-_.]+'))
      .where((part) => part.isNotEmpty)
      .toList();
  if (parts.isEmpty) return '?';
  if (parts.length == 1) return parts.first.substring(0, 1).toUpperCase();
  return (parts[0].substring(0, 1) + parts[1].substring(0, 1)).toUpperCase();
}

class SurfaceCard extends StatelessWidget {
  const SurfaceCard({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(14),
  });

  final Widget child;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: kSurface,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: kBorder),
      ),
      child: child,
    );
  }
}

class ErrorBanner extends StatelessWidget {
  const ErrorBanner({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: BoxDecoration(
        color: kDanger.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: kDanger.withValues(alpha: 0.45)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          const Icon(Icons.error_outline, color: kDanger, size: 18),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              message,
              style: const TextStyle(color: kDanger, fontSize: 13),
            ),
          ),
        ],
      ),
    );
  }
}

class EmptyTabState extends StatelessWidget {
  const EmptyTabState({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
  });

  final IconData icon;
  final String title;
  final String message;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Icon(icon, size: 40, color: kMuted),
            const SizedBox(height: 10),
            Text(
              title,
              style: const TextStyle(
                fontSize: 16,
                fontWeight: FontWeight.w700,
                color: kInk,
              ),
            ),
            const SizedBox(height: 6),
            Text(
              message,
              textAlign: TextAlign.center,
              style: const TextStyle(color: kMuted, fontSize: 13),
            ),
          ],
        ),
      ),
    );
  }
}

Color tierColor(String tier) {
  switch (tier.toUpperCase()) {
    case 'S':
      return kSave;
    case 'A':
      return const Color(0xFFB07CFF);
    case 'B':
      return kAccent;
    case 'C':
      return kOk;
    default:
      return kMuted;
  }
}

class TierBadge extends StatelessWidget {
  const TierBadge({super.key, required this.tier});

  final String tier;

  @override
  Widget build(BuildContext context) {
    final color = tierColor(tier);
    return Container(
      width: 24,
      height: 24,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.18),
        borderRadius: BorderRadius.circular(7),
        border: Border.all(color: color),
      ),
      child: Text(
        tier.toUpperCase(),
        style: TextStyle(
          color: color,
          fontSize: 12,
          fontWeight: FontWeight.w800,
        ),
      ),
    );
  }
}

class BrawlerPortrait extends ConsumerWidget {
  const BrawlerPortrait({
    super.key,
    required this.brawlerId,
    required this.name,
    this.size = 44,
  });

  final int brawlerId;
  final String name;
  final double size;

  Widget _placeholder() {
    return Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: kSurfaceRaised,
        borderRadius: BorderRadius.circular(size * 0.24),
        border: Border.all(color: kBorder),
      ),
      child: Text(
        initialsFor(name),
        style: TextStyle(
          color: kAccent,
          fontWeight: FontWeight.w800,
          fontSize: size * 0.32,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final client = ref.watch(bsApiClientProvider);
    final url = brawlerId > 0 ? client.iconUrl(brawlerId) : '';
    if (url.isEmpty) return _placeholder();
    return ClipRRect(
      borderRadius: BorderRadius.circular(size * 0.24),
      child: Image.network(
        url,
        width: size,
        height: size,
        fit: BoxFit.cover,
        filterQuality: FilterQuality.medium,
        errorBuilder: (context, error, stackTrace) => _placeholder(),
        loadingBuilder: (context, child, loadingProgress) {
          if (loadingProgress == null) return child;
          return _placeholder();
        },
      ),
    );
  }
}
