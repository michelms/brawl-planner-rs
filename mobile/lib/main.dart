import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'app.dart';
import 'core/api_config.dart';
import 'core/providers.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final config = await ApiConfig.load();
  final strategy = await loadUpgradeStrategy();
  runApp(
    ProviderScope(
      overrides: [
        initialApiConfigProvider.overrideWithValue(config),
        initialUpgradeStrategyProvider.overrideWithValue(strategy),
      ],
      child: const BsApp(),
    ),
  );
}
