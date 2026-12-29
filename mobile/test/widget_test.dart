import 'package:bs_mobile/app.dart';
import 'package:bs_mobile/core/api_client.dart';
import 'package:bs_mobile/core/models.dart';
import 'package:bs_mobile/core/providers.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

const RankedReadinessSummary _sampleRankedSummary = RankedReadinessSummary(
  p11Count: 2,
  diamondTarget: 12,
  modesCovered: 1,
  totalRankedModes: 6,
  modeCoverage: <ModeCoverage>[
    ModeCoverage(mode: 'gemGrab', readyP11Count: 1, totalRankedMaps: 4),
    ModeCoverage(mode: 'bounty', readyP11Count: 0, totalRankedMaps: 4),
  ],
);

class _FakeBsApiClient extends BsApiClient {
  _FakeBsApiClient({this.failPlan = false})
    : super(baseUrl: 'https://api.example.test');

  final bool failPlan;
  final List<String> planTags = <String>[];
  final List<UpgradeStrategy> planStrategyCalls = <UpgradeStrategy>[];
  final List<bool> activeOnlyCalls = <bool>[];
  final List<MapPool> poolCalls = <MapPool>[];
  final List<String?> modeCalls = <String?>[];

  PlayerMapsResponse _mapsResponse({
    required MapPool pool,
    required bool activeOnly,
    required String? modeFilter,
    required List<MapRecommendation> maps,
    required List<ModeRankedSummary> summaries,
  }) {
    return PlayerMapsResponse(
      player: const PlayerProfile(
        playerTag: '2PP0',
        name: 'CanaryPlayer',
        brawlers: <PlayerBrawler>[],
      ),
      activeOnly: activeOnly,
      modeFilter: modeFilter,
      pool: pool,
      rankedSeason: 52,
      modeSummaries: summaries,
      maps: maps,
      disclaimer: kFallbackDisclaimer,
    );
  }

  @override
  Future<HealthResponse> health() async {
    return const HealthResponse(
      status: 'ok',
      service: 'brawl-planner-rs',
      metaBrawlerCount: 111,
      metaMapCount: 25,
      rankedSeason: 52,
      rankedMapCount: 24,
      playerCacheTtlSecs: 180,
      eventsCacheTtlSecs: 300,
      disclaimer: kFallbackDisclaimer,
    );
  }

  @override
  Future<BrawlerMetadataResponse> brawlerMetadata() async {
    return BrawlerMetadataResponse(
      brawlers: const <int, BrawlerMetadata>{
        1: BrawlerMetadata(
          id: 1,
          name: 'Shelly',
          brawlerClass: 'Damage Dealer',
          rarity: 'Mythic',
        ),
      },
      count: 1,
      source: 'brawlapi',
    );
  }

  @override
  Future<ActiveEventsResponse> activeEvents() async {
    return ActiveEventsResponse(
      events: List<ActiveEvent>.unmodifiable(const <ActiveEvent>[
        ActiveEvent(
          mode: 'showdown',
          mapName: 'Skull Creek',
          windows: <EventWindow>[
            EventWindow(
              startTime: '2026-12-27T00:00:00Z',
              endTime: '2026-12-28T00:00:00Z',
            ),
          ],
          inMeta: true,
        ),
      ]),
      cachedAtEpochSecs: 1782000000,
      disclaimer: kFallbackDisclaimer,
    );
  }

