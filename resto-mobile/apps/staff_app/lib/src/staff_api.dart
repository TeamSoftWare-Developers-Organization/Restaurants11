import 'package:resto_core_client/resto_core_client.dart';

abstract class StaffApi {
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  });

  Future<UserInfo> fetchMe();
  Future<SubscriptionStatusInfo> fetchSubscriptionStatus();
  Future<List<SubscriptionPlanInfo>> fetchSubscriptionPlans();
  Future<List<SubscriptionPaymentInfo>> fetchMySubscriptionPayments();
  Future<SubscriptionPaymentInfo> submitBankTransferPayment({
    required String planCode,
    required String bankName,
    required String transferReference,
    required String receiptR2Key,
  });

  Future<List<DriverProfileInfo>> fetchDrivers();
  Future<List<CustodyItem>> fetchDriverCustodyItems({String? driverId, String? status});
  Future<List<DriverSettlement>> fetchDriverSettlements({String? driverId});
  Future<DriverSettlement> settleDriverCustody({
    required String driverId,
    required List<String> custodyItemIds,
    required String actualCashReceived,
    required String settlementMode,
    required String treasuryReceiptNo,
    String? note,
  });
  Future<PickupQrIssueInfo> issueDeliveryPickupQr(String orderId);
  Future<PickupQrIssueInfo> rotateDeliveryPickupQr({
    required String orderId,
    required String reason,
  });
  Future<bool> releaseDeliveryLock({
    required String orderId,
    required String reason,
  });
  Future<bool> retryPendingDeliveryLoyalty(String orderId);

  Future<LoyaltyProgramInfo?> fetchLoyaltyProgram();
  Future<ChainVerificationInfo> verifyAuditChain({int? limit});
  Future<TenantSettingsInfo> fetchTenantSettings();
}

class GraphqlStaffApi implements StaffApi {
  GraphqlStaffApi(this._client);

  final RestoGraphqlClient _client;

