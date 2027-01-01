import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:resto_core_client/resto_core_client.dart';

import 'driver_api.dart';
import 'push_service.dart';

class DriverController extends ChangeNotifier {
  DriverController({
    required DriverApi api,
    required TokenStore tokenStore,
    required DispatchRealtimeSource realtimeSource,
  }) : _api = api,
       _tokenStore = tokenStore,
       _realtimeSource = realtimeSource;

  final DriverApi _api;
  final TokenStore _tokenStore;
  final DispatchRealtimeSource _realtimeSource;

  StreamSubscription<DispatchRealtimeEvent>? _eventSub;

  UserInfo? _currentUser;
  List<RedactedDispatch> _availableDispatches = [];
  List<ActiveDelivery> _activeDeliveries = [];
  List<CustodyItem> _custodyItems = [];
  List<DriverSettlement> _settlements = [];
  bool _isLoading = false;
  String? _lastError;
  String? _lastNotice;

  UserInfo? get currentUser => _currentUser;
  bool get isAuthenticated => _currentUser != null && _currentUser!.isDriver;
  List<RedactedDispatch> get availableDispatches =>
      List.unmodifiable(_availableDispatches);
  List<ActiveDelivery> get activeDeliveries =>
      List.unmodifiable(_activeDeliveries);
  List<CustodyItem> get custodyItems => List.unmodifiable(_custodyItems);
  List<DriverSettlement> get settlements => List.unmodifiable(_settlements);
  bool get isLoading => _isLoading;
  String? get lastError => _lastError;
  String? get lastNotice => _lastNotice;

  void clearMessages() {
    _lastError = null;
    _lastNotice = null;
    notifyListeners();
  }

