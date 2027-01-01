enum RestoErrorKind {
  unauthorized,
  forbidden,
  conflict,
  network,
  timeout,
  validation,
  server,
}

class RestoApiException implements Exception {
  const RestoApiException({
    required this.kind,
    required this.message,
    this.statusCode,
  });

  final RestoErrorKind kind;
  final String message;
  final int? statusCode;

  bool get isUnauthorized => kind == RestoErrorKind.unauthorized;
  bool get isConflict => kind == RestoErrorKind.conflict;
  bool get isForbidden => kind == RestoErrorKind.forbidden;

  @override
  String toString() => 'RestoApiException($kind, $statusCode): $message';

  static RestoApiException fromHttpStatus(int statusCode, [String? bodyMessage]) {
    switch (statusCode) {
      case 401:
        return RestoApiException(
          kind: RestoErrorKind.unauthorized,
          statusCode: statusCode,
          message: bodyMessage ?? 'انتهت صلاحية الجلسة، يرجى تسجيل الدخول مجدداً.',
        );
      case 403:
        return RestoApiException(
          kind: RestoErrorKind.forbidden,
          statusCode: statusCode,
          message: bodyMessage ?? 'الوصول مرفوض.',
        );
      case 409:
        return RestoApiException(
          kind: RestoErrorKind.conflict,
          statusCode: statusCode,
          message: bodyMessage ?? 'تم قبول الطلب مسبقاً من سائق آخر.',
        );
      default:
        return RestoApiException(
          kind: RestoErrorKind.server,
          statusCode: statusCode,
          message: bodyMessage ?? 'تعذر الاتصال بالخادم حالياً.',
        );
    }
  }

  static RestoApiException fromGraphqlMessage(String rawMessage) {
    final msg = rawMessage.trim();
    final lower = msg.toLowerCase();
    if (lower.contains('غير مصرح') ||
        lower.contains('unauthorized') ||
        lower.contains('توكن') ||
        lower.contains('token') && lower.contains('expired')) {
      return RestoApiException(kind: RestoErrorKind.unauthorized, message: msg);
    }
    if (lower.contains('الوصول مرفوض') || lower.contains('forbidden')) {
      return RestoApiException(kind: RestoErrorKind.forbidden, message: msg);
    }
    if (lower.contains('محجوز') ||
        lower.contains('مسبقاً') ||
        lower.contains('conflict') ||
        lower.contains('409') ||
        lower.contains('تم استلامه') ||
        lower.contains('تم استهلاك')) {
      return RestoApiException(kind: RestoErrorKind.conflict, message: msg);
    }
    return RestoApiException(kind: RestoErrorKind.validation, message: msg);
  }
}
