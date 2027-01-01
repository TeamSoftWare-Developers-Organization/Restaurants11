use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::CoreError;

type HmacSha256 = Hmac<Sha256>;

pub const MIN_QR_SECRET_LEN: usize = 32;
pub const QR_TOKEN_PREFIX: &str = "RQR1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickupQrVerifyError {
    InvalidFormat,
    Expired,
    OrderMismatch,
    InvalidSignature,
    KeyVersionUnsupported,
    SecretTooShort,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickupQrClaims {
    pub tenant_id: Uuid,
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub invoice_number: String,
    pub pickup_qr_nonce: Uuid,
    pub expires_at_epoch_s: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPickupQrToken {
    pub assignment_id: Uuid,
    pub key_version: u32,
    pub expires_at_epoch_s: i64,
    pub signature: [u8; 32],
}

pub fn validate_qr_secret(secret: &str) -> Result<&[u8], CoreError> {
    let bytes = secret.trim().as_bytes();
    if bytes.len() < MIN_QR_SECRET_LEN {
        return Err(CoreError::InvalidLicenseToken);
    }
    Ok(bytes)
}

fn invoice_sha256_hex(invoice_number: &str) -> String {
    let mut h = Sha256::new();
    h.update(invoice_number.trim().as_bytes());
    hex::encode(h.finalize())
}

/// بناء رسالة HMAC القياسية بفصل نطاق صريح:
/// `RESTOERP_DELIVERY_QR_V1:{tenant_id}:{assignment_id}:{order_id}:{invoice_sha256_hex}:{pickup_qr_nonce}:{expires_at_epoch_s}`
pub fn canonical_qr_signing_message(claims: &PickupQrClaims) -> String {
    format!(
        "RESTOERP_DELIVERY_QR_V1:{}:{}:{}:{}:{}:{}",
        claims.tenant_id,
        claims.assignment_id,
        claims.order_id,
        invoice_sha256_hex(&claims.invoice_number),
        claims.pickup_qr_nonce,
        claims.expires_at_epoch_s
    )
}

fn compute_hmac_tag(secret: &[u8], message: &[u8]) -> Result<[u8; 32], CoreError> {
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| CoreError::InvalidLicenseToken)?;
    mac.update(message);
    let out = mac.finalize().into_bytes();
    out.as_slice()
        .try_into()
        .map_err(|_| CoreError::InvalidLicenseToken)
}

/// توليد رمز QR مضغوط مناسب لطباعة الفواتير الحرارية 80mm:
/// `RQR1.<assignment_id>.<key_version>.<expires_at_epoch_s>.<sig_b64url_nopad>`
pub fn sign_pickup_qr_token(
    secret: &str,
    key_version: u32,
    claims: &PickupQrClaims,
) -> Result<String, CoreError> {
    let key = validate_qr_secret(secret)?;
    let msg = canonical_qr_signing_message(claims);
    let tag = compute_hmac_tag(key, msg.as_bytes())?;
    Ok(format!(
        "{}.{}.{}.{}.{}",
        QR_TOKEN_PREFIX,
        claims.assignment_id,
        key_version,
        claims.expires_at_epoch_s,
        URL_SAFE_NO_PAD.encode(tag)
    ))
}

pub fn parse_pickup_qr_token(raw_token: &str) -> Result<ParsedPickupQrToken, CoreError> {
    let parts: Vec<&str> = raw_token.trim().split('.').collect();
    if parts.len() != 5 || parts[0] != QR_TOKEN_PREFIX {
        return Err(CoreError::InvalidLicenseToken);
    }
    let assignment_id = Uuid::parse_str(parts[1]).map_err(|_| CoreError::InvalidLicenseToken)?;
    let key_version: u32 = parts[2].parse().map_err(|_| CoreError::InvalidLicenseToken)?;
    let expires_at_epoch_s: i64 = parts[3].parse().map_err(|_| CoreError::InvalidLicenseToken)?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(parts[4])
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let signature: [u8; 32] = sig_bytes
        .try_into()
        .map_err(|_| CoreError::InvalidLicenseToken)?;

    Ok(ParsedPickupQrToken {
        assignment_id,
        key_version,
        expires_at_epoch_s,
        signature,
    })
}

