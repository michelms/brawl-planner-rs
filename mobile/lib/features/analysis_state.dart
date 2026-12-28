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
    this.activeOnly = false,
  });

  final PlanRequest? request;
  final bool isLoading;
  final String? errorMessage;
  final PlayerPlanResponse? plan;
  final Map<int, BrawlerMetadata> metadata;
  final PlayerMapsResponse? maps;
  final bool mapsLoading;
  final String? mapsError;
  final bool activeOnly;
}

class AnalysisNotifier extends Notifier<AnalysisState> {
  @override
  AnalysisState build() => const AnalysisState();

  Future<void> analyze(PlanRequest request) async {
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
      );

      var metadata = const <int, BrawlerMetadata>{};
      try {
        final response = await client.brawlerMetadata();
        metadata = response.brawlers;
      } catch (_) {
        // Metadata only decorates rows; keep the plan usable offline.
      }

      PlayerMapsResponse? maps;
      String? mapsError;
      try {
        maps = await client.playerMaps(request.tag, top: 3, activeOnly: false);
      } catch (error) {
        mapsError = safeErrorMessage(error);
      }

      state = AnalysisState(
        request: request,
        plan: plan,
        metadata: metadata,
        maps: maps,
        mapsError: mapsError,
      );
    } catch (error) {
      state = AnalysisState(
        request: request,
        errorMessage: safeErrorMessage(error),
      );
    }
  }

  Future<void> setActiveOnly(bool activeOnly) async {
    final current = state;
    final request = current.request;
    if (request == null || current.isLoading) return;
    final client = ref.read(bsApiClientProvider);
    state = AnalysisState(
      request: request,
      errorMessage: current.errorMessage,
      plan: current.plan,
      metadata: current.metadata,
      maps: current.maps,
      mapsLoading: true,
      mapsError: current.mapsError,
      activeOnly: activeOnly,
    );
    try {
      final maps = await client.playerMaps(
        request.tag,
        top: 3,
        activeOnly: activeOnly,
      );
      state = AnalysisState(
        request: request,
        errorMessage: current.errorMessage,
        plan: current.plan,
        metadata: current.metadata,
        maps: maps,
        activeOnly: activeOnly,
      );
    } catch (error) {
      state = AnalysisState(
        request: request,
        errorMessage: current.errorMessage,
        plan: current.plan,
        metadata: current.metadata,
        maps: current.maps,
        mapsError: safeErrorMessage(error),
        activeOnly: activeOnly,
      );
    }
  }
}

final analysisProvider = NotifierProvider<AnalysisNotifier, AnalysisState>(
  AnalysisNotifier.new,
);
