import 'package:flutter/foundation.dart';
import 'package:resto_core_client/resto_core_client.dart';

import 'dining_floor_repository.dart';
import 'staff_api.dart';

class StaffController extends ChangeNotifier {
  StaffController({
    required StaffApi api,
    required TokenStore tokenStore,
    required ThreatGuardController threatGuard,
    DiningFloorRepository? diningFloor,
  }) : _api = api,
       _tokenStore = tokenStore,
       _threatGuard = threatGuard,
       diningFloor = diningFloor ?? const UnlinkedDiningFloorRepository();

  final StaffApi _api;
  final TokenStore _tokenStore;
  final ThreatGuardController _threatGuard;
  final DiningFloorRepository diningFloor;

  UserInfo? _currentUser;
  SubscriptionStatusInfo? _subscriptionStatus;
  List<SubscriptionPlanInfo> _plans = [];
  List<SubscriptionPaymentInfo> _payments = [];
  List<DriverProfileInfo> _drivers = [];
  List<CustodyItem> _custodyItems = [];
  List<DriverSettlement> _settlements = [];
  LoyaltyProgramInfo? _loyaltyProgram;
  ChainVerificationInfo? _auditStatus;
  TenantSettingsInfo? _tenantSettings;

  bool _isLoading = false;
  String? _lastError;
  String? _lastNotice;

  UserInfo? get currentUser => _currentUser;
  bool get isAuthenticated => _currentUser != null;
  bool get isManager =>
      _currentUser != null &&
      (_currentUser!.role.toUpperCase() == 'MANAGER' || _currentUser!.isSuperdev);
  bool get isWaiter =>
      _currentUser != null && _currentUser!.role.toUpperCase() == 'WAITER';

  SubscriptionStatusInfo? get subscriptionStatus => _subscriptionStatus;
  bool get isWriteAllowed => _subscriptionStatus?.isWriteAllowed ?? true;
  List<SubscriptionPlanInfo> get plans => List.unmodifiable(_plans);
  List<SubscriptionPaymentInfo> get payments => List.unmodifiable(_payments);
  List<DriverProfileInfo> get drivers => List.unmodifiable(_drivers);
  List<CustodyItem> get custodyItems => List.unmodifiable(_custodyItems);
  List<DriverSettlement> get settlements => List.unmodifiable(_settlements);
  LoyaltyProgramInfo? get loyaltyProgram => _loyaltyProgram;
  ChainVerificationInfo? get auditStatus => _auditStatus;
  TenantSettingsInfo? get tenantSettings => _tenantSettings;

  bool get isLoading => _isLoading;
  String? get lastError => _lastError;
  String? get lastNotice => _lastNotice;

  void clearMessages() {
    _lastError = null;
    _lastNotice = null;
    notifyListeners();
  }

  /// يحسب فرق العجز أو الزيادة بالوحدات الصغرى (`int`) دون أي `double`.
  static int computeSettlementVarianceMinor({
    required int expectedCashHandoverMinor,
    required int actualCashReceivedMinor,
  }) {
    return actualCashReceivedMinor - expectedCashHandoverMinor;
  }

  Future<bool> login({
    required String tenantSlug,
    required String username,
    required String password,
  }) async {
    _lastError = null;
    _lastNotice = null;
    _setLoading(true);
    try {
      final session = await _api.login(
        tenantSlug: tenantSlug,
        username: username,
        password: password,
      );
      await RoleGate.enforceStaff(
        user: session.user,
        tokenStore: _tokenStore,
      );
      await _tokenStore.write(
        TokenPair(
          accessToken: session.accessToken,
          refreshToken: session.refreshToken,
        ),
      );
      _currentUser = session.user;
      await refreshAll();
      return true;
    } on RestoApiException catch (e) {
      _currentUser = null;
      _clearSensitiveMemory();
      _lastError = e.message;
      return false;
    } finally {
      _setLoading(false);
    }
  }

  Future<void> logout() async {
    await _tokenStore.clear();
    _currentUser = null;
    _clearSensitiveMemory();
    notifyListeners();
  }

