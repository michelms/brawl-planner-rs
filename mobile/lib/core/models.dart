/// Immutable Dart models matching the verified Rust backend JSON payloads.
library;

const String kFallbackDisclaimer =
    'This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell\'s Fan Content Policy.';

Map<String, dynamic> _asMap(Object? value) =>
    value is Map ? Map<String, dynamic>.from(value) : <String, dynamic>{};

String _asString(Object? value, {String fallback = ''}) =>
    value is String ? value : fallback;

String? _asNullableString(Object? value) => value is String ? value : null;

int _asInt(Object? value, {int fallback = 0}) =>
    value is num ? value.toInt() : fallback;

int? _asNullableInt(Object? value) => value is num ? value.toInt() : null;

double _asDouble(Object? value, {double fallback = 0}) =>
    value is num ? value.toDouble() : fallback;

bool _asBool(Object? value, {bool fallback = false}) =>
    value is bool ? value : fallback;

List<dynamic> _asList(Object? value) => value is List ? value : const [];

/// Map pool query values accepted by `/api/v1/players/{tag}/maps`.
enum MapPool {
  all('all'),
  ranked('ranked');

  const MapPool(this.value);

  final String value;

  static MapPool fromJson(Object? raw) =>
      raw == 'ranked' ? MapPool.ranked : MapPool.all;

  @override
  String toString() => value;
}

/// Upgrade ranking strategy values accepted by `/api/v1/players/{tag}/plan`.
enum UpgradeStrategy {
  resourceEfficiency('resource_efficiency'),
  rankedEfficiency('ranked_efficiency');

  const UpgradeStrategy(this.value);

  final String value;

  static UpgradeStrategy fromJson(Object? raw) => raw == 'ranked_efficiency'
      ? UpgradeStrategy.rankedEfficiency
      : UpgradeStrategy.resourceEfficiency;

  @override
  String toString() => value;
}

class ApiErrorResponse {
  const ApiErrorResponse({required this.error, required this.code});

  final String error;
  final String code;

  factory ApiErrorResponse.fromJson(Map<String, dynamic> json) {
    return ApiErrorResponse(
      error: _asString(json['error']),
      code: _asString(json['code']),
    );
  }
}

class HealthResponse {
  const HealthResponse({
    required this.status,
    required this.service,
    required this.metaBrawlerCount,
    required this.metaMapCount,
    required this.playerCacheTtlSecs,
    required this.eventsCacheTtlSecs,
    required this.disclaimer,
    this.rankedSeason,
    this.rankedMapCount = 0,
  });

  final String status;
  final String service;
  final int metaBrawlerCount;
  final int metaMapCount;
  final int? rankedSeason;
  final int rankedMapCount;
  final int playerCacheTtlSecs;
  final int eventsCacheTtlSecs;
  final String disclaimer;

  factory HealthResponse.fromJson(Map<String, dynamic> json) {
    return HealthResponse(
      status: _asString(json['status']),
      service: _asString(json['service']),
      metaBrawlerCount: _asInt(json['meta_brawler_count']),
      metaMapCount: _asInt(json['meta_map_count']),
      rankedSeason: _asNullableInt(json['ranked_season']),
      rankedMapCount: _asInt(json['ranked_map_count']),
      playerCacheTtlSecs: _asInt(json['player_cache_ttl_secs']),
      eventsCacheTtlSecs: _asInt(json['events_cache_ttl_secs']),
      disclaimer: _asString(json['disclaimer'], fallback: kFallbackDisclaimer),
    );
  }
}

class BrawlerMetadata {
  const BrawlerMetadata({
    required this.id,
    required this.name,
    this.brawlerClass,
    this.rarity,
    this.rarityColor,
  });

  final int id;
  final String name;
  final String? brawlerClass;
  final String? rarity;
  final String? rarityColor;

  String get classRarityLabel {
    final parts = <String>[
      if (brawlerClass != null && brawlerClass!.trim().isNotEmpty)
        brawlerClass!.trim(),
      if (rarity != null && rarity!.trim().isNotEmpty) rarity!.trim(),
    ];
    return parts.isEmpty ? 'Unrated' : parts.join(' · ');
  }

  factory BrawlerMetadata.fromJson(Map<String, dynamic> json) {
    return BrawlerMetadata(
      id: _asInt(json['id']),
      name: _asString(json['name']),
      brawlerClass: _asNullableString(json['class']),
      rarity: _asNullableString(json['rarity']),
      rarityColor: _asNullableString(json['rarity_color']),
    );
  }
}

