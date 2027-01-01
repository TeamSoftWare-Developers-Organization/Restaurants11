use std::collections::HashSet;
use std::sync::RwLock;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use resto_core::TenantId;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::error::AppError;

pub const MIN_JWT_SECRET_LEN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenType {
    Access,
    Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: Uuid,
    pub tenant_id: TenantId,
    pub role: String,
    pub is_superdev: bool,
    pub jti: Uuid,
    pub token_type: TokenType,
    pub exp: i64,
    pub iat: i64,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub user_id: Uuid,
    pub tenant_id: TenantId,
    pub role: String,
    pub is_superdev: bool,
    pub jti: Uuid,
}

impl AuthenticatedUser {
    pub fn require_manager(&self) -> Result<(), AppError> {
        if self.role.eq_ignore_ascii_case("MANAGER") || self.is_superdev {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }

    pub fn require_superdev(&self) -> Result<(), AppError> {
        if self.is_superdev {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

/// واجهة إبطال رموز JWT (`jti`) — حالياً في الذاكرة وجاهزة للربط بـ Redis في المهمة #9.
pub trait TokenRevocationStore: Send + Sync {
    fn is_revoked(&self, jti: Uuid) -> bool;
    fn revoke(&self, jti: Uuid);
}

#[derive(Default)]
pub struct InMemoryRevocationStore {
    revoked: RwLock<HashSet<Uuid>>,
}

impl TokenRevocationStore for InMemoryRevocationStore {
    fn is_revoked(&self, jti: Uuid) -> bool {
        self.revoked
            .read()
            .map(|g| g.contains(&jti))
            .unwrap_or(true)
    }

    fn revoke(&self, jti: Uuid) {
        if let Ok(mut g) = self.revoked.write() {
            g.insert(jti);
        }
    }
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| AppError::Internal)
}

pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// مقارنة ثابتة زمنياً وFail-Closed لرمز `SUPERDEV_MASTER_PASSCODE`.
pub fn verify_superdev_master_passcode(provided: &str, configured: Option<&str>) -> bool {
    let Some(expected) = configured.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let clean = provided.trim();
    if clean.is_empty() {
        return false;
    }
    clean.as_bytes().ct_eq(expected.as_bytes()).into()
}

pub fn issue_token_pair(
    jwt_secret: &str,
    user_id: Uuid,
    tenant_id: TenantId,
    role: &str,
    is_superdev: bool,
) -> Result<(String, String), AppError> {
    if jwt_secret.len() < MIN_JWT_SECRET_LEN {
        return Err(AppError::Internal);
    }
    let now = Utc::now();
    let enc_key = EncodingKey::from_secret(jwt_secret.as_bytes());
    let header = Header::new(Algorithm::HS256);

    let access_claims = TokenClaims {
        sub: user_id,
        tenant_id,
        role: role.to_uppercase(),
        is_superdev,
        jti: Uuid::new_v4(),
        token_type: TokenType::Access,
        iat: now.timestamp(),
        exp: (now + Duration::hours(1)).timestamp(),
    };
    let refresh_claims = TokenClaims {
        sub: user_id,
        tenant_id,
        role: role.to_uppercase(),
        is_superdev,
        jti: Uuid::new_v4(),
        token_type: TokenType::Refresh,
        iat: now.timestamp(),
        exp: (now + Duration::days(7)).timestamp(),
    };

    let access = encode(&header, &access_claims, &enc_key).map_err(|_| AppError::Internal)?;
    let refresh = encode(&header, &refresh_claims, &enc_key).map_err(|_| AppError::Internal)?;
    Ok((access, refresh))
}

pub fn verify_token(
    jwt_secret: &str,
    token: &str,
    expected_type: TokenType,
    revocation: &dyn TokenRevocationStore,
) -> Result<AuthenticatedUser, AppError> {
    if jwt_secret.len() < MIN_JWT_SECRET_LEN {
        return Err(AppError::Unauthorized);
    }
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;
    validation.required_spec_claims.insert("exp".to_string());

    let decoded = decode::<TokenClaims>(
        token.trim(),
        &DecodingKey::from_secret(jwt_secret.as_bytes()),
        &validation,
    )
    .map_err(|_| AppError::Unauthorized)?;

    let claims = decoded.claims;
    if claims.token_type != expected_type {
        return Err(AppError::Unauthorized);
    }
    if revocation.is_revoked(claims.jti) {
        return Err(AppError::Unauthorized);
    }

    Ok(AuthenticatedUser {
        user_id: claims.sub,
        tenant_id: claims.tenant_id,
        role: claims.role,
        is_superdev: claims.is_superdev,
        jti: claims.jti,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef_strong_secret";

    #[test]
    fn argon2id_hash_and_verify() {
        let hash = hash_password("MyStrongP@ss123").expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("MyStrongP@ss123", &hash));
        assert!(!verify_password("WrongPassword", &hash));
    }

    #[test]
    fn jwt_lifecycle_and_type_enforcement() {
        let rev = InMemoryRevocationStore::default();
        let uid = Uuid::new_v4();
        let tid = TenantId::new_v4();
        let (access, refresh) = issue_token_pair(SECRET, uid, tid, "MANAGER", false).unwrap();

        let user = verify_token(SECRET, &access, TokenType::Access, &rev).expect("valid access");
        assert_eq!(user.user_id, uid);
        assert_eq!(user.tenant_id, tid);
        assert!(user.require_manager().is_ok());
        assert!(user.require_superdev().is_err());

        // رفض refresh في موضع access
        assert!(verify_token(SECRET, &refresh, TokenType::Access, &rev).is_err());
        // مفتاح خاطئ أو قصير
        assert!(verify_token("short", &access, TokenType::Access, &rev).is_err());
        assert!(verify_token(
            "ffffffffffffffffffffffffffffffffffffffff",
            &access,
            TokenType::Access,
            &rev
        )
        .is_err());

        // إبطال jti
        rev.revoke(user.jti);
        assert!(verify_token(SECRET, &access, TokenType::Access, &rev).is_err());
    }

    #[test]
    fn superdev_passcode_is_fail_closed() {
        assert!(!verify_superdev_master_passcode("anything", None));
        assert!(!verify_superdev_master_passcode("anything", Some("")));
        assert!(!verify_superdev_master_passcode("", Some("master-123")));
        assert!(!verify_superdev_master_passcode("wrong", Some("master-123")));
        assert!(verify_superdev_master_passcode("master-123", Some("master-123")));
    }
}
