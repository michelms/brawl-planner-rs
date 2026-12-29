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
        padding: const EdgeInsets.fromLTRB(12, 10, 12, 24),
        children: <Widget>[
          const HeroBanner(),
          const SizedBox(height: 10),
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
        padding: EdgeInsets.fromLTRB(12, 10, 12, 24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            HeroBanner(),
            SizedBox(height: 12),
            EmptyTabState(
              icon: Icons.trending_up,
              title: 'Ready to plan',
              message: 'Enter a player tag and tap Analyze Account.',
            ),
          ],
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
          const HeroBanner(),
          const SizedBox(height: 10),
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
          Container(
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              color: kSurfaceDeep,
              borderRadius: BorderRadius.circular(999),
              border: Border.all(color: kBorder, width: 1),
            ),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: _StrategyOption(
                    label: 'Resource',
                    selected: strategy == UpgradeStrategy.resourceEfficiency,
                    accent: kAccent,
                    foreground: kAccentInk,
                    onTap: () => onChanged(UpgradeStrategy.resourceEfficiency),
                  ),
                ),
                const SizedBox(width: 3),
                Expanded(
                  child: _StrategyOption(
                    label: 'Ranked',
                    selected: strategy == UpgradeStrategy.rankedEfficiency,
                    accent: kGold,
                    foreground: const Color(0xFF1A1300),
                    onTap: () => onChanged(UpgradeStrategy.rankedEfficiency),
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

class _StrategyOption extends StatelessWidget {
  const _StrategyOption({
    required this.label,
    required this.selected,
    required this.accent,
    required this.foreground,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final Color accent;
  final Color foreground;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: selected,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          borderRadius: BorderRadius.circular(999),
          onTap: onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            alignment: Alignment.center,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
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
              borderRadius: BorderRadius.circular(999),
              boxShadow: selected
                  ? <BoxShadow>[
                      BoxShadow(
                        color: accent.withValues(alpha: 0.28),
                        blurRadius: 12,
                        offset: const Offset(0, 4),
                      ),
                    ]
                  : null,
            ),
            child: Text(
              label,
              style: TextStyle(
                color: selected ? foreground : kMuted,
                fontSize: 12,
                fontWeight: FontWeight.w800,
              ),
            ),
          ),
        ),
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
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: <Color>[
            kGold.withValues(alpha: 0.08),
            kCyan.withValues(alpha: 0.05),
            kSurfaceRaised.withValues(alpha: 0.78),
          ],
        ),
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: kGold.withValues(alpha: 0.32), width: 1),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.22),
            blurRadius: 18,
            offset: const Offset(0, 8),
          ),
        ],
      ),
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
                    fontWeight: FontWeight.w800,
                    letterSpacing: 0.4,
                    color: Color(0xFFF8D772),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: kGold.withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(999),
                  border: Border.all(
                    color: kGold.withValues(alpha: 0.45),
                    width: 1,
                  ),
                ),
                child: Text(
                  '$p11 / $target Power 11',
                  style: const TextStyle(
                    color: kGold,
                    fontSize: 11,
                    fontWeight: FontWeight.w800,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 9),
          _ReadinessProgressBar(progress: progress),
          const SizedBox(height: 7),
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

class _ReadinessProgressBar extends StatelessWidget {
  const _ReadinessProgressBar({required this.progress});

  final double progress;

  @override
  Widget build(BuildContext context) {
    final value = progress.clamp(0.0, 1.0).toDouble();
    return Container(
      height: 10,
      padding: const EdgeInsets.all(1.5),
      decoration: BoxDecoration(
        color: kSurfaceDeep,
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: kBorder, width: 1),
      ),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(999),
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            Align(
              alignment: Alignment.centerLeft,
              child: FractionallySizedBox(
                widthFactor: value,
                heightFactor: 1,
                child: const DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      colors: <Color>[kCyan, kAccent, kGold],
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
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
    final color = covered ? kCyan : kMuted;
    final textColor = covered ? const Color(0xFFBFE9FF) : kMuted;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: covered ? 0.14 : 0.08),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(
          color: color.withValues(alpha: covered ? 0.42 : 0.30),
          width: 1,
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Text(
            label,
            style: TextStyle(
              color: textColor,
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
                color: textColor,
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
                Flexible(
                  child: Text(
                    player.name.isEmpty ? 'Unknown player' : player.name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontSize: 17,
                      fontWeight: FontWeight.w800,
                      color: kInk,
                    ),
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
        color: kSurfaceDeep.withValues(alpha: 0.72),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: kBorder, width: 1),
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
                    Expanded(
                      child: Row(
                        children: <Widget>[
                          Flexible(
                            child: Text(
                              recommendation.brawlerName,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                fontSize: 15,
                                fontWeight: FontWeight.w700,
                                color: kInk,
                              ),
                            ),
                          ),
                          const SizedBox(width: 6),
                          TierBadge(tier: recommendation.tier),
                        ],
                      ),
                    ),
                    const SizedBox(width: 6),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 7,
                        vertical: 3,
                      ),
                      decoration: BoxDecoration(
                        color: (affordable ? kOk : kDanger).withValues(
                          alpha: 0.14,
                        ),
                        borderRadius: BorderRadius.circular(999),
                        border: Border.all(
                          color: (affordable ? kOk : kDanger).withValues(
                            alpha: 0.55,
                          ),
                          width: 1,
                        ),
                      ),
                      child: Text(
                        affordable ? '[OK]' : '[DEFICIT]',
                        style: TextStyle(
                          color: affordable ? kOk : kDanger,
                          fontSize: 11,
                          fontWeight: FontWeight.w800,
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
        color: kCyan.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: kCyan.withValues(alpha: 0.34), width: 1),
      ),
      child: Text(
        label,
        style: const TextStyle(
          color: kCyan,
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
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: color.withValues(alpha: 0.30), width: 1),
      ),
      child: Text(
        label,
        style: TextStyle(
          color: color,
          fontSize: 11,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}