class BrawlerMetadataResponse {
  const BrawlerMetadataResponse({
    required this.brawlers,
    required this.count,
    required this.source,
  });

  final Map<int, BrawlerMetadata> brawlers;
  final int count;
  final String source;

  factory BrawlerMetadataResponse.fromJson(Map<String, dynamic> json) {
    final parsed = <int, BrawlerMetadata>{};
    final rawBrawlers = _asMap(json['brawlers']);
    for (final entry in rawBrawlers.entries) {
      final metadata = BrawlerMetadata.fromJson(_asMap(entry.value));
      final id = int.tryParse(entry.key) ?? metadata.id;
      parsed[id] = metadata;
    }
    return BrawlerMetadataResponse(
      brawlers: Map.unmodifiable(parsed),
      count: _asInt(json['count'], fallback: parsed.length),
      source: _asString(json['source'], fallback: 'brawlapi'),
    );
  }
}

class EventWindow {
  const EventWindow({required this.startTime, required this.endTime});

  final String startTime;
  final String endTime;

  factory EventWindow.fromJson(Map<String, dynamic> json) {
    return EventWindow(
      startTime: _asString(json['startTime']),
      endTime: _asString(json['endTime']),
    );
  }
}

class ActiveEvent {
  const ActiveEvent({
    required this.mode,
    required this.mapName,
    required this.windows,
    required this.inMeta,
  });

  final String mode;
  final String mapName;
  final List<EventWindow> windows;
  final bool inMeta;

  factory ActiveEvent.fromJson(Map<String, dynamic> json) {
    return ActiveEvent(
      mode: _asString(json['mode']),
      mapName: _asString(json['map_name']),
      windows: List.unmodifiable(
        _asList(json['windows'])
            .map((item) => EventWindow.fromJson(_asMap(item))),
      ),
      inMeta: _asBool(json['in_meta']),
    );
  }
}

class ActiveEventsResponse {
  const ActiveEventsResponse({
    required this.events,
    required this.cachedAtEpochSecs,
    required this.disclaimer,
  });

  final List<ActiveEvent> events;
  final int cachedAtEpochSecs;
  final String disclaimer;

  factory ActiveEventsResponse.fromJson(Map<String, dynamic> json) {
    return ActiveEventsResponse(
      events: List.unmodifiable(
        _asList(json['events'])
            .map((item) => ActiveEvent.fromJson(_asMap(item))),
      ),
      cachedAtEpochSecs: _asInt(json['cached_at_epoch_secs']),
      disclaimer: _asString(json['disclaimer'], fallback: kFallbackDisclaimer),
    );
  }
}

class BuffieState {
  const BuffieState({required this.owned});

  final int owned;

  factory BuffieState.fromJson(Map<String, dynamic> json) {
    return BuffieState(owned: _asInt(json['owned']));
  }
}

class PlayerBrawler {
  const PlayerBrawler({
    required this.name,
    required this.id,
    required this.powerLevel,
    required this.ownedGadget,
    required this.ownedStarPower,
    required this.ownedGears,
    required this.ownedHypercharge,
    required this.buffies,
  });

  final String name;
  final int id;
  final int powerLevel;
  final bool ownedGadget;
  final bool ownedStarPower;
  final int ownedGears;
  final bool ownedHypercharge;
  final BuffieState buffies;

  factory PlayerBrawler.fromJson(Map<String, dynamic> json) {
    return PlayerBrawler(
      name: _asString(json['name']),
      id: _asInt(json['id']),
      powerLevel: _asInt(json['power_level']),
      ownedGadget: _asBool(json['owned_gadget']),
      ownedStarPower: _asBool(json['owned_star_power']),
      ownedGears: _asInt(json['owned_gears']),
      ownedHypercharge: _asBool(json['owned_hypercharge']),
      buffies: BuffieState.fromJson(_asMap(json['buffies'])),
    );
  }
}

class PlayerProfile {
  const PlayerProfile({
    required this.playerTag,
    required this.name,
    required this.brawlers,
  });

  final String playerTag;
  final String name;
  final List<PlayerBrawler> brawlers;

  factory PlayerProfile.fromJson(Map<String, dynamic> json) {
    return PlayerProfile(
      playerTag: _asString(json['player_tag']),
      name: _asString(json['name']),
      brawlers: List.unmodifiable(
        _asList(json['brawlers'])
            .map((item) => PlayerBrawler.fromJson(_asMap(item))),
      ),
    );
  }
}

