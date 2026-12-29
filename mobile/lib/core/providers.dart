import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'api_client.dart';
import 'api_config.dart';
import 'models.dart';

const String upgradeStrategyPreferenceKey = 'bs_upgrade_strategy';
const String upgradeStrategyLegacyPreferenceKey = 'upgrade_strategy';

Future<UpgradeStrategy> loadUpgradeStrategy() async {
  try {
    final prefs = await SharedPreferences.getInstance();
    final stored =
        prefs.getString(upgradeStrategyPreferenceKey) ??
        prefs.getString(upgradeStrategyLegacyPreferenceKey);
    if (stored != null) return UpgradeStrategy.fromJson(stored);
  } catch (_) {
    // Fall through to the default strategy if storage is unavailable.
  }
  return UpgradeStrategy.resourceEfficiency;
}

Future<void> persistUpgradeStrategy(UpgradeStrategy strategy) async {
  try {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(upgradeStrategyPreferenceKey, strategy.value);
    await prefs.setString(upgradeStrategyLegacyPreferenceKey, strategy.value);
  } catch (_) {
    // Keep the in-memory selection even when persistence is unavailable.
  }
}

/// Optional startup strategy injected from `main()` after loading prefs.
final initialUpgradeStrategyProvider = Provider<UpgradeStrategy>(
  (ref) => UpgradeStrategy.resourceEfficiency,
);

class UpgradeStrategyNotifier extends Notifier<UpgradeStrategy> {
  @override
  UpgradeStrategy build() => ref.read(initialUpgradeStrategyProvider);

  Future<void> select(UpgradeStrategy strategy) async {
    state = strategy;
    await persistUpgradeStrategy(strategy);
  }
}

final upgradeStrategyProvider =
    NotifierProvider<UpgradeStrategyNotifier, UpgradeStrategy>(
      UpgradeStrategyNotifier.new,
    );

/// Optional startup config injected from `main()` after loading prefs.
final initialApiConfigProvider = Provider<ApiConfig>(
  (ref) => ApiConfig.initial(),
);

class ApiConfigNotifier extends Notifier<ApiConfig> {
  @override
  ApiConfig build() => ref.read(initialApiConfigProvider);

  Future<void> saveBaseUrl(String raw) async {
    final saved = await ApiConfig.saveOverride(raw);
    state = saved;
  }
}

final apiConfigProvider = NotifierProvider<ApiConfigNotifier, ApiConfig>(
  ApiConfigNotifier.new,
);

/// Overridable client provider (tests replace this with a fake client).
final bsApiClientProvider = Provider<BsApiClient>((ref) {
  final config = ref.watch(apiConfigProvider);
  return BsApiClient(baseUrl: config.baseUrl);
});

final healthProvider = FutureProvider<HealthResponse>((ref) {
  return ref.watch(bsApiClientProvider).health();
});

final rotationProvider = FutureProvider<ActiveEventsResponse>((ref) {
  return ref.watch(bsApiClientProvider).activeEvents();
});