  @override
  Future<PlayerPlanResponse> playerPlan(
    String rawTag, {
    int? coins,
    int? pp,
    double coinWeight = 1.0,
    double ppWeight = 2.0,
    bool includeBuffies = true,
    bool includeUnrated = true,
    int top = 0,
    UpgradeStrategy strategy = UpgradeStrategy.resourceEfficiency,
  }) async {
    planTags.add(normalizePlayerTag(rawTag));
    planStrategyCalls.add(strategy);
    if (failPlan) {
      throw const BsApiException(
        code: 'upstream_unavailable',
        message: 'upstream game API unavailable',
      );
    }
    if (strategy == UpgradeStrategy.rankedEfficiency) {
      return PlayerPlanResponse(
        player: const PlayerProfile(
          playerTag: '2PP0',
          name: 'CanaryPlayer',
          brawlers: <PlayerBrawler>[],
        ),
        metaBrawlerCount: 111,
        budget: const BudgetView(
          coins: 50000,
          pp: 20000,
          coinWeight: 1.0,
          ppWeight: 2.0,
          includeBuffies: true,
          includeUnrated: true,
        ),
        ratedCount: 1,
        unratedCount: 0,
        totalSteps: 1,
        strategy: UpgradeStrategy.rankedEfficiency,
        rankedSummary: _sampleRankedSummary,
        recommendations: const <UpgradeRecommendation>[
          UpgradeRecommendation(
            brawlerName: 'Spike',
            brawlerId: 1,
            tier: 'S',
            isRated: true,
            step: 'RankedReady',
            currentPower: 10,
            targetPower: 11,
            coinCost: 7800,
            ppCost: 1440,
            weightedCost: 10680,
            metaScore: 0.95,
            modeCoverage: 8,
            milestoneGain: 1.0,
            roiScore: 0.5,
            affordableNow: true,
            reasons: <String>['S-Tier meta', 'Strong on 8/24 Ranked maps'],
            rankedMapsStrong: 8,
          ),
        ],
        disclaimer: kFallbackDisclaimer,
      );
    }
    return PlayerPlanResponse(
      player: const PlayerProfile(
        playerTag: '2PP0',
        name: 'CanaryPlayer',
        brawlers: <PlayerBrawler>[],
      ),
      metaBrawlerCount: 111,
      budget: const BudgetView(
        coins: 50000,
        pp: 20000,
        coinWeight: 1.0,
        ppWeight: 2.0,
        includeBuffies: true,
        includeUnrated: true,
      ),
      ratedCount: 1,
      unratedCount: 0,
      totalSteps: 1,
      strategy: UpgradeStrategy.resourceEfficiency,
      rankedSummary: _sampleRankedSummary,
      recommendations: const <UpgradeRecommendation>[
        UpgradeRecommendation(
          brawlerName: 'Shelly',
          brawlerId: 1,
          tier: 'A',
          isRated: true,
          step: 'PowerTo9StarPower',
          currentPower: 7,
          targetPower: 9,
          coinCost: 1000,
          ppCost: 100,
          weightedCost: 1200,
          metaScore: 0.8,
          modeCoverage: 3,
          milestoneGain: 0.2,
          roiScore: 0.5,
          affordableNow: true,
        ),
      ],
      disclaimer: kFallbackDisclaimer,
    );
  }

