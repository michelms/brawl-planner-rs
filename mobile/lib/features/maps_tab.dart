import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models.dart';
import 'analysis_state.dart';
import 'common.dart';

class _ModeFilterOption {
  const _ModeFilterOption({required this.label, required this.mode});

  final String label;
  final String? mode;
}

const List<_ModeFilterOption> _modeFilters = <_ModeFilterOption>[
  _ModeFilterOption(label: 'All Modes', mode: null),
  _ModeFilterOption(label: 'Gem Grab', mode: 'gemGrab'),
  _ModeFilterOption(label: 'Brawl Ball', mode: 'brawlBall'),
  _ModeFilterOption(label: 'Heist', mode: 'heist'),
  _ModeFilterOption(label: 'Bounty', mode: 'bounty'),
  _ModeFilterOption(label: 'Hot Zone', mode: 'hotZone'),
  _ModeFilterOption(label: 'Knockout', mode: 'knockout'),
];

String _modeLabel(String mode) {
  switch (mode) {
    case 'gemGrab':
      return 'Gem Grab';
    case 'brawlBall':
      return 'Brawl Ball';
    case 'heist':
      return 'Heist';
    case 'bounty':
      return 'Bounty';
    case 'hotZone':
      return 'Hot Zone';
    case 'knockout':
      return 'Knockout';
    default:
      return mode.isEmpty ? 'Unknown mode' : mode;
  }
}

class MapsTab extends ConsumerWidget {
  const MapsTab({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(analysisProvider);
    final request = state.request;
    if (request == null) {
      return const EmptyTabState(
        icon: Icons.map_outlined,
        title: 'Map picks',
        message: 'Analyze an account to see the best owned picks per map.',
      );
    }

    final notifier = ref.read(analysisProvider.notifier);
    final busy = state.isLoading || state.mapsLoading;
    final maps = state.maps;
    final selectedMode = state.mapsMode;
    final summaries = maps == null
        ? const <ModeRankedSummary>[]
        : maps.modeSummaries
              .where(
                (summary) =>
                    selectedMode == null ||
                    summary.mode.toLowerCase() == selectedMode.toLowerCase(),
              )
              .toList(growable: false);
    final isRankedPool =
        state.mapsView == MapsViewMode.ranked ||
        (maps != null && maps.pool == MapPool.ranked);

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(12, 4, 12, 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          SurfaceCard(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                const Text(
                  'Best Picks Per Map',
                  style: TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
                Text(
                  'Player #${request.tag}',
                  style: const TextStyle(color: kMuted, fontSize: 11),
                ),
                const SizedBox(height: 10),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: <Widget>[
                    for (final view in MapsViewMode.values)
                      _ChipButton(
                        key: Key('maps_pool_${view.name}'),
                        label: view.label,
                        selected: state.mapsView == view,
                        selectedColor: view == MapsViewMode.ranked
                            ? kGold
                            : kAccent,
                        selectedForeground: view == MapsViewMode.ranked
                            ? const Color(0xFF1A1300)
                            : kAccentInk,
                        onTap: busy
                            ? null
                            : () => unawaited(notifier.selectMapsView(view)),
                      ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 8),
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(
              children: <Widget>[
                for (final option in _modeFilters) ...<Widget>[
                  _ChipButton(
                    key: Key('maps_mode_${option.mode ?? 'all'}'),
                    label: option.label,
                    selected: selectedMode == option.mode,
                    onTap: busy
                        ? null
                        : () => unawaited(notifier.selectMapsMode(option.mode)),
                  ),
                  const SizedBox(width: 8),
                ],
              ],
            ),
          ),
          if (state.mapsLoading) ...<Widget>[
            const SizedBox(height: 8),
            const LinearProgressIndicator(minHeight: 3),
          ],
          if (state.mapsError != null) ...<Widget>[
            const SizedBox(height: 8),
            ErrorBanner(message: state.mapsError!),
          ],
          const SizedBox(height: 10),
          if (maps == null && !state.mapsLoading && state.mapsError == null)
            const Text(
              'Map picks are not available yet.',
              style: TextStyle(color: kMuted, fontSize: 12),
            ),
          if (summaries.isNotEmpty) ...<Widget>[
            _ModeSummaryStrip(summaries: summaries),
            const SizedBox(height: 4),
          ],
          if (maps != null) ...<Widget>[
            if (maps.maps.isEmpty)
              const Padding(
                padding: EdgeInsets.symmetric(vertical: 12),
                child: Text(
                  'No maps match the current filter.',
                  style: TextStyle(color: kMuted),
                ),
              ),
            ...maps.maps.map(
              (map) => Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: _MapCard(map: map, isRankedPool: isRankedPool),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                maps.disclaimer,
                style: const TextStyle(
                  color: kMuted,
                  fontSize: 11,
                  height: 1.4,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _ChipButton extends StatelessWidget {
  const _ChipButton({
    super.key,
    required this.label,
    required this.selected,
    required this.onTap,
    this.selectedColor = kAccent,
    this.selectedForeground = kAccentInk,
  });

  final String label;
  final bool selected;
  final VoidCallback? onTap;
  final Color selectedColor;
  final Color selectedForeground;

  @override
  Widget build(BuildContext context) {
    final accent = selectedColor;
    return Semantics(
      button: true,
      selected: selected,
      enabled: onTap != null,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          padding: const EdgeInsets.symmetric(horizontal: 11, vertical: 8),
          decoration: BoxDecoration(
            gradient: selected
                ? LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: <Color>[
                      Color.lerp(accent, Colors.white, 0.18)!,
                      accent,
                    ],
                  )
                : null,
            color: selected ? null : kSurfaceDeep.withValues(alpha: 0.78),
            borderRadius: BorderRadius.circular(999),
            border: Border.all(
              color: selected ? accent.withValues(alpha: 0.65) : kBorder,
              width: 1,
            ),
            boxShadow: selected
                ? <BoxShadow>[
                    BoxShadow(
                      color: accent.withValues(alpha: 0.24),
                      blurRadius: 12,
                      offset: const Offset(0, 4),
                    ),
                  ]
                : null,
          ),
          child: Text(
            label,
            style: TextStyle(
              color: selected ? selectedForeground : kMuted,
              fontSize: 11,
              fontWeight: FontWeight.w800,
            ),
          ),
        ),
      ),
    );
  }
}

class _ModeSummaryStrip extends StatelessWidget {
  const _ModeSummaryStrip({required this.summaries});

  final List<ModeRankedSummary> summaries;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const Text(
          'Best in Mode',
          style: TextStyle(
            fontSize: 13,
            fontWeight: FontWeight.w700,
            color: kInk,
          ),
        ),
        const SizedBox(height: 6),
        ...summaries.map(
          (summary) => Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: _ModeSummaryCard(summary: summary),
          ),
        ),
      ],
    );
  }
}

class _ModeSummaryCard extends StatelessWidget {
  const _ModeSummaryCard({required this.summary});

  final ModeRankedSummary summary;

  @override
  Widget build(BuildContext context) {
    return SurfaceCard(
      padding: const EdgeInsets.all(10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Text(
            '${_modeLabel(summary.mode)} · ${summary.mapCount} maps',
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
              color: kInk,
              fontSize: 12,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(height: 6),
          if (summary.topPicks.isEmpty)
            const Text(
              'No mode picks available.',
              style: TextStyle(color: kMuted, fontSize: 11),
            )
          else
            ...summary.topPicks.map(_ModePickRow.new),
        ],
      ),
    );
  }
}

class _ModePickRow extends StatelessWidget {
  const _ModePickRow(this.pick);

  final ModePickSummary pick;

  @override
  Widget build(BuildContext context) {
    final tier = pick.metaTier?.trim().toUpperCase() ?? '';
    return Padding(
      padding: const EdgeInsets.only(bottom: 5),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              pick.brawlerName,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                color: kInk,
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (tier.isNotEmpty) ...<Widget>[
            const SizedBox(width: 6),
            TierBadge(tier: tier),
          ],
          const SizedBox(width: 6),
          _ModePowerBadge(pick: pick),
        ],
      ),
    );
  }
}

