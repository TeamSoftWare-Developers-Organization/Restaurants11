import 'package:flutter/services.dart';

/// واجهة خفيفة لتفعيل `FLAG_SECURE` على Android لمنع لقطات الشاشة في الشاشات الحساسة.
/// تتجاهل `MissingPluginException` بأمان على المنصات الأخرى وأثناء الاختبارات.
class ScreenSecurity {
  const ScreenSecurity._();

  static const MethodChannel _channel =
      MethodChannel('com.techtwo.resto/screen_security');

  static Future<void> setSecure(bool enabled) async {
    try {
      await _channel.invokeMethod<void>(
        enabled ? 'enableSecure' : 'disableSecure',
      );
    } on MissingPluginException {
      // آمن أثناء الاختبارات أو المنصات غير الداعمة.
    } on PlatformException {
      // لا يُعطّل تشغيل التطبيق عند تعذر ضبط النافذة.
    }
  }
}
