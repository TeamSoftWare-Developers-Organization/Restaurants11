use std::env;
use std::fmt;

use resto_core::delivery_qr::{
    parse_pickup_qr_token, sign_pickup_qr_token, validate_qr_secret, verify_pickup_qr_token,
    PickupQrClaims, PickupQrVerifyError,
};

#[derive(Clone)]
pub struct DeliveryQrConfig {
    pub active_secret: String,
    pub active_version: u32,
    pub previous_secret: Option<String>,
    pub previous_version: Option<u32>,
    pub ttl_seconds: i64,
    pub max_failed_attempts: i32,
}

impl fmt::Debug for DeliveryQrConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeliveryQrConfig")
            .field("active_secret", &"[REDACTED]")
            .field("active_version", &self.active_version)
            .field("previous_secret", &self.previous_secret.as_ref().map(|_| "[REDACTED]"))
            .field("previous_version", &self.previous_version)
            .field("ttl_seconds", &self.ttl_seconds)
            .field("max_failed_attempts", &self.max_failed_attempts)
            .finish()
    }
}

impl DeliveryQrConfig {
    /// سرّ مستقل تماماً عن `JWT_SECRET` و`LICENSE_SECRET_SALT` (Fail-Closed خارج `local_dev`).
    pub fn from_env(run_env: &str) -> Result<Option<Self>, String> {
        let active_secret = env::var("DELIVERY_QR_HMAC_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let Some(active_secret) = active_secret else {
            if run_env == "production" {
                return Err("متغير DELIVERY_QR_HMAC_SECRET مطلوب في وضع الإنتاج.".to_string());
            }
            return Ok(None);
        };

        if validate_qr_secret(&active_secret).is_err() {
            return Err("متغير DELIVERY_QR_HMAC_SECRET يجب أن يكون 32 بايت على الأقل.".to_string());
        }

        let active_version: u32 = env::var("DELIVERY_QR_HMAC_KEY_VERSION")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(1)
            .max(1);

        let previous_secret = env::var("DELIVERY_QR_HMAC_SECRET_PREVIOUS")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        let previous_version: Option<u32> = env::var("DELIVERY_QR_HMAC_KEY_VERSION_PREVIOUS")
            .ok()
            .and_then(|v| v.trim().parse().ok());

        let ttl_seconds: i64 = env::var("DELIVERY_QR_TTL_SECONDS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(43_200)
            .clamp(300, 172_800);

        let max_failed_attempts: i32 = env::var("DELIVERY_QR_MAX_FAILED_ATTEMPTS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(5)
            .clamp(1, 20);

        Ok(Some(Self {
            active_secret,
            active_version,
            previous_secret,
            previous_version,
            ttl_seconds,
            max_failed_attempts,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct DeliveryQrSigner {
    pub config: DeliveryQrConfig,
}

impl DeliveryQrSigner {
    pub fn new(config: DeliveryQrConfig) -> Self {
        Self { config }
    }

    pub fn sign(&self, claims: &PickupQrClaims) -> Result<String, &'static str> {
        sign_pickup_qr_token(&self.config.active_secret, self.config.active_version, claims)
            .map_err(|_| "failed to sign pickup QR token")
    }

    pub fn verify(
        &self,
        raw_token: &str,
        expected_claims: &PickupQrClaims,
        now_epoch_s: i64,
    ) -> Result<(), PickupQrVerifyError> {
        let parsed =
            parse_pickup_qr_token(raw_token).map_err(|_| PickupQrVerifyError::InvalidFormat)?;
        verify_pickup_qr_token(
            &parsed,
            &self.config.active_secret,
            self.config.active_version,
            self.config.previous_secret.as_deref(),
            self.config.previous_version,
            expected_claims,
            now_epoch_s,
        )
    }
}
