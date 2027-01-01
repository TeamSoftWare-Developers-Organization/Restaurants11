pub mod delivery;
pub mod delivery_qr;
pub mod ledger;
pub mod license;
pub mod loyalty;
pub mod subscription;
pub mod sync_hash;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;
use uuid::Uuid;

/// معرّف المستأجر/المطعم الموحّد عبر خادم السحابة والترخيص وعزل RLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TenantId(Uuid);

impl TenantId {
    pub fn new(id: Uuid) -> Self {
        Self(id)
    }

    pub fn new_v4() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl fmt::Display for TenantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for TenantId {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        Uuid::parse_str(trimmed)
            .map(Self)
            .map_err(|_| CoreError::InvalidTenantId)
    }
}

impl From<Uuid> for TenantId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("معرّف المستأجر (tenant_id) غير صالح.")]
    InvalidTenantId,
    #[error("غير مصرح: يرجى تسجيل الدخول.")]
    Unauthorized,
    #[error("الوصول مرفوض: لا تملك الصلاحية الكافية.")]
    Forbidden,
    #[error("العنصر المطلوب غير موجود.")]
    NotFound,
    #[error("قاعدة البيانات غير متاحة حالياً.")]
    DatabaseUnavailable,
    #[error("رمز الترخيص غير صالح أو تم التلاعب بتوقيعه.")]
    InvalidLicenseToken,
    #[error("المفتاح العام غير صالح.")]
    InvalidPublicKey,
    #[error("حدث خطأ داخلي في الخادم.")]
    Internal,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenant_id_roundtrip_and_validation() {
        let raw = "550e8400-e29b-41d4-a716-446655440000";
        let tid = TenantId::from_str(raw).expect("valid uuid");
        assert_eq!(tid.to_string(), raw);
        assert!(TenantId::from_str("not-a-uuid").is_err());
    }
}
