/// تحقق محلي من بنية ومحارف رمز استلام الطلب `RQR1.*` فقط قبل الإرسال للخادم،
/// لحماية محاولات القفل الخمس على الخادم عند مسح باركود عشوائي.
/// القرار النهائي لانتهاء الصلاحية يبقى على الخادم دائماً تفادياً لاختلاف ساعة الهاتف.
class Rqr1ParseResult {
  const Rqr1ParseResult._({
    required this.isValid,
    this.assignmentId,
    this.keyVersion,
    this.expiresAtEpochSeconds,
    this.isLikelyExpiredLocally = false,
    this.warningMessage,
    this.errorMessage,
  });

  final bool isValid;
  final String? assignmentId;
  final int? keyVersion;
  final int? expiresAtEpochSeconds;
  final bool isLikelyExpiredLocally;
  final String? warningMessage;
  final String? errorMessage;

  static final RegExp _uuidRe = RegExp(
    r'^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$',
  );
  static final RegExp _b64UrlRe = RegExp(r'^[A-Za-z0-9\-_]{16,128}$');

  static Rqr1ParseResult validate(String rawToken, {int? nowEpochSeconds}) {
    final token = rawToken.trim();
    if (!token.startsWith('RQR1.')) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'الرمز الممسوح ليس رمز استلام RestoERP صالحاً.',
      );
    }
    final parts = token.split('.');
    if (parts.length != 5) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'صيغة رمز الاستلام غير مكتملة (يجب أن تتكون من 5 أجزاء).',
      );
    }
    final assignmentId = parts[1];
    final keyVersion = int.tryParse(parts[2]);
    final expiresAt = int.tryParse(parts[3]);
    final sig = parts[4];

    if (!_uuidRe.hasMatch(assignmentId)) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'معرّف الطلب داخل الرمز غير صالح.',
      );
    }
    if (keyVersion == null || keyVersion < 1) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'إصدار مفتاح الرمز غير صالح.',
      );
    }
    if (expiresAt == null || expiresAt <= 0) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'تاريخ انتهاء الرمز غير صالح.',
      );
    }
    if (!_b64UrlRe.hasMatch(sig)) {
      return const Rqr1ParseResult._(
        isValid: false,
        errorMessage: 'توقيع رمز الاستلام غير صالح.',
      );
    }

    // تحذير غير مانع فقط إذا بدت ساعة الهاتف متجاوزة لتاريخ انتهاء الرمز.
    final likelyExpired =
        nowEpochSeconds != null && expiresAt < nowEpochSeconds;
    return Rqr1ParseResult._(
      isValid: true,
      assignmentId: assignmentId,
      keyVersion: keyVersion,
      expiresAtEpochSeconds: expiresAt,
      isLikelyExpiredLocally: likelyExpired,
      warningMessage: likelyExpired
          ? 'قد يكون الرمز منتهياً حسب ساعة الجهاز — سيتم التحقق النهائي من الخادم.'
          : null,
    );
  }
}

/// مانع تكرار المسح (debounce) حتى لا تُرسل نفس اللقطة أكثر من مرة أثناء انشغال الكاميرا.
class QrScanDebouncer {
  QrScanDebouncer({this.cooldown = const Duration(seconds: 2)});

  final Duration cooldown;
  DateTime? _lastAcceptedAt;
  String? _lastValue;

  bool shouldProcess(String raw, {DateTime? now}) {
    final ts = now ?? DateTime.now();
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return false;
    if (_lastAcceptedAt != null &&
        _lastValue == trimmed &&
        ts.difference(_lastAcceptedAt!) < cooldown) {
      return false;
    }
    _lastAcceptedAt = ts;
    _lastValue = trimmed;
    return true;
  }

  void reset() {
    _lastAcceptedAt = null;
    _lastValue = null;
  }
}
