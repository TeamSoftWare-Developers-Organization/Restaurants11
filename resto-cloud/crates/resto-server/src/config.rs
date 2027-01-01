use std::env;
use std::fmt;
use std::net::SocketAddr;

#[derive(Clone)]
pub struct AppConfig {
    pub run_env: String,
    pub bind_addr: SocketAddr,
    pub database_url: Option<String>,
    pub db_max_connections: u32,
    pub db_disable_prepared_cache: bool,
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

        Ok(Self {
            run_env,
            bind_addr,
            database_url,
            db_max_connections,
            db_disable_prepared_cache,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_database_url() {
        let cfg = AppConfig {
            run_env: "development".to_string(),
            bind_addr: "127.0.0.1:8080".parse().unwrap(),
            database_url: Some("postgresql://user:supersecret@127.0.0.1:5432/db".to_string()),
            db_max_connections: 5,
            db_disable_prepared_cache: true,
        };
        let rendered = format!("{cfg:?}");
        assert!(!rendered.contains("supersecret"));
        assert!(rendered.contains("[REDACTED]"));
    }
}
