import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'api_client.dart';
import 'api_config.dart';
import 'models.dart';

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
