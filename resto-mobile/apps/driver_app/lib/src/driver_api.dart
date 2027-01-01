import 'package:resto_core_client/resto_core_client.dart';

abstract class DriverApi {
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  });

  Future<UserInfo> fetchMe();

  Future<List<RedactedDispatch>> fetchAvailableDispatches();

  Future<List<ActiveDelivery>> fetchMyActiveDeliveries();

  /// قبول الطلب بدون إرسال `driverId` — يُستخرج السائق من JWT على الخادم فقط.
  Future<ActiveDelivery> claimDeliveryOrder(String orderId);

  Future<ActiveDelivery> scanDeliveryPickupQr({
    required String orderId,
    required String qrToken,
  });

  Future<DeliveryCompletion> completeDeliveryOrder({
    required String orderId,
    String? note,
  });

  Future<List<CustodyItem>> fetchCustodyItems({String? status});

  Future<List<DriverSettlement>> fetchSettlements();
}

class GraphqlDriverApi implements DriverApi {
  GraphqlDriverApi(this._client);

  final RestoGraphqlClient _client;

  @override
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  }) async {
    const mutation = r'''
      mutation DriverLogin($tenantSlug: String!, $username: String!, $password: String!) {
        login(tenantSlug: $tenantSlug, username: $username, password: $password) {
          accessToken
          refreshToken
          user { userId tenantId role isSuperdev }
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {
        'tenantSlug': tenantSlug.trim(),
        'username': username.trim(),
        'password': password,
      },
      requireAuth: false,
    );
    return AuthSession.fromJson(data['login'] as Map<String, dynamic>);
  }

  @override
  Future<UserInfo> fetchMe() async {
    const query = r'''
      query DriverMe {
        me { userId tenantId role isSuperdev }
      }
    ''';
    final data = await _client.execute(query: query);
    return UserInfo.fromJson(data['me'] as Map<String, dynamic>);
  }

  @override
  Future<List<RedactedDispatch>> fetchAvailableDispatches() async {
    const query = r'''
      query AvailableDispatches {
        availableDeliveryDispatches {
          orderId
          branchName
          areaLabel
          estimatedDistanceM
          deliveryFeeMinor
          paymentMode
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['availableDeliveryDispatches'] as List<dynamic>? ?? const [];
    return list
        .map((e) => RedactedDispatch.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<List<ActiveDelivery>> fetchMyActiveDeliveries() async {
    const query = r'''
      query MyActiveDeliveries {
        myActiveDeliveries {
          orderId
          invoiceNumber
          status
          branchName
          areaLabel
          paymentMode
          orderTotalMinor
          deliveryFeeMinor
          customerName
          customerPhone
          customerAddressFull
          customerLat
          customerLng
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['myActiveDeliveries'] as List<dynamic>? ?? const [];
    return list
        .map((e) => ActiveDelivery.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<ActiveDelivery> claimDeliveryOrder(String orderId) async {
    const mutation = r'''
      mutation ClaimDelivery($orderId: UUID!) {
        claimDeliveryOrder(orderId: $orderId) {
          orderId
          invoiceNumber
          status
          branchName
          areaLabel
          paymentMode
          orderTotalMinor
          deliveryFeeMinor
          customerName
          customerPhone
          customerAddressFull
          customerLat
          customerLng
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId},
    );
    return ActiveDelivery.fromJson(
      data['claimDeliveryOrder'] as Map<String, dynamic>,
    );
  }

  @override
  Future<ActiveDelivery> scanDeliveryPickupQr({
    required String orderId,
    required String qrToken,
  }) async {
    const mutation = r'''
      mutation ScanPickupQr($orderId: UUID!, $qrToken: String!) {
        scanDeliveryPickupQr(orderId: $orderId, qrToken: $qrToken) {
          orderId
          invoiceNumber
          status
          branchName
          areaLabel
          paymentMode
          orderTotalMinor
          deliveryFeeMinor
          customerName
          customerPhone
          customerAddressFull
          customerLat
          customerLng
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId, 'qrToken': qrToken},
    );
    return ActiveDelivery.fromJson(
      data['scanDeliveryPickupQr'] as Map<String, dynamic>,
    );
  }

  @override
  Future<DeliveryCompletion> completeDeliveryOrder({
    required String orderId,
    String? note,
  }) async {
    const mutation = r'''
      mutation CompleteDelivery($orderId: UUID!, $note: String) {
        completeDeliveryOrder(orderId: $orderId, note: $note) {
          assignmentId
          orderId
          status
          custodyItemId
          loyaltyEmitted
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {
        'orderId': orderId,
        if (note != null && note.trim().isNotEmpty) 'note': note.trim(),
      },
    );
    return DeliveryCompletion.fromJson(
      data['completeDeliveryOrder'] as Map<String, dynamic>,
    );
  }

  @override
  Future<List<CustodyItem>> fetchCustodyItems({String? status}) async {
    const query = r'''
      query DriverCustody($status: String) {
        driverCustodyItems(status: $status) {
          id
          assignmentId
          orderId
          driverId
          paymentMode
          codExpectedMinor
          commissionEarnedMinor
          settlementMode
          expectedCashHandoverMinor
          driverPayoutDueMinor
          status
        }
      }
    ''';
    final data = await _client.execute(
      query: query,
      variables: {if (status != null) 'status': status},
    );
    final list = data['driverCustodyItems'] as List<dynamic>? ?? const [];
    return list
        .map((e) => CustodyItem.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<List<DriverSettlement>> fetchSettlements() async {
    const query = r'''
      query DriverSettlements {
        driverSettlements {
          id
          driverId
          settlementMode
          itemCount
          expectedCashHandoverMinor
          actualCashReceivedMinor
          totalCommissionMinor
          driverPayoutDueMinor
          varianceMinor
          treasuryReceiptNo
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['driverSettlements'] as List<dynamic>? ?? const [];
    return list
        .map((e) => DriverSettlement.fromJson(e as Map<String, dynamic>))
        .toList();
  }
}
