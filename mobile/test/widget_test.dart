import 'package:bs_mobile/app.dart';
import 'package:bs_mobile/core/api_client.dart';
import 'package:bs_mobile/core/models.dart';
import 'package:bs_mobile/core/providers.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _FakeBsApiClient extends BsApiClient {
  _FakeBsApiClient({this.failPlan = false})
    : super(baseUrl: 'https://api.example.test');

  final bool failPlan;
  final List<String> planTags = <String>[];
  final List<bool> activeOnlyCalls = <bool>[];

  @override
  Future<HealthResponse> health() async {
    return const HealthResponse(
      status: 'ok',
      service: 'brawl-planner-rs',
      metaBrawlerCount: 111,
      metaMapCount: 4,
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
  }) async {
    planTags.add(normalizePlayerTag(rawTag));
    if (failPlan) {
      throw const BsApiException(
        code: 'upstream_unavailable',
        message: 'upstream game API unavailable',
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
    String? mode,
    int top = 3,
    bool activeOnly = false,
  }) async {
    activeOnlyCalls.add(activeOnly);
    final maps = activeOnly
        ? const <MapRecommendation>[]
        : const <MapRecommendation>[
            MapRecommendation(
              mapName: 'Hard Rock Mine',
              mode: 'gemGrab',
              picks: <AccountPick>[
                AccountPick(
                  brawlerName: 'Shelly',
                  brawlerId: 1,
                  powerLevel: 9,
                  fitScore: 0.9,
                  readiness: 0.8,
                  accountFit: 0.72,
                ),
              ],
              upgradeTarget: null,
            ),
          ];
    return PlayerMapsResponse(
      player: const PlayerProfile(
        playerTag: '2PP0',
        name: 'CanaryPlayer',
        brawlers: <PlayerBrawler>[],
      ),
      activeOnly: activeOnly,
      modeFilter: null,
      maps: maps,
      disclaimer: kFallbackDisclaimer,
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

void main() {
  testWidgets('boots, analyzes a tag, and switches all four tabs', (
    tester,
  ) async {
    final client = _FakeBsApiClient();
    await _pumpApp(tester, client: client);

    expect(find.text('Brawl Planner'), findsOneWidget);
    expect(find.text('Player Tag'), findsOneWidget);
    expect(find.text('PP Weight'), findsOneWidget);
    expect(find.text('Include Buffies'), findsOneWidget);
    expect(find.text('Include Unrated'), findsOneWidget);
    expect(find.text('Analyze Account'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('player_tag_field')), '#2pp0');
    await tester.tap(find.byKey(const Key('analyze_button')));
    await tester.pumpAndSettle();

    expect(client.planTags, <String>['2PP0']);
    expect(find.text('CanaryPlayer'), findsOneWidget);
    expect(find.text('Shelly'), findsOneWidget);
    expect(find.text('A'), findsOneWidget);
    expect(find.text('Damage Dealer · Mythic'), findsOneWidget);
    expect(find.text('[OK]'), findsOneWidget);
    expect(find.textContaining('Power 7 → 9'), findsOneWidget);
    expect(find.textContaining('Supercell'), findsWidgets);

    await tester.tap(find.text('Maps'));
    await tester.pumpAndSettle();
    expect(find.text('Active Only'), findsOneWidget);
    expect(find.text('Hard Rock Mine'), findsOneWidget);
    expect(find.textContaining('fit 0.90'), findsOneWidget);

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
    expect(find.textContaining('Supercell'), findsWidgets);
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
