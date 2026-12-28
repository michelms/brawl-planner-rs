import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models.dart';
import 'analysis_state.dart';
import 'common.dart';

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

    final maps = state.maps;
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(12, 4, 12, 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          SurfaceCard(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(
              children: <Widget>[
                Expanded(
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
                    ],
                  ),
                ),
                Switch(
                  value: state.activeOnly,
                  onChanged: state.isLoading || state.mapsLoading
                      ? null
                      : (value) {
                          unawaited(
                            ref
                                .read(analysisProvider.notifier)
                                .setActiveOnly(value),
                          );
                        },
                ),
                const Text(
                  'Active Only',
                  style: TextStyle(color: kMuted, fontSize: 12),
                ),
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
                child: _MapCard(map: map),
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

class _MapCard extends StatelessWidget {
  const _MapCard({required this.map});

  final MapRecommendation map;

  @override
  Widget build(BuildContext context) {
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
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: kAccent.withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(7),
                  border: Border.all(color: kAccent.withValues(alpha: 0.40)),
                ),
                child: Text(
                  map.mode,
                  style: const TextStyle(color: kAccent, fontSize: 11),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          if (map.picks.isEmpty)
            const Text(
              'No owned picks for this map.',
              style: TextStyle(color: kMuted, fontSize: 12),
            )
          else
            ...map.picks.map(_PickRow.new),
          if (map.upgradeTarget != null) ...<Widget>[
            const SizedBox(height: 6),
            Text(
              'Upgrade target: ${map.upgradeTarget!.brawlerName}',
              style: const TextStyle(
                color: kSave,
                fontSize: 12,
                fontWeight: FontWeight.w600,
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
            child: Text(
              pick.brawlerName,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                color: kInk,
                fontSize: 13,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          Text(
            'P${pick.powerLevel} · fit ${pick.fitScore.toStringAsFixed(2)} · ready ${pick.readiness.toStringAsFixed(2)}',
            style: const TextStyle(color: kMuted, fontSize: 11),
          ),
        ],
      ),
    );
  }
}
