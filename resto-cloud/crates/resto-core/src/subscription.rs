use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::{CoreError, TenantId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SubscriptionStatus {
    Trial,
    Active,
    GracePeriod,
    Suspended,
}

impl SubscriptionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Trial => "TRIAL",
            Self::Active => "ACTIVE",
            Self::GracePeriod => "GRACE_PERIOD",
            Self::Suspended => "SUSPENDED",
        }
    }

    pub fn from_db(raw: &str) -> Result<Self, CoreError> {
        match raw.trim().to_uppercase().as_str() {
            "TRIAL" => Ok(Self::Trial),
            "ACTIVE" => Ok(Self::Active),
            "GRACE_PERIOD" => Ok(Self::GracePeriod),
            "SUSPENDED" => Ok(Self::Suspended),
            _ => Err(CoreError::Internal),
        }
    }
}

/// طرق الدفع المسموح بها حصرياً (دون أي بوابات دفع إلكترونية خارجية).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaymentMethod {
    Cash,
    BankTransfer,
}

impl PaymentMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cash => "CASH",
            Self::BankTransfer => "BANK_TRANSFER",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaymentReviewStatus {
    Pending,
    Approved,
    Rejected,
}

impl PaymentReviewStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SubscriptionSnapshot {
    pub status: SubscriptionStatus,
    pub trial_ends_at: Option<DateTime<Utc>>,
    pub current_period_end: Option<DateTime<Utc>>,
    pub grace_period_ends_at: Option<DateTime<Utc>>,
    pub grace_days: i64,
}

/// تطبيع مرجع الحوالة البنكية: إزالة الفراغات الطرفية ودمج المتعددة وتحويل إلى UPPERCASE.
pub fn normalize_transfer_reference(raw: &str) -> Result<String, CoreError> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    if collapsed.len() < 4 || collapsed.len() > 80 {
        return Err(CoreError::InvalidLicenseToken);
    }
    if !collapsed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | ' '))
    {
        return Err(CoreError::InvalidLicenseToken);
    }
    Ok(collapsed)
}

/// التحقق الصارم من مفتاح إيصال الحوالة في Cloudflare R2:
/// - يرفض الروابط الخارجية (`http://` / `https://`) و`..` والمسارات المبدوءة بـ `/`
/// - يُلزم البادئة `receipts/{tenant_id}/`
pub fn validate_receipt_r2_key(raw: &str, tenant_id: TenantId) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains("..")
        || trimmed.to_lowercase().starts_with("http://")
        || trimmed.to_lowercase().starts_with("https://")
    {
        return Err(CoreError::Forbidden);
    }
    let expected_prefix = format!("receipts/{}/", tenant_id);
    if !trimmed.starts_with(&expected_prefix) || trimmed.len() <= expected_prefix.len() {
        return Err(CoreError::Forbidden);
    }
    Ok(trimmed.to_string())
}

/// حساب الحالة الفعلية للاشتراك آنياً حتى قبل تشغيل مهمة المسح الدوري.
pub fn evaluate_subscription_state(
    snapshot: &SubscriptionSnapshot,
    now_utc: DateTime<Utc>,
) -> SubscriptionStatus {
    let grace = Duration::days(snapshot.grace_days.clamp(0, 30));
    match snapshot.status {
        SubscriptionStatus::Suspended => SubscriptionStatus::Suspended,
        SubscriptionStatus::Trial => match snapshot.trial_ends_at {
            None => SubscriptionStatus::Trial,
            Some(trial_end) if now_utc <= trial_end => SubscriptionStatus::Trial,
            Some(trial_end) if now_utc <= trial_end + grace => SubscriptionStatus::GracePeriod,
            Some(_) => SubscriptionStatus::Suspended,
        },
        SubscriptionStatus::Active => match snapshot.current_period_end {
            None => SubscriptionStatus::Active,
            Some(period_end) if now_utc <= period_end => SubscriptionStatus::Active,
            Some(period_end) => {
                let grace_end = snapshot.grace_period_ends_at.unwrap_or(period_end + grace);
                if now_utc <= grace_end {
                    SubscriptionStatus::GracePeriod
                } else {
                    SubscriptionStatus::Suspended
                }
            }
        },
        SubscriptionStatus::GracePeriod => {
            let grace_end = snapshot
                .grace_period_ends_at
                .or_else(|| snapshot.current_period_end.map(|e| e + grace))
                .or_else(|| snapshot.trial_ends_at.map(|e| e + grace));
            match grace_end {
                Some(end) if now_utc <= end => SubscriptionStatus::GracePeriod,
                Some(_) => SubscriptionStatus::Suspended,
                None => SubscriptionStatus::GracePeriod,
            }
        }
    }
}

