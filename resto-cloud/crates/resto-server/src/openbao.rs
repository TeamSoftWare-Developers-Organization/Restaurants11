use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct OpenBaoConfig {
    pub addr: String,
    pub role_id: String,
    pub secret_id: String,
    pub transit_key: String,
    pub audit_transit_key: String,
}

impl fmt::Debug for OpenBaoConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenBaoConfig")
            .field("addr", &self.addr)
            .field("role_id", &"[REDACTED]")
            .field("secret_id", &"[REDACTED]")
            .field("transit_key", &self.transit_key)
            .field("audit_transit_key", &self.audit_transit_key)
            .finish()
    }
}

impl OpenBaoConfig {
    pub fn from_env(run_env: &str) -> Result<Option<Self>, String> {
        let addr = match env::var("BAO_ADDR") {
            Ok(v) if !v.trim().is_empty() => v.trim().trim_end_matches('/').to_string(),
            _ => return Ok(None),
        };

        let is_loopback = addr.starts_with("http://127.0.0.1")
            || addr.starts_with("http://localhost")
            || addr.starts_with("http://[::1]");
        if run_env == "production" && addr.starts_with("http://") && !is_loopback {
            return Err("يُمنع استخدام http:// غير المشفر لـ OpenBao في وضع الإنتاج.".to_string());
        }

        let role_id = env::var("BAO_ROLE_ID")
            .unwrap_or_default()
            .trim()
            .to_string();
        let secret_id = env::var("BAO_SECRET_ID")
            .unwrap_or_default()
            .trim()
            .to_string();
        if role_id.is_empty() || secret_id.is_empty() {
            return Err("BAO_ROLE_ID وBAO_SECRET_ID مطلوبان عند ضبط BAO_ADDR.".to_string());
        }

        let transit_key = env::var("BAO_TRANSIT_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "restoerp-license".to_string());

        let audit_transit_key = env::var("BAO_AUDIT_TRANSIT_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "restoerp-audit".to_string());

        Ok(Some(Self {
            addr,
            role_id,
            secret_id,
            transit_key,
            audit_transit_key,
        }))
    }
}

#[derive(Debug, Clone)]
struct CachedToken {
    token: String,
    expires_at: Instant,
}

impl CachedToken {
    fn is_valid(&self) -> bool {
        Instant::now() + Duration::from_secs(30) < self.expires_at
    }
}

#[derive(Debug)]
pub struct OpenBaoError(pub &'static str);

impl fmt::Display for OpenBaoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for OpenBaoError {}

pub struct OpenBaoClient {
    config: OpenBaoConfig,
    http: Client,
    cached_token: RwLock<Option<CachedToken>>,
}

impl OpenBaoClient {
    pub fn new(config: OpenBaoConfig) -> Result<Self, OpenBaoError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| OpenBaoError("failed to initialize OpenBao HTTP client"))?;
        Ok(Self {
            config,
            http,
            cached_token: RwLock::new(None),
        })
    }

    async fn clear_token(&self) {
        let mut guard = self.cached_token.write().await;
        *guard = None;
    }

    async fn get_token(&self) -> Result<String, OpenBaoError> {
        {
            let guard = self.cached_token.read().await;
            if let Some(ref ct) = *guard {
                if ct.is_valid() {
                    return Ok(ct.token.clone());
                }
            }
        }

        let url = format!("{}/v1/auth/approle/login", self.config.addr);
        let resp = self
            .http
            .post(url)
            .json(&json!({
                "role_id": self.config.role_id,
                "secret_id": self.config.secret_id,
            }))
            .send()
            .await
            .map_err(|_| OpenBaoError("OpenBao AppRole login request failed"))?;

        if !resp.status().is_success() {
            return Err(OpenBaoError("OpenBao AppRole login rejected"));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|_| OpenBaoError("OpenBao AppRole login response invalid"))?;
        let token = body
            .pointer("/auth/client_token")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(OpenBaoError("OpenBao AppRole client_token missing"))?
            .to_string();
        let ttl = body
            .pointer("/auth/lease_duration")
            .and_then(|v| v.as_u64())
            .unwrap_or(300)
            .max(60);

        let mut guard = self.cached_token.write().await;
        *guard = Some(CachedToken {
            token: token.clone(),
            expires_at: Instant::now() + Duration::from_secs(ttl),
        });
        Ok(token)
    }

    async fn fetch_public_keys_for_once(
        &self,
        key_name: &str,
    ) -> Result<(String, BTreeMap<u64, String>), OpenBaoError> {
        let token = self.get_token().await?;
        let url = format!("{}/v1/transit/keys/{}", self.config.addr, key_name);
        let resp = self
            .http
            .get(url)
            .header("X-Vault-Token", token)
            .send()
            .await
            .map_err(|_| OpenBaoError("OpenBao public key request failed"))?;

        if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
            self.clear_token().await;
            return Err(OpenBaoError("auth_expired"));
        }
        if !resp.status().is_success() {
            return Err(OpenBaoError("OpenBao public key lookup failed"));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|_| OpenBaoError("OpenBao public key response invalid"))?;
        let keys_obj = body
            .pointer("/data/keys")
            .and_then(|v| v.as_object())
            .ok_or(OpenBaoError("OpenBao transit keys map missing"))?;

        let mut version_map = BTreeMap::new();
        for (ver_str, val) in keys_obj {
            if let (Ok(ver), Some(pub_b64)) = (
                ver_str.parse::<u64>(),
                val.get("public_key").and_then(|v| v.as_str()),
            ) {
                if !pub_b64.trim().is_empty() {
                    version_map.insert(ver, pub_b64.trim().to_string());
                }
            }
        }

        let latest_version = body
            .pointer("/data/latest_version")
            .and_then(|v| v.as_u64())
            .or_else(|| version_map.keys().next_back().copied())
            .ok_or(OpenBaoError("OpenBao latest_version missing"))?;

        let latest_key = version_map
            .get(&latest_version)
            .cloned()
            .ok_or(OpenBaoError("OpenBao latest public_key missing"))?;

        Ok((latest_key, version_map))
    }

