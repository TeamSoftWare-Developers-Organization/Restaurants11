use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeliveryStatus {
    Ready,
    Locked,
    OutForDelivery,
    Delivered,
    Cancelled,
}

impl DeliveryStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::Locked => "LOCKED",
            Self::OutForDelivery => "OUT_FOR_DELIVERY",
            Self::Delivered => "DELIVERED",
            Self::Cancelled => "CANCELLED",
        }
    }

    pub fn from_db(raw: &str) -> Result<Self, CoreError> {
        match raw.trim().to_uppercase().as_str() {
            "READY" => Ok(Self::Ready),
            "LOCKED" => Ok(Self::Locked),
            "OUT_FOR_DELIVERY" => Ok(Self::OutForDelivery),
            "DELIVERED" => Ok(Self::Delivered),
            "CANCELLED" => Ok(Self::Cancelled),
            _ => Err(CoreError::Internal),
        }
    }

    /// انتقالات الحالة المسموحة في المهمة #19 (بينما Locked -> OutForDelivery -> Delivered مخصصة لـ QR HMAC في #20).
    pub fn can_transition_task19(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Ready, Self::Locked)
                | (Self::Locked, Self::Ready)
                | (Self::Ready, Self::Cancelled)
                | (Self::Locked, Self::Cancelled)
        )
    }

    /// انتقالات الحالة المسموحة في المهمة #20 (تحقّق QR HMAC -> تسليم مكتمل، دون قفز مباشر).
    pub fn can_transition_task20(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Locked, Self::OutForDelivery) | (Self::OutForDelivery, Self::Delivered)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderPaymentMode {
    Cod,
    Prepaid,
}

