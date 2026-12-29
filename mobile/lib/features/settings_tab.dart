import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/api_client.dart';
import '../core/api_config.dart';
import '../core/models.dart';
import '../core/providers.dart';
import 'common.dart';

class SettingsTab extends ConsumerStatefulWidget {
  const SettingsTab({super.key});

  @override
  ConsumerState<SettingsTab> createState() => _SettingsTabState();
}

class _SettingsTabState extends ConsumerState<SettingsTab> {
  late final TextEditingController _baseUrlController;
  String? _baseUrlError;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _baseUrlController = TextEditingController(
      text: ref.read(apiConfigProvider).baseUrl,
    );
  }

  @override
  void dispose() {
    _baseUrlController.dispose();
    super.dispose();
  }

  Future<void> _saveBaseUrl() async {
    final value = _baseUrlController.text;
    final error = ApiConfig.validateBaseUrl(value);
    if (error != null) {
      setState(() => _baseUrlError = error);
      return;
    }
    final normalized = ApiConfig.normalizeBaseUrl(value);
    setState(() {
      _baseUrlError = null;
      _saving = true;
    });
    try {
      await ref.read(apiConfigProvider.notifier).saveBaseUrl(normalized);
      if (!mounted) return;
      _baseUrlController.text = normalized;
      setState(() => _saving = false);
      ref.invalidate(healthProvider);
    } on FormatException catch (error) {
      if (!mounted) return;
      setState(() {
        _saving = false;
        _baseUrlError = error.message.toString();
      });
    } catch (_) {
      if (!mounted) return;
      setState(() {
        _saving = false;
        _baseUrlError = 'Could not save the API base URL.';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final config = ref.watch(apiConfigProvider);
    final health = ref.watch(healthProvider);
    final disclaimer = health.when(
      data: (response) => response.disclaimer.trim().isEmpty
          ? kFallbackDisclaimer
          : response.disclaimer,
      error: (error, stackTrace) => kFallbackDisclaimer,
      loading: () => kFallbackDisclaimer,
    );

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(12, 12, 12, 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          SurfaceCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                const Text(
                  'API Base URL',
                  style: TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  config.baseUrl.isEmpty
                      ? 'Not configured. Set an https:// URL in release builds.'
                      : 'Current: ${config.baseUrl}',
                  style: const TextStyle(color: kMuted, fontSize: 11),
                ),
                const SizedBox(height: 10),
                TextField(
                  key: const Key('api_base_url_field'),
                  controller: _baseUrlController,
                  keyboardType: TextInputType.url,
                  decoration: InputDecoration(
                    labelText: 'API Base URL',
                    hintText: 'https://example.com',
                    errorText: _baseUrlError,
                  ),
                ),
                const SizedBox(height: 10),
                Align(
                  alignment: Alignment.centerLeft,
                  child: FilledButton(
                    onPressed: _saving ? null : () => unawaited(_saveBaseUrl()),
                    child: Text(_saving ? 'Saving…' : 'Save URL'),
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(height: 10),
          SurfaceCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    const Expanded(
                      child: Text(
                        'API Health',
                        style: TextStyle(
                          fontSize: 14,
                          fontWeight: FontWeight.w700,
                          color: kInk,
                        ),
                      ),
                    ),
                    IconButton(
                      tooltip: 'Ping health',
                      onPressed: () => ref.invalidate(healthProvider),
                      icon: const Icon(Icons.refresh, color: kMuted),
                    ),
                  ],
                ),
                health.when(
                  loading: () => const Row(
                    children: <Widget>[
                      SizedBox(
                        width: 16,
                        height: 16,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      ),
                      SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          'Pinging /api/v1/health…',
                          style: TextStyle(color: kMuted, fontSize: 12),
                        ),
                      ),
                    ],
                  ),
                  error: (error, stackTrace) => Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      ErrorBanner(message: safeErrorMessage(error)),
                      const SizedBox(height: 6),
                      TextButton(
                        onPressed: () => ref.invalidate(healthProvider),
                        child: const Text('Ping'),
                      ),
                    ],
                  ),
                  data: (response) => Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      _HealthRow(label: 'Status', value: response.status),
                      _HealthRow(label: 'Service', value: response.service),
                      _HealthRow(
                        label: 'Catalog',
                        value:
                            '${response.metaBrawlerCount} brawlers · ${response.metaMapCount} maps',
                      ),
                      if (response.rankedSeason != null ||
                          response.rankedMapCount > 0)
                        _HealthRow(
                          label: 'Ranked',
                          value: response.rankedSeason == null
                              ? '${response.rankedMapCount} Ranked maps'
                              : 'Season ${response.rankedSeason} · ${response.rankedMapCount} Ranked maps',
                        ),
                      _HealthRow(
                        label: 'Cache TTL',
                        value:
                            'Players ${response.playerCacheTtlSecs}s · Events ${response.eventsCacheTtlSecs}s',
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(height: 10),
          SurfaceCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                const Text(
                  'Disclaimer',
                  style: TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  disclaimer,
                  style: const TextStyle(
                    color: kMuted,
                    fontSize: 11,
                    height: 1.4,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _HealthRow extends StatelessWidget {
  const _HealthRow({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          SizedBox(
            width: 78,
            child: Text(
              label,
              style: const TextStyle(color: kMuted, fontSize: 12),
            ),
          ),
          Expanded(
            child: Text(
              value,
              style: const TextStyle(color: kInk, fontSize: 12),
            ),
          ),
        ],
      ),
    );
  }
}