    /// قراءة خريطة جميع إصدارات المفتاح العام لمفتاح محدد (`restoerp-license` أو `restoerp-audit`).
    pub async fn fetch_public_keys_map_for(
        &self,
        key_name: &str,
    ) -> Result<BTreeMap<u64, String>, OpenBaoError> {
        match self.fetch_public_keys_for_once(key_name).await {
            Ok((_, map)) => Ok(map),
            Err(OpenBaoError("auth_expired")) => {
                self.fetch_public_keys_for_once(key_name).await.map(|(_, map)| map)
            }
            Err(err) => Err(err),
        }
    }

    pub fn audit_transit_key(&self) -> &str {
        &self.config.audit_transit_key
    }

    async fn sign_bytes_once(
        &self,
        key_name: &str,
        raw_bytes: &[u8],
    ) -> Result<(i32, String), OpenBaoError> {
        let token = self.get_token().await?;
        let url = format!("{}/v1/transit/sign/{}", self.config.addr, key_name);
        let resp = self
            .http
            .post(url)
            .header("X-Vault-Token", token)
            .json(&json!({
                "input": STANDARD.encode(raw_bytes),
                "prehashed": false,
            }))
            .send()
            .await
            .map_err(|_| OpenBaoError("OpenBao sign request failed"))?;

        if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
            self.clear_token().await;
            return Err(OpenBaoError("auth_expired"));
        }
        if !resp.status().is_success() {
            return Err(OpenBaoError("OpenBao sign request rejected"));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|_| OpenBaoError("OpenBao sign response invalid"))?;
        let vault_sig = body
            .pointer("/data/signature")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .ok_or(OpenBaoError("OpenBao signature field missing"))?;

        let rest = vault_sig
            .strip_prefix("vault:v")
            .ok_or(OpenBaoError("OpenBao signature prefix invalid"))?;
        let (ver_str, sig_b64) = rest
            .split_once(':')
            .ok_or(OpenBaoError("OpenBao signature delimiter missing"))?;
        let key_version: i32 = ver_str
            .parse()
            .map_err(|_| OpenBaoError("OpenBao signature key version invalid"))?;
        let sig_bytes = STANDARD
            .decode(sig_b64.trim())
            .map_err(|_| OpenBaoError("OpenBao signature base64 invalid"))?;
        if sig_bytes.len() != 64 {
            return Err(OpenBaoError("OpenBao Ed25519 signature must be 64 bytes"));
        }

