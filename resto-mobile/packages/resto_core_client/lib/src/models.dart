class UserInfo {
  const UserInfo({
    required this.userId,
    required this.tenantId,
    required this.role,
    required this.isSuperdev,
  });

  final String userId;
  final String tenantId;
  final String role;
  final bool isSuperdev;

  bool get isDriver => role.toUpperCase() == 'DRIVER';

  factory UserInfo.fromJson(Map<String, dynamic> json) {
    return UserInfo(
      userId: json['userId'] as String,
      tenantId: json['tenantId'] as String,
      role: json['role'] as String,
      isSuperdev: json['isSuperdev'] as bool? ?? false,
    );
  }
}

class AuthSession {
  const AuthSession({
    required this.accessToken,
    required this.refreshToken,
    required this.user,
  });

  final String accessToken;
  final String refreshToken;
  final UserInfo user;

  factory AuthSession.fromJson(Map<String, dynamic> json) {
    return AuthSession(
      accessToken: json['accessToken'] as String,
      refreshToken: json['refreshToken'] as String,
      user: UserInfo.fromJson(json['user'] as Map<String, dynamic>),
    );
  }
}

class RedactedDispatch {
  const RedactedDispatch({
    required this.orderId,
    required this.branchName,
    required this.areaLabel,
    required this.estimatedDistanceM,
    required this.deliveryFeeMinor,
    required this.paymentMode,
  });

  final String orderId;
  final String branchName;
  final String areaLabel;
  final int? estimatedDistanceM;
  final int deliveryFeeMinor;
  final String paymentMode;

  factory RedactedDispatch.fromJson(Map<String, dynamic> json) {
    return RedactedDispatch(
      orderId: json['orderId'] as String,
      branchName: json['branchName'] as String,
      areaLabel: json['areaLabel'] as String,
      estimatedDistanceM: (json['estimatedDistanceM'] as num?)?.toInt(),
      deliveryFeeMinor: (json['deliveryFeeMinor'] as num).toInt(),
      paymentMode: json['paymentMode'] as String,
    );
  }
}

class ActiveDelivery {
  const ActiveDelivery({
    required this.orderId,
    required this.invoiceNumber,
    required this.status,
    required this.branchName,
    required this.areaLabel,
    required this.paymentMode,
    required this.orderTotalMinor,
    required this.deliveryFeeMinor,
    this.customerName,
    this.customerPhone,
    this.customerAddressFull,
    this.customerLat,
    this.customerLng,
  });

  final String orderId;
  final String invoiceNumber;
  final String status;
  final String branchName;
  final String areaLabel;
  final String paymentMode;
  final int orderTotalMinor;
  final int deliveryFeeMinor;
  final String? customerName;
  final String? customerPhone;
  final String? customerAddressFull;
  final String? customerLat;
  final String? customerLng;

  bool get isLocked => status == 'LOCKED';
  bool get isOutForDelivery => status == 'OUT_FOR_DELIVERY';
  bool get hasMapCoordinates =>
      isOutForDelivery &&
      customerLat != null &&
      customerLat!.trim().isNotEmpty &&
      customerLng != null &&
      customerLng!.trim().isNotEmpty;

  /// نسخة خالية تماماً من بيانات الزبون الشخصية عند الانتهاء أو تسجيل الخروج.
  ActiveDelivery redactedPii() => ActiveDelivery(
        orderId: orderId,
        invoiceNumber: invoiceNumber,
        status: status,
        branchName: branchName,
        areaLabel: areaLabel,
        paymentMode: paymentMode,
        orderTotalMinor: orderTotalMinor,
        deliveryFeeMinor: deliveryFeeMinor,
      );

  factory ActiveDelivery.fromJson(Map<String, dynamic> json) {
    return ActiveDelivery(
      orderId: json['orderId'] as String,
      invoiceNumber: json['invoiceNumber'] as String,
      status: json['status'] as String,
      branchName: json['branchName'] as String,
      areaLabel: json['areaLabel'] as String,
      paymentMode: json['paymentMode'] as String,
      orderTotalMinor: (json['orderTotalMinor'] as num).toInt(),
      deliveryFeeMinor: (json['deliveryFeeMinor'] as num).toInt(),
      customerName: json['customerName'] as String?,
      customerPhone: json['customerPhone'] as String?,
      customerAddressFull: json['customerAddressFull'] as String?,
      customerLat: json['customerLat'] as String?,
      customerLng: json['customerLng'] as String?,
    );
  }
}

