import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models.dart';
import '../core/providers.dart';
import 'analysis_state.dart';
import 'common.dart';

const List<({String mode, String label})> _rankedModes =
    <({String mode, String label})>[
      (mode: 'gemGrab', label: 'Gem Grab'),
      (mode: 'brawlBall', label: 'Brawl Ball'),
      (mode: 'heist', label: 'Heist'),
      (mode: 'bounty', label: 'Bounty'),
      (mode: 'hotZone', label: 'Hot Zone'),
      (mode: 'knockout', label: 'Knockout'),
    ];

class UpgradeOrderTab extends ConsumerWidget {
  const UpgradeOrderTab({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(analysisProvider);
    final strategy = ref.watch(upgradeStrategyProvider);
    return Column(
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 0),
          child: _StrategyToggleCard(
            strategy: strategy,
            onChanged: (next) {
              unawaited(
                ref.read(upgradeStrategyProvider.notifier).select(next),
              );
              unawaited(ref.read(analysisProvider.notifier).refreshPlan());
            },
          ),
        ),
        Expanded(child: _buildBody(state, strategy)),
      ],
    );
  }

  Widget _buildBody(AnalysisState state, UpgradeStrategy strategy) {
    if (state.isLoading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (state.errorMessage != null && state.plan == null) {
      return ListView(
        padding: const EdgeInsets.all(12),
        children: <Widget>[
          ErrorBanner(message: state.errorMessage!),
          const SizedBox(height: 8),
          const Text(
            'Check the player tag or API base URL in Settings, then try again.',
            style: TextStyle(color: kMuted, fontSize: 12),
          ),
        ],
      );
    }
    final plan = state.plan;
    if (plan == null) {
      return const SingleChildScrollView(
        child: EmptyTabState(
          icon: Icons.trending_up,
          title: 'Ready to plan',
          message: 'Enter a player tag and tap Analyze Account.',
        ),
      );
    }

    final recommendations = plan.recommendations;
    final RankedReadinessSummary? readiness =
        strategy == UpgradeStrategy.rankedEfficiency
        ? plan.rankedSummary
        : null;
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _PlanHeader(plan: plan),
          if (readiness != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 10),
              child: _RankedReadinessCard(summary: readiness),
            ),
          if (recommendations.isEmpty)
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 16),
              child: Text(
                'No upgrade recommendations for the current filters.',
                style: TextStyle(color: kMuted),
              ),
            )
          else
            ...recommendations.map(
              (recommendation) => Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: _RecommendationCard(
                  recommendation: recommendation,
                  metadata: state.metadata[recommendation.brawlerId],
                  budget: plan.budget,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _StrategyToggleCard extends StatelessWidget {
  const _StrategyToggleCard({required this.strategy, required this.onChanged});

  final UpgradeStrategy strategy;
  final ValueChanged<UpgradeStrategy> onChanged;

  @override
  Widget build(BuildContext context) {
    return SurfaceCard(
      padding: const EdgeInsets.all(10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          const Text(
            'Upgrade Strategy',
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w700,
              color: kInk,
            ),
          ),
          const SizedBox(height: 6),
          SegmentedButton<UpgradeStrategy>(
            segments: const <ButtonSegment<UpgradeStrategy>>[
              ButtonSegment<UpgradeStrategy>(
                value: UpgradeStrategy.resourceEfficiency,
                label: Text('Resource'),
              ),
              ButtonSegment<UpgradeStrategy>(
                value: UpgradeStrategy.rankedEfficiency,
                label: Text('Ranked'),
              ),
            ],
            selected: <UpgradeStrategy>{strategy},
            onSelectionChanged: (selection) {
              if (selection.isEmpty) return;
              onChanged(selection.first);
            },
            showSelectedIcon: false,
          ),
        ],
      ),
    );
  }
}

class _RankedReadinessCard extends StatelessWidget {
  const _RankedReadinessCard({required this.summary});

