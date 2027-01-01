import 'package:flutter_test/flutter_test.dart';
import 'package:resto_core_client/resto_core_client.dart';
import 'package:resto_driver_app/src/driver_api.dart';
import 'package:resto_driver_app/src/driver_controller.dart';
import 'package:resto_driver_app/src/push_service.dart';

class FakeDriverApi implements DriverApi {
  AuthSession? nextLoginSession;
  RestoApiException? claimError;
  List<RedactedDispatch> available = [];
  List<ActiveDelivery> active = [];
  List<CustodyItem> custody = [];
  List<DriverSettlement> settlements = [];
  bool claimCalled = false;
  bool scanCalled = false;
  bool completeCalled = false;

  @override
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  }) async {
    return nextLoginSession!;
  }

  @override
  Future<UserInfo> fetchMe() async => nextLoginSession!.user;

  @override
  Future<List<RedactedDispatch>> fetchAvailableDispatches() async =>
      List.of(available);

  @override
  Future<List<ActiveDelivery>> fetchMyActiveDeliveries() async =>
      List.of(active);

  @override
  Future<ActiveDelivery> claimDeliveryOrder(String orderId) async {
    claimCalled = true;
    if (claimError != null) throw claimError!;
    return ActiveDelivery(
      orderId: orderId,
      invoiceNumber: 'INV-100',
      status: 'LOCKED',
      branchName: 'الفرع الرئيسي',
      areaLabel: 'وسط المدينة',
      paymentMode: 'COD',
      orderTotalMinor: 4500,
      deliveryFeeMinor: 500,
      customerName: 'أحمد',
      customerPhone: '0911111111',
    );
  }

  @override
  Future<ActiveDelivery> scanDeliveryPickupQr({
    required String orderId,
    required String qrToken,
  }) async {
    scanCalled = true;
    return ActiveDelivery(
      orderId: orderId,
      invoiceNumber: 'INV-100',
      status: 'OUT_FOR_DELIVERY',
      branchName: 'الفرع الرئيسي',
      areaLabel: 'وسط المدينة',
      paymentMode: 'COD',
      orderTotalMinor: 4500,
      deliveryFeeMinor: 500,
      customerName: 'أحمد',
      customerPhone: '0911111111',
      customerAddressFull: 'شارع الجمهورية مبنى 5',
      customerLat: '32.887209',
      customerLng: '13.191338',
    );
  }

  @override
  Future<DeliveryCompletion> completeDeliveryOrder({
    required String orderId,
    String? note,
  }) async {
    completeCalled = true;
    return DeliveryCompletion(
      assignmentId: 'a1',
      orderId: orderId,
      status: 'DELIVERED',
      custodyItemId: 'c1',
      loyaltyEmitted: true,
    );
  }

  @override
  Future<List<CustodyItem>> fetchCustodyItems({String? status}) async =>
      List.of(custody);

  @override
  Future<List<DriverSettlement>> fetchSettlements() async =>
      List.of(settlements);
}

