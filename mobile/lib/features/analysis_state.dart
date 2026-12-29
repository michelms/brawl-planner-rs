import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/api_client.dart';
import '../core/models.dart';
import '../core/providers.dart';

class PlanRequest {
  const PlanRequest({
    required this.tag,
    this.coins,
    this.pp,
    this.ppWeight = 2.0,
    this.includeBuffies = true,
    this.includeUnrated = true,
  });

  final String tag;
  final int? coins;
  final int? pp;
  final double ppWeight;
  final bool includeBuffies;
  final bool includeUnrated;
}

/// Pool/rotation selection for the Maps tab.
enum MapsViewMode {
  ranked('Ranked', MapPool.ranked, false),
  liveRotation('Live Rotation', MapPool.all, true),
  allMaps('All Maps', MapPool.all, false);

  const MapsViewMode(this.label, this.pool, this.activeOnly);

  final String label;
  final MapPool pool;
  final bool activeOnly;
}

class AnalysisState {
  const AnalysisState({
    this.request,
    this.isLoading = false,
    this.errorMessage,
    this.plan,
    this.metadata = const <int, BrawlerMetadata>{},
    this.maps,
    this.mapsLoading = false,
    this.mapsError,
    this.mapsView = MapsViewMode.ranked,
    this.mapsMode,
  });

  final PlanRequest? request;
  final bool isLoading;
  final String? errorMessage;
  final PlayerPlanResponse? plan;
  final Map<int, BrawlerMetadata> metadata;
  final PlayerMapsResponse? maps;
  final bool mapsLoading;
  final String? mapsError;
  final MapsViewMode mapsView;
  final String? mapsMode;

  bool get activeOnly => mapsView == MapsViewMode.liveRotation;
}

class AnalysisNotifier extends Notifier<AnalysisState> {
  int _planRequestSerial = 0;

  @override
  AnalysisState build() => const AnalysisState();

  Future<void> analyze(PlanRequest request) async {
    final serial = ++_planRequestSerial;
    final strategy = ref.read(upgradeStrategyProvider);
    final client = ref.read(bsApiClientProvider);
    state = AnalysisState(request: request, isLoading: true);
    try {
      final plan = await client.playerPlan(
        request.tag,
        coins: request.coins,
        pp: request.pp,
        coinWeight: 1.0,
        ppWeight: request.ppWeight,
        includeBuffies: request.includeBuffies,
        includeUnrated: request.includeUnrated,
        top: 0,
        strategy: strategy,
      );
      if (serial != _planRequestSerial) return;

      var metadata = const <int, BrawlerMetadata>{};
      try {
        final response = await client.brawlerMetadata();
        metadata = response.brawlers;
      } catch (_) {
        // Metadata only decorates rows; keep the plan usable offline.
      }
      if (serial != _planRequestSerial) return;

      PlayerMapsResponse? maps;
      String? mapsError;
      try {
        maps = await client.playerMaps(
          request.tag,
          pool: MapPool.ranked,
          top: 3,
          activeOnly: false,
        );
      } catch (error) {
        mapsError = safeErrorMessage(error);
      }
      if (serial != _planRequestSerial) return;

      state = AnalysisState(
        request: request,
        plan: plan,
        metadata: metadata,
        maps: maps,
        mapsError: mapsError,
        mapsView: MapsViewMode.ranked,
      );
    } catch (error) {
      if (serial != _planRequestSerial) return;
      state = AnalysisState(
        request: request,
        errorMessage: safeErrorMessage(error),
      );
    }
  }

  AnalysisState _withPlan(
    AnalysisState current, {
    required bool isLoading,
    required PlayerPlanResponse? plan,
    required String? errorMessage,
  }) {
    return AnalysisState(
      request: current.request,
      isLoading: isLoading,
      errorMessage: errorMessage,
      plan: plan,
      metadata: current.metadata,
      maps: current.maps,
      mapsLoading: current.mapsLoading,
      mapsError: current.mapsError,
      mapsView: current.mapsView,
      mapsMode: current.mapsMode,
    );
  }

