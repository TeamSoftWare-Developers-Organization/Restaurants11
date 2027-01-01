use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CoreError;

/// مستوى ولاء العميل — يُحسب دائماً من `lifetime_points_earned` (لا من الرصيد القابل للصرف)
/// حتى لا يهبط مستوى العميل عند استبدال نقاطه.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoyaltyTier {
    Bronze,
    Silver,
    Gold,
    Platinum,
}

impl LoyaltyTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bronze => "BRONZE",
            Self::Silver => "SILVER",
            Self::Gold => "GOLD",
            Self::Platinum => "PLATINUM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoyaltyTxType {
    Earn,
    Redeem,
    Reversal,
    Adjustment,
    Expire,
}

impl LoyaltyTxType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Earn => "EARN",
            Self::Redeem => "REDEEM",
            Self::Reversal => "REVERSAL",
            Self::Adjustment => "ADJUSTMENT",
            Self::Expire => "EXPIRE",
        }
    }
}

/// بنية حدث RabbitMQ الموحدة `order.delivered.loyalty` للتكامل مع المهمة #16.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderDeliveredLoyaltyEvent {
    pub event_id: Uuid,
    pub idempotency_key: Uuid,
    pub tenant_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub customer_phone: Option<String>,
    pub order_id: Uuid,
    pub order_subtotal_minor: i64,
    pub delivery_fee_minor: i64,
    pub currency_minor_factor: i64,
    pub occurred_at_epoch_ms: i64,
}

/// تطبيع رقم هاتف العميل: إزالة الفراغات والشرطات والأقواس، وقبول `+` اختيارية في البداية،
/// والتحقق من الطول بين 7 و15 رقماً.
pub fn normalize_customer_phone(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidLicenseToken);
    }
    let has_plus = trimmed.starts_with('+');
    let mut digits = String::with_capacity(trimmed.len());
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx == 0 && ch == '+' {
            continue;
        }
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if matches!(ch, ' ' | '-' | '(' | ')') {
            continue;
        } else {
            return Err(CoreError::InvalidLicenseToken);
        }
    }
    if !(7..=15).contains(&digits.len()) {
        return Err(CoreError::InvalidLicenseToken);
    }
    if has_plus {
        Ok(format!("+{digits}"))
    } else {
        Ok(digits)
    }
}

/// تحليل مبلغ عشري نصي إلى وحدات صغرى صحيحة (`i64`) بدون أي `f64` أو `f32`.
pub fn parse_decimal_to_minor(raw: &str, scale: u32) -> Result<i64, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err(CoreError::InvalidLicenseToken);
    }
    let mut parts = trimmed.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return Err(CoreError::InvalidLicenseToken);
    }
    if int_part.is_empty() || !int_part.chars().all(|c| c.is_ascii_digit()) {
        return Err(CoreError::InvalidLicenseToken);
    }
    let mut frac_digits = String::new();
    if let Some(fp) = frac_part {
        if !fp.chars().all(|c| c.is_ascii_digit()) || fp.len() > scale as usize {
            return Err(CoreError::InvalidLicenseToken);
        }
        frac_digits.push_str(fp);
    }
    while frac_digits.len() < scale as usize {
        frac_digits.push('0');
    }
    let factor = 10i128.pow(scale);
    let whole: i128 = int_part.parse().map_err(|_| CoreError::InvalidLicenseToken)?;
    let frac: i128 = if frac_digits.is_empty() {
        0
    } else {
        frac_digits.parse().map_err(|_| CoreError::InvalidLicenseToken)?
    };
    let total = whole
        .checked_mul(factor)
        .and_then(|v| v.checked_add(frac))
        .ok_or(CoreError::InvalidLicenseToken)?;
    i64::try_from(total).map_err(|_| CoreError::InvalidLicenseToken)
}

/// استبعاد رسوم التوصيل افتراضياً عند حساب المبلغ المؤهل لاكتساب النقاط.
pub fn compute_eligible_amount_minor(
    event: &OrderDeliveredLoyaltyEvent,
    earn_on_delivery_fee: bool,
) -> Result<i64, CoreError> {
    if event.order_subtotal_minor < 0 || event.delivery_fee_minor < 0 {
        return Err(CoreError::InvalidLicenseToken);
    }
    if earn_on_delivery_fee {
        event
            .order_subtotal_minor
            .checked_add(event.delivery_fee_minor)
            .ok_or(CoreError::InvalidLicenseToken)
    } else {
        Ok(event.order_subtotal_minor)
    }
}