class UpgradeRecommendation {
  const UpgradeRecommendation({
    required this.brawlerName,
    required this.brawlerId,
    required this.tier,
    required this.isRated,
    required this.step,
    required this.currentPower,
    required this.targetPower,
    required this.coinCost,
    required this.ppCost,
    required this.weightedCost,
    required this.metaScore,
    required this.modeCoverage,
    required this.milestoneGain,
    required this.roiScore,
    required this.affordableNow,
    this.reasons = const <String>[],
    this.rankedMapsStrong = 0,
  });

  final String brawlerName;
  final int brawlerId;
  final String tier;
  final bool isRated;
  final String step;
  final int currentPower;
  final int targetPower;
  final int coinCost;
  final int ppCost;
  final double weightedCost;
  final double metaScore;
  final int modeCoverage;
  final double milestoneGain;
  final double roiScore;
  final bool affordableNow;
  final List<String> reasons;
  final int rankedMapsStrong;

  factory UpgradeRecommendation.fromJson(Map<String, dynamic> json) {
    final reasons = _asList(json['reasons'])
        .whereType<String>()
        .map((reason) => reason.trim())
        .where((reason) => reason.isNotEmpty)
        .toList();
    return UpgradeRecommendation(
      brawlerName: _asString(json['brawler_name']),
      brawlerId: _asInt(json['brawler_id']),
      tier: _asString(json['tier'], fallback: 'D'),
      isRated: _asBool(json['is_rated'], fallback: true),
      step: _asString(json['step']),
      currentPower: _asInt(json['current_power']),
      targetPower: _asInt(json['target_power']),
      coinCost: _asInt(json['coin_cost']),
      ppCost: _asInt(json['pp_cost']),
      weightedCost: _asDouble(json['weighted_cost']),
      metaScore: _asDouble(json['meta_score']),
      modeCoverage: _asInt(json['mode_coverage']),
      milestoneGain: _asDouble(json['milestone_gain']),
      roiScore: _asDouble(json['roi_score']),
      affordableNow: _asBool(json['affordable_now']),
      reasons: List.unmodifiable(reasons),
      rankedMapsStrong: _asInt(json['ranked_maps_strong']),
    );
  }
}

class BudgetView {
  const BudgetView({
    required this.coins,
    required this.pp,
    required this.coinWeight,
    required this.ppWeight,
    required this.includeBuffies,
    required this.includeUnrated,
  });

  final int? coins;
  final int? pp;
  final double coinWeight;
  final double ppWeight;
  final bool includeBuffies;
  final bool includeUnrated;

  factory BudgetView.fromJson(Map<String, dynamic> json) {
    return BudgetView(
      coins: _asNullableInt(json['coins']),
      pp: _asNullableInt(json['pp']),
      coinWeight: _asDouble(json['coin_weight']),
      ppWeight: _asDouble(json['pp_weight']),
      includeBuffies: _asBool(json['include_buffies'], fallback: true),
      includeUnrated: _asBool(json['include_unrated'], fallback: true),
    );
  }
}

class ModeCoverage {
  const ModeCoverage({
    required this.mode,
    required this.readyP11Count,
    required this.totalRankedMaps,
  });

  final String mode;
  final int readyP11Count;
  final int totalRankedMaps;

  factory ModeCoverage.fromJson(Map<String, dynamic> json) {
    return ModeCoverage(
      mode: _asString(json['mode']),
      readyP11Count: _asInt(json['ready_p11_count']),
      totalRankedMaps: _asInt(json['total_ranked_maps']),
    );
  }
}

class RankedReadinessSummary {
  const RankedReadinessSummary({
    required this.p11Count,
    required this.diamondTarget,
    required this.modesCovered,
    required this.totalRankedModes,
    this.modeCoverage = const <ModeCoverage>[],
  });

  final int p11Count;
  final int diamondTarget;
  final int modesCovered;
  final int totalRankedModes;
  final List<ModeCoverage> modeCoverage;

  factory RankedReadinessSummary.fromJson(Map<String, dynamic> json) {
    final coverage = List<ModeCoverage>.unmodifiable(
      _asList(json['mode_coverage'])
          .map((item) => ModeCoverage.fromJson(_asMap(item))),
    );
    return RankedReadinessSummary(
      p11Count: _asInt(json['p11_count']),
      diamondTarget: _asInt(json['diamond_target'], fallback: 12),
      modesCovered: _asInt(json['modes_covered']),
      totalRankedModes: _asInt(
        json['total_ranked_modes'],
        fallback: coverage.length,
      ),
      modeCoverage: coverage,
    );
  }
}

