import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:http/http.dart' as http;
import 'package:http/io_client.dart';

/// مقارنة ثابتة زمنياً لتفادي هجمات التوقيت عند مطابقة بصمات الشهادات.
bool constantTimeEquals(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  var diff = 0;
  for (var i = 0; i < a.length; i++) {
    diff |= a[i] ^ b[i];
  }
  return diff == 0;
}

/// يطبّع بصمة SHA-256 (Hex بطول 64 أو Base64 يفك إلى 32 بايت) إلى 32 بايت خام.
List<int>? parseSha256Pin(String raw) {
  final cleaned = raw.trim().replaceAll(':', '').replaceAll(' ', '');
  if (cleaned.isEmpty) return null;

  // Hex (64 chars -> 32 bytes)
  final hexRe = RegExp(r'^[0-9a-fA-F]{64}$');
  if (hexRe.hasMatch(cleaned)) {
    final lower = cleaned.toLowerCase();
    final bytes = <int>[];
    for (var i = 0; i < 64; i += 2) {
      bytes.add(int.parse(lower.substring(i, i + 2), radix: 16));
    }
    return bytes;
  }

  // Base64 (decodes to 32 bytes)
  try {
    final decoded = base64Decode(cleaned);
    if (decoded.length == 32) {
      return decoded;
    }
  } catch (_) {
    return null;
  }
  return null;
}

/// إعدادات تثبيت الشهادة (SSL Pinning).
///
/// **تحذير مهم بخصوص Cloudflare Free SSL:**
/// شهادات Cloudflare الطرفية تتجدد تلقائياً بمدد قصيرة؛ لذلك يجب تثبيت بصمة
/// شهادة وسيطة/جذرية (Intermediate / Root CA) أو تمرير بصمتين على الأقل
/// (نشطة + احتياطية) في وضع الإنتاج مع خطة تدوير، لا بصمة ورقة واحدة قد تقطع الاتصال.
class SslPinningConfig {
  const SslPinningConfig({
    required this.enabled,
    required this.allowedHost,
    required this.pinsSha256,
    this.isProduction = false,
    this.allowSinglePinForTest = false,
  });

  final bool enabled;
  final String allowedHost;
  final List<String> pinsSha256;
  final bool isProduction;
  final bool allowSinglePinForTest;

  factory SslPinningConfig.fromEnvironment() {
    const appEnv = String.fromEnvironment('APP_ENV', defaultValue: 'dev');
    final isProd = appEnv.toLowerCase() == 'prod';
    const enabledRaw = String.fromEnvironment('SSL_PINNING_ENABLED', defaultValue: '');
    final enabled = enabledRaw.isEmpty
        ? isProd
        : enabledRaw.toLowerCase() == 'true';
    const allowedHost = String.fromEnvironment('SSL_PIN_ALLOWED_HOST', defaultValue: '');
    const pinsRaw = String.fromEnvironment('SSL_PINS_SHA256', defaultValue: '');
    const allowSingle = bool.fromEnvironment(
      'SSL_ALLOW_SINGLE_PIN_FOR_TEST',
      defaultValue: false,
    );

    final pins = pinsRaw
        .split(',')
        .map((e) => e.trim())
        .where((e) => e.isNotEmpty)
        .toList();

    return SslPinningConfig(
      enabled: enabled,
      allowedHost: allowedHost.trim().toLowerCase(),
      pinsSha256: pins,
      isProduction: isProd,
      allowSinglePinForTest: allowSingle,
    );
  }

  /// يرجع البصمات الخام (32 بايت) بعد التحقق Fail-Closed.
  List<List<int>> validatedPinsOrThrow() {
    if (!enabled) return const [];
    final host = allowedHost.trim().toLowerCase();
    if (host.isEmpty || host.contains('*') || host.contains('/')) {
      throw StateError(
        'SSL_PIN_ALLOWED_HOST مفقود أو غير صالح عند تفعيل SSL Pinning.',
      );
    }

    final parsed = <List<int>>[];
    for (final raw in pinsSha256) {
      final bytes = parseSha256Pin(raw);
      if (bytes == null) {
        throw StateError('بصمة SHA-256 غير صالحة في SSL_PINS_SHA256.');
      }
      parsed.add(bytes);
    }

    final minRequired = (isProduction && !allowSinglePinForTest) ? 2 : 1;
    if (parsed.length < minRequired) {
      throw StateError(
        'يجب توفير بصمتَي SHA-256 على الأقل (نشطة + احتياطية) في وضع الإنتاج.',
      );
    }
    return parsed;
  }
}

/// التحقق الصريح من مطابقة `host` وتاريخ صلاحية الشهادة وبصمة `SHA-256(der)` بزمن ثابت.
bool verifyCertificatePin({
  required String host,
  required List<int> certDerBytes,
  required DateTime startValidity,
  required DateTime endValidity,
  required String allowedHost,
  required List<List<int>> allowedPinsBytes,
  DateTime? now,
}) {
  final ts = now ?? DateTime.now().toUtc();
  final reqHost = host.trim().toLowerCase();
  final expectedHost = allowedHost.trim().toLowerCase();
  if (expectedHost.isEmpty || expectedHost.contains('*') || reqHost != expectedHost) {
    return false;
  }
  if (ts.isBefore(startValidity.toUtc()) || ts.isAfter(endValidity.toUtc())) {
    return false;
  }
  if (certDerBytes.isEmpty || allowedPinsBytes.isEmpty) {
    return false;
  }
  final digestBytes = sha256.convert(certDerBytes).bytes;
  var matched = false;
  for (final pin in allowedPinsBytes) {
    if (constantTimeEquals(digestBytes, pin)) {
      matched = true;
    }
  }
  return matched;
}

/// ينشئ `http.Client` محصّناً باستخدام `SecurityContext(withTrustedRoots: false)`:
/// - **مسار 1 (مُفضَّل لـ Cloudflare / step-ca):** تمرير [trustedCaPemBytes]
///   لتثبيت الشهادة الوسيطة أو الجذرية (Intermediate / Root CA PEM) عبر
///   `setTrustedCertificatesBytes(...)` دون الاعتماد على `badCertificateCallback`.
/// - **مسار 2 (تثبيت الشهادة الطرفية Leaf فقط):** لأن `badCertificateCallback`
///   في `dart:io` لا يستقبل إلا الشهادة الطرفية للخادم، تُقارَن بصمة `SHA-256(cert.der)`
///   بزمن ثابت ضد بصمتَي الإنتاج (نشطة + احتياطية).
http.Client createPinnedHttpClient(
  SslPinningConfig config, {
  List<int>? trustedCaPemBytes,
  Duration timeout = const Duration(seconds: 15),
}) {
  if (!config.enabled) {
    return http.Client();
  }

  final context = SecurityContext(withTrustedRoots: false);
  if (trustedCaPemBytes != null && trustedCaPemBytes.isNotEmpty) {
    context.setTrustedCertificatesBytes(trustedCaPemBytes);
    final ioHttp = HttpClient(context: context)..connectionTimeout = timeout;
    return IOClient(ioHttp);
  }

  final allowedPins = config.validatedPinsOrThrow();
  final allowedHost = config.allowedHost.trim().toLowerCase();

  final ioHttp = HttpClient(context: context)
    ..connectionTimeout = timeout
    ..badCertificateCallback = (X509Certificate cert, String host, int port) {
      return verifyCertificatePin(
        host: host,
        certDerBytes: cert.der,
        startValidity: cert.startValidity,
        endValidity: cert.endValidity,
        allowedHost: allowedHost,
        allowedPinsBytes: allowedPins,
      );
    };
  return IOClient(ioHttp);
}