  @override
  Future<PlayerMapsResponse> playerMaps(
    String rawTag, {
    MapPool pool = MapPool.all,
    String? mode,
    int top = 3,
    bool activeOnly = false,
  }) async {
    poolCalls.add(pool);
    modeCalls.add(mode);
    activeOnlyCalls.add(activeOnly);
    final trimmedMode = mode?.trim();

    if (trimmedMode == 'bounty') {
      return _mapsResponse(
        pool: pool,
        activeOnly: activeOnly,
        modeFilter: trimmedMode,
        summaries: const <ModeRankedSummary>[
          ModeRankedSummary(
            mode: 'bounty',
            mapCount: 1,
            topPicks: <ModePickSummary>[
              ModePickSummary(
                brawlerName: 'Piper',
                metaTier: 'A',
                averageFit: 0.9,
                modeScore: 0.9,
                mapCount: 1,
                ownedPower: 10,
                rankedReady: false,
              ),
            ],
          ),
        ],
        maps: const <MapRecommendation>[
          MapRecommendation(
            mapName: 'Goldarm Gulch',
            mode: 'bounty',
            inRanked: true,
            picks: <AccountPick>[
              AccountPick(
                brawlerName: 'Spike',
                brawlerId: 1,
                powerLevel: 11,
                fitScore: 0.82,
                readiness: 1.0,
                accountFit: 0.82,
                myTier: 'S',
              ),
            ],
            upgradeTarget: null,
          ),
        ],
      );
    }

    if (activeOnly) {
      return _mapsResponse(
        pool: pool,
        activeOnly: true,
        modeFilter: trimmedMode,
        summaries: const <ModeRankedSummary>[],
        maps: const <MapRecommendation>[
          MapRecommendation(
            mapName: 'Live Rotation Map',
            mode: 'gemGrab',
            picks: <AccountPick>[
              AccountPick(
                brawlerName: 'Spike',
                brawlerId: 1,
                powerLevel: 11,
                fitScore: 0.88,
                readiness: 1.0,
                accountFit: 0.88,
                myTier: 'S',
              ),
            ],
            upgradeTarget: null,
          ),
        ],
      );
    }

    if (pool == MapPool.ranked) {
      return _mapsResponse(
        pool: MapPool.ranked,
        activeOnly: false,
        modeFilter: trimmedMode,
        summaries: const <ModeRankedSummary>[
          ModeRankedSummary(
            mode: 'gemGrab',
            mapCount: 4,
            topPicks: <ModePickSummary>[
              ModePickSummary(
                brawlerName: 'Spike',
                metaTier: 'S',
                averageFit: 0.92,
                modeScore: 0.86,
                mapCount: 4,
                ownedPower: 11,
                rankedReady: true,
              ),
              ModePickSummary(
                brawlerName: 'Shelly',
                metaTier: 'A',
                averageFit: 0.8,
                modeScore: 0.6,
                mapCount: 3,
                ownedPower: 9,
                rankedReady: false,
              ),
              ModePickSummary(
                brawlerName: 'Fang',
                metaTier: 'B',
                averageFit: 0.75,
                modeScore: 0.5,
                mapCount: 2,
                ownedPower: null,
                rankedReady: false,
              ),
            ],
          ),
        ],
        maps: const <MapRecommendation>[
          MapRecommendation(
            mapName: 'Hard Rock Mine',
            mode: 'gemGrab',
            inRanked: true,
            picks: <AccountPick>[
              AccountPick(
                brawlerName: 'Spike',
                brawlerId: 1,
                powerLevel: 11,
                fitScore: 0.9,
                readiness: 1.0,
                accountFit: 0.9,
                myTier: 'S',
              ),
            ],
            upgradeTarget: null,
            underleveledWarnings: <UnderleveledWarning>[
              UnderleveledWarning(
                brawlerName: 'Shelly',
                metaTier: 'A',
                mapFitScore: 0.95,
                currentPower: 10,
                currentAccountFit: 0.0,
                potentialAccountFit: 0.95,
                beatsCurrentBestBy: 0.05,
                rankedIneligible: true,
                message: 'Shelly is top meta on Hard Rock Mine (95% fit) but Power 10 — upgrade to Power 11 to unlock for Ranked.',
              ),
            ],
            unownedTopPicks: <MapPickScore>[
              MapPickScore(brawlerName: 'Colt', score: 0.88),
            ],
          ),
          MapRecommendation(
            mapName: 'No Ready Map',
            mode: 'gemGrab',
            inRanked: true,
            picks: <AccountPick>[],
            upgradeTarget: null,
          ),
        ],
      );
    }

    return _mapsResponse(
      pool: MapPool.all,
      activeOnly: false,
      modeFilter: trimmedMode,
      summaries: const <ModeRankedSummary>[],
      maps: const <MapRecommendation>[
        MapRecommendation(
          mapName: 'Casual Map',
          mode: 'gemGrab',
          picks: <AccountPick>[
            AccountPick(
              brawlerName: 'Shelly',
              brawlerId: 1,
              powerLevel: 9,
              fitScore: 0.8,
              readiness: 0.85,
              accountFit: 0.68,
              myTier: 'B',
            ),
          ],
          upgradeTarget: null,
        ),
      ],
    );
  }
}