class PlayerPlanResponse {
  const PlayerPlanResponse({
    required this.player,
    required this.metaBrawlerCount,
    required this.budget,
    required this.ratedCount,
    required this.unratedCount,
    required this.totalSteps,
    required this.recommendations,
    required this.disclaimer,
    this.strategy = UpgradeStrategy.resourceEfficiency,
    this.rankedSummary,
  });

  final PlayerProfile player;
  final int metaBrawlerCount;
  final BudgetView budget;
  final int ratedCount;
  final int unratedCount;
  final int totalSteps;
  final UpgradeStrategy strategy;
  final RankedReadinessSummary? rankedSummary;
  final List<UpgradeRecommendation> recommendations;
  final String disclaimer;

  factory PlayerPlanResponse.fromJson(Map<String, dynamic> json) {
    final rawSummary = json['ranked_summary'];
    return PlayerPlanResponse(
      player: PlayerProfile.fromJson(_asMap(json['player'])),
      metaBrawlerCount: _asInt(json['meta_brawler_count']),
      budget: BudgetView.fromJson(_asMap(json['budget'])),
      ratedCount: _asInt(json['rated_count']),
      unratedCount: _asInt(json['unrated_count']),
      totalSteps: _asInt(json['total_steps']),
      strategy: UpgradeStrategy.fromJson(json['strategy']),
      rankedSummary: rawSummary is Map
          ? RankedReadinessSummary.fromJson(_asMap(rawSummary))
          : null,
      recommendations: List.unmodifiable(
        _asList(json['recommendations'])
            .map((item) => UpgradeRecommendation.fromJson(_asMap(item))),
      ),
      disclaimer: _asString(json['disclaimer'], fallback: kFallbackDisclaimer),
    );
  }
}

class AccountPick {
  const AccountPick({
    required this.brawlerName,
    required this.brawlerId,
    required this.powerLevel,
    required this.fitScore,
    required this.readiness,
    required this.accountFit,
    this.myTier,
  });

  final String brawlerName;
  final int brawlerId;
  final int powerLevel;
  final double fitScore;
  final double readiness;
  final double accountFit;
  final String? myTier;

  factory AccountPick.fromJson(Map<String, dynamic> json) {
    return AccountPick(
      brawlerName: _asString(json['brawler_name']),
      brawlerId: _asInt(json['brawler_id']),
      powerLevel: _asInt(json['power_level']),
      fitScore: _asDouble(json['fit_score']),
      readiness: _asDouble(json['readiness']),
      accountFit: _asDouble(json['account_fit']),
      myTier: _asNullableString(json['my_tier']),
    );
  }
}

class UnderleveledWarning {
  const UnderleveledWarning({
    required this.brawlerName,
    required this.metaTier,
    required this.mapFitScore,
    required this.currentPower,
    required this.currentAccountFit,
    required this.potentialAccountFit,
    required this.beatsCurrentBestBy,
    required this.rankedIneligible,
    required this.message,
  });

  final String brawlerName;
  final String metaTier;
  final double mapFitScore;
  final int currentPower;
  final double currentAccountFit;
  final double potentialAccountFit;
  final double beatsCurrentBestBy;
  final bool rankedIneligible;
  final String message;

  factory UnderleveledWarning.fromJson(Map<String, dynamic> json) {
    return UnderleveledWarning(
      brawlerName: _asString(json['brawler_name']),
      metaTier: _asString(json['meta_tier'], fallback: 'D'),
      mapFitScore: _asDouble(json['map_fit_score']),
      currentPower: _asInt(json['current_power']),
      currentAccountFit: _asDouble(json['current_account_fit']),
      potentialAccountFit: _asDouble(json['potential_account_fit']),
      beatsCurrentBestBy: _asDouble(json['beats_current_best_by']),
      rankedIneligible: _asBool(json['ranked_ineligible']),
      message: _asString(json['message']),
    );
  }
}

class ModePickSummary {
  const ModePickSummary({
    required this.brawlerName,
    required this.metaTier,
    required this.averageFit,
    required this.modeScore,
    required this.mapCount,
    required this.ownedPower,
    required this.rankedReady,
  });

  final String brawlerName;
  final String? metaTier;
  final double averageFit;
  final double modeScore;
  final int mapCount;
  final int? ownedPower;
  final bool rankedReady;

