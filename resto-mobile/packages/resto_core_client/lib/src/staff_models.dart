class TenantSettingsInfo {
  const TenantSettingsInfo({
    required this.tenantId,
    required this.currency,
    required this.timezone,
  });

  final String tenantId;
  final String currency;
  final String timezone;

  factory TenantSettingsInfo.fromJson(Map<String, dynamic> json) {
    return TenantSettingsInfo(
      tenantId: json['tenantId'] as String,
      currency: json['currency'] as String,
      timezone: json['timezone'] as String,
    );
  }
}

class SubscriptionPlanInfo {
  const SubscriptionPlanInfo({
    required this.id,
    required this.code,
    required this.nameAr,
    required this.priceLyd,
    required this.billingCycleDays,
    required this.maxBranches,
    required this.maxDevices,
  });

  final String id;
  final String code;
  final String nameAr;
  final String priceLyd;
  final int billingCycleDays;
  final int maxBranches;
  final int maxDevices;

  factory SubscriptionPlanInfo.fromJson(Map<String, dynamic> json) {
    return SubscriptionPlanInfo(
      id: json['id'] as String,
      code: json['code'] as String,
      nameAr: json['nameAr'] as String,
      priceLyd: json['priceLyd'] as String,
      billingCycleDays: (json['billingCycleDays'] as num).toInt(),
      maxBranches: (json['maxBranches'] as num).toInt(),
      maxDevices: (json['maxDevices'] as num).toInt(),
    );
  }
}

class SubscriptionStatusInfo {
  const SubscriptionStatusInfo({
    required this.tenantId,
    required this.status,
    required this.isWriteAllowed,
    this.planCode,
    this.trialEndsAt,
    this.currentPeriodEnd,
    this.gracePeriodEndsAt,
    this.suspendedAt,
  });

  final String tenantId;
  final String status;
  final bool isWriteAllowed;
  final String? planCode;
  final String? trialEndsAt;
  final String? currentPeriodEnd;
  final String? gracePeriodEndsAt;
  final String? suspendedAt;

  bool get isSuspended => status.toUpperCase() == 'SUSPENDED';

  factory SubscriptionStatusInfo.fromJson(Map<String, dynamic> json) {
    return SubscriptionStatusInfo(
      tenantId: json['tenantId'] as String,
      status: json['status'] as String,
      isWriteAllowed: json['isWriteAllowed'] as bool? ?? false,
      planCode: json['planCode'] as String?,
      trialEndsAt: json['trialEndsAt'] as String?,
      currentPeriodEnd: json['currentPeriodEnd'] as String?,
      gracePeriodEndsAt: json['gracePeriodEndsAt'] as String?,
      suspendedAt: json['suspendedAt'] as String?,
    );
  }
}

class SubscriptionPaymentInfo {
  const SubscriptionPaymentInfo({
    required this.id,
    required this.tenantId,
    required this.planCode,
    required this.paymentMethod,
    required this.amountLyd,
    required this.status,
    required this.createdAt,
    this.bankName,
    this.transferReference,
  });

  final String id;
  final String tenantId;
  final String planCode;
  final String paymentMethod;
  final String amountLyd;
  final String status;
  final String createdAt;
  final String? bankName;
  final String? transferReference;

  factory SubscriptionPaymentInfo.fromJson(Map<String, dynamic> json) {
    return SubscriptionPaymentInfo(
      id: json['id'] as String,
      tenantId: json['tenantId'] as String,
      planCode: json['planCode'] as String,
      paymentMethod: json['paymentMethod'] as String,
      amountLyd: json['amountLyd'] as String,
      status: json['status'] as String,
      createdAt: json['createdAt'] as String,
      bankName: json['bankName'] as String?,
      transferReference: json['transferReference'] as String?,
    );
  }
}

class DriverProfileInfo {
  const DriverProfileInfo({
    required this.id,
    required this.userId,
    required this.fullName,
    required this.phoneNormalized,
    required this.vehicleType,
    required this.commissionType,
    required this.commissionValue,
    required this.isAvailable,
    required this.isActive,
  });

  final String id;
  final String userId;
  final String fullName;
  final String phoneNormalized;
  final String vehicleType;
  final String commissionType;
  final int commissionValue;
  final bool isAvailable;
  final bool isActive;

  factory DriverProfileInfo.fromJson(Map<String, dynamic> json) {
    return DriverProfileInfo(
      id: json['id'] as String,
      userId: json['userId'] as String,
      fullName: json['fullName'] as String,
      phoneNormalized: json['phoneNormalized'] as String,
      vehicleType: json['vehicleType'] as String,
      commissionType: json['commissionType'] as String,
      commissionValue: (json['commissionValue'] as num).toInt(),
      isAvailable: json['isAvailable'] as bool? ?? false,
      isActive: json['isActive'] as bool? ?? false,
    );
  }
}