  /// يحاول استعادة الجلسة الحالية مع التحقق الصارم من أن الدور `DRIVER` فقط.
  Future<void> bootstrap() async {
    final existing = await _tokenStore.read();
    if (existing == null) return;
    _setLoading(true);
    try {
      final me = await _api.fetchMe();
      if (!me.isDriver) {
        await logout();
        _lastError = 'هذا التطبيق مخصص لحسابات المناديب (DRIVER) فقط.';
        return;
      }
      _currentUser = me;
      await _startRealtime();
      await refreshAll();
    } catch (_) {
      await logout();
    } finally {
      _setLoading(false);
    }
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
      if (!session.user.isDriver) {
        await _tokenStore.clear();
        _clearSensitiveMemory();
        _currentUser = null;
        _lastError = 'الدخول مرفوض: هذا التطبيق مخصص للمناديب (DRIVER) فقط.';
        return false;
      }
      await _tokenStore.write(
        TokenPair(
          accessToken: session.accessToken,
          refreshToken: session.refreshToken,
        ),
      );
      _currentUser = session.user;
      await _startRealtime();
      await refreshAll();
      return true;
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return false;
    } finally {
      _setLoading(false);
    }
  }

  Future<void> logout() async {
    await _eventSub?.cancel();
    _eventSub = null;
    await _realtimeSource.stop();
    await _tokenStore.clear();
    _clearSensitiveMemory();
    _currentUser = null;
    notifyListeners();
  }

  Future<void> refreshAll() async {
    if (!isAuthenticated) return;
    _lastError = null;
    _setLoading(true);
    try {
      final results = await Future.wait([
        _api.fetchAvailableDispatches(),
        _api.fetchMyActiveDeliveries(),
        _api.fetchCustodyItems(),
        _api.fetchSettlements(),
      ]);
      _availableDispatches = results[0] as List<RedactedDispatch>;
      _activeDeliveries = results[1] as List<ActiveDelivery>;
      _custodyItems = results[2] as List<CustodyItem>;
      _settlements = results[3] as List<DriverSettlement>;
    } on RestoApiException catch (e) {
      _lastError = e.message;
    } finally {
      _setLoading(false);
    }
  }

  /// قبول الطلب بالقفل الذري (بدون `driverId`) مع معالجة `409 Conflict` دون كشف السائق الفائز.
  Future<bool> claimOrder(String orderId) async {
    _lastError = null;
    _lastNotice = null;
    _setLoading(true);
    try {
      final active = await _api.claimDeliveryOrder(orderId);
      _availableDispatches =
          _availableDispatches.where((d) => d.orderId != orderId).toList();
      _activeDeliveries = [
        active,
        ..._activeDeliveries.where((d) => d.orderId != orderId),
      ];
      _lastNotice = 'تم قبول الطلب بنجاح. امسح رمز QR عند استلام الكيس.';
      return true;
    } on RestoApiException catch (e) {
      if (e.isConflict) {
        _availableDispatches =
            _availableDispatches.where((d) => d.orderId != orderId).toList();
        _lastError = 'تعذر قبول الطلب: تم حجزه مسبقاً من سائق آخر.';
        // إعادة جلب القائمة المتاحة لتحديث الشاشة
        try {
          _availableDispatches = await _api.fetchAvailableDispatches();
        } catch (_) {}
      } else {
        _lastError = e.message;
      }
      return false;
    } finally {
      _setLoading(false);
    }
  }

  /// مسح رمز الاستلام مع فحص محلي لبنية `RQR1.*` قبل استهلاك محاولات الخادم.
  Future<bool> scanPickupQr({
    required String orderId,
    required String rawQrToken,
    int? nowEpochSeconds,
  }) async {
    _lastError = null;
    _lastNotice = null;
    final parsed = Rqr1ParseResult.validate(
      rawQrToken,
      nowEpochSeconds: nowEpochSeconds,
    );
    if (!parsed.isValid) {
      _lastError = parsed.errorMessage;
      notifyListeners();
      return false;
    }
    _setLoading(true);
    try {
      final updated = await _api.scanDeliveryPickupQr(
        orderId: orderId,
        qrToken: rawQrToken.trim(),
      );
      _activeDeliveries = _activeDeliveries
          .map((d) => d.orderId == orderId ? updated : d)
          .toList();
      _lastNotice = 'تم تأكيد الاستلام بنجاح. تم إظهار موقع التسليم.';
      return true;
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return false;
    } finally {
      _setLoading(false);
    }
  }

  /// إتمام التسليم مع مسح بيانات الزبون الشخصية (`phone`, `address`, `lat`, `lng`) من الذاكرة فوراً.
  Future<bool> completeOrder({
    required String orderId,
    String? note,
  }) async {
    _lastError = null;
    _lastNotice = null;
    _setLoading(true);
    try {
      await _api.completeDeliveryOrder(orderId: orderId, note: note);
      // مسح أي مرجع يحمل بيانات الزبون الشخصية من الذاكرة فوراً
      _activeDeliveries =
          _activeDeliveries.where((d) => d.orderId != orderId).toList();
      _lastNotice = 'تم تسجيل التسليم بنجاح وإضافة العهدة.';
      try {
        _custodyItems = await _api.fetchCustodyItems();
      } catch (_) {}
      return true;
    } on RestoApiException catch (e) {
      _lastError = e.message;
      return false;
    } finally {
      _setLoading(false);
    }
  }

  Future<void> _startRealtime() async {
    await _eventSub?.cancel();
    await _realtimeSource.start();
    _eventSub = _realtimeSource.events.listen(_handleRealtimeEvent);
  }

  void _handleRealtimeEvent(DispatchRealtimeEvent event) {
    switch (event.type) {
      case DispatchRealtimeEventType.orderLocked:
      case DispatchRealtimeEventType.orderCancelled:
        _availableDispatches = _availableDispatches
            .where((d) => d.orderId != event.orderId)
            .toList();
        // في حال إلغاء طلب نشط، أزله فوراً لمسح بيانات الزبون من الذاكرة
        if (event.type == DispatchRealtimeEventType.orderCancelled) {
          _activeDeliveries = _activeDeliveries
              .where((d) => d.orderId != event.orderId)
              .toList();
        }
        notifyListeners();
        break;
      case DispatchRealtimeEventType.orderReady:
        final card = event.redactedDispatch;
        if (card == null) return;
        final exists = _availableDispatches.any((d) => d.orderId == card.orderId);
        if (!exists) {
          _availableDispatches = [card, ..._availableDispatches];
          notifyListeners();
        }
        break;
    }
  }

  void _clearSensitiveMemory() {
    _availableDispatches = [];
    _activeDeliveries = [];
    _custodyItems = [];
    _settlements = [];
    _lastError = null;
    _lastNotice = null;
  }

  void _setLoading(bool value) {
    _isLoading = value;
    notifyListeners();
  }

  @override
  void dispose() {
    _eventSub?.cancel();
    super.dispose();
  }
}
