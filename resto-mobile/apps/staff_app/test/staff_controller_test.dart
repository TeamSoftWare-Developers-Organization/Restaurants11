import 'package:flutter_test/flutter_test.dart';
import 'package:resto_core_client/resto_core_client.dart';
import 'package:resto_staff_app/src/staff_api.dart';
import 'package:resto_staff_app/src/staff_controller.dart';

class FakeStaffApi implements StaffApi {
  AuthSession? nextSession;
  SubscriptionStatusInfo subStatus = const SubscriptionStatusInfo(
    tenantId: 't1',
    status: 'ACTIVE',
    isWriteAllowed: true,
    planCode: 'PRO',
  );
  bool settleCalled = false;
  bool transferCalled = false;

  @override
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  }) async =>
      nextSession!;

  @override
  Future<UserInfo> fetchMe() async => nextSession!.user;

  @override
  Future<SubscriptionStatusInfo> fetchSubscriptionStatus() async => subStatus;

  @override
  Future<List<SubscriptionPlanInfo>> fetchSubscriptionPlans() async => const [];

  @override
  Future<List<SubscriptionPaymentInfo>> fetchMySubscriptionPayments() async =>
      const [];

  @override
  Future<SubscriptionPaymentInfo> submitBankTransferPayment({
    required String planCode,
    required String bankName,
    required String transferReference,
    required String receiptR2Key,
  }) async {
    transferCalled = true;
    return SubscriptionPaymentInfo(
      id: 'p1',
      tenantId: 't1',
      planCode: planCode,
      paymentMethod: 'BANK_TRANSFER',
      amountLyd: '250.00',
      bankName: bankName,
      transferReference: transferReference,
      status: 'PENDING',
      createdAt: '2027-01-01T00:00:00Z',
    );
  }

  @override
  Future<List<DriverProfileInfo>> fetchDrivers() async => const [];

  @override
  Future<List<CustodyItem>> fetchDriverCustodyItems({
    String? driverId,
    String? status,
  }) async =>
      const [];

  @override
  Future<List<DriverSettlement>> fetchDriverSettlements({
    String? driverId,
  }) async =>
      const [];

  @override
  Future<DriverSettlement> settleDriverCustody({
    required String driverId,
    required List<String> custodyItemIds,
    required String actualCashReceived,
    required String settlementMode,
    required String treasuryReceiptNo,
    String? note,
  }) async {
    settleCalled = true;
    return DriverSettlement(
      id: 's1',
      driverId: driverId,
      settlementMode: settlementMode,
      itemCount: custodyItemIds.length,
      expectedCashHandoverMinor: 5000,
      actualCashReceivedMinor: 4800,
      totalCommissionMinor: 500,
      driverPayoutDueMinor: 0,
      varianceMinor: -200,
      treasuryReceiptNo: treasuryReceiptNo,
    );
  }

  @override
  Future<PickupQrIssueInfo> issueDeliveryPickupQr(String orderId) =>
      throw UnimplementedError();

  @override
  Future<PickupQrIssueInfo> rotateDeliveryPickupQr({
    required String orderId,
    required String reason,
  }) =>
      throw UnimplementedError();

  @override
  Future<bool> releaseDeliveryLock({
    required String orderId,
    required String reason,
  }) async =>
      true;

  @override
  Future<bool> retryPendingDeliveryLoyalty(String orderId) async => true;

  @override
  Future<LoyaltyProgramInfo?> fetchLoyaltyProgram() async =>
      const LoyaltyProgramInfo(
        tenantId: 't1',
        isActive: true,
        pointsPerCurrencyUnit: 2,
        pointRedemptionValueMinor: 10,
        earnOnDeliveryFee: false,
        minRedeemPoints: 100,
        maxRedeemPercent: 50,
        maxPointsPerOrder: 500,
        maxManualAdjustmentAbs: 100,
        silverThreshold: 500,
        goldThreshold: 1500,
        platinumThreshold: 3000,
      );

  @override
  Future<ChainVerificationInfo> verifyAuditChain({int? limit}) async =>
      const ChainVerificationInfo(valid: true, checkedCount: 12);

  @override
  Future<TenantSettingsInfo> fetchTenantSettings() async =>
      const TenantSettingsInfo(
        tenantId: 't1',
        currency: 'LYD',
        timezone: 'Africa/Tripoli',
      );
}

