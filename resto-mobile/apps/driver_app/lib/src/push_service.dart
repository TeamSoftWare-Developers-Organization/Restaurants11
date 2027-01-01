import 'dart:async';

import 'package:resto_core_client/resto_core_client.dart';

enum DispatchRealtimeEventType {
  orderReady,
  orderLocked,
  orderCancelled,
}

/// حدث فوري خالٍ تماماً من بيانات الزبون الشخصية (هاتف/عنوان/إحداثيات).
class DispatchRealtimeEvent {
  const DispatchRealtimeEvent({
    required this.type,
    required this.orderId,
    this.redactedDispatch,
  });

  final DispatchRealtimeEventType type;
  final String orderId;
  final RedactedDispatch? redactedDispatch;

  /// يبني الحدث من حمولة FCM data مع تجاهل أي حقول PII غير متوقعة.
  factory DispatchRealtimeEvent.fromFcmPayload(Map<String, dynamic> data) {
    final rawType = (data['eventType'] as String? ?? '').toUpperCase();
    final orderId = (data['orderId'] as String? ?? '').trim();

    switch (rawType) {
      case 'ORDER_LOCKED':
        return DispatchRealtimeEvent(
          type: DispatchRealtimeEventType.orderLocked,
          orderId: orderId,
        );
      case 'ORDER_CANCELLED':
        return DispatchRealtimeEvent(
          type: DispatchRealtimeEventType.orderCancelled,
          orderId: orderId,
        );
      case 'ORDER_READY':
      default:
        final feeMinor = int.tryParse('${data['deliveryFeeMinor'] ?? 0}') ?? 0;
        final distM = int.tryParse('${data['estimatedDistanceM'] ?? ''}');
        return DispatchRealtimeEvent(
          type: DispatchRealtimeEventType.orderReady,
          orderId: orderId,
          redactedDispatch: RedactedDispatch(
            orderId: orderId,
            branchName: (data['branchName'] as String? ?? '').trim(),
            areaLabel: (data['areaLabel'] as String? ?? '').trim(),
            estimatedDistanceM: distM,
            deliveryFeeMinor: feeMinor,
            paymentMode: (data['paymentMode'] as String? ?? 'COD').toUpperCase(),
          ),
        );
    }
  }
}

abstract class DispatchRealtimeSource {
  Stream<DispatchRealtimeEvent> get events;
  Future<void> start();
  Future<void> stop();
}

/// تنفيذ آمن واختياري لخدمة الإشعارات الفورية (FCM) بدون وضع `google-services.json` داخل Git.
class PushNotificationService implements DispatchRealtimeSource {
  final _controller = StreamController<DispatchRealtimeEvent>.broadcast();
  bool _started = false;

  @override
  Stream<DispatchRealtimeEvent> get events => _controller.stream;

  bool get isStarted => _started;

  @override
  Future<void> start() async {
    _started = true;
  }

  /// يُستدعى من معالج FCM عند ربط Firebase الفعلي في بيئة الإنتاج.
  void emitFromFcmData(Map<String, dynamic> data) {
    final orderId = (data['orderId'] as String? ?? '').trim();
    if (orderId.isEmpty) return;
    _controller.add(DispatchRealtimeEvent.fromFcmPayload(data));
  }

  @override
  Future<void> stop() async {
    _started = false;
  }

  Future<void> dispose() async {
    await _controller.close();
  }
}