/// حساب النقاط المكتسبة بأعداد صحيحة دقيقة (`i128` داخلياً لمنع overflow)،
/// تقريب للأسفل (`floor`) وتطبيق سقف `max_points_per_order`.
pub fn compute_points_earned(
    eligible_amount_minor: i64,
    points_per_currency_unit: i64,
    currency_minor_factor: i64,
    max_points_per_order: i64,
) -> Result<i64, CoreError> {
    if eligible_amount_minor < 0
        || points_per_currency_unit < 0
        || currency_minor_factor <= 0
        || max_points_per_order < 0
    {
        return Err(CoreError::InvalidLicenseToken);
    }
    let raw = (eligible_amount_minor as i128)
        .checked_mul(points_per_currency_unit as i128)
        .ok_or(CoreError::InvalidLicenseToken)?
        / (currency_minor_factor as i128);
    let capped = raw.min(max_points_per_order as i128);
    i64::try_from(capped).map_err(|_| CoreError::InvalidLicenseToken)
}

pub fn compute_tier(
    lifetime_points_earned: i64,
    silver_min: i64,
    gold_min: i64,
    platinum_min: i64,
) -> LoyaltyTier {
    if lifetime_points_earned >= platinum_min {
        LoyaltyTier::Platinum
    } else if lifetime_points_earned >= gold_min {
        LoyaltyTier::Gold
    } else if lifetime_points_earned >= silver_min {
        LoyaltyTier::Silver
    } else {
        LoyaltyTier::Bronze
    }
}

/// التحقق من صحة طلب الاستبدال وإرجاع قيمة الخصم النقدي بالوحدات الصغرى (`i64`).
pub fn validate_redemption(
    points_to_redeem: i64,
    current_balance: i64,
    order_amount_minor: i64,
    point_value_minor: i64,
    min_redeem_points: i64,
    max_redeem_percent: i64,
) -> Result<i64, CoreError> {
    if points_to_redeem <= 0
        || points_to_redeem < min_redeem_points
        || points_to_redeem > current_balance
        || order_amount_minor <= 0
        || point_value_minor < 0
        || !(0..=100).contains(&max_redeem_percent)
    {
        return Err(CoreError::Forbidden);
    }

    let discount_minor = (points_to_redeem as i128)
        .checked_mul(point_value_minor as i128)
        .ok_or(CoreError::Forbidden)?;
    let max_discount_minor = (order_amount_minor as i128)
        .checked_mul(max_redeem_percent as i128)
        .ok_or(CoreError::Forbidden)?
        / 100i128;

    if discount_minor > max_discount_minor {
        return Err(CoreError::Forbidden);
    }
    i64::try_from(discount_minor).map_err(|_| CoreError::Forbidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_normalization_and_decimal_parsing() {
        assert_eq!(normalize_customer_phone("+218 91-123 (4567)").unwrap(), "+218911234567");
        assert!(normalize_customer_phone("1234").is_err());
        assert!(normalize_customer_phone("091-abc-4567").is_err());

        assert_eq!(parse_decimal_to_minor("25.50", 2).unwrap(), 2550);
        assert_eq!(parse_decimal_to_minor("10", 2).unwrap(), 1000);
        assert!(parse_decimal_to_minor("-5.00", 2).is_err());
        assert!(parse_decimal_to_minor("1.234", 2).is_err());
    }

    #[test]
    fn points_earning_floors_caps_and_excludes_delivery_fee() {
        let ev = OrderDeliveredLoyaltyEvent {
            event_id: Uuid::new_v4(),
            idempotency_key: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            customer_id: Some(Uuid::new_v4()),
            customer_phone: None,
            order_id: Uuid::new_v4(),
            order_subtotal_minor: 2599,
            delivery_fee_minor: 500,
            currency_minor_factor: 100,
            occurred_at_epoch_ms: 1735747200000,
        };
        assert_eq!(compute_eligible_amount_minor(&ev, false).unwrap(), 2599);
        assert_eq!(compute_eligible_amount_minor(&ev, true).unwrap(), 3099);
        assert_eq!(compute_points_earned(2599, 1, 100, 10000).unwrap(), 25); // floor
        assert_eq!(compute_points_earned(99999900, 1, 100, 500).unwrap(), 500); // capped
        assert!(compute_points_earned(-10, 1, 100, 500).is_err());
    }

    #[test]
    fn tier_uses_lifetime_and_redemption_checks_all_guards() {
        assert_eq!(compute_tier(0, 500, 2000, 5000), LoyaltyTier::Bronze);
        assert_eq!(compute_tier(500, 500, 2000, 5000), LoyaltyTier::Silver);
        assert_eq!(compute_tier(2000, 500, 2000, 5000), LoyaltyTier::Gold);
        assert_eq!(compute_tier(5000, 500, 2000, 5000), LoyaltyTier::Platinum);

        // استبدال صالح: 100 نقطة * 10 قرش = 1000 قرش (<= 50% من 4000)
        assert_eq!(validate_redemption(100, 500, 4000, 10, 100, 50).unwrap(), 1000);
        // أقل من الحد الأدنى
        assert!(validate_redemption(50, 500, 4000, 10, 100, 50).is_err());
        // رصيد غير كافٍ
        assert!(validate_redemption(600, 500, 40000, 10, 100, 50).is_err());
        // يتجاوز سقف 50% من قيمة الطلب
        assert!(validate_redemption(300, 500, 4000, 10, 100, 50).is_err());
    }
}