  Future<void> refreshPlan() async {
    final current = state;
    final request = current.request;
    if (request == null) return;
    final serial = ++_planRequestSerial;
    final strategy = ref.read(upgradeStrategyProvider);
    final client = ref.read(bsApiClientProvider);
    state = _withPlan(
      current,
      isLoading: true,
      plan: current.plan,
      errorMessage: current.errorMessage,
    );
    try {
      final plan = await client.playerPlan(
        request.tag,
        coins: request.coins,
        pp: request.pp,
        coinWeight: 1.0,
        ppWeight: request.ppWeight,
        includeBuffies: request.includeBuffies,
        includeUnrated: request.includeUnrated,
        top: 0,
        strategy: strategy,
      );
      if (serial != _planRequestSerial) return;
      state = _withPlan(
        current,
        isLoading: false,
        plan: plan,
        errorMessage: null,
      );
    } catch (error) {
      if (serial != _planRequestSerial) return;
      state = _withPlan(
        current,
        isLoading: false,
        plan: current.plan,
        errorMessage: safeErrorMessage(error),
      );
    }
  }

  AnalysisState _withMaps({
    required AnalysisState current,
    required MapsViewMode mapsView,
    required String? mapsMode,
    required PlayerMapsResponse? maps,
    required bool mapsLoading,
    required String? mapsError,
  }) {
    return AnalysisState(
      request: current.request,
      isLoading: current.isLoading,
      errorMessage: current.errorMessage,
      plan: current.plan,
      metadata: current.metadata,
      maps: maps,
      mapsLoading: mapsLoading,
      mapsError: mapsError,
      mapsView: mapsView,
      mapsMode: mapsMode,
    );
  }

  Future<void> selectMapsView(MapsViewMode view) async {
    final current = state;
    final request = current.request;
    if (request == null || current.isLoading || current.mapsLoading) return;
    final client = ref.read(bsApiClientProvider);
    state = _withMaps(
      current: current,
      mapsView: view,
      mapsMode: current.mapsMode,
      maps: current.maps,
      mapsLoading: true,
      mapsError: null,
    );
    try {
      final maps = await client.playerMaps(
        request.tag,
        pool: view.pool,
        mode: current.mapsMode,
        top: 3,
        activeOnly: view.activeOnly,
      );
      state = _withMaps(
        current: current,
        mapsView: view,
        mapsMode: current.mapsMode,
        maps: maps,
        mapsLoading: false,
        mapsError: null,
      );
    } catch (error) {
      state = _withMaps(
        current: current,
        mapsView: view,
        mapsMode: current.mapsMode,
        maps: current.maps,
        mapsLoading: false,
        mapsError: safeErrorMessage(error),
      );
    }
  }

  Future<void> selectMapsMode(String? mode) async {
    final trimmed = mode?.trim();
    final selectedMode = (trimmed == null || trimmed.isEmpty) ? null : trimmed;
    final current = state;
    final request = current.request;
    if (request == null || current.isLoading || current.mapsLoading) return;
    final client = ref.read(bsApiClientProvider);
    state = _withMaps(
      current: current,
      mapsView: current.mapsView,
      mapsMode: selectedMode,
      maps: current.maps,
      mapsLoading: true,
      mapsError: null,
    );
    try {
      final maps = await client.playerMaps(
        request.tag,
        pool: current.mapsView.pool,
        mode: selectedMode,
        top: 3,
        activeOnly: current.mapsView.activeOnly,
      );
      state = _withMaps(
        current: current,
        mapsView: current.mapsView,
        mapsMode: selectedMode,
        maps: maps,
        mapsLoading: false,
        mapsError: null,
      );
    } catch (error) {
      state = _withMaps(
        current: current,
        mapsView: current.mapsView,
        mapsMode: selectedMode,
        maps: current.maps,
        mapsLoading: false,
        mapsError: safeErrorMessage(error),
      );
    }
  }

  Future<void> setActiveOnly(bool activeOnly) async {
    final view = activeOnly ? MapsViewMode.liveRotation : MapsViewMode.allMaps;
    if (state.mapsView == view) return;
    await selectMapsView(view);
  }
}

final analysisProvider = NotifierProvider<AnalysisNotifier, AnalysisState>(
  AnalysisNotifier.new,
);