class DeliveryCompletion {
  const DeliveryCompletion({
    required this.assignmentId,
    required this.orderId,
    required this.status,
    required this.custodyItemId,
    required this.loyaltyEmitted,
  });

  final String assignmentId;
  final String orderId;
  final String status;
  final String custodyItemId;
  final bool loyaltyEmitted;

  factory DeliveryCompletion.fromJson(Map<String, dynamic> json) {
    return DeliveryCompletion(
      assignmentId: json['assignmentId'] as String,
      orderId: json['orderId'] as String,
      status: json['status'] as String,
      custodyItemId: json['custodyItemId'] as String,
      loyaltyEmitted: json['loyaltyEmitted'] as bool? ?? false,
    );
  }
}

class CustodyItem {
  const CustodyItem({
    required this.id,
    required this.assignmentId,
    required this.orderId,
    required this.driverId,
    required this.paymentMode,
    required this.codExpectedMinor,
    required this.commissionEarnedMinor,
    required this.settlementMode,
    required this.expectedCashHandoverMinor,
    required this.driverPayoutDueMinor,
    required this.status,
  });

  final String id;
  final String assignmentId;
  final String orderId;
  final String driverId;
  final String paymentMode;
  final int codExpectedMinor;
  final int commissionEarnedMinor;
  final String settlementMode;
  final int expectedCashHandoverMinor;
  final int driverPayoutDueMinor;
  final String status;

  factory CustodyItem.fromJson(Map<String, dynamic> json) {
    return CustodyItem(
      id: json['id'] as String,
      assignmentId: json['assignmentId'] as String,
      orderId: json['orderId'] as String,
      driverId: json['driverId'] as String,
      paymentMode: json['paymentMode'] as String,
      codExpectedMinor: (json['codExpectedMinor'] as num).toInt(),
      commissionEarnedMinor: (json['commissionEarnedMinor'] as num).toInt(),
      settlementMode: json['settlementMode'] as String,
      expectedCashHandoverMinor:
          (json['expectedCashHandoverMinor'] as num).toInt(),
      driverPayoutDueMinor: (json['driverPayoutDueMinor'] as num).toInt(),
      status: json['status'] as String,
    );
  }
}

class DriverSettlement {
  const DriverSettlement({
    required this.id,
    required this.driverId,
    required this.settlementMode,
    required this.itemCount,
    required this.expectedCashHandoverMinor,
    required this.actualCashReceivedMinor,
    required this.totalCommissionMinor,
    required this.driverPayoutDueMinor,
    required this.varianceMinor,
    required this.treasuryReceiptNo,
  });

  final String id;
  final String driverId;
  final String settlementMode;
  final int itemCount;
  final int expectedCashHandoverMinor;
  final int actualCashReceivedMinor;
  final int totalCommissionMinor;
  final int driverPayoutDueMinor;
  final int varianceMinor;
  final String treasuryReceiptNo;

  factory DriverSettlement.fromJson(Map<String, dynamic> json) {
    return DriverSettlement(
      id: json['id'] as String,
      driverId: json['driverId'] as String,
      settlementMode: json['settlementMode'] as String,
      itemCount: (json['itemCount'] as num).toInt(),
      expectedCashHandoverMinor:
          (json['expectedCashHandoverMinor'] as num).toInt(),
      actualCashReceivedMinor: (json['actualCashReceivedMinor'] as num).toInt(),
      totalCommissionMinor: (json['totalCommissionMinor'] as num).toInt(),
      driverPayoutDueMinor: (json['driverPayoutDueMinor'] as num).toInt(),
      varianceMinor: (json['varianceMinor'] as num).toInt(),
      treasuryReceiptNo: json['treasuryReceiptNo'] as String,
    );
  }
}
