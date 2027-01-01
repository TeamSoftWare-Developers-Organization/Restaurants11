use std::env;
use std::fmt;
use std::net::SocketAddr;

use crate::delivery::qr::DeliveryQrConfig;
use crate::grpc::GrpcConfig;
use crate::openbao::OpenBaoConfig;

#[derive(Clone)]
pub struct AppConfig {
    pub run_env: String,
    pub bind_addr: SocketAddr,
    pub database_url: Option<String>,
    pub db_max_connections: u32,
    pub db_disable_prepared_cache: bool,
    pub jwt_secret: Option<String>,
    pub license_ed25519_public_key: Option<String>,
    pub superdev_master_passcode: Option<String>,
    pub cors_allowed_origins: Vec<String>,
    pub openbao: Option<OpenBaoConfig>,
    pub grpc: Option<GrpcConfig>,
    pub delivery_qr: Option<DeliveryQrConfig>,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("run_env", &self.run_env)
            .field("bind_addr", &self.bind_addr)
            .field(
                "database_url",
                &self.database_url.as_ref().map(|_| "[REDACTED]"),
            )
            .field("db_max_connections", &self.db_max_connections)
            .field("db_disable_prepared_cache", &self.db_disable_prepared_cache)
            .field("jwt_secret", &self.jwt_secret.as_ref().map(|_| "[REDACTED]"))
            .field(
                "superdev_master_passcode",
                &self.superdev_master_passcode.as_ref().map(|_| "[REDACTED]"),
            )
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("openbao", &self.openbao)
            .field("grpc", &self.grpc)
            .field("delivery_qr", &self.delivery_qr)
            .finish()
    }
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let run_env = env::var("RUN_ENV")
            .unwrap_or_else(|_| "production".to_string())
            .trim()
            .to_lowercase();

        let bind_raw = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .map_err(|_| format!("قيمة BIND_ADDR غير صالحة: {bind_raw}"))?;

        let database_url = env::var("DATABASE_URL")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        if run_env == "production" && database_url.is_none() {
            return Err("متغير البيئة DATABASE_URL مطلوب في وضع الإنتاج.".to_string());
        }

        let db_max_connections: u32 = env::var("DB_MAX_CONNECTIONS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(10)
            .clamp(1, 200);

        let db_disable_prepared_cache = env::var("DB_DISABLE_PREPARED_CACHE")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        let jwt_secret = env::var("JWT_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        if run_env == "production" {
            let valid_len = jwt_secret
                .as_deref()
                .map(|s| s.len() >= crate::auth::MIN_JWT_SECRET_LEN)
                .unwrap_or(false);
            if !valid_len {
                return Err("متغير JWT_SECRET مطلوب في وضع الإنتاج وبطول 32 بايت على الأقل.".to_string());
            }
        }

        let license_ed25519_public_key = env::var("LICENSE_ED25519_PUBLIC_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let superdev_master_passcode = env::var("SUPERDEV_MASTER_PASSCODE")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let cors_allowed_origins = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "*")
            .collect();

        let openbao = OpenBaoConfig::from_env(&run_env)?;
        let grpc = GrpcConfig::from_env(&run_env)?;
        let delivery_qr = DeliveryQrConfig::from_env(&run_env)?;

        Ok(Self {
            run_env,
            bind_addr,
            database_url,
            db_max_connections,
            db_disable_prepared_cache,
            jwt_secret,
            license_ed25519_public_key,
            superdev_master_passcode,
            cors_allowed_origins,
            openbao,
            grpc,
            delivery_qr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_all_secrets() {
        let cfg = AppConfig {
            run_env: "development".to_string(),
            bind_addr: "127.0.0.1:8080".parse().unwrap(),
            database_url: Some("postgresql://user:supersecret@127.0.0.1:5432/db".to_string()),
            db_max_connections: 5,
            db_disable_prepared_cache: true,
            jwt_secret: Some("jwt_super_secret_value_at_least_32_bytes".to_string()),
            license_ed25519_public_key: None,
            superdev_master_passcode: Some("master_pass_secret".to_string()),
            cors_allowed_origins: vec!["https://app.example.com".to_string()],
            openbao: Some(OpenBaoConfig {
                addr: "https://bao.internal".to_string(),
                role_id: "secret-role".to_string(),
                secret_id: "secret-id".to_string(),
                transit_key: "restoerp-license".to_string(),
                audit_transit_key: "restoerp-audit".to_string(),
            }),
            grpc: None,
            delivery_qr: None,
        };
        let rendered = format!("{cfg:?}");
        assert!(!rendered.contains("supersecret"));
        assert!(!rendered.contains("jwt_super_secret"));
        assert!(!rendered.contains("master_pass_secret"));
        assert!(!rendered.contains("secret-role"));
        assert!(!rendered.contains("secret-id"));
        assert!(rendered.contains("[REDACTED]"));
    }
}