  Future<void> refreshAll() async {
    if (!isAuthenticated) return;
    _lastError = null;
    _setLoading(true);
    try {
      _subscriptionStatus = await _api.fetchSubscriptionStatus();
      _loyaltyProgram = await _api.fetchLoyaltyProgram();

      if (isManager) {
        final results = await Future.wait([
          _api.fetchSubscriptionPlans(),
          _api.fetchMySubscriptionPayments(),
          _api.fetchDrivers(),
          _api.fetchDriverCustodyItems(),
          _api.fetchDriverSettlements(),
          _api.verifyAuditChain(),
          _api.fetchTenantSettings(),
        ]);
        _plans = results[0] as List<SubscriptionPlanInfo>;
        _payments = results[1] as List<SubscriptionPaymentInfo>;
        _drivers = results[2] as List<DriverProfileInfo>;
        _custodyItems = results[3] as List<CustodyItem>;
        _settlements = results[4] as List<DriverSettlement>;
        _auditStatus = results[5] as ChainVerificationInfo;
        _tenantSettings = results[6] as TenantSettingsInfo;
      }
    } on RestoApiException catch (e) {
      _lastError = e.message;
    } finally {
      _setLoading(false);
    }
  }

  /// إرسال إثبات حوالة بنكية — مُستثنى من `SUSPENDED` ليتمكن المطعم من التجديد،
  /// لكنه محظور عند رصد تهديد RASP حرج.
  Future<bool> submitBankTransfer({
    required String planCode,
    required String bankName,
    required String transferReference,
    required String receiptR2Key,
  }) async {
    _lastError = null;
    _lastNotice = null;
    try {
      _threatGuard.ensureOperationAllowed();
    } on StateError catch (e) {
      _lastError = e.message;
      notifyListeners();
      return false;
    }
    _setLoading(true);
    try {
      final p = await _api.submitBankTransferPayment(
        planCode: planCode,
        bankName: bankName,
        transferReference: transferReference,
        receiptR2Key: receiptR2Key,
      );
      _payments = [p, ..._payments];
      _lastNotice = 'تم إرسال طلب الحوالة البنكية للمراجعة بنجاح.';
      return true;
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return false;
    } finally {
      _setLoading(false);
    }
  }

  /// تصفية عهدة سائق — محمية بـ `ThreatGuardController` و`isWriteAllowed`.
  Future<DriverSettlement?> settleCustody({
    required String driverId,
    required List<String> custodyItemIds,
    required int actualCashReceivedMinor,
    required String settlementMode,
    required String treasuryReceiptNo,
    String? note,
  }) async {
    _lastError = null;
    _lastNotice = null;
    try {
      _threatGuard.ensureOperationAllowed();
    } on StateError catch (e) {
      _lastError = e.message;
      notifyListeners();
      return null;
    }
    if (!isWriteAllowed) {
      _lastError = 'الاشتراك موقوف حالياً (للقراءة فقط). يرجى التجديد لتصفية العهدة.';
      notifyListeners();
      return null;
    }
    if (actualCashReceivedMinor < 0) {
      _lastError = 'المبلغ المستلم لا يمكن أن يكون سالباً.';
      notifyListeners();
      return null;
    }

    final decimalStr =
        '${actualCashReceivedMinor ~/ 100}.${(actualCashReceivedMinor % 100).toString().padLeft(2, '0')}';
    _setLoading(true);
    try {
      final settlement = await _api.settleDriverCustody(
        driverId: driverId,
        custodyItemIds: custodyItemIds,
        actualCashReceived: decimalStr,
        settlementMode: settlementMode,
        treasuryReceiptNo: treasuryReceiptNo,
        note: note,
      );
      _settlements = [settlement, ..._settlements];
      _lastNotice = 'تمت تصفية العهدة بنجاح (إيصال: ${settlement.treasuryReceiptNo}).';
      return settlement;
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return null;
    } finally {
      _setLoading(false);
    }
  }

  Future<PickupQrIssueInfo?> rotatePickupQr({
    required String orderId,
    required String reason,
  }) async {
    _lastError = null;
    try {
      _threatGuard.ensureOperationAllowed();
    } on StateError catch (e) {
      _lastError = e.message;
      notifyListeners();
      return null;
    }
    if (!isWriteAllowed) {
      _lastError = 'الاشتراك موقوف حالياً (للقراءة فقط).';
      notifyListeners();
      return null;
    }
    _setLoading(true);
    try {
      return await _api.rotateDeliveryPickupQr(orderId: orderId, reason: reason);
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return null;
    } finally {
      _setLoading(false);
    }
  }

  void _clearSensitiveMemory() {
    _subscriptionStatus = null;
    _plans = [];
    _payments = [];
    _drivers = [];
    _custodyItems = [];
    _settlements = [];
    _loyaltyProgram = null;
    _auditStatus = null;
    _tenantSettings = null;
    _lastError = null;
    _lastNotice = null;
  }

  void _setLoading(bool v) {
    _isLoading = v;
    notifyListeners();
  }
}
