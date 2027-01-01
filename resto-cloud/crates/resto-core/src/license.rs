use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::CoreError;

/// حمولة ترخيص قياسية متوافقة 100% مع Django (`license_service.py`) و`openbao_client.py`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalLicensePayload {
    pub machine_id: String,
    pub tenant_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jti: Option<String>,
}

/// ترتيب المفاتيح تصاعدياً وبدون مسافات — مطابق تماماً لـ:
/// `json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False)` في Python.
pub fn canonical_license_json(payload: &CanonicalLicensePayload) -> Result<String, CoreError> {
    let raw = serde_json::to_value(payload).map_err(|_| CoreError::InvalidLicenseToken)?;
    let sorted = sort_json_value(raw);
    serde_json::to_string(&sorted).map_err(|_| CoreError::InvalidLicenseToken)
}

fn sort_json_value(val: Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted_map = Map::new();
            for (k, v) in entries {
                sorted_map.insert(k, sort_json_value(v));
            }
            Value::Object(sorted_map)
        }
        Value::Array(arr) => Value::Array(arr.into_iter().map(sort_json_value).collect()),
        other => other,
    }
}

/// تحليل والتحقق الرياضي اللامتماثل من رمز ترخيص Ed25519 بصيغة:
/// `RS2.<base64url_nopad(canonical_json_utf8_bytes)>.<base64url_nopad(sig_64_bytes)>`
///
/// يتحقق مباشرةً من بايتات الحمولة الخام (`payload_bytes`) وليس من بصمة SHA-256
/// لضمان التطابق 100% مع Django (`license_service.py`) وOpenBao Transit (`prehashed=false`).
pub fn parse_and_verify_rs2_token(
    token: &str,
    public_key_b64: &str,
) -> Result<CanonicalLicensePayload, CoreError> {
    let trimmed = token.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || parts[0] != "RS2" {
        return Err(CoreError::InvalidLicenseToken);
    }

    let pub_bytes = STANDARD
        .decode(public_key_b64.trim())
        .map_err(|_| CoreError::InvalidPublicKey)?;
    let pub_array: [u8; 32] = pub_bytes
        .try_into()
        .map_err(|_| CoreError::InvalidPublicKey)?;
    let verifying_key =
        VerifyingKey::from_bytes(&pub_array).map_err(|_| CoreError::InvalidPublicKey)?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let signature = Signature::from_bytes(&sig_array);

    // التحقق مباشرةً على بايتات الحمولة الخام (prehashed = false)
    verifying_key
        .verify(&payload_bytes, &signature)
        .map_err(|_| CoreError::InvalidLicenseToken)?;

    let payload: CanonicalLicensePayload =
        serde_json::from_slice(&payload_bytes).map_err(|_| CoreError::InvalidLicenseToken)?;

    if payload.machine_id.trim().is_empty() || payload.tenant_id.trim().is_empty() {
        return Err(CoreError::InvalidLicenseToken);
    }

    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_keypair() -> (SigningKey, String) {
        let seed = [42u8; 32];
        let sk = SigningKey::from_bytes(&seed);
        let pub_b64 = STANDARD.encode(sk.verifying_key().to_bytes());
        (sk, pub_b64)
    }

    fn sign_rs2(sk: &SigningKey, payload_bytes: &[u8]) -> String {
        let sig = sk.sign(payload_bytes);
        format!(
            "RS2.{}.{}",
            URL_SAFE_NO_PAD.encode(payload_bytes),
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        )
    }

    #[test]
    fn canonical_json_matches_python_sort_keys_compact() {
        let p = CanonicalLicensePayload {
            machine_id: "E165-594A-81A8-FF6F".to_string(),
            tenant_id: "tenant-1".to_string(),
            tier: Some("LIFETIME".to_string()),
            issued_at: None,
            expires_at: None,
            jti: Some("jti-1".to_string()),
        };
        assert_eq!(
            canonical_license_json(&p).unwrap(),
            r#"{"jti":"jti-1","machine_id":"E165-594A-81A8-FF6F","tenant_id":"tenant-1","tier":"LIFETIME"}"#
        );
    }

    #[test]
    fn rs2_verification_accepts_valid_and_rejects_tampered() {
        let (sk, pub_b64) = test_keypair();
        let p = CanonicalLicensePayload {
            machine_id: "E165-594A-81A8-FF6F".to_string(),
            tenant_id: "tenant-A".to_string(),
            tier: Some("LIFETIME".to_string()),
            issued_at: None,
            expires_at: None,
            jti: None,
        };
        let bytes = canonical_license_json(&p).unwrap().into_bytes();
        let token = sign_rs2(&sk, &bytes);

        let decoded = parse_and_verify_rs2_token(&token, &pub_b64).expect("valid token");
        assert_eq!(decoded, p);

        // تعديل الـ payload
        let parts: Vec<&str> = token.split('.').collect();
        let tampered_payload = format!(
            "RS2.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"machine_id":"EVIL","tenant_id":"tenant-A"}"#),
            parts[2]
        );
        assert!(parse_and_verify_rs2_token(&tampered_payload, &pub_b64).is_err());

        // تعديل التوقيع
        let mut sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        sig_bytes[0] ^= 0xFF;
        let tampered_sig = format!("RS2.{}.{}", parts[1], URL_SAFE_NO_PAD.encode(&sig_bytes));
        assert!(parse_and_verify_rs2_token(&tampered_sig, &pub_b64).is_err());

        // مفتاح خاطئ
        let other_pub = STANDARD.encode(SigningKey::from_bytes(&[7u8; 32]).verifying_key().to_bytes());
        assert!(parse_and_verify_rs2_token(&token, &other_pub).is_err());

        // بادئة غير صالحة
        let wrong_prefix = token.replacen("RS2.", "RS1.", 1);
        assert!(parse_and_verify_rs2_token(&wrong_prefix, &pub_b64).is_err());
    }
}