        Ok((key_version, URL_SAFE_NO_PAD.encode(&sig_bytes)))
    }

    /// توقيع بايتات خام باستخدام مفتاح Transit محدد وإرجاع `(key_version, sig_64_bytes_b64url_nopad)`.
    pub async fn sign_bytes_with_key(
        &self,
        key_name: &str,
        raw_bytes: &[u8],
    ) -> Result<(i32, String), OpenBaoError> {
        match self.sign_bytes_once(key_name, raw_bytes).await {
            Ok(pair) => Ok(pair),
            Err(OpenBaoError("auth_expired")) => self.sign_bytes_once(key_name, raw_bytes).await,
            Err(err) => Err(err),
        }
    }

    /// قراءة خريطة جميع إصدارات المفاتيح العامة لدعم التحقق بعد تدوير المفتاح (`v1` -> `v2`).
    pub async fn fetch_public_keys_map(&self) -> Result<BTreeMap<u64, String>, OpenBaoError> {
        self.fetch_public_keys_map_for(&self.config.transit_key).await
    }

    /// قراءة المفتاح العام Ed25519 لآخر إصدار (`latest_version`) مع إعادة تسجيل دخول واحدة عند 401/403.
    pub async fn fetch_public_key_b64(&self) -> Result<String, OpenBaoError> {
        match self.fetch_public_keys_for_once(&self.config.transit_key).await {
            Ok((latest, _)) => Ok(latest),
            Err(OpenBaoError("auth_expired")) => self
                .fetch_public_keys_for_once(&self.config.transit_key)
                .await
                .map(|(latest, _)| latest),
            Err(err) => Err(err),
        }
    }

    async fn sign_once(&self, canonical_payload: &str) -> Result<String, OpenBaoError> {
        let token = self.get_token().await?;
        let payload_bytes = canonical_payload.as_bytes();
        let url = format!("{}/v1/transit/sign/{}", self.config.addr, self.config.transit_key);

        let resp = self
            .http
            .post(url)
            .header("X-Vault-Token", token)
            .json(&json!({
                "input": STANDARD.encode(payload_bytes),
                "prehashed": false,
            }))
            .send()
            .await
            .map_err(|_| OpenBaoError("OpenBao sign request failed"))?;

        if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
            self.clear_token().await;
            return Err(OpenBaoError("auth_expired"));
        }
        if !resp.status().is_success() {
            return Err(OpenBaoError("OpenBao sign request rejected"));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|_| OpenBaoError("OpenBao sign response invalid"))?;
        let vault_sig = body
            .pointer("/data/signature")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .ok_or(OpenBaoError("OpenBao signature field missing"))?;

        if !vault_sig.starts_with("vault:v") {
            return Err(OpenBaoError("OpenBao signature prefix invalid"));
        }
        let (_, sig_b64) = vault_sig
            .rsplit_once(':')
            .ok_or(OpenBaoError("OpenBao signature delimiter missing"))?;
        let sig_bytes = STANDARD
            .decode(sig_b64.trim())
            .map_err(|_| OpenBaoError("OpenBao signature base64 invalid"))?;
        if sig_bytes.len() != 64 {
            return Err(OpenBaoError("OpenBao Ed25519 signature must be 64 bytes"));
        }

        Ok(format!(
            "RS2.{}.{}",
            URL_SAFE_NO_PAD.encode(payload_bytes),
            URL_SAFE_NO_PAD.encode(&sig_bytes)
        ))
    }

    /// توقيع الحمولة القياسية الخام وإرجاع رمز `RS2.*` متوافق 100% مع Django و`resto-core`.
    pub async fn sign_license_payload(&self, canonical_payload: &str) -> Result<String, OpenBaoError> {
        match self.sign_once(canonical_payload).await {
            Ok(tok) => Ok(tok),
            Err(OpenBaoError("auth_expired")) => self.sign_once(canonical_payload).await,
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use ed25519_dalek::{Signer, SigningKey};
    use resto_core::license::{canonical_license_json, parse_and_verify_rs2_token, CanonicalLicensePayload};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    struct MockBaoState {
        sk: SigningKey,
        pub_b64: String,
        login_calls: AtomicUsize,
        key_calls: AtomicUsize,
    }

    async fn mock_login(State(st): State<Arc<MockBaoState>>) -> Json<Value> {
        let n = st.login_calls.fetch_add(1, Ordering::SeqCst);
        let tok = if n == 0 { "expired-tok" } else { "fresh-tok" };
        Json(json!({ "auth": { "client_token": tok, "lease_duration": 3600 } }))
    }

    async fn mock_keys(
        State(st): State<Arc<MockBaoState>>,
        headers: HeaderMap,
    ) -> (StatusCode, Json<Value>) {
        let n = st.key_calls.fetch_add(1, Ordering::SeqCst);
        let tok = headers
            .get("X-Vault-Token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if n == 0 && tok == "expired-tok" {
            return (StatusCode::UNAUTHORIZED, Json(json!({ "errors": ["expired"] })));
        }
        (
            StatusCode::OK,
            Json(json!({
                "data": {
                    "latest_version": 2,
                    "keys": {
                        "1": { "public_key": "OLD_KEY" },
                        "2": { "public_key": st.pub_b64 }
                    }
                }
            })),
        )
    }

    async fn mock_sign(
        State(st): State<Arc<MockBaoState>>,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        let input_b64 = body.get("input").and_then(|v| v.as_str()).unwrap_or("");
        let input_bytes = STANDARD.decode(input_b64).unwrap_or_default();
        let sig = st.sk.sign(&input_bytes);
        (
            StatusCode::OK,
            Json(json!({
                "data": {
                    "signature": format!("vault:v2:{}", STANDARD.encode(sig.to_bytes()))
                }
            })),
        )
    }

    #[tokio::test]
    async fn openbao_approle_reauth_latest_key_and_rs2_verify() {
        let sk = SigningKey::from_bytes(&[9u8; 32]);
        let pub_b64 = STANDARD.encode(sk.verifying_key().to_bytes());
        let st = Arc::new(MockBaoState {
            sk,
            pub_b64: pub_b64.clone(),
            login_calls: AtomicUsize::new(0),
            key_calls: AtomicUsize::new(0),
        });

        let app = Router::new()
            .route("/v1/auth/approle/login", post(mock_login))
            .route("/v1/transit/keys/restoerp-license", get(mock_keys))
            .route("/v1/transit/sign/restoerp-license", post(mock_sign))
            .with_state(st.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = OpenBaoClient::new(OpenBaoConfig {
            addr: format!("http://{addr}"),
            role_id: "role-1".to_string(),
            secret_id: "secret-1".to_string(),
            transit_key: "restoerp-license".to_string(),
            audit_transit_key: "restoerp-audit".to_string(),
        })
        .unwrap();

        // يعيد المصادقة تلقائياً بعد 401 ويقرأ latest_version (2)
        let fetched_pub = client.fetch_public_key_b64().await.expect("fetch pub");
        assert_eq!(fetched_pub, pub_b64);
        assert_eq!(st.login_calls.load(Ordering::SeqCst), 2);

        // يوقّع بصيغة vault:v2: ويُرجع RS2.* يتحقق منه resto-core
        let payload = CanonicalLicensePayload {
            machine_id: "E165-594A-81A8-FF6F".to_string(),
            tenant_id: "tenant-cloud-1".to_string(),
            tier: Some("LIFETIME".to_string()),
            issued_at: None,
            expires_at: None,
            jti: Some("jti-123".to_string()),
        };
        let canon = canonical_license_json(&payload).unwrap();
        let token = client.sign_license_payload(&canon).await.expect("sign");
        assert!(token.starts_with("RS2."));

        let verified = parse_and_verify_rs2_token(&token, &fetched_pub).expect("verify rs2");
        assert_eq!(verified, payload);

        // توقيع بمفتاح التدقيق وإرجاع (key_version=2, sig_b64url_nopad)
        let (ver, sig_b64url) = client
            .sign_bytes_with_key("restoerp-license", b"RESTOERP_AUDIT_V1:test")
            .await
            .expect("sign_bytes_with_key");
        assert_eq!(ver, 2);
        assert!(resto_core::ledger::verify_ed25519_raw_signature(
            b"RESTOERP_AUDIT_V1:test",
            &sig_b64url,
            &fetched_pub
        )
        .is_ok());
    }
}