/// التحقق الثابت زمنياً من رمز QR مع دعم تدوير المفتاح (`active_version` / `previous_version`).
#[allow(clippy::too_many_arguments)]
pub fn verify_pickup_qr_token(
    parsed: &ParsedPickupQrToken,
    active_secret: &str,
    active_version: u32,
    previous_secret: Option<&str>,
    previous_version: Option<u32>,
    expected_claims: &PickupQrClaims,
    now_epoch_s: i64,
) -> Result<(), PickupQrVerifyError> {
    if parsed.assignment_id != expected_claims.assignment_id
        || parsed.expires_at_epoch_s != expected_claims.expires_at_epoch_s
    {
        return Err(PickupQrVerifyError::OrderMismatch);
    }
    if now_epoch_s > parsed.expires_at_epoch_s {
        return Err(PickupQrVerifyError::Expired);
    }

    let secret_str = if parsed.key_version == active_version {
        active_secret
    } else if Some(parsed.key_version) == previous_version {
        previous_secret.ok_or(PickupQrVerifyError::KeyVersionUnsupported)?
    } else {
        return Err(PickupQrVerifyError::KeyVersionUnsupported);
    };

    let key = validate_qr_secret(secret_str).map_err(|_| PickupQrVerifyError::SecretTooShort)?;
    let msg = canonical_qr_signing_message(expected_claims);
    let expected_tag =
        compute_hmac_tag(key, msg.as_bytes()).map_err(|_| PickupQrVerifyError::InvalidSignature)?;

    if bool::from(expected_tag.ct_eq(&parsed.signature)) {
        Ok(())
    } else {
        Err(PickupQrVerifyError::InvalidSignature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_V2: &str = "delivery_qr_secret_v2_at_least_32_bytes_long!";
    const SECRET_V1: &str = "delivery_qr_secret_v1_at_least_32_bytes_long!";

    fn sample_claims(exp: i64) -> PickupQrClaims {
        PickupQrClaims {
            tenant_id: Uuid::new_v4(),
            assignment_id: Uuid::new_v4(),
            order_id: Uuid::new_v4(),
            invoice_number: "INV-2027-001".to_string(),
            pickup_qr_nonce: Uuid::new_v4(),
            expires_at_epoch_s: exp,
        }
    }

    #[test]
    fn qr_sign_verify_rotation_expiry_and_tamper() {
        let now = 1_767_292_800i64;
        let claims = sample_claims(now + 3600);

        // توقيع والتحقق بالمفتاح النشط (v2)
        let tok = sign_pickup_qr_token(SECRET_V2, 2, &claims).expect("sign");
        let parsed = parse_pickup_qr_token(&tok).expect("parse");
        assert!(verify_pickup_qr_token(&parsed, SECRET_V2, 2, Some(SECRET_V1), Some(1), &claims, now).is_ok());

        // تدوير المفتاح: رمز موقّع بـ v1 يبقى صالحاً أثناء فترة الانتقال
        let tok_v1 = sign_pickup_qr_token(SECRET_V1, 1, &claims).expect("sign v1");
        let parsed_v1 = parse_pickup_qr_token(&tok_v1).expect("parse v1");
        assert!(verify_pickup_qr_token(&parsed_v1, SECRET_V2, 2, Some(SECRET_V1), Some(1), &claims, now).is_ok());

        // رفض انتهاء الصلاحية
        assert_eq!(
            verify_pickup_qr_token(&parsed, SECRET_V2, 2, None, None, &claims, now + 7200),
            Err(PickupQrVerifyError::Expired)
        );

        // رفض تعديل الفاتورة أو nonce أو order_id
        let mut wrong_inv = claims.clone();
        wrong_inv.invoice_number = "INV-2027-999".to_string();
        assert_eq!(
            verify_pickup_qr_token(&parsed, SECRET_V2, 2, None, None, &wrong_inv, now),
            Err(PickupQrVerifyError::InvalidSignature)
        );

        // رفض تعديل بايت واحد من التوقيع
        let mut bad_sig = parsed.clone();
        bad_sig.signature[0] ^= 0xAA;
        assert_eq!(
            verify_pickup_qr_token(&bad_sig, SECRET_V2, 2, None, None, &claims, now),
            Err(PickupQrVerifyError::InvalidSignature)
        );

        // رفض المفتاح القصير (< 32 بايت)
        assert!(sign_pickup_qr_token("short", 1, &claims).is_err());
    }
}
