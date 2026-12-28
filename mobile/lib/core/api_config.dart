import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Runtime API base URL configuration.
///
/// Reads `--dart-define=BS_API_BASE_URL=...` first, then an optional persisted
/// override from [SharedPreferences], then platform-safe debug defaults.
class ApiConfig {
  const ApiConfig({required this.baseUrl});

  final String baseUrl;

  static const String envBaseUrl = String.fromEnvironment('BS_API_BASE_URL');
  static const String preferencesKey = 'bs_api_base_url_override';
  static const String androidDebugBaseUrl = 'http://10.0.2.2:8501';
  static const String localDebugBaseUrl = 'http://127.0.0.1:8501';

  factory ApiConfig.initial() => ApiConfig(baseUrl: defaultBaseUrl);

  /// Default URL when no persisted override exists.
  ///
  /// Debug/profile builds default to loopback (`10.0.2.2` on Android,
  /// `127.0.0.1` elsewhere). Release builds use the `--dart-define` value when
  /// it is a valid HTTPS URL, otherwise they stay unconfigured (`''`).
  static String get defaultBaseUrl {
    final env = envBaseUrl.trim();
    if (env.isNotEmpty) {
      if (validateBaseUrl(env) != null) return '';
      return normalizeBaseUrl(env);
    }
    if (kReleaseMode) return '';
    if (!kIsWeb && Platform.isAndroid) return androidDebugBaseUrl;
    return localDebugBaseUrl;
  }

  static String normalizeBaseUrl(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return '';
    return trimmed.replaceAll(RegExp(r'/+$'), '');
  }

  /// Returns a user-facing validation error, or `null` when [raw] is allowed.
  ///
  /// Release builds require HTTPS; [releaseOverride] is exposed for tests.
  static String? validateBaseUrl(String raw, {bool? releaseOverride}) {
    final value = raw.trim();
    if (value.isEmpty) return 'API base URL is required.';
    final uri = Uri.tryParse(value);
    if (uri == null || !uri.hasScheme || uri.host.isEmpty) {
      return 'Enter a valid URL, for example https://example.com.';
    }
    if (uri.scheme != 'https' && uri.scheme != 'http') {
      return 'API base URL must start with https://.';
    }
    final release = releaseOverride ?? kReleaseMode;
    if (release && uri.scheme != 'https') {
      return 'Release builds require an https:// API base URL.';
    }
    if (uri.userInfo.isNotEmpty) {
      return 'API base URL must not include credentials.';
    }
    if (uri.hasQuery || uri.hasFragment) {
      return 'API base URL must not include a query or fragment.';
    }
    return null;
  }

  /// Load the persisted override when valid, otherwise the default URL.
  static Future<ApiConfig> load() async {
    try {
      final prefs = await SharedPreferences.getInstance();
      final stored = prefs.getString(preferencesKey)?.trim();
      if (stored != null &&
          stored.isNotEmpty &&
          validateBaseUrl(stored) == null) {
        return ApiConfig(baseUrl: normalizeBaseUrl(stored));
      }
    } catch (_) {
      // Fall through to the compile-time/default URL if storage is unavailable.
    }
    return ApiConfig(baseUrl: defaultBaseUrl);
  }

  /// Validate and persist a user-entered override.
  static Future<ApiConfig> saveOverride(String raw) async {
    final error = validateBaseUrl(raw);
    if (error != null) {
      throw FormatException(error);
    }
    final normalized = normalizeBaseUrl(raw);
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(preferencesKey, normalized);
    return ApiConfig(baseUrl: normalized);
  }
}
