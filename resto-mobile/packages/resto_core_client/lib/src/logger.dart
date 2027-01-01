import 'package:flutter/foundation.dart';

/// مُسجِّل آمن يمنع طباعة التوكنات أو رمز QR أو بيانات الزبائن الشخصية (PII).
class SanitizedLogger {
  const SanitizedLogger({this.enabled = kDebugMode});

  final bool enabled;

  static final RegExp _bearerRe =
      RegExp(r'Bearer\s+[A-Za-z0-9\-_\.]+', caseSensitive: false);
  static final RegExp _rqrRe = RegExp(r'RQR1\.[A-Za-z0-9\-_\.]+');
  static final RegExp _phoneRe = RegExp(r'\+?\d{8,15}');

  static String sanitize(String input) {
    return input
        .replaceAll(_bearerRe, 'Bearer [REDACTED]')
        .replaceAll(_rqrRe, 'RQR1.[REDACTED]')
        .replaceAll(_phoneRe, '[PHONE]');
  }

  void info(String message) {
    if (!enabled) return;
    debugPrint('[RestoClient][INFO] ${sanitize(message)}');
  }

  void warn(String message) {
    if (!enabled) return;
    debugPrint('[RestoClient][WARN] ${sanitize(message)}');
  }
}