  final RankedReadinessSummary summary;

  @override
  Widget build(BuildContext context) {
    final p11 = summary.p11Count;
    final target = summary.diamondTarget > 0 ? summary.diamondTarget : 12;
    final progress = target > 0
        ? (p11 / target).clamp(0.0, 1.0).toDouble()
        : 0.0;
    final coverageByMode = <String, ModeCoverage>{
      for (final entry in summary.modeCoverage) entry.mode: entry,
    };
    final totalModes = summary.totalRankedModes > 0
        ? summary.totalRankedModes
        : _rankedModes.length;
    return SurfaceCard(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              const Expanded(
                child: Text(
                  'Ranked Readiness',
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                decoration: BoxDecoration(
                  color: kAccent.withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(7),
                  border: Border.all(color: kAccent.withValues(alpha: 0.4)),
                ),
                child: Text(
                  '$p11 / $target Power 11',
                  style: const TextStyle(
                    color: kAccent,
                    fontSize: 11,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          ClipRRect(
            borderRadius: BorderRadius.circular(999),
            child: LinearProgressIndicator(
              value: progress,
              minHeight: 6,
              backgroundColor: kSurfaceRaised,
              color: kAccent,
            ),
          ),
          const SizedBox(height: 6),
          Text(
            '${summary.modesCovered} / $totalModes modes covered',
            style: const TextStyle(color: kMuted, fontSize: 11),
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: <Widget>[
              for (final mode in _rankedModes)
                _ModeCoverageChip(
                  label: mode.label,
                  readyCount: coverageByMode[mode.mode]?.readyP11Count ?? 0,
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class _ModeCoverageChip extends StatelessWidget {
  const _ModeCoverageChip({required this.label, required this.readyCount});

  final String label;
  final int readyCount;

  @override
  Widget build(BuildContext context) {
    final covered = readyCount >= 1;
    final color = covered ? kOk : kMuted;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: covered ? 0.16 : 0.10),
        borderRadius: BorderRadius.circular(9),
        border: Border.all(
          color: color.withValues(alpha: covered ? 0.55 : 0.30),
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Text(
            label,
            style: TextStyle(
              color: color,
              fontSize: 10.5,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(width: 4),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
            decoration: BoxDecoration(
              color: color.withValues(alpha: 0.18),
              borderRadius: BorderRadius.circular(999),
            ),
            child: Text(
              '$readyCount',
              style: TextStyle(
                color: color,
                fontSize: 10,
                fontWeight: FontWeight.w800,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _PlanHeader extends StatelessWidget {
  const _PlanHeader({required this.plan});

  final PlayerPlanResponse plan;

  @override
  Widget build(BuildContext context) {
    final player = plan.player;
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: SurfaceCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              children: <Widget>[
                Text(
                  player.name.isEmpty ? 'Unknown player' : player.name,
                  style: const TextStyle(
                    fontSize: 17,
                    fontWeight: FontWeight.w800,
                    color: kInk,
                  ),
                ),
                const SizedBox(width: 8),
                Text(
                  '#${player.playerTag}',
                  style: const TextStyle(color: kMuted, fontSize: 12),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 6,
              children: <Widget>[
                _SummaryChip(label: '${plan.totalSteps} steps'),
                _SummaryChip(label: 'Rated ${plan.ratedCount}'),
                _SummaryChip(label: 'Unrated ${plan.unratedCount}'),
                _SummaryChip(label: 'Meta ${plan.metaBrawlerCount}'),
                if (plan.budget.coins != null)
                  _SummaryChip(label: '${plan.budget.coins} coins'),
                if (plan.budget.pp != null)
                  _SummaryChip(label: '${plan.budget.pp} PP'),
              ],
            ),
            const SizedBox(height: 8),
            Text(
              plan.disclaimer,
              key: const Key('plan_disclaimer'),
              style: const TextStyle(color: kMuted, fontSize: 11, height: 1.4),
            ),
          ],
        ),
      ),
    );
  }
}

class _SummaryChip extends StatelessWidget {
  const _SummaryChip({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: kSurfaceRaised,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: kBorder),
      ),
      child: Text(label, style: const TextStyle(color: kMuted, fontSize: 11)),
    );
  }
}

class _RecommendationCard extends StatelessWidget {
  const _RecommendationCard({
    required this.recommendation,
    required this.metadata,
    required this.budget,
  });

  final UpgradeRecommendation recommendation;
  final BrawlerMetadata? metadata;
  final BudgetView budget;

  List<String> _deficits() {
    final deficits = <String>[];
    if (budget.coins != null && recommendation.coinCost > budget.coins!) {
      deficits.add('${recommendation.coinCost - budget.coins!} coins short');
    }
    if (budget.pp != null && recommendation.ppCost > budget.pp!) {
      deficits.add('${recommendation.ppCost - budget.pp!} PP short');
    }
    return deficits;
  }

  @override
  Widget build(BuildContext context) {
    final meta = metadata;
    final subtitle = meta == null
        ? 'Class · rarity unavailable'
        : meta.classRarityLabel;
    final deficits = _deficits();
    final affordable = recommendation.affordableNow;
    return SurfaceCard(
      padding: const EdgeInsets.all(12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          BrawlerPortrait(
            brawlerId: recommendation.brawlerId,
            name: recommendation.brawlerName,
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    Flexible(
                      child: Text(
                        recommendation.brawlerName,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontSize: 15,
                          fontWeight: FontWeight.w700,
                          color: kInk,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    TierBadge(tier: recommendation.tier),
                    const Spacer(),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 7,
                        vertical: 3,
                      ),
                      decoration: BoxDecoration(
                        color: (affordable ? kOk : kDanger).withValues(
                          alpha: 0.14,
                        ),
                        borderRadius: BorderRadius.circular(7),
                        border: Border.all(
                          color: (affordable ? kOk : kDanger).withValues(
                            alpha: 0.55,
                          ),
                        ),
                      ),
                      child: Text(
                        affordable ? '[OK]' : '[DEFICIT]',
                        style: TextStyle(
                          color: affordable ? kOk : kDanger,
                          fontSize: 11,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 2),
                Text(
                  subtitle,
                  style: const TextStyle(color: kMuted, fontSize: 12),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  runSpacing: 5,
                  children: <Widget>[
                    _DetailPill(label: milestoneLabel(recommendation.step)),
                    _DetailPill(
                      label:
                          'Power ${recommendation.currentPower} → ${recommendation.targetPower}',
                    ),
                    _DetailPill(
                      label:
                          '${recommendation.coinCost} coins · ${recommendation.ppCost} PP',
                    ),
                    _DetailPill(
                      label:
                          'ROI ${recommendation.roiScore.toStringAsFixed(2)}',
                    ),
                    if (!affordable && deficits.isNotEmpty)
                      _DetailPill(label: deficits.join(' · '), color: kDanger),
                  ],
                ),
                if (recommendation.reasons.isNotEmpty) ...<Widget>[
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 5,
                    children: <Widget>[
                      for (final reason in recommendation.reasons)
                        _ReasonChip(label: reason),
                    ],
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _ReasonChip extends StatelessWidget {
  const _ReasonChip({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: kAccent.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: kAccent.withValues(alpha: 0.34)),
      ),
      child: Text(
        label,
        style: const TextStyle(
          color: kAccent,
          fontSize: 10.5,
          fontWeight: FontWeight.w700,
        ),
      ),
    );
  }
}

class _DetailPill extends StatelessWidget {
  const _DetailPill({required this.label, this.color = kMuted});

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.10),
        borderRadius: BorderRadius.circular(7),
        border: Border.all(color: color.withValues(alpha: 0.30)),
      ),
      child: Text(label, style: TextStyle(color: color, fontSize: 11)),
    );
  }
}