  @override
  Future<AuthSession> login({
    required String tenantSlug,
    required String username,
    required String password,
  }) async {
    const mutation = r'''
      mutation StaffLogin($tenantSlug: String!, $username: String!, $password: String!) {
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
    const query = r'{ me { userId tenantId role isSuperdev } }';
    final data = await _client.execute(query: query);
    return UserInfo.fromJson(data['me'] as Map<String, dynamic>);
  }

  @override
  Future<SubscriptionStatusInfo> fetchSubscriptionStatus() async {
    const query = r'''
      query SubStatus {
        subscriptionStatus {
          tenantId status isWriteAllowed planCode trialEndsAt currentPeriodEnd gracePeriodEndsAt suspendedAt
        }
      }
    ''';
    final data = await _client.execute(query: query);
    return SubscriptionStatusInfo.fromJson(
      data['subscriptionStatus'] as Map<String, dynamic>,
    );
  }

  @override
  Future<List<SubscriptionPlanInfo>> fetchSubscriptionPlans() async {
    const query = r'''
      query SubPlans {
        subscriptionPlans {
          id code nameAr priceLyd billingCycleDays maxBranches maxDevices
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['subscriptionPlans'] as List<dynamic>? ?? const [];
    return list
        .map((e) => SubscriptionPlanInfo.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<List<SubscriptionPaymentInfo>> fetchMySubscriptionPayments() async {
    const query = r'''
      query MySubPayments {
        mySubscriptionPayments {
          id tenantId planCode paymentMethod amountLyd bankName transferReference status createdAt
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['mySubscriptionPayments'] as List<dynamic>? ?? const [];
    return list
        .map((e) => SubscriptionPaymentInfo.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<SubscriptionPaymentInfo> submitBankTransferPayment({
    required String planCode,
    required String bankName,
    required String transferReference,
    required String receiptR2Key,
  }) async {
    const mutation = r'''
      mutation SubmitTransfer(
        $planCode: String!,
        $bankName: String!,
        $transferReference: String!,
        $receiptR2Key: String!
      ) {
        submitBankTransferPayment(
          planCode: $planCode,
          bankName: $bankName,
          transferReference: $transferReference,
          receiptR2Key: $receiptR2Key
        ) {
          id tenantId planCode paymentMethod amountLyd bankName transferReference status createdAt
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {
        'planCode': planCode.trim(),
        'bankName': bankName.trim(),
        'transferReference': transferReference.trim(),
        'receiptR2Key': receiptR2Key.trim(),
      },
    );
    return SubscriptionPaymentInfo.fromJson(
      data['submitBankTransferPayment'] as Map<String, dynamic>,
    );
  }

  @override
  Future<List<DriverProfileInfo>> fetchDrivers() async {
    const query = r'''
      query Drivers {
        drivers {
          id userId fullName phoneNormalized vehicleType commissionType commissionValue isAvailable isActive
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final list = data['drivers'] as List<dynamic>? ?? const [];
    return list
        .map((e) => DriverProfileInfo.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<List<CustodyItem>> fetchDriverCustodyItems({
    String? driverId,
    String? status,
  }) async {
    const query = r'''
      query CustodyItems($driverId: UUID, $status: String) {
        driverCustodyItems(driverId: $driverId, status: $status) {
          id assignmentId orderId driverId paymentMode codExpectedMinor commissionEarnedMinor
          settlementMode expectedCashHandoverMinor driverPayoutDueMinor status
        }
      }
    ''';
    final data = await _client.execute(
      query: query,
      variables: {
        if (driverId != null) 'driverId': driverId,
        if (status != null) 'status': status,
      },
    );
    final list = data['driverCustodyItems'] as List<dynamic>? ?? const [];
    return list
        .map((e) => CustodyItem.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<List<DriverSettlement>> fetchDriverSettlements({
    String? driverId,
  }) async {
    const query = r'''
      query Settlements($driverId: UUID) {
        driverSettlements(driverId: $driverId) {
          id driverId settlementMode itemCount expectedCashHandoverMinor actualCashReceivedMinor
          totalCommissionMinor driverPayoutDueMinor varianceMinor treasuryReceiptNo
        }
      }
    ''';
    final data = await _client.execute(
      query: query,
      variables: {if (driverId != null) 'driverId': driverId},
    );
    final list = data['driverSettlements'] as List<dynamic>? ?? const [];
    return list
        .map((e) => DriverSettlement.fromJson(e as Map<String, dynamic>))
        .toList();
  }

  @override
  Future<DriverSettlement> settleDriverCustody({
    required String driverId,
    required List<String> custodyItemIds,
    required String actualCashReceived,
    required String settlementMode,
    required String treasuryReceiptNo,
    String? note,
  }) async {
    const mutation = r'''
      mutation SettleCustody(
        $driverId: UUID!,
        $custodyItemIds: [UUID!]!,
        $actualCashReceived: String!,
        $settlementMode: String!,
        $treasuryReceiptNo: String!,
        $note: String
      ) {
        settleDriverCustody(
          driverId: $driverId,
          custodyItemIds: $custodyItemIds,
          actualCashReceived: $actualCashReceived,
          settlementMode: $settlementMode,
          treasuryReceiptNo: $treasuryReceiptNo,
          note: $note
        ) {
          id driverId settlementMode itemCount expectedCashHandoverMinor actualCashReceivedMinor
          totalCommissionMinor driverPayoutDueMinor varianceMinor treasuryReceiptNo
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {
        'driverId': driverId,
        'custodyItemIds': custodyItemIds,
        'actualCashReceived': actualCashReceived.trim(),
        'settlementMode': settlementMode,
        'treasuryReceiptNo': treasuryReceiptNo.trim(),
        if (note != null && note.trim().isNotEmpty) 'note': note.trim(),
      },
    );
    return DriverSettlement.fromJson(
      data['settleDriverCustody'] as Map<String, dynamic>,
    );
  }

  @override
  Future<PickupQrIssueInfo> issueDeliveryPickupQr(String orderId) async {
    const mutation = r'''
      mutation IssueQr($orderId: UUID!) {
        issueDeliveryPickupQr(orderId: $orderId) {
          assignmentId orderId invoiceNumber qrToken expiresAt
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId},
    );
    return PickupQrIssueInfo.fromJson(
      data['issueDeliveryPickupQr'] as Map<String, dynamic>,
    );
  }

  @override
  Future<PickupQrIssueInfo> rotateDeliveryPickupQr({
    required String orderId,
    required String reason,
  }) async {
    const mutation = r'''
      mutation RotateQr($orderId: UUID!, $reason: String!) {
        rotateDeliveryPickupQr(orderId: $orderId, reason: $reason) {
          assignmentId orderId invoiceNumber qrToken expiresAt
        }
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId, 'reason': reason.trim()},
    );
    return PickupQrIssueInfo.fromJson(
      data['rotateDeliveryPickupQr'] as Map<String, dynamic>,
    );
  }

  @override
  Future<bool> releaseDeliveryLock({
    required String orderId,
    required String reason,
  }) async {
    const mutation = r'''
      mutation ReleaseLock($orderId: UUID!, $reason: String!) {
        releaseDeliveryLock(orderId: $orderId, reason: $reason)
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId, 'reason': reason.trim()},
    );
    return data['releaseDeliveryLock'] as bool? ?? false;
  }

  @override
  Future<bool> retryPendingDeliveryLoyalty(String orderId) async {
    const mutation = r'''
      mutation RetryLoyalty($orderId: UUID!) {
        retryPendingDeliveryLoyalty(orderId: $orderId)
      }
    ''';
    final data = await _client.execute(
      query: mutation,
      variables: {'orderId': orderId},
    );
    return data['retryPendingDeliveryLoyalty'] as bool? ?? false;
  }

  @override
  Future<LoyaltyProgramInfo?> fetchLoyaltyProgram() async {
    const query = r'''
      query LoyaltyProg {
        loyaltyProgram {
          tenantId isActive pointsPerCurrencyUnit pointRedemptionValueMinor earnOnDeliveryFee
          minRedeemPoints maxRedeemPercent maxPointsPerOrder maxManualAdjustmentAbs
          silverThreshold goldThreshold platinumThreshold
        }
      }
    ''';
    final data = await _client.execute(query: query);
    final raw = data['loyaltyProgram'];
    if (raw == null) return null;
    return LoyaltyProgramInfo.fromJson(raw as Map<String, dynamic>);
  }

  @override
  Future<ChainVerificationInfo> verifyAuditChain({int? limit}) async {
    const query = r'''
      query VerifyChain($limit: Int) {
        verifyAuditChain(limit: $limit) {
          valid checkedCount brokenAtSeq reason
        }
      }
    ''';
    final data = await _client.execute(
      query: query,
      variables: {if (limit != null) 'limit': limit},
    );
    return ChainVerificationInfo.fromJson(
      data['verifyAuditChain'] as Map<String, dynamic>,
    );
  }

  @override
  Future<TenantSettingsInfo> fetchTenantSettings() async {
    const query = r'{ tenantSettings { tenantId currency timezone } }';
    final data = await _client.execute(query: query);
    return TenantSettingsInfo.fromJson(
      data['tenantSettings'] as Map<String, dynamic>,
    );
  }
}