/// حساب نافذة التجديد: إذا كان الاشتراك سارياً (`current_period_end > now_utc`)
/// يُضاف التمديد فوق تاريخ الانتهاء الحالي كي لا تضيع أيام العميل المتبقية.
pub fn compute_renewal_window(
    current_period_end: Option<DateTime<Utc>>,
    now_utc: DateTime<Utc>,
    period_days: i64,
    grace_days: i64,
) -> (DateTime<Utc>, DateTime<Utc>, DateTime<Utc>) {
    let start = match current_period_end {
        Some(end) if end > now_utc => end,
        _ => now_utc,
    };
    let end = start + Duration::days(period_days.max(1));
    let grace_end = end + Duration::days(grace_days.clamp(0, 30));
    (start, end, grace_end)
}

/// حارس الكتابة: يُسمح بالكتابة في حالات Trial / Active / GracePeriod، وتُحجب في Suspended.
pub fn can_perform_write(effective_status: SubscriptionStatus) -> bool {
    !matches!(effective_status, SubscriptionStatus::Suspended)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_transitions_and_write_guard() {
        let now = Utc::now();
        let trial_active = SubscriptionSnapshot {
            status: SubscriptionStatus::Trial,
            trial_ends_at: Some(now + Duration::days(2)),
            current_period_end: None,
            grace_period_ends_at: None,
            grace_days: 7,
        };
        assert_eq!(evaluate_subscription_state(&trial_active, now), SubscriptionStatus::Trial);
        assert!(can_perform_write(SubscriptionStatus::Trial));

        let trial_grace = SubscriptionSnapshot {
            trial_ends_at: Some(now - Duration::days(1)),
            ..trial_active.clone()
        };
        assert_eq!(evaluate_subscription_state(&trial_grace, now), SubscriptionStatus::GracePeriod);
        assert!(can_perform_write(SubscriptionStatus::GracePeriod));

        let trial_suspended = SubscriptionSnapshot {
            trial_ends_at: Some(now - Duration::days(10)),
            ..trial_active
        };
        assert_eq!(evaluate_subscription_state(&trial_suspended, now), SubscriptionStatus::Suspended);
        assert!(!can_perform_write(SubscriptionStatus::Suspended));
    }

    #[test]
    fn early_renewal_preserves_remaining_days() {
        let now = Utc::now();
        let remaining_end = now + Duration::days(10);
        let (start, end, grace) = compute_renewal_window(Some(remaining_end), now, 30, 7);
        assert_eq!(start, remaining_end);
        assert_eq!(end, remaining_end + Duration::days(30));
        assert_eq!(grace, end + Duration::days(7));

        let (start_late, end_late, _) = compute_renewal_window(Some(now - Duration::days(5)), now, 30, 7);
        assert_eq!(start_late, now);
        assert_eq!(end_late, now + Duration::days(30));
    }

    #[test]
    fn transfer_ref_and_r2_key_validation() {
        assert_eq!(normalize_transfer_reference("  trx   1234-ab  ").unwrap(), "TRX 1234-AB");
        assert!(normalize_transfer_reference("ab").is_err());
        assert!(normalize_transfer_reference("bad$char!").is_err());

        let tid = TenantId::new_v4();
        let ok_key = format!("receipts/{tid}/2027/slip.png");
        assert_eq!(validate_receipt_r2_key(&ok_key, tid).unwrap(), ok_key);
        assert!(validate_receipt_r2_key("https://evil.com/slip.png", tid).is_err());
        assert!(validate_receipt_r2_key(&format!("receipts/{tid}/../other.png"), tid).is_err());
        assert!(validate_receipt_r2_key("receipts/other-tenant/slip.png", tid).is_err());
    }
}