void main() {
  const validQr =
      'RQR1.11111111-2222-3333-4444-555555555555.1.2000000000.AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcd';

  late FakeDriverApi api;
  late InMemoryTokenStore store;
  late PushNotificationService push;
  late DriverController controller;

  setUp(() {
    api = FakeDriverApi();
    store = InMemoryTokenStore();
    push = PushNotificationService();
    controller = DriverController(
      api: api,
      tokenStore: store,
      realtimeSource: push,
    );
  });

  tearDown(() async {
    controller.dispose();
    await push.dispose();
  });

  Future<void> loginAsDriver() async {
    api.nextLoginSession = const AuthSession(
      accessToken: 'acc',
      refreshToken: 'ref',
      user: UserInfo(
        userId: 'u-driver',
        tenantId: 't1',
        role: 'DRIVER',
        isSuperdev: false,
      ),
    );
    final ok = await controller.login(
      tenantSlug: 'demo',
      username: 'driver1',
      password: 'secret',
    );
    expect(ok, isTrue);
  }

  test('rejects non-DRIVER role and clears secure storage', () async {
    api.nextLoginSession = const AuthSession(
      accessToken: 'acc',
      refreshToken: 'ref',
      user: UserInfo(
        userId: 'u-mgr',
        tenantId: 't1',
        role: 'MANAGER',
        isSuperdev: false,
      ),
    );
    final ok = await controller.login(
      tenantSlug: 'demo',
      username: 'manager1',
      password: 'secret',
    );
    expect(ok, isFalse);
    expect(controller.isAuthenticated, isFalse);
    expect(await store.read(), isNull);
  });

  test('handles 409 conflict on claimDeliveryOrder and refreshes list', () async {
    api.available = const [
      RedactedDispatch(
        orderId: 'o1',
        branchName: 'الفرع الرئيسي',
        areaLabel: 'وسط المدينة',
        estimatedDistanceM: 1200,
        deliveryFeeMinor: 500,
        paymentMode: 'COD',
      ),
    ];
    await loginAsDriver();

    api.claimError = const RestoApiException(
      kind: RestoErrorKind.conflict,
      statusCode: 409,
      message: 'الطلب غير محجوز لهذا السائق أو تم استلامه مسبقاً.',
    );
    api.available = [];

    final ok = await controller.claimOrder('o1');
    expect(ok, isFalse);
    expect(controller.availableDispatches, isEmpty);
    expect(controller.lastError, contains('حجزه مسبقاً'));
  });

  test('LOCKED -> scan RQR1 -> OUT_FOR_DELIVERY -> complete wipes customer PII',
      () async {
    await loginAsDriver();

    // 1. قبول الطلب -> LOCKED بدون خريطة أو عنوان
    final claimed = await controller.claimOrder('o-flow');
    expect(claimed, isTrue);
    expect(controller.activeDeliveries.single.isLocked, isTrue);
    expect(controller.activeDeliveries.single.hasMapCoordinates, isFalse);
    expect(controller.activeDeliveries.single.customerAddressFull, isNull);

    // 2. رفض باركود عشوائي محلياً دون استدعاء الخادم
    final badScan = await controller.scanPickupQr(
      orderId: 'o-flow',
      rawQrToken: 'RANDOM-BARCODE',
      nowEpochSeconds: 1700000000,
    );
    expect(badScan, isFalse);
    expect(api.scanCalled, isFalse);

    // 3. مسح RQR1 صحيح -> OUT_FOR_DELIVERY وكشف الموقع
    final goodScan = await controller.scanPickupQr(
      orderId: 'o-flow',
      rawQrToken: validQr,
      nowEpochSeconds: 1700000000,
    );
    expect(goodScan, isTrue);
    expect(controller.activeDeliveries.single.isOutForDelivery, isTrue);
    expect(controller.activeDeliveries.single.hasMapCoordinates, isTrue);

    // 4. إتمام التسليم -> مسح بيانات الزبون من الذاكرة فوراً
    final completed = await controller.completeOrder(orderId: 'o-flow');
    expect(completed, isTrue);
    expect(api.completeCalled, isTrue);
    expect(controller.activeDeliveries, isEmpty);
  });

  test('FCM events add redacted ORDER_READY and remove ORDER_LOCKED/CANCELLED',
      () async {
    await loginAsDriver();

    push.emitFromFcmData({
      'eventType': 'ORDER_READY',
      'orderId': 'o-fcm',
      'branchName': 'الفرع الشرقي',
      'areaLabel': 'حي الأندلس',
      'deliveryFeeMinor': '700',
      'paymentMode': 'PREPAID',
      // حتى لو وصلت حقول PII بالخطأ يجب ألا تُحفظ في RedactedDispatch
      'customerPhone': '0999999999',
    });
    await Future<void>.delayed(Duration.zero);
    expect(controller.availableDispatches.any((d) => d.orderId == 'o-fcm'), isTrue);

    push.emitFromFcmData({
      'eventType': 'ORDER_LOCKED',
      'orderId': 'o-fcm',
    });
    await Future<void>.delayed(Duration.zero);
    expect(controller.availableDispatches.any((d) => d.orderId == 'o-fcm'), isFalse);
  });
}