class _ModePowerBadge extends StatelessWidget {
  const _ModePowerBadge({required this.pick});

  final ModePickSummary pick;

  @override
  Widget build(BuildContext context) {
    final ready = pick.rankedReady;
    final label = ready
        ? 'P11 Ready'
        : pick.ownedPower != null
        ? 'P${pick.ownedPower}'
        : 'Unowned';
    final color = ready ? kOk : kMuted;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: ready ? 0.16 : 0.08),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(
          color: color.withValues(alpha: ready ? 0.55 : 0.30),
          width: 1,
        ),
      ),
      child: Text(
        label,
        style: TextStyle(
          color: color,
          fontSize: 10.5,
          fontWeight: FontWeight.w800,
        ),
      ),
    );
  }
}

class _MapCard extends StatelessWidget {
  const _MapCard({required this.map, required this.isRankedPool});

  final MapRecommendation map;
  final bool isRankedPool;

  String _unownedLabel() {
    final parts = map.unownedTopPicks
        .where((pick) => pick.brawlerName.trim().isNotEmpty)
        .map((pick) => '${pick.brawlerName} (${(pick.score * 100).round()}%)')
        .toList();
    if (parts.isEmpty) return '';
    return 'Unowned top picks: ${parts.join(' · ')}';
  }

  @override
  Widget build(BuildContext context) {
    final unownedLabel = _unownedLabel();
    return SurfaceCard(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  map.mapName,
                  style: const TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: kCyan.withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(999),
                  border: Border.all(
                    color: kCyan.withValues(alpha: 0.32),
                    width: 1,
                  ),
                ),
                child: Text(
                  map.mode,
                  style: const TextStyle(
                    color: Color(0xFFBAE6FD),
                    fontSize: 11,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 10),
          const Text(
            'My Best Picks',
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w700,
              color: kInk,
            ),
          ),
          const SizedBox(height: 6),
          if (map.picks.isEmpty)
            Text(
              isRankedPool
                  ? 'No Power 11 picks ready for Ranked on this map'
                  : 'No owned picks for this map.',
              style: const TextStyle(color: kMuted, fontSize: 12),
            )
          else
            ...map.picks.map(_PickRow.new),
          if (map.underleveledWarnings.isNotEmpty) ...<Widget>[
            const SizedBox(height: 4),
            _UnderleveledWarningCallout(warnings: map.underleveledWarnings),
          ],
          if (map.upgradeTarget != null) ...<Widget>[
            const SizedBox(height: 8),
            Text(
              'Upgrade target: ${map.upgradeTarget!.brawlerName}',
              style: const TextStyle(
                color: kSave,
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
            ),
          ],
          if (unownedLabel.isNotEmpty) ...<Widget>[
            const SizedBox(height: 6),
            Text(
              unownedLabel,
              style: const TextStyle(
                color: kMuted,
                fontSize: 10.5,
                height: 1.35,
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _PickRow extends StatelessWidget {
  const _PickRow(this.pick);

  final AccountPick pick;

  @override
  Widget build(BuildContext context) {
    final tier = (pick.myTier ?? 'D').trim().toUpperCase();
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: Row(
        children: <Widget>[
          BrawlerPortrait(
            brawlerId: pick.brawlerId,
            name: pick.brawlerName,
            size: 30,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    Expanded(
                      child: Text(
                        pick.brawlerName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          color: kInk,
                          fontSize: 13,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    _MyTierBadge(tier: tier.isEmpty ? 'D' : tier),
                    const SizedBox(width: 6),
                    _PowerLevelBadge(powerLevel: pick.powerLevel),
                  ],
                ),
                const SizedBox(height: 2),
                Text(
                  'Fit ${pick.fitScore.toStringAsFixed(2)} · Ready ${pick.readiness.toStringAsFixed(2)} · Acct ${pick.accountFit.toStringAsFixed(2)}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: kMuted, fontSize: 10.5),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _MyTierBadge extends StatelessWidget {
  const _MyTierBadge({required this.tier});

  final String tier;

  @override
  Widget build(BuildContext context) {
    final normalized = tier.toUpperCase();
    final color = tierColor(normalized);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.18),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: color.withValues(alpha: 0.65), width: 1),
        boxShadow: normalized == 'S'
            ? <BoxShadow>[
                BoxShadow(color: kGold.withValues(alpha: 0.16), blurRadius: 8),
              ]
            : null,
      ),
      child: Text(
        'My Tier $tier',
        style: TextStyle(
          color: color,
          fontSize: 10,
          fontWeight: FontWeight.w800,
        ),
      ),
    );
  }
}

class _PowerLevelBadge extends StatelessWidget {
  const _PowerLevelBadge({required this.powerLevel});

  final int powerLevel;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: kSurfaceRaised,
        borderRadius: BorderRadius.circular(7),
        border: Border.all(color: kBorder),
      ),
      child: Text(
        'P$powerLevel',
        style: const TextStyle(
          color: kInk,
          fontSize: 10.5,
          fontWeight: FontWeight.w700,
        ),
      ),
    );
  }
}

class _UnderleveledWarningCallout extends StatelessWidget {
  const _UnderleveledWarningCallout({required this.warnings});

  final List<UnderleveledWarning> warnings;

  String _message(UnderleveledWarning warning) {
    final message = warning.message.trim();
    if (message.isNotEmpty) return message;
    final name = warning.brawlerName.trim().isEmpty
        ? 'This pick'
        : warning.brawlerName.trim();
    return '$name is underleveled at P${warning.currentPower}.';
  }

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: <Color>[
            kGold.withValues(alpha: 0.14),
            kGold.withValues(alpha: 0.05),
          ],
        ),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: kGold.withValues(alpha: 0.5), width: 1),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: kGold.withValues(alpha: 0.08),
            blurRadius: 12,
            offset: const Offset(0, 4),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          const Row(
            children: <Widget>[
              Icon(Icons.warning_amber_rounded, color: kGold, size: 16),
              SizedBox(width: 6),
              Expanded(
                child: Text(
                  'Underleveled Top Pick',
                  style: TextStyle(
                    color: Color(0xFFFFD75E),
                    fontSize: 11.5,
                    fontWeight: FontWeight.w800,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          ...warnings.map(
            (warning) => Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(
                _message(warning),
                style: const TextStyle(
                  color: Color(0xFFFFE3A0),
                  fontSize: 11.5,
                  height: 1.35,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
