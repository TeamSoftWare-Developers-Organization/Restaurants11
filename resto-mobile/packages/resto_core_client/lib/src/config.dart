import 'package:flutter/foundation.dart';

/// إعدادات الاتصال بخادم RestoERP السحابي.
/// يُمرَّر العنوان عبر `--dart-define=API_BASE_URL=https://api.example.com`.
class ApiConfig {
  const ApiConfig({
    required this.baseUrl,
    this.requestTimeout = const Duration(seconds: 15),
    this.allowInsecureHttp = kDebugMode,
  });

  final String baseUrl;
  final Duration requestTimeout;
  final bool allowInsecureHttp;

  /// يبني الإعداد من `--dart-define=API_BASE_URL=...` مع رفض `http://` خارج التطوير.
  factory ApiConfig.fromEnvironment({
    bool? allowInsecureHttp,
  }) {
    const raw = String.fromEnvironment(
      'API_BASE_URL',
      defaultValue: 'https://api.restoerp.local',
    );
    final config = ApiConfig(
      baseUrl: raw,
      allowInsecureHttp: allowInsecureHttp ?? kDebugMode,
    );
    config.validate();
    return config;
  }

  void validate() {
    final uri = Uri.tryParse(baseUrl.trim());
    if (uri == null || !uri.hasScheme || uri.host.isEmpty) {
      throw ArgumentError('Invalid API_BASE_URL configuration.');
    }
    final scheme = uri.scheme.toLowerCase();
    if (scheme == 'https') return;
    if (scheme == 'http' && allowInsecureHttp) return;
    throw StateError(
      'Insecure HTTP API_BASE_URL is rejected outside debug/dev mode.',
    );
  }

  Uri get graphqlUri {
    final trimmed = baseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    return Uri.parse('$trimmed/graphql');
  }
}
