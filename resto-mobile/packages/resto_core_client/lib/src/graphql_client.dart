import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;

import 'config.dart';
import 'errors.dart';
import 'logger.dart';
import 'ssl_pinning.dart';
import 'token_store.dart';

typedef SessionExpiredCallback = void Function();

/// عميل GraphQL مشترك مع:
/// - حقن `Authorization: Bearer <accessToken>`
/// - دعم SSL Pinning عند تمرير `sslPinningConfig` (دون إفساد تمرير `httpClient` وهمي في الاختبارات)
/// - تدوير `refreshToken` بنمط Single-Flight عند انتهاء الجلسة
/// - تحويل أخطاء HTTP/GraphQL إلى `RestoApiException`
/// - تسجيل آمن خالٍ من التوكنات وبيانات الزبائن.
class RestoGraphqlClient {
  RestoGraphqlClient({
    required this.config,
    required this.tokenStore,
    http.Client? httpClient,
    SslPinningConfig? sslPinningConfig,
    SanitizedLogger? logger,
    this.onSessionExpired,
  }) : _http = httpClient ??
           (sslPinningConfig != null
               ? createPinnedHttpClient(
                   sslPinningConfig,
                   timeout: config.requestTimeout,
                 )
               : http.Client()),
       _logger = logger ?? const SanitizedLogger() {
    config.validate();
  }

  final ApiConfig config;
  final TokenStore tokenStore;
  final http.Client _http;
  final SanitizedLogger _logger;
  final SessionExpiredCallback? onSessionExpired;

  Future<bool>? _refreshInFlight;

  Future<Map<String, dynamic>> execute({
    required String query,
    Map<String, dynamic>? variables,
    bool requireAuth = true,
  }) async {
    try {
      return await _executeOnce(
        query: query,
        variables: variables,
        requireAuth: requireAuth,
      );
    } on RestoApiException catch (e) {
      if (!requireAuth || !e.isUnauthorized) rethrow;
      final refreshed = await refreshSessionSingleFlight();
      if (!refreshed) {
        await tokenStore.clear();
        onSessionExpired?.call();
        rethrow;
      }
      return _executeOnce(
        query: query,
        variables: variables,
        requireAuth: requireAuth,
      );
    }
  }

  /// يضمن إرسال طلب `refreshToken` واحد فقط حتى لو تزامنت عدة استدعاءات منتهية.
  Future<bool> refreshSessionSingleFlight() {
    final existing = _refreshInFlight;
    if (existing != null) return existing;

    final future = _performRefresh();
    _refreshInFlight = future;
    future.whenComplete(() {
      if (identical(_refreshInFlight, future)) {
        _refreshInFlight = null;
      }
    });
    return future;
  }

  Future<bool> _performRefresh() async {
    final stored = await tokenStore.read();
    if (stored == null || stored.refreshToken.isEmpty) {
      return false;
    }
    const mutation = r'''
      mutation RefreshSession($refreshToken: String!) {
        refreshToken(refreshToken: $refreshToken) {
          accessToken
          refreshToken
          user { userId tenantId role isSuperdev }
        }
      }
    ''';
    try {
      final data = await _executeOnce(
        query: mutation,
        variables: {'refreshToken': stored.refreshToken},
        requireAuth: false,
      );
      final payload = data['refreshToken'] as Map<String, dynamic>?;
      if (payload == null) return false;
      final newAccess = payload['accessToken'] as String?;
      final newRefresh = payload['refreshToken'] as String?;
      if (newAccess == null ||
          newAccess.isEmpty ||
          newRefresh == null ||
          newRefresh.isEmpty) {
        return false;
      }
      await tokenStore.write(
        TokenPair(accessToken: newAccess, refreshToken: newRefresh),
      );
      _logger.info('Session token rotated successfully.');
      return true;
    } catch (err) {
      _logger.warn('Session refresh failed: $err');
      return false;
    }
  }

  Future<Map<String, dynamic>> _executeOnce({
    required String query,
    Map<String, dynamic>? variables,
    required bool requireAuth,
  }) async {
    final headers = <String, String>{
      'Content-Type': 'application/json',
      'Accept': 'application/json',
    };
    if (requireAuth) {
      final tokens = await tokenStore.read();
      if (tokens == null || tokens.accessToken.isEmpty) {
        throw const RestoApiException(
          kind: RestoErrorKind.unauthorized,
          statusCode: 401,
          message: 'يرجى تسجيل الدخول أولاً.',
        );
      }
      headers['Authorization'] = 'Bearer ${tokens.accessToken}';
    }

    http.Response response;
    try {
      response = await _http
          .post(
            config.graphqlUri,
            headers: headers,
            body: jsonEncode({
              'query': query,
              if (variables != null) 'variables': variables,
            }),
          )
          .timeout(config.requestTimeout);
    } on TimeoutException {
      throw const RestoApiException(
        kind: RestoErrorKind.timeout,
        message: 'انتهت مهلة الاتصال بالخادم. حاول مجدداً.',
      );
    } on SocketException {
      throw const RestoApiException(
        kind: RestoErrorKind.network,
        message: 'تعذر الوصول إلى الشبكة. تحقق من الاتصال.',
      );
    }

    if (response.statusCode >= 400) {
      throw RestoApiException.fromHttpStatus(response.statusCode);
    }

    final decoded = jsonDecode(response.body) as Map<String, dynamic>;
    final errors = decoded['errors'];
    if (errors is List && errors.isNotEmpty) {
      final first = errors.first;
      final message = first is Map<String, dynamic>
          ? (first['message'] as String? ?? 'حدث خطأ أثناء تنفيذ الطلب.')
          : 'حدث خطأ أثناء تنفيذ الطلب.';
      _logger.warn('GraphQL error: $message');
      throw RestoApiException.fromGraphqlMessage(message);
    }

    final data = decoded['data'];
    if (data is! Map<String, dynamic>) {
      throw const RestoApiException(
        kind: RestoErrorKind.server,
        message: 'استجابة غير متوقعة من الخادم.',
      );
    }
    return data;
  }

  void dispose() {
    _http.close();
  }
}