impl OrderPaymentMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cod => "COD",
            Self::Prepaid => "PREPAID",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommissionType {
    FixedPerOrder,
    PercentOfDeliveryFee,
    PercentOfOrderSubtotal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CustodySettlementMode {
    GrossCod,
    NetAfterCommission,
}

impl CustodySettlementMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GrossCod => "GROSS_COD",
            Self::NetAfterCommission => "NET_AFTER_COMMISSION",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CustodyItemStatus {
    Open,
    Settled,
    Disputed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DriverVehicleType {
    Bike,
    Motorcycle,
    Car,
    Van,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustodyAmounts {
    pub cod_expected_minor: i64,
    pub expected_cash_handover_minor: i64,
    pub driver_payout_due_minor: i64,
}

/// حساب عمولة المندوب بأعداد صحيحة دقيقة (`i128` داخلياً + تقريب للأسفل `floor`).
/// في حالات النسبة المئوية: `commission_value` يُقاس بنقاط الأساس (`bps` من `0..=10000`، حيث `10000 = 100%`).
pub fn compute_driver_commission_minor(
    order_subtotal_minor: i64,
    delivery_fee_minor: i64,
    commission_type: CommissionType,
    commission_value: i64,
) -> Result<i64, CoreError> {
    if order_subtotal_minor < 0 || delivery_fee_minor < 0 || commission_value < 0 {
        return Err(CoreError::InvalidLicenseToken);
    }
    let raw: i128 = match commission_type {
        CommissionType::FixedPerOrder => commission_value as i128,
        CommissionType::PercentOfDeliveryFee => {
            if commission_value > 10_000 {
                return Err(CoreError::InvalidLicenseToken);
            }
            (delivery_fee_minor as i128)
                .checked_mul(commission_value as i128)
                .ok_or(CoreError::InvalidLicenseToken)?
                / 10_000i128
        }
        CommissionType::PercentOfOrderSubtotal => {
            if commission_value > 10_000 {
                return Err(CoreError::InvalidLicenseToken);
            }
            (order_subtotal_minor as i128)
                .checked_mul(commission_value as i128)
                .ok_or(CoreError::InvalidLicenseToken)?
                / 10_000i128
        }
    };
    i64::try_from(raw).map_err(|_| CoreError::InvalidLicenseToken)
}

/// حساب مبالغ العهدة بدقة تامة دون أرقام سالبة غامضة.
pub fn compute_custody_amounts(
    payment_mode: OrderPaymentMode,
    order_total_minor: i64,
    commission_earned_minor: i64,
    settlement_mode: CustodySettlementMode,
) -> Result<CustodyAmounts, CoreError> {
    if order_total_minor < 0 || commission_earned_minor < 0 {
        return Err(CoreError::InvalidLicenseToken);
    }
    let cod_expected = match payment_mode {
        OrderPaymentMode::Cod => order_total_minor,
        OrderPaymentMode::Prepaid => 0,
    };
    let (handover, payout_due) = match settlement_mode {
        CustodySettlementMode::GrossCod => (cod_expected, commission_earned_minor),
        CustodySettlementMode::NetAfterCommission => {
            if cod_expected >= commission_earned_minor {
                (cod_expected - commission_earned_minor, 0)
            } else {
                (0, commission_earned_minor - cod_expected)
            }
        }
    };
    Ok(CustodyAmounts {
        cod_expected_minor: cod_expected,
        expected_cash_handover_minor: handover,
        driver_payout_due_minor: payout_due,
    })
}

/// فرق التسوية: موجب = زيادة، سالب = عجز، صفر = مطابق.
pub fn compute_settlement_variance(expected_handover_minor: i64, actual_cash_received_minor: i64) -> i64 {
    actual_cash_received_minor.saturating_sub(expected_handover_minor)
}

/// بطاقة العرض في حالة `READY`: خالية تماماً من اسم/هاتف/عنوان/إحداثيات الزبون.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactedDispatchCard {
    pub order_id: Uuid,
    pub branch_name: String,
    pub area_label: String,
    pub estimated_distance_m: Option<i32>,
    pub delivery_fee_minor: i64,
    pub payment_mode: OrderPaymentMode,
}

/// عرض الطلب بعد القبول (`LOCKED`): يُكشف اسم/هاتف الزبون للسائق الفائز فقط،
/// مع إبقاء `lat/lng` والعنوان الكامل محجوبَين حتى مسح QR الاستلام (#20).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedAssignmentView {
    pub order_id: Uuid,
    pub invoice_number: String,
    pub branch_name: String,
    pub area_label: String,
    pub payment_mode: OrderPaymentMode,
    pub order_total_minor: i64,
    pub delivery_fee_minor: i64,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
}

/// عرض الطلب بعد مسح QR الاستلام (`OUT_FOR_DELIVERY`): يكشف موقع الزبون والعنوان الكامل.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutForDeliveryView {
    pub order_id: Uuid,
    pub invoice_number: String,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address_full: Option<String>,
    pub customer_lat: Option<String>,
    pub customer_lng: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commission_and_custody_modes_are_exact() {
        assert_eq!(compute_driver_commission_minor(10000, 500, CommissionType::FixedPerOrder, 300).unwrap(), 300);
        assert_eq!(compute_driver_commission_minor(10000, 500, CommissionType::PercentOfDeliveryFee, 8000).unwrap(), 400);
        assert_eq!(compute_driver_commission_minor(10000, 500, CommissionType::PercentOfOrderSubtotal, 500).unwrap(), 500);
        assert!(compute_driver_commission_minor(10000, 500, CommissionType::PercentOfDeliveryFee, 12000).is_err());

        let gross = compute_custody_amounts(OrderPaymentMode::Cod, 5000, 400, CustodySettlementMode::GrossCod).unwrap();
        assert_eq!(gross.expected_cash_handover_minor, 5000);
        assert_eq!(gross.driver_payout_due_minor, 400);

        let net = compute_custody_amounts(OrderPaymentMode::Cod, 5000, 400, CustodySettlementMode::NetAfterCommission).unwrap();
        assert_eq!(net.expected_cash_handover_minor, 4600);
        assert_eq!(net.driver_payout_due_minor, 0);

        let prepaid = compute_custody_amounts(OrderPaymentMode::Prepaid, 5000, 400, CustodySettlementMode::NetAfterCommission).unwrap();
        assert_eq!(prepaid.expected_cash_handover_minor, 0);
        assert_eq!(prepaid.driver_payout_due_minor, 400);

        assert_eq!(compute_settlement_variance(4600, 4500), -100);
        assert_eq!(compute_settlement_variance(4600, 4700), 100);
        assert_eq!(compute_settlement_variance(4600, 4600), 0);
    }

    #[test]
    fn state_machine_and_privacy_views() {
        assert!(DeliveryStatus::Ready.can_transition_task19(DeliveryStatus::Locked));
        assert!(DeliveryStatus::Locked.can_transition_task19(DeliveryStatus::Ready));
        assert!(!DeliveryStatus::Ready.can_transition_task19(DeliveryStatus::Delivered));
        assert!(!DeliveryStatus::Locked.can_transition_task19(DeliveryStatus::OutForDelivery));

        let card = RedactedDispatchCard {
            order_id: Uuid::new_v4(),
            branch_name: "Main".to_string(),
            area_label: "Downtown".to_string(),
            estimated_distance_m: Some(2500),
            delivery_fee_minor: 500,
            payment_mode: OrderPaymentMode::Cod,
        };
        let dbg = format!("{card:?}").to_lowercase();
        assert!(!dbg.contains("phone") && !dbg.contains("lat") && !dbg.contains("lng") && !dbg.contains("address"));
    }
}
