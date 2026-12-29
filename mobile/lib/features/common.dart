import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/providers.dart';

const Color kBg = Color(0xFF080D1A);
const Color kSurface = Color(0xFF10182B);
const Color kSurfaceRaised = Color(0xFF16213A);
const Color kSurfaceDeep = Color(0xFF0A1222);
const Color kBorder = Color(0xFF1F2F50);
const Color kInk = Color(0xFFEAF1FC);
const Color kMuted = Color(0xFF9BB0D0);
const Color kAccent = Color(0xFF5B9BF8);
const Color kAccentInk = Color(0xFF06101F);
const Color kCyan = Color(0xFF7DD3FC);
const Color kGold = Color(0xFFF5B700);
const Color kOk = Color(0xFF43C59E);
const Color kSave = kGold;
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

class HeroBanner extends ConsumerWidget {
  const HeroBanner({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final health = ref.watch(healthProvider);
    final status = health.when(
      loading: () => 'Loading catalog…',
      error: (error, stackTrace) => 'Ranked planner · Fan companion',
      data: (response) {
        final season = response.rankedSeason;
        final ranked = season != null
            ? 'Season $season Ranked'
            : '${response.rankedMapCount} Ranked maps';
        return '$ranked · ${response.metaBrawlerCount} brawlers · ${response.metaMapCount} maps';
      },
    );
    return Container(
      key: const Key('hero_banner'),
      height: 124,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(18),
        border: Border.all(color: kBorder, width: 1),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.35),
            blurRadius: 24,
            offset: const Offset(0, 12),
          ),
        ],
      ),
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Image.asset(
            'assets/images/hero_banner.jpg',
            fit: BoxFit.cover,
            alignment: const Alignment(0, -0.56),
            errorBuilder: (context, error, stackTrace) => const DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: <Color>[kSurfaceRaised, kBg],
                ),
              ),
            ),
          ),
          DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: const <double>[0.0, 0.36, 0.64, 0.84, 1.0],
                colors: <Color>[
                  kBg.withValues(alpha: 0.04),
                  kBg.withValues(alpha: 0.16),
                  kBg.withValues(alpha: 0.72),
                  kBg.withValues(alpha: 0.94),
                  kBg,
                ],
              ),
            ),
          ),
          Positioned(
            left: 12,
            right: 12,
            bottom: 10,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const Text(
                  'BRAWL PLANNER',
                  style: TextStyle(
                    color: kCyan,
                    fontSize: 11,
                    fontWeight: FontWeight.w800,
                    letterSpacing: 2.2,
                    shadows: <Shadow>[
                      Shadow(color: Colors.black87, blurRadius: 10),
                    ],
                  ),
                ),
                const SizedBox(height: 4),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 9,
                    vertical: 4,
                  ),
                  decoration: BoxDecoration(
                    color: kBg.withValues(alpha: 0.66),
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(
                      color: kCyan.withValues(alpha: 0.30),
                      width: 1,
                    ),
                    boxShadow: <BoxShadow>[
                      BoxShadow(
                        color: Colors.black.withValues(alpha: 0.30),
                        blurRadius: 12,
                        offset: const Offset(0, 6),
                      ),
                    ],
                  ),
                  child: Text(
                    status,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: Color(0xFFDCE9FC),
                      fontSize: 11,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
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
        gradient: const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[Color(0xFF18243D), kSurface],
        ),
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: kBorder, width: 1),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.26),
            blurRadius: 22,
            offset: const Offset(0, 10),
          ),
        ],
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
        border: Border.all(color: kDanger.withValues(alpha: 0.45), width: 1),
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
            Icon(icon, size: 40, color: kCyan.withValues(alpha: 0.82)),
            const SizedBox(height: 10),
            Text(
              title,
              style: const TextStyle(
                fontSize: 16,
                fontWeight: FontWeight.w800,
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
      return kGold;
    case 'A':
      return const Color(0xFFB79CFF);
    case 'B':
      return kCyan;
    case 'C':
      return const Color(0xFFA8B9D6);
    default:
      return kMuted;
  }
}

class TierBadge extends StatelessWidget {
  const TierBadge({super.key, required this.tier});

  final String tier;

  @override
  Widget build(BuildContext context) {
    final normalized = tier.trim().toUpperCase();
    final color = tierColor(normalized);
    return Container(
      constraints: const BoxConstraints(minWidth: 26),
      height: 24,
      alignment: Alignment.center,
      padding: const EdgeInsets.symmetric(horizontal: 6),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.18),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: color.withValues(alpha: 0.65), width: 1),
        boxShadow: normalized == 'S'
            ? <BoxShadow>[
                BoxShadow(color: kGold.withValues(alpha: 0.18), blurRadius: 10),
              ]
            : null,
      ),
      child: Text(
        normalized,
        style: TextStyle(
          color: color,
          fontSize: 11,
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
        color: kSurfaceDeep,
        borderRadius: BorderRadius.circular(size * 0.24),
        border: Border.all(color: kBorder, width: 1),
      ),
      child: Text(
        initialsFor(name),
        style: TextStyle(
          color: kCyan,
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
