import 'package:dio/dio.dart';

import 'api_config.dart';
import 'models.dart';

const String kPlayerTagAlphabet = '0289PYLQGRJCUV';

/// Safe API error surfaced to the UI (never includes raw stack traces).
class BsApiException implements Exception {
  const BsApiException({required this.message, this.code, this.statusCode});

  final String message;
  final String? code;
  final int? statusCode;

  @override
  String toString() => message;
}

String safeErrorMessage(Object error) {
  if (error is BsApiException) return error.message;
  if (error is FormatException) return error.message.toString();
  return 'Something went wrong. Please try again.';
}

/// Normalize a player tag: trim, strip one leading `#`, uppercase, validate the
/// Brawl Stars tag alphabet.
String normalizePlayerTag(String raw) {
  final trimmed = raw.trim();
  final withoutHash = trimmed.startsWith('#') ? trimmed.substring(1) : trimmed;
  if (withoutHash.isEmpty) {
    throw const FormatException('Enter a valid Brawl Stars player tag.');
  }
  final normalized = withoutHash.toUpperCase();
  for (final codeUnit in normalized.codeUnits) {
    if (!kPlayerTagAlphabet.contains(String.fromCharCode(codeUnit))) {
      throw const FormatException('Enter a valid Brawl Stars player tag.');
    }
  }
  return normalized;
}

/// HTTP client for the brawl-planner `/api/v1` JSON API.
class BsApiClient {
  BsApiClient({required String baseUrl, Dio? dio})
    : baseUrl = ApiConfig.normalizeBaseUrl(baseUrl),
      _dio = dio ?? Dio() {
    if (this.baseUrl.isNotEmpty) {
      final error = ApiConfig.validateBaseUrl(this.baseUrl);
      if (error != null) {
        throw ArgumentError.value(this.baseUrl, 'baseUrl', error);
      }
    }
    _dio.options
      ..connectTimeout = const Duration(seconds: 15)
      ..receiveTimeout = const Duration(seconds: 20)
      ..headers['Accept'] = 'application/json';
  }

  final String baseUrl;
  final Dio _dio;

  /// Proxied brawler portrait URL for the API host.
  String iconUrl(int id) {
    if (baseUrl.isEmpty) return '';
    return '$baseUrl/api/v1/brawlers/$id/icon';
  }

  Future<HealthResponse> health() async {
    return HealthResponse.fromJson(await _getJson('/api/v1/health'));
  }

  Future<BrawlerMetadataResponse> brawlerMetadata() async {
    return BrawlerMetadataResponse.fromJson(
      await _getJson('/api/v1/brawlers/metadata'),
    );
  }

  Future<ActiveEventsResponse> activeEvents() async {
    return ActiveEventsResponse.fromJson(
      await _getJson('/api/v1/events/active'),
    );
  }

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
    final tag = normalizePlayerTag(rawTag);
    final query = <String, dynamic>{
      'coin_weight': coinWeight,
      'pp_weight': ppWeight,
      'include_buffies': includeBuffies ? 'true' : 'false',
      'include_unrated': includeUnrated ? 'true' : 'false',
      'top': top,
      'strategy': strategy.value,
    };
    if (coins != null) query['coins'] = coins;
    if (pp != null) query['pp'] = pp;
    return PlayerPlanResponse.fromJson(
      await _getJson('/api/v1/players/$tag/plan', query: query),
    );
  }

  Future<PlayerMapsResponse> playerMaps(
    String rawTag, {
    MapPool pool = MapPool.all,
    String? mode,
    int top = 3,
    bool activeOnly = false,
  }) async {
    final tag = normalizePlayerTag(rawTag);
    final query = <String, dynamic>{
      'pool': pool.value,
      'top': top,
      'active_only': activeOnly ? 'true' : 'false',
    };
    final trimmedMode = mode?.trim() ?? '';
    if (trimmedMode.isNotEmpty) query['mode'] = trimmedMode;
    return PlayerMapsResponse.fromJson(
      await _getJson('/api/v1/players/$tag/maps', query: query),
    );
  }

  Future<Map<String, dynamic>> _getJson(
    String path, {
    Map<String, dynamic>? query,
  }) async {
    if (baseUrl.isEmpty) {
      throw const BsApiException(
        code: 'not_configured',
        message: 'API base URL is not configured. Set it in Settings.',
      );
    }
    try {
      final response = await _dio.get<dynamic>(
        '$baseUrl$path',
        queryParameters: query,
      );
      final data = response.data;
      if (data is Map<String, dynamic>) return data;
      if (data is Map) return Map<String, dynamic>.from(data);
      throw const BsApiException(
        code: 'invalid_response',
        message: 'The API returned an unexpected response.',
      );
    } on BsApiException {
      rethrow;
    } on DioException catch (error) {
      throw _mapDioError(error);
    } catch (_) {
      throw const BsApiException(
        code: 'unexpected',
        message: 'Something went wrong while contacting the API.',
      );
    }
  }

  BsApiException _mapDioError(DioException error) {
    final statusCode = error.response?.statusCode;
    final data = error.response?.data;
    if (data is Map) {
      final parsed = ApiErrorResponse.fromJson(Map<String, dynamic>.from(data));
      if (parsed.error.isNotEmpty) {
        return BsApiException(
          message: parsed.error,
          code: parsed.code.isEmpty ? null : parsed.code,
          statusCode: statusCode,
        );
      }
    }
    switch (error.type) {
      case DioExceptionType.connectionTimeout:
      case DioExceptionType.sendTimeout:
      case DioExceptionType.receiveTimeout:
      case DioExceptionType.transformTimeout:
        return BsApiException(
          message: 'The request timed out. Please try again.',
          statusCode: statusCode,
        );
      case DioExceptionType.connectionError:
        return BsApiException(
          message: 'Could not reach the API. Check your connection and API base URL.',
          statusCode: statusCode,
        );
      case DioExceptionType.badCertificate:
        return BsApiException(
          message: 'The API connection could not be verified.',
          statusCode: statusCode,
        );
      case DioExceptionType.cancel:
        return const BsApiException(
          code: 'cancelled',
          message: 'The request was cancelled.',
        );
      case DioExceptionType.badResponse:
        return BsApiException(
          message: statusCode == null
              ? 'The API returned an error.'
              : 'The API returned an error (HTTP $statusCode).',
          statusCode: statusCode,
        );
      case DioExceptionType.unknown:
        return BsApiException(
          message: 'Could not complete the request. Please try again.',
          statusCode: statusCode,
        );
    }
  }
}