  factory ModePickSummary.fromJson(Map<String, dynamic> json) {
    return ModePickSummary(
      brawlerName: _asString(json['brawler_name']),
      metaTier: _asNullableString(json['meta_tier']),
      averageFit: _asDouble(json['average_fit']),
      modeScore: _asDouble(json['mode_score']),
      mapCount: _asInt(json['map_count']),
      ownedPower: _asNullableInt(json['owned_power']),
      rankedReady: _asBool(json['ranked_ready']),
    );
  }
}

class ModeRankedSummary {
  const ModeRankedSummary({
    required this.mode,
    required this.mapCount,
    required this.topPicks,
  });

  final String mode;
  final int mapCount;
  final List<ModePickSummary> topPicks;

  factory ModeRankedSummary.fromJson(Map<String, dynamic> json) {
    return ModeRankedSummary(
      mode: _asString(json['mode']),
      mapCount: _asInt(json['map_count']),
      topPicks: List.unmodifiable(
        _asList(json['top_picks'])
            .map((item) => ModePickSummary.fromJson(_asMap(item))),
      ),
    );
  }
}

class MapPickScore {
  const MapPickScore({required this.brawlerName, required this.score});

  final String brawlerName;
  final double score;

  factory MapPickScore.fromJson(Map<String, dynamic> json) {
    return MapPickScore(
      brawlerName: _asString(json['brawler_name']),
      score: _asDouble(json['score']),
    );
  }
}

typedef UnownedTopPick = MapPickScore;

class MapRecommendation {
  const MapRecommendation({
    required this.mapName,
    required this.mode,
    required this.picks,
    required this.upgradeTarget,
    this.inRanked = false,
    this.underleveledWarnings = const <UnderleveledWarning>[],
    this.unownedTopPicks = const <MapPickScore>[],
  });

  final String mapName;
  final String mode;
  final bool inRanked;
  final List<AccountPick> picks;
  final AccountPick? upgradeTarget;
  final List<UnderleveledWarning> underleveledWarnings;
  final List<MapPickScore> unownedTopPicks;

  factory MapRecommendation.fromJson(Map<String, dynamic> json) {
    final rawTarget = json['upgrade_target'];
    return MapRecommendation(
      mapName: _asString(json['map_name']),
      mode: _asString(json['mode']),
      inRanked: _asBool(json['in_ranked']),
      picks: List.unmodifiable(
        _asList(json['picks'])
            .map((item) => AccountPick.fromJson(_asMap(item))),
      ),
      upgradeTarget: rawTarget is Map
          ? AccountPick.fromJson(_asMap(rawTarget))
          : null,
      underleveledWarnings: List.unmodifiable(
        _asList(json['underleveled_warnings'])
            .map((item) => UnderleveledWarning.fromJson(_asMap(item))),
      ),
      unownedTopPicks: List.unmodifiable(
        _asList(json['unowned_top_picks'])
            .map((item) => MapPickScore.fromJson(_asMap(item))),
      ),
    );
  }
}

class PlayerMapsResponse {
  const PlayerMapsResponse({
    required this.player,
    required this.activeOnly,
    required this.modeFilter,
    required this.maps,
    required this.disclaimer,
    this.pool = MapPool.all,
    this.rankedSeason,
    this.modeSummaries = const <ModeRankedSummary>[],
  });

  final PlayerProfile player;
  final bool activeOnly;
  final String? modeFilter;
  final MapPool pool;
  final int? rankedSeason;
  final List<ModeRankedSummary> modeSummaries;
  final List<MapRecommendation> maps;
  final String disclaimer;

  factory PlayerMapsResponse.fromJson(Map<String, dynamic> json) {
    return PlayerMapsResponse(
      player: PlayerProfile.fromJson(_asMap(json['player'])),
      activeOnly: _asBool(json['active_only']),
      modeFilter: _asNullableString(json['mode_filter']),
      pool: MapPool.fromJson(json['pool']),
      rankedSeason: _asNullableInt(json['ranked_season']),
      modeSummaries: List.unmodifiable(
        _asList(json['mode_summaries'])
            .map((item) => ModeRankedSummary.fromJson(_asMap(item))),
      ),
      maps: List.unmodifiable(
        _asList(json['maps'])
            .map((item) => MapRecommendation.fromJson(_asMap(item))),
      ),
      disclaimer: _asString(json['disclaimer'], fallback: kFallbackDisclaimer),
    );
  }
}