class PickupQrIssueInfo {
  const PickupQrIssueInfo({
    required this.assignmentId,
    required this.orderId,
    required this.invoiceNumber,
    required this.qrToken,
    required this.expiresAt,
  });

  final String assignmentId;
  final String orderId;
  final String invoiceNumber;
  final String qrToken;
  final String expiresAt;

  factory PickupQrIssueInfo.fromJson(Map<String, dynamic> json) {
    return PickupQrIssueInfo(
      assignmentId: json['assignmentId'] as String,
      orderId: json['orderId'] as String,
      invoiceNumber: json['invoiceNumber'] as String,
      qrToken: json['qrToken'] as String,
      expiresAt: json['expiresAt'] as String,
    );
  }
}

class LoyaltyProgramInfo {
  const LoyaltyProgramInfo({
    required this.tenantId,
    required this.isActive,
    required this.pointsPerCurrencyUnit,
    required this.pointRedemptionValueMinor,
    required this.earnOnDeliveryFee,
    required this.minRedeemPoints,
    required this.maxRedeemPercent,
    required this.maxPointsPerOrder,
    required this.maxManualAdjustmentAbs,
    required this.silverThreshold,
    required this.goldThreshold,
    required this.platinumThreshold,
  });

  final String tenantId;
  final bool isActive;
  final int pointsPerCurrencyUnit;
  final int pointRedemptionValueMinor;
  final bool earnOnDeliveryFee;
  final int minRedeemPoints;
  final int maxRedeemPercent;
  final int maxPointsPerOrder;
  final int maxManualAdjustmentAbs;
  final int silverThreshold;
  final int goldThreshold;
  final int platinumThreshold;

  factory LoyaltyProgramInfo.fromJson(Map<String, dynamic> json) {
    return LoyaltyProgramInfo(
      tenantId: json['tenantId'] as String,
      isActive: json['isActive'] as bool? ?? false,
      pointsPerCurrencyUnit: (json['pointsPerCurrencyUnit'] as num).toInt(),
      pointRedemptionValueMinor:
          (json['pointRedemptionValueMinor'] as num).toInt(),
      earnOnDeliveryFee: json['earnOnDeliveryFee'] as bool? ?? false,
      minRedeemPoints: (json['minRedeemPoints'] as num).toInt(),
      maxRedeemPercent: (json['maxRedeemPercent'] as num).toInt(),
      maxPointsPerOrder: (json['maxPointsPerOrder'] as num).toInt(),
      maxManualAdjustmentAbs: (json['maxManualAdjustmentAbs'] as num).toInt(),
      silverThreshold: (json['silverThreshold'] as num).toInt(),
      goldThreshold: (json['goldThreshold'] as num).toInt(),
      platinumThreshold: (json['platinumThreshold'] as num).toInt(),
    );
  }
}

class ChainVerificationInfo {
  const ChainVerificationInfo({
    required this.valid,
    required this.checkedCount,
    this.brokenAtSeq,
    this.reason,
  });

  final bool valid;
  final int checkedCount;
  final int? brokenAtSeq;
  final String? reason;

  factory ChainVerificationInfo.fromJson(Map<String, dynamic> json) {
    return ChainVerificationInfo(
      valid: json['valid'] as bool? ?? false,
      checkedCount: (json['checkedCount'] as num).toInt(),
      brokenAtSeq: (json['brokenAtSeq'] as num?)?.toInt(),
      reason: json['reason'] as String?,
    );
  }
}

class DailyMerkleRootInfo {
  const DailyMerkleRootInfo({
    required this.id,
    required this.tenantId,
    required this.anchorDate,
    required this.firstSeqNo,
    required this.lastSeqNo,
    required this.entryCount,
    required this.merkleRoot,
    required this.signingKeyVersion,
    required this.signatureB64,
    required this.otsStatus,
  });

  final String id;
  final String tenantId;
  final String anchorDate;
  final int firstSeqNo;
  final int lastSeqNo;
  final int entryCount;
  final String merkleRoot;
  final int signingKeyVersion;
  final String signatureB64;
  final String otsStatus;

  factory DailyMerkleRootInfo.fromJson(Map<String, dynamic> json) {
    return DailyMerkleRootInfo(
      id: json['id'] as String,
      tenantId: json['tenantId'] as String,
      anchorDate: json['anchorDate'] as String,
      firstSeqNo: (json['firstSeqNo'] as num).toInt(),
      lastSeqNo: (json['lastSeqNo'] as num).toInt(),
      entryCount: (json['entryCount'] as num).toInt(),
      merkleRoot: json['merkleRoot'] as String,
      signingKeyVersion: (json['signingKeyVersion'] as num).toInt(),
      signatureB64: json['signatureB64'] as String,
      otsStatus: json['otsStatus'] as String,
    );
  }
}
