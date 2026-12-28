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
  });

  final String status;
  final String service;
  final int metaBrawlerCount;
  final int metaMapCount;
  final int playerCacheTtlSecs;
  final int eventsCacheTtlSecs;
  final String disclaimer;

  factory HealthResponse.fromJson(Map<String, dynamic> json) {
    return HealthResponse(
      status: _asString(json['status']),
      service: _asString(json['service']),
      metaBrawlerCount: _asInt(json['meta_brawler_count']),
      metaMapCount: _asInt(json['meta_map_count']),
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

  factory UpgradeRecommendation.fromJson(Map<String, dynamic> json) {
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
  });

  final PlayerProfile player;
  final int metaBrawlerCount;
  final BudgetView budget;
  final int ratedCount;
  final int unratedCount;
  final int totalSteps;
  final List<UpgradeRecommendation> recommendations;
  final String disclaimer;

  factory PlayerPlanResponse.fromJson(Map<String, dynamic> json) {
    return PlayerPlanResponse(
      player: PlayerProfile.fromJson(_asMap(json['player'])),
      metaBrawlerCount: _asInt(json['meta_brawler_count']),
      budget: BudgetView.fromJson(_asMap(json['budget'])),
      ratedCount: _asInt(json['rated_count']),
      unratedCount: _asInt(json['unrated_count']),
      totalSteps: _asInt(json['total_steps']),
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
  });

  final String brawlerName;
  final int brawlerId;
  final int powerLevel;
  final double fitScore;
  final double readiness;
  final double accountFit;

  factory AccountPick.fromJson(Map<String, dynamic> json) {
    return AccountPick(
      brawlerName: _asString(json['brawler_name']),
      brawlerId: _asInt(json['brawler_id']),
      powerLevel: _asInt(json['power_level']),
      fitScore: _asDouble(json['fit_score']),
      readiness: _asDouble(json['readiness']),
      accountFit: _asDouble(json['account_fit']),
    );
  }
}

class MapRecommendation {
  const MapRecommendation({
    required this.mapName,
    required this.mode,
    required this.picks,
    required this.upgradeTarget,
  });

  final String mapName;
  final String mode;
  final List<AccountPick> picks;
  final AccountPick? upgradeTarget;

  factory MapRecommendation.fromJson(Map<String, dynamic> json) {
    final rawTarget = json['upgrade_target'];
    return MapRecommendation(
      mapName: _asString(json['map_name']),
      mode: _asString(json['mode']),
      picks: List.unmodifiable(
        _asList(json['picks'])
            .map((item) => AccountPick.fromJson(_asMap(item))),
      ),
      upgradeTarget: rawTarget is Map
          ? AccountPick.fromJson(_asMap(rawTarget))
          : null,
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
  });

  final PlayerProfile player;
  final bool activeOnly;
  final String? modeFilter;
  final List<MapRecommendation> maps;
  final String disclaimer;

  factory PlayerMapsResponse.fromJson(Map<String, dynamic> json) {
    return PlayerMapsResponse(
      player: PlayerProfile.fromJson(_asMap(json['player'])),
      activeOnly: _asBool(json['active_only']),
      modeFilter: _asNullableString(json['mode_filter']),
      maps: List.unmodifiable(
        _asList(json['maps'])
            .map((item) => MapRecommendation.fromJson(_asMap(item))),
      ),
      disclaimer: _asString(json['disclaimer'], fallback: kFallbackDisclaimer),
    );
  }
}
