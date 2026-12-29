import 'dart:convert';

import 'package:bs_mobile/core/api_client.dart';
import 'package:bs_mobile/core/api_config.dart';
import 'package:bs_mobile/core/models.dart';
import 'package:bs_mobile/core/providers.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

Map<String, dynamic> _decode(String raw) =>
    Map<String, dynamic>.from(jsonDecode(raw) as Map);

void main() {
  group('models', () {
    test('parses HealthResponse', () {
      final json = _decode('''
      {
        "status": "ok",
        "service": "brawl-planner-rs",
        "meta_brawler_count": 111,
        "meta_map_count": 4,
        "player_cache_ttl_secs": 180,
        "events_cache_ttl_secs": 300,
        "disclaimer": "This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell's Fan Content Policy."
      }
      ''');
      final health = HealthResponse.fromJson(json);
      expect(health.status, 'ok');
      expect(health.service, 'brawl-planner-rs');
      expect(health.metaBrawlerCount, 111);
      expect(health.metaMapCount, 4);
      expect(health.rankedSeason, isNull);
      expect(health.rankedMapCount, 0);
      expect(health.playerCacheTtlSecs, 180);
      expect(health.eventsCacheTtlSecs, 300);
      expect(health.disclaimer, kFallbackDisclaimer);
    });

    test('parses HealthResponse ranked fields', () {
      final json = _decode('''
      {
        "status": "ok",
        "service": "brawl-planner-rs",
        "meta_brawler_count": 111,
        "meta_map_count": 25,
        "ranked_season": 52,
        "ranked_map_count": 24,
        "player_cache_ttl_secs": 180,
        "events_cache_ttl_secs": 300,
        "disclaimer": "fan content"
      }
      ''');
      final health = HealthResponse.fromJson(json);
      expect(health.rankedSeason, 52);
      expect(health.rankedMapCount, 24);
      expect(health.metaMapCount, 25);
      expect(health.disclaimer, 'fan content');
    });

    test('parses BrawlerMetadataResponse with exact Rust field names', () {
      final json = _decode('''
      {
        "brawlers": {
          "16000110": {
            "id": 16000110,
            "name": "Vince",
            "class": "Damage Dealer",
            "rarity": "Mythic",
            "rarity_color": "#fe5e72"
          },
          "16000111": {
            "id": 16000111,
            "name": "Trimmed",
            "class": null,
            "rarity": "Rare",
            "rarity_color": null
          }
        },
        "count": 2,
        "source": "brawlapi"
      }
      ''');
      final response = BrawlerMetadataResponse.fromJson(json);
      expect(response.count, 2);
      expect(response.source, 'brawlapi');
      final vince = response.brawlers[16000110]!;
      expect(vince.name, 'Vince');
      expect(vince.brawlerClass, 'Damage Dealer');
      expect(vince.rarity, 'Mythic');
      expect(vince.rarityColor, '#fe5e72');
      expect(vince.classRarityLabel, 'Damage Dealer · Mythic');
      final trimmed = response.brawlers[16000111]!;
      expect(trimmed.brawlerClass, isNull);
      expect(trimmed.classRarityLabel, 'Rare');
    });

    test('parses ActiveEventsResponse with camelCase windows', () {
      final json = _decode('''
      {
        "events": [
          {
            "mode": "gemGrab",
            "map_name": "Hard Rock Mine",
            "windows": [
              {
                "startTime": "2026-12-27T00:00:00Z",
                "endTime": "2026-12-28T00:00:00Z"
              }
            ],
            "in_meta": true
          }
        ],
        "cached_at_epoch_secs": 1782000000,
        "disclaimer": "fan content"
      }
      ''');
      final response = ActiveEventsResponse.fromJson(json);
      expect(response.cachedAtEpochSecs, 1782000000);
      expect(response.disclaimer, 'fan content');
      expect(response.events, hasLength(1));
      final event = response.events.single;
      expect(event.mode, 'gemGrab');
      expect(event.mapName, 'Hard Rock Mine');
      expect(event.inMeta, isTrue);
      expect(event.windows.single.startTime, '2026-12-27T00:00:00Z');
      expect(event.windows.single.endTime, '2026-12-28T00:00:00Z');
    });

    test('parses PlayerPlanResponse and recommendation rows', () {
      final json = _decode('''
      {
        "player": {
          "player_tag": "2PP0",
          "name": "CanaryPlayer",
          "brawlers": [
            {
              "name": "Shelly",
              "id": 1,
              "power_level": 7,
              "owned_gadget": true,
              "owned_star_power": false,
              "owned_gears": 2,
              "owned_hypercharge": false,
              "buffies": {"owned": 1}
            }
          ]
        },
        "meta_brawler_count": 111,
        "budget": {
          "coins": 50000,
          "pp": 20000,
          "coin_weight": 1.0,
          "pp_weight": 2.0,
          "include_buffies": true,
          "include_unrated": true
        },
        "rated_count": 1,
        "unrated_count": 0,
        "total_steps": 1,
        "recommendations": [
          {
            "brawler_name": "Shelly",
            "brawler_id": 1,
            "tier": "A",
            "is_rated": true,
            "step": "PowerTo9StarPower",
            "current_power": 7,
            "target_power": 9,
            "coin_cost": 1000,
            "pp_cost": 100,
            "weighted_cost": 1200.0,
            "meta_score": 0.8,
            "mode_coverage": 3,
            "milestone_gain": 0.2,
            "roi_score": 0.5,
            "affordable_now": true
          }
        ],
        "disclaimer": "fan content"
      }
      ''');
      final response = PlayerPlanResponse.fromJson(json);
      expect(response.player.playerTag, '2PP0');
      expect(response.player.name, 'CanaryPlayer');
      final owned = response.player.brawlers.single;
      expect(owned.name, 'Shelly');
      expect(owned.id, 1);
      expect(owned.powerLevel, 7);
      expect(owned.ownedGadget, isTrue);
      expect(owned.ownedStarPower, isFalse);
      expect(owned.ownedGears, 2);
      expect(owned.ownedHypercharge, isFalse);
      expect(owned.buffies.owned, 1);
      expect(response.metaBrawlerCount, 111);
      expect(response.budget.coins, 50000);
      expect(response.budget.pp, 20000);
      expect(response.budget.coinWeight, 1.0);
      expect(response.budget.ppWeight, 2.0);
      expect(response.budget.includeBuffies, isTrue);
      expect(response.budget.includeUnrated, isTrue);
      expect(response.ratedCount, 1);
      expect(response.unratedCount, 0);
      expect(response.totalSteps, 1);
      expect(response.strategy, UpgradeStrategy.resourceEfficiency);
      expect(response.rankedSummary, isNull);
      final recommendation = response.recommendations.single;
      expect(recommendation.brawlerName, 'Shelly');
      expect(recommendation.brawlerId, 1);
      expect(recommendation.tier, 'A');
      expect(recommendation.isRated, isTrue);
      expect(recommendation.step, 'PowerTo9StarPower');
      expect(recommendation.currentPower, 7);
      expect(recommendation.targetPower, 9);
      expect(recommendation.coinCost, 1000);
      expect(recommendation.ppCost, 100);
      expect(recommendation.weightedCost, 1200.0);
      expect(recommendation.metaScore, 0.8);
      expect(recommendation.modeCoverage, 3);
      expect(recommendation.milestoneGain, 0.2);
      expect(recommendation.roiScore, 0.5);
      expect(recommendation.affordableNow, isTrue);
      expect(recommendation.reasons, isEmpty);
      expect(recommendation.rankedMapsStrong, 0);
      expect(response.disclaimer, 'fan content');
    });

    test('parses UpgradeStrategy values and falls back safely', () {
      expect(
        UpgradeStrategy.fromJson('resource_efficiency'),
        UpgradeStrategy.resourceEfficiency,
      );
      expect(
        UpgradeStrategy.fromJson('ranked_efficiency'),
        UpgradeStrategy.rankedEfficiency,
      );
      expect(
        UpgradeStrategy.fromJson('unknown'),
        UpgradeStrategy.resourceEfficiency,
      );
      expect(
        UpgradeStrategy.fromJson(null),
        UpgradeStrategy.resourceEfficiency,
      );
      expect(UpgradeStrategy.resourceEfficiency.value, 'resource_efficiency');
      expect(UpgradeStrategy.rankedEfficiency.value, 'ranked_efficiency');
    });

    test('parses ranked PlayerPlanResponse readiness summary and reasons', () {
      final json = _decode('''
      {
        "player": {
          "player_tag": "2PP0",
          "name": "CanaryPlayer",
          "brawlers": []
        },
        "meta_brawler_count": 111,
        "budget": {
          "coins": 50000,
          "pp": 20000,
          "coin_weight": 1.0,
          "pp_weight": 2.0,
          "include_buffies": true,
          "include_unrated": true
        },
        "rated_count": 1,
        "unrated_count": 0,
        "total_steps": 1,
        "strategy": "ranked_efficiency",
        "ranked_summary": {
          "p11_count": 4,
          "diamond_target": 12,
          "modes_covered": 1,
          "total_ranked_modes": 6,
          "mode_coverage": [
            {
              "mode": "gemGrab",
              "ready_p11_count": 2,
              "total_ranked_maps": 4
            },
            {
              "mode": "bounty",
              "ready_p11_count": 0,
              "total_ranked_maps": 4
            }
          ]
        },
        "recommendations": [
          {
            "brawler_name": "Spike",
            "brawler_id": 1,
            "tier": "S",
            "is_rated": true,
            "step": "RankedReady",
            "current_power": 10,
            "target_power": 11,
            "coin_cost": 7800,
            "pp_cost": 1440,
            "weighted_cost": 10680.0,
            "meta_score": 0.95,
            "mode_coverage": 8,
            "milestone_gain": 1.0,
            "roi_score": 0.5,
            "affordable_now": true,
            "reasons": ["S-Tier meta", "Strong on 8/24 Ranked maps"],
            "ranked_maps_strong": 8
          }
        ],
        "disclaimer": "fan content"
      }
      ''');
      final response = PlayerPlanResponse.fromJson(json);
      expect(response.strategy, UpgradeStrategy.rankedEfficiency);
      final summary = response.rankedSummary;
      expect(summary, isNotNull);
      expect(summary!.p11Count, 4);
      expect(summary.diamondTarget, 12);
      expect(summary.modesCovered, 1);
      expect(summary.totalRankedModes, 6);
      expect(summary.modeCoverage, hasLength(2));
      final gem = summary.modeCoverage.first;
      expect(gem.mode, 'gemGrab');
      expect(gem.readyP11Count, 2);
      expect(gem.totalRankedMaps, 4);
      final bounty = summary.modeCoverage.last;
      expect(bounty.mode, 'bounty');
      expect(bounty.readyP11Count, 0);
      expect(bounty.totalRankedMaps, 4);

      final recommendation = response.recommendations.single;
      expect(recommendation.step, 'RankedReady');
      expect(recommendation.targetPower, 11);
      expect(recommendation.reasons, <String>[
        'S-Tier meta',
        'Strong on 8/24 Ranked maps',
      ]);
      expect(recommendation.rankedMapsStrong, 8);
    });

    test('parses PlayerMapsResponse with picks and upgrade target', () {
      final json = _decode('''
      {
        "player": {
          "player_tag": "2PP0",
          "name": "CanaryPlayer",
          "brawlers": []
        },
        "active_only": true,
        "mode_filter": "gemGrab",
        "maps": [
          {
            "map_name": "Hard Rock Mine",
            "mode": "gemGrab",
            "picks": [
              {
                "brawler_name": "Shelly",
                "brawler_id": 1,
                "power_level": 9,
                "fit_score": 0.9,
                "readiness": 0.8,
                "account_fit": 0.72
              }
            ],
            "upgrade_target": {
              "brawler_name": "Colt",
              "brawler_id": 2,
              "power_level": 5,
              "fit_score": 0.7,
              "readiness": 0.4,
              "account_fit": 0.28
            }
          },
          {
            "map_name": "Skull Creek",
            "mode": "showdown",
            "picks": [],
            "upgrade_target": null
          }
        ],
        "disclaimer": "fan content"
      }
      ''');
      final response = PlayerMapsResponse.fromJson(json);
      expect(response.player.playerTag, '2PP0');
      expect(response.activeOnly, isTrue);
      expect(response.modeFilter, 'gemGrab');
      expect(response.pool, MapPool.all);
      expect(response.rankedSeason, isNull);
      expect(response.modeSummaries, isEmpty);
      expect(response.maps, hasLength(2));
      final map = response.maps.first;
      expect(map.mapName, 'Hard Rock Mine');
      expect(map.mode, 'gemGrab');
      expect(map.inRanked, isFalse);
      expect(map.underleveledWarnings, isEmpty);
      expect(map.unownedTopPicks, isEmpty);
      final pick = map.picks.single;
      expect(pick.brawlerName, 'Shelly');
      expect(pick.brawlerId, 1);
      expect(pick.powerLevel, 9);
      expect(pick.fitScore, 0.9);
      expect(pick.readiness, 0.8);
      expect(pick.accountFit, 0.72);
      expect(pick.myTier, isNull);
      final target = map.upgradeTarget!;
      expect(target.brawlerName, 'Colt');
      expect(target.brawlerId, 2);
      expect(target.powerLevel, 5);
      expect(response.maps.last.upgradeTarget, isNull);
      expect(response.maps.last.picks, isEmpty);
    });

    test('parses ranked PlayerMapsResponse with warnings and summaries', () {
      final json = _decode('''
      {
        "player": {
          "player_tag": "2PP0",
          "name": "CanaryPlayer",
          "brawlers": []
        },
        "active_only": false,
        "mode_filter": "gemGrab",
        "pool": "ranked",
        "ranked_season": 52,
        "mode_summaries": [
          {
            "mode": "gemGrab",
            "map_count": 1,
            "top_picks": [
              {
                "brawler_name": "Spike",
                "meta_tier": "S",
                "average_fit": 0.92,
                "mode_score": 0.92,
                "map_count": 1,
                "owned_power": 11,
                "ranked_ready": true
              },
              {
                "brawler_name": "Shelly",
                "meta_tier": null,
                "average_fit": 0.8,
                "mode_score": 0.8,
                "map_count": 1,
                "owned_power": null,
                "ranked_ready": false
              }
            ]
          }
        ],
        "maps": [
          {
            "map_name": "Hard Rock Mine",
            "mode": "gemGrab",
            "in_ranked": true,
            "picks": [
              {
                "brawler_name": "Spike",
                "brawler_id": 1,
                "power_level": 11,
                "fit_score": 0.9,
                "readiness": 1.0,
                "account_fit": 0.9,
                "my_tier": "S"
              }
            ],
            "upgrade_target": null,
            "underleveled_warnings": [
              {
                "brawler_name": "Shelly",
                "meta_tier": "A",
                "map_fit_score": 0.95,
                "current_power": 10,
                "current_account_fit": 0.0,
                "potential_account_fit": 0.95,
                "beats_current_best_by": 0.05,
                "ranked_ineligible": true,
                "message": "Shelly is top meta on Hard Rock Mine (95% fit) but Power 10 — upgrade to Power 11 to unlock for Ranked."
              }
            ],
            "unowned_top_picks": [
              {"brawler_name": "Colt", "score": 0.88}
            ]
          }
        ],
        "disclaimer": "fan content"
      }
      ''');
      final response = PlayerMapsResponse.fromJson(json);
      expect(response.pool, MapPool.ranked);
      expect(response.rankedSeason, 52);
      expect(response.modeSummaries, hasLength(1));
      final summary = response.modeSummaries.single;
      expect(summary.mode, 'gemGrab');
      expect(summary.mapCount, 1);
      expect(summary.topPicks, hasLength(2));
      final readyPick = summary.topPicks.first;
      expect(readyPick.brawlerName, 'Spike');
      expect(readyPick.metaTier, 'S');
      expect(readyPick.averageFit, 0.92);
      expect(readyPick.modeScore, 0.92);
      expect(readyPick.mapCount, 1);
      expect(readyPick.ownedPower, 11);
      expect(readyPick.rankedReady, isTrue);
      final unownedPick = summary.topPicks.last;
      expect(unownedPick.metaTier, isNull);
      expect(unownedPick.ownedPower, isNull);
      expect(unownedPick.rankedReady, isFalse);

      final map = response.maps.single;
      expect(map.inRanked, isTrue);
      expect(map.picks.single.myTier, 'S');
      expect(map.underleveledWarnings, hasLength(1));
      final warning = map.underleveledWarnings.single;
      expect(warning.brawlerName, 'Shelly');
      expect(warning.metaTier, 'A');
      expect(warning.mapFitScore, 0.95);
      expect(warning.currentPower, 10);
      expect(warning.currentAccountFit, 0.0);
      expect(warning.potentialAccountFit, 0.95);
      expect(warning.beatsCurrentBestBy, 0.05);
      expect(warning.rankedIneligible, isTrue);
      expect(warning.message, contains('Power 11'));
      expect(map.unownedTopPicks, hasLength(1));
      expect(map.unownedTopPicks.single.brawlerName, 'Colt');
      expect(map.unownedTopPicks.single.score, 0.88);
      expect(MapPool.fromJson('ranked'), MapPool.ranked);
      expect(MapPool.fromJson('all'), MapPool.all);
      expect(MapPool.fromJson(null), MapPool.all);
      expect(MapPool.ranked.value, 'ranked');
    });

    test('parses ApiErrorResponse', () {
      final error = ApiErrorResponse.fromJson(
        _decode('{"error":"player not found","code":"player_not_found"}'),
      );
      expect(error.error, 'player not found');
      expect(error.code, 'player_not_found');
    });
  });

  group('player tag normalization', () {
    test('strips one hash, trims, and uppercases', () {
      expect(normalizePlayerTag('  #2pp0  '), '2PP0');
      expect(normalizePlayerTag('2pp0'), '2PP0');
      expect(normalizePlayerTag('#0289PYLQGRJCUV'), '0289PYLQGRJCUV');
    });

    test('rejects empty, double-hash, and non-alphabet tags', () {
      for (final bad in <String>['', '   ', '#', '##2PP0', '#2PPI', '#2PPO']) {
        expect(
          () => normalizePlayerTag(bad),
          throwsA(isA<FormatException>()),
          reason: 'expected rejection for "$bad"',
        );
      }
    });
  });

  group('ApiConfig and BsApiClient', () {
    test('release validation requires https and rejects unsafe URLs', () {
      expect(
        ApiConfig.validateBaseUrl(
          'http://10.0.2.2:8501',
          releaseOverride: true,
        ),
        'Release builds require an https:// API base URL.',
      );
      expect(
        ApiConfig.validateBaseUrl(
          'https://api.example.test',
          releaseOverride: true,
        ),
        isNull,
      );
      expect(
        ApiConfig.validateBaseUrl(
          'http://127.0.0.1:8501',
          releaseOverride: false,
        ),
        isNull,
      );
      expect(
        ApiConfig.validateBaseUrl('ftp://example.com', releaseOverride: false),
        isNotNull,
      );
      expect(
        ApiConfig.validateBaseUrl(
          'https://user:pass@example.com',
          releaseOverride: true,
        ),
        isNotNull,
      );
      expect(
        ApiConfig.validateBaseUrl(
          'https://example.com/?token=1',
          releaseOverride: true,
        ),
        isNotNull,
      );
    });

    test('normalizes bare hostnames, whitespace, and trailing slashes', () {
      expect(
        ApiConfig.normalizeBaseUrl('  example.workers.dev/  '),
        'https://example.workers.dev',
      );
      expect(
        ApiConfig.normalizeBaseUrl('example.workers.dev/api///'),
        'https://example.workers.dev/api',
      );
      expect(
        ApiConfig.normalizeBaseUrl('https://api.example.test///'),
        'https://api.example.test',
      );
      expect(ApiConfig.normalizeBaseUrl('   '), '');
      expect(
        ApiConfig.validateBaseUrl('example.workers.dev', releaseOverride: true),
        isNull,
      );
      expect(
        ApiConfig.validateBaseUrl(
          ' example.workers.dev/api ',
          releaseOverride: true,
        ),
        isNull,
      );
      expect(
        ApiConfig.validateBaseUrl('http://example.com', releaseOverride: true),
        'Release builds require an https:// API base URL.',
      );
    });

    test('rejects malformed hosts, empty input, and embedded whitespace', () {
      final invalid = <String>[
        '',
        '   ',
        'https://',
        'https://exa mple.com',
        'https://example.com bad',
        'exa mple.com',
        'https://-bad.example.com',
        'https://bad-.example.com',
        'https://example..com',
        'https://exa_mple.com',
        'https://example',
      ];
      for (final raw in invalid) {
        expect(
          ApiConfig.validateBaseUrl(raw, releaseOverride: false),
          isNotNull,
          reason: 'expected rejection for "$raw"',
        );
      }
    });

    test('saveOverride persists normalized bare hostnames', () async {
      SharedPreferences.setMockInitialValues(<String, Object>{});
      final saved = await ApiConfig.saveOverride(
        '  example.workers.dev/api/  ',
      );
      expect(saved.baseUrl, 'https://example.workers.dev/api');
      final prefs = await SharedPreferences.getInstance();
      expect(
        prefs.getString(ApiConfig.preferencesKey),
        'https://example.workers.dev/api',
      );
    });

    test('loads and persists UpgradeStrategy with default fallback', () async {
      SharedPreferences.setMockInitialValues(<String, Object>{});
      expect(await loadUpgradeStrategy(), UpgradeStrategy.resourceEfficiency);
      await persistUpgradeStrategy(UpgradeStrategy.rankedEfficiency);
      expect(await loadUpgradeStrategy(), UpgradeStrategy.rankedEfficiency);
      final prefs = await SharedPreferences.getInstance();
      expect(
        prefs.getString(upgradeStrategyPreferenceKey),
        'ranked_efficiency',
      );
    });

    test('debug default base URL is loopback', () {
      final base = ApiConfig.initial().baseUrl;
      expect(
        base == ApiConfig.localDebugBaseUrl ||
            base == ApiConfig.androidDebugBaseUrl,
        isTrue,
      );
    });

    test('builds proxied portrait URLs on the configured base host', () {
      final client = BsApiClient(baseUrl: 'https://api.example.test/');
      expect(client.baseUrl, 'https://api.example.test');
      expect(
        client.iconUrl(16000110),
        'https://api.example.test/api/v1/brawlers/16000110/icon',
      );
      final bareClient = BsApiClient(baseUrl: 'example.workers.dev/api/');
      expect(bareClient.baseUrl, 'https://example.workers.dev/api');
      expect(
        bareClient.iconUrl(7),
        'https://example.workers.dev/api/api/v1/brawlers/7/icon',
      );
    });
  });
}
