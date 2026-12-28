import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models.dart';
import 'analysis_state.dart';
import 'common.dart';

class UpgradeOrderTab extends ConsumerWidget {
  const UpgradeOrderTab({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(analysisProvider);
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
      return const EmptyTabState(
        icon: Icons.trending_up,
        title: 'Ready to plan',
        message: 'Enter a player tag and tap Analyze Account.',
      );
    }

    final recommendations = plan.recommendations;
    final itemCount = recommendations.isEmpty ? 2 : recommendations.length + 1;
    return ListView.builder(
      padding: const EdgeInsets.fromLTRB(12, 4, 12, 24),
      itemCount: itemCount,
      itemBuilder: (context, index) {
        if (index == 0) return _PlanHeader(plan: plan);
        if (recommendations.isEmpty) {
          return const Padding(
            padding: EdgeInsets.symmetric(vertical: 16),
            child: Text(
              'No upgrade recommendations for the current filters.',
              style: TextStyle(color: kMuted),
            ),
          );
        }
        final recommendation = recommendations[index - 1];
        return Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: _RecommendationCard(
            recommendation: recommendation,
            metadata: state.metadata[recommendation.brawlerId],
            budget: plan.budget,
          ),
        );
      },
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
              ],
            ),
          ),
        ],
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