Future<void> _pumpApp(
  WidgetTester tester, {
  required _FakeBsApiClient client,
}) async {
  await tester.pumpWidget(
    ProviderScope(
      overrides: [bsApiClientProvider.overrideWithValue(client)],
      child: const BsApp(),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _analyze(WidgetTester tester) async {
  await tester.enterText(find.byKey(const Key('player_tag_field')), '#2pp0');
  await tester.tap(find.byKey(const Key('analyze_button')));
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('boots, analyzes a tag, and switches all four tabs', (
    tester,
  ) async {
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    expect(find.text('Brawl Planner'), findsOneWidget);
    expect(find.text('Player Tag'), findsOneWidget);
    expect(find.text('Power Pts'), findsOneWidget);
    expect(find.text('Power Points'), findsNothing);
    expect(find.text('PP Weight'), findsOneWidget);
    expect(find.text('Include Buffies'), findsOneWidget);
    expect(find.text('Include Unrated'), findsOneWidget);
    expect(find.text('Analyze Account'), findsOneWidget);

    expect(find.text('Resource'), findsOneWidget);
    expect(find.text('Ranked'), findsOneWidget);

    await _analyze(tester);

    expect(client.planTags, <String>['2PP0']);
    expect(client.planStrategyCalls, <UpgradeStrategy>[
      UpgradeStrategy.resourceEfficiency,
    ]);
    expect(client.poolCalls, <MapPool>[MapPool.ranked]);
    expect(client.activeOnlyCalls, <bool>[false]);
    expect(client.modeCalls, <String?>[null]);
    expect(find.text('CanaryPlayer'), findsOneWidget);
    expect(find.text('Shelly'), findsOneWidget);
    expect(find.text('A'), findsOneWidget);
    expect(find.text('Damage Dealer · Mythic'), findsOneWidget);
    expect(find.text('[OK]'), findsOneWidget);
    expect(find.textContaining('Power 7 → 9'), findsOneWidget);
    expect(find.textContaining('Supercell'), findsWidgets);

    await tester.tap(find.text('Maps'));
    await tester.pumpAndSettle();
    expect(find.text('Ranked'), findsOneWidget);
    expect(find.text('Live Rotation'), findsOneWidget);
    expect(find.text('All Maps'), findsOneWidget);
    expect(find.text('Active Only'), findsNothing);
    expect(find.text('Best in Mode'), findsOneWidget);
    expect(find.text('P11 Ready'), findsOneWidget);
    expect(find.text('P9'), findsOneWidget);
    expect(find.text('Unowned'), findsOneWidget);
    expect(find.text('Hard Rock Mine'), findsOneWidget);
    expect(find.text('My Best Picks'), findsNWidgets(2));
    expect(find.text('My Tier S'), findsOneWidget);
    expect(find.text('P11'), findsOneWidget);
    expect(find.textContaining('Fit 0.90'), findsOneWidget);
    expect(find.text('Underleveled Top Pick'), findsOneWidget);
    expect(
      find.textContaining('Shelly is top meta on Hard Rock Mine'),
      findsOneWidget,
    );
    expect(
      find.textContaining('Unowned top picks: Colt (88%)'),
      findsOneWidget,
    );
    expect(
      find.text('No Power 11 picks ready for Ranked on this map'),
      findsOneWidget,
    );

    await tester.tap(find.text('Rotation'));
    await tester.pumpAndSettle();
    expect(find.text('Live Rotation'), findsOneWidget);
    expect(find.text('Skull Creek'), findsOneWidget);
    expect(find.text('In meta'), findsOneWidget);

    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('API Base URL'), findsNWidgets(2));
    expect(find.text('API Health'), findsOneWidget);
    expect(find.text('brawl-planner-rs'), findsOneWidget);
    expect(find.textContaining('111 brawlers'), findsOneWidget);
    expect(find.textContaining('24 Ranked maps'), findsOneWidget);
    expect(find.textContaining('Supercell'), findsWidgets);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'upgrade strategy toggle refreshes plan and persists preference',
    (tester) async {
      SharedPreferences.setMockInitialValues(<String, Object>{});
      final client = _FakeBsApiClient();
      await _pumpApp(tester, client: client);
      await _analyze(tester);

      expect(client.planStrategyCalls, <UpgradeStrategy>[
        UpgradeStrategy.resourceEfficiency,
      ]);
      expect(find.text('Ranked Readiness'), findsNothing);

      await tester.tap(find.text('Ranked'));
      await tester.pumpAndSettle();

      expect(client.planStrategyCalls.last, UpgradeStrategy.rankedEfficiency);
      final prefs = await SharedPreferences.getInstance();
      expect(
        prefs.getString(upgradeStrategyPreferenceKey),
        'ranked_efficiency',
      );
      expect(find.text('Ranked Readiness'), findsOneWidget);
      expect(find.text('2 / 12 Power 11'), findsOneWidget);
      expect(find.text('1 / 6 modes covered'), findsOneWidget);
      for (final mode in <String>[
        'Gem Grab',
        'Brawl Ball',
        'Heist',
        'Bounty',
        'Hot Zone',
        'Knockout',
      ]) {
        expect(find.text(mode), findsOneWidget, reason: 'mode chip $mode');
      }
      expect(find.text('Ranked Ready (P11)'), findsOneWidget);
      expect(find.text('S-Tier meta'), findsOneWidget);
      expect(find.text('Strong on 8/24 Ranked maps'), findsOneWidget);
      expect(find.text('Spike'), findsOneWidget);
      expect(find.textContaining('Power 10 → 11'), findsOneWidget);

      await tester.tap(find.text('Resource'));
      await tester.pumpAndSettle();

      expect(client.planStrategyCalls.last, UpgradeStrategy.resourceEfficiency);
      expect(
        prefs.getString(upgradeStrategyPreferenceKey),
        'resource_efficiency',
      );
      expect(find.text('Ranked Readiness'), findsNothing);
      expect(find.text('Ranked Ready (P11)'), findsNothing);
      expect(find.text('Shelly'), findsOneWidget);
      expect(find.textContaining('Power 7 → 9'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('ranked strategy layout avoids overflow at 360dp', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(360, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    SharedPreferences.setMockInitialValues(<String, Object>{});
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);
    await _analyze(tester);
    await tester.tap(find.text('Ranked'));
    await tester.pumpAndSettle();

    expect(find.text('Ranked Readiness'), findsOneWidget);
    expect(find.text('2 / 12 Power 11'), findsOneWidget);
    expect(find.text('Ranked Ready (P11)'), findsOneWidget);
    expect(find.text('S-Tier meta'), findsOneWidget);
    expect(find.text('Strong on 8/24 Ranked maps'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('maps tab switches pool and mode chips cleanly', (tester) async {
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);
    await _analyze(tester);
    await tester.tap(find.text('Maps'));
    await tester.pumpAndSettle();

    expect(client.poolCalls.last, MapPool.ranked);
    expect(client.activeOnlyCalls.last, isFalse);
    expect(client.modeCalls.last, isNull);

    await tester.tap(find.text('Live Rotation'));
    await tester.pumpAndSettle();
    expect(client.poolCalls.last, MapPool.all);
    expect(client.activeOnlyCalls.last, isTrue);
    expect(client.modeCalls.last, isNull);
    expect(find.text('Live Rotation Map'), findsOneWidget);

    await tester.tap(find.text('All Maps'));
    await tester.pumpAndSettle();
    expect(client.poolCalls.last, MapPool.all);
    expect(client.activeOnlyCalls.last, isFalse);
    expect(find.text('Casual Map'), findsOneWidget);

    await tester.tap(find.text('Bounty'));
    await tester.pumpAndSettle();
    expect(client.poolCalls.last, MapPool.all);
    expect(client.activeOnlyCalls.last, isFalse);
    expect(client.modeCalls.last, 'bounty');
    expect(find.text('Goldarm Gulch'), findsOneWidget);
    expect(find.text('P10'), findsOneWidget);

    await tester.tap(find.text('All Modes'));
    await tester.pumpAndSettle();
    expect(client.modeCalls.last, isNull);
    expect(find.text('Casual Map'), findsOneWidget);

    await tester.tap(find.text('Ranked'));
    await tester.pumpAndSettle();
    expect(client.poolCalls.last, MapPool.ranked);
    expect(client.activeOnlyCalls.last, isFalse);
    expect(client.modeCalls.last, isNull);
    expect(find.text('Hard Rock Mine'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('settings accepts a bare hostname and normalizes it', (
    tester,
  ) async {
    SharedPreferences.setMockInitialValues(<String, Object>{});
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('api_base_url_field')),
      '  example.workers.dev/  ',
    );
    await tester.tap(find.text('Save URL'));
    await tester.pumpAndSettle();

    final field = tester.widget<TextField>(
      find.byKey(const Key('api_base_url_field')),
    );
    expect(field.controller?.text, 'https://example.workers.dev');
    expect(
      find.textContaining('Current: https://example.workers.dev'),
      findsOneWidget,
    );
    final prefs = await SharedPreferences.getInstance();
    expect(
      prefs.getString('bs_api_base_url_override'),
      'https://example.workers.dev',
    );
    expect(tester.takeException(), isNull);
  });

  testWidgets('compact 360dp layout avoids overflow and truncation', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(360, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    expect(find.text('Power Pts'), findsOneWidget);
    expect(find.text('Power Points'), findsNothing);
    expect(tester.takeException(), isNull);

    await _analyze(tester);
    await tester.tap(find.text('Maps'));
    await tester.pumpAndSettle();
    expect(find.text('Best in Mode'), findsOneWidget);
    expect(find.text('Underleveled Top Pick'), findsOneWidget);
    expect(find.textContaining('My Tier'), findsWidgets);
    expect(tester.takeException(), isNull);

    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('API Base URL'), findsNWidgets(2));
    expect(tester.takeException(), isNull);
  });

  testWidgets('home hero banner renders asset cleanly at 360dp', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(360, 780);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    final heroFinder = find.byWidgetPredicate((widget) {
      if (widget is! Image) return false;
      final image = widget.image;
      return image is AssetImage &&
          image.assetName == 'assets/images/hero_banner.jpg';
    });
    expect(heroFinder, findsOneWidget);
    final heroImage = tester.widget<Image>(heroFinder);
    expect(heroImage.fit, BoxFit.cover);
    expect(heroImage.alignment, const Alignment(0, -0.56));
    expect(find.text('BRAWL PLANNER'), findsOneWidget);
    expect(find.textContaining('Season 52 Ranked'), findsOneWidget);
    expect(find.textContaining('111 brawlers'), findsOneWidget);
    expect(tester.takeException(), isNull);

    await _analyze(tester);
    expect(find.text('CanaryPlayer'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('shows a safe message when the API fails', (tester) async {
    final client = _FakeBsApiClient(failPlan: true);
    await _pumpApp(tester, client: client);

    await tester.enterText(find.byKey(const Key('player_tag_field')), '#2PP0');
    await tester.tap(find.byKey(const Key('analyze_button')));
    await tester.pumpAndSettle();

    expect(find.text('upstream game API unavailable'), findsWidgets);
    expect(find.textContaining('DioException'), findsNothing);
    expect(find.textContaining('StackTrace'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('rejects an invalid tag without calling the API', (tester) async {
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    await tester.enterText(find.byKey(const Key('player_tag_field')), '#bad');
    await tester.tap(find.byKey(const Key('analyze_button')));
    await tester.pumpAndSettle();

    expect(find.text('Enter a valid Brawl Stars player tag.'), findsOneWidget);
    expect(client.planTags, isEmpty);
    expect(tester.takeException(), isNull);
  });
}