void main() {
  late FakeStaffApi api;
  late InMemoryTokenStore store;
  late NoopRaspSecurityService raspSvc;
  late ThreatGuardController guard;
  late StaffController controller;

  setUp(() async {
    api = FakeStaffApi();
    store = InMemoryTokenStore();
    raspSvc = NoopRaspSecurityService();
    guard = ThreatGuardController(
      service: raspSvc,
      policy: const RaspPolicyConfig(enabled: true, isProduction: false),
    );
    await guard.start();
    controller = StaffController(
      api: api,
      tokenStore: store,
      threatGuard: guard,
    );
  });

  tearDown(() async {
    guard.dispose();
    await raspSvc.dispose();
  });

  test('rejects DRIVER and CASHIER logins and clears secure storage', () async {
    for (final role in ['DRIVER', 'CASHIER']) {
      api.nextSession = AuthSession(
        accessToken: 'acc',
        refreshToken: 'ref',
        user: UserInfo(userId: 'u1', tenantId: 't1', role: role, isSuperdev: false),
      );
      final ok = await controller.login(
        tenantSlug: 'demo',
        username: 'user',
        password: 'pw',
      );
      expect(ok, isFalse);
      expect(controller.isAuthenticated, isFalse);
      expect(await store.read(), isNull);
    }
  });

  test('SUSPENDED blocks custody settlement while allowing submitBankTransfer', () async {
    api.subStatus = const SubscriptionStatusInfo(
      tenantId: 't1',
      status: 'SUSPENDED',
      isWriteAllowed: false,
      planCode: 'PRO',
    );
    api.nextSession = const AuthSession(
      accessToken: 'acc',
      refreshToken: 'ref',
      user: UserInfo(userId: 'u-mgr', tenantId: 't1', role: 'MANAGER', isSuperdev: false),
    );
    expect(
      await controller.login(tenantSlug: 'demo', username: 'mgr', password: 'pw'),
      isTrue,
    );
    expect(controller.isWriteAllowed, isFalse);

    final settlement = await controller.settleCustody(
      driverId: 'd1',
      custodyItemIds: const ['c1'],
      actualCashReceivedMinor: 5000,
      settlementMode: 'GROSS_COD',
      treasuryReceiptNo: 'REC-1',
    );
    expect(settlement, isNull);
    expect(api.settleCalled, isFalse);

    final submitted = await controller.submitBankTransfer(
      planCode: 'PRO',
      bankName: 'مصرف الجمهورية',
      transferReference: 'TR-12345',
      receiptR2Key: 'receipts/t1/tr.jpg',
    );
    expect(submitted, isTrue);
    expect(api.transferCalled, isTrue);
  });

  test('critical RASP threat blocks financial mutations', () async {
    api.nextSession = const AuthSession(
      accessToken: 'acc',
      refreshToken: 'ref',
      user: UserInfo(userId: 'u-mgr', tenantId: 't1', role: 'MANAGER', isSuperdev: false),
    );
    await controller.login(tenantSlug: 'demo', username: 'mgr', password: 'pw');

    raspSvc.emitForTest(RaspThreat.appTampered);
    await Future<void>.delayed(Duration.zero);
    expect(guard.isLocked, isTrue);

    expect(
      await controller.settleCustody(
        driverId: 'd1',
        custodyItemIds: const ['c1'],
        actualCashReceivedMinor: 5000,
        settlementMode: 'GROSS_COD',
        treasuryReceiptNo: 'REC-2',
      ),
      isNull,
    );
    expect(api.settleCalled, isFalse);
  });

  test('WAITER mode loads loyaltyProgram and DiningFloorRepository safely', () async {
    api.nextSession = const AuthSession(
      accessToken: 'acc',
      refreshToken: 'ref',
      user: UserInfo(userId: 'u-w', tenantId: 't1', role: 'WAITER', isSuperdev: false),
    );
    expect(
      await controller.login(tenantSlug: 'demo', username: 'waiter', password: 'pw'),
      isTrue,
    );
    expect(controller.isWaiter, isTrue);
    expect(controller.loyaltyProgram?.isActive, isTrue);
    expect(controller.diningFloor.isBackendConnected, isFalse);
    expect(controller.drivers, isEmpty);
  });

  test('computes settlement variance using exact integer minor units', () {
    expect(
      StaffController.computeSettlementVarianceMinor(
        expectedCashHandoverMinor: 5000,
        actualCashReceivedMinor: 4800,
      ),
      -200,
    );
    expect(
      StaffController.computeSettlementVarianceMinor(
        expectedCashHandoverMinor: 5000,
        actualCashReceivedMinor: 5250,
      ),
      250,
    );
  });
}
