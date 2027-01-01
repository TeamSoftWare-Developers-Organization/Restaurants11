pub mod cert_identity;

pub mod proto {
    tonic::include_proto!("resto.v1");
}

use std::env;
use std::fmt;
use std::fs;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use proto::driver_dispatch_stream_service_server::{
    DriverDispatchStreamService, DriverDispatchStreamServiceServer,
};
use proto::kitchen_stream_service_server::{KitchenStreamService, KitchenStreamServiceServer};
use proto::order_sync_service_server::{OrderSyncService, OrderSyncServiceServer};
use proto::{
    DriverDispatchEvent, KitchenOrderEvent, OfflineOrderSyncResult, OfflineOrderSyncStatus,
    StreamDriverDispatchesRequest, StreamKitchenOrdersRequest, SyncOfflineOrdersRequest,
    SyncOfflineOrdersResponse,
};
use resto_core::sync_hash::{verify_outbox_chain_item, GENESIS_HASH_HEX};
use resto_core::TenantId;
use crate::ledger::AuditLedgerService;
use sqlx::{Postgres, Row, Transaction};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tonic::metadata::MetadataMap;
use tonic::transport::{Certificate, Identity, Server, ServerTlsConfig};
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::auth::{verify_token, AuthenticatedUser, TokenRevocationStore, TokenType};
use crate::db;
use crate::AppState;

const DEFAULT_MAX_DECODING_BYTES: usize = 1024 * 1024; // 1 MB
const MAX_OFFLINE_SYNC_BATCH: usize = 200;
const EVENT_CHANNEL_CAPACITY: usize = 256;

#[derive(Clone)]
pub struct GrpcConfig {
    pub bind_addr: SocketAddr,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
    pub client_ca_path: Option<String>,
    pub allow_insecure_local: bool,
    pub require_cert_tenant_claim: bool,
    pub max_decoding_bytes: usize,
}

impl fmt::Debug for GrpcConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrpcConfig")
            .field("bind_addr", &self.bind_addr)
            .field("tls_configured", &(self.tls_cert_path.is_some() && self.tls_key_path.is_some()))
            .field("client_ca_configured", &self.client_ca_path.is_some())
            .field("allow_insecure_local", &self.allow_insecure_local)
            .field("require_cert_tenant_claim", &self.require_cert_tenant_claim)
            .field("max_decoding_bytes", &self.max_decoding_bytes)
            .finish()
    }
}

impl GrpcConfig {
    pub fn from_env(run_env: &str) -> Result<Option<Self>, String> {
        let bind_raw = match env::var("GRPC_BIND_ADDR") {
            Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ => return Ok(None),
        };
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .map_err(|_| format!("قيمة GRPC_BIND_ADDR غير صالحة: {bind_raw}"))?;

        let tls_cert_path = env::var("GRPC_TLS_CERT_PATH")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        let tls_key_path = env::var("GRPC_TLS_KEY_PATH")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        let client_ca_path = env::var("GRPC_CLIENT_CA_PATH")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let allow_insecure_local = env::var("GRPC_ALLOW_INSECURE_LOCAL")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        let require_cert_tenant_claim = env::var("GRPC_REQUIRE_CERT_TENANT_CLAIM")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(run_env != "local_dev");

        let max_decoding_bytes = env::var("GRPC_MAX_DECODING_BYTES")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(DEFAULT_MAX_DECODING_BYTES)
            .clamp(64 * 1024, 16 * 1024 * 1024);

        let cfg = Self {
            bind_addr,
            tls_cert_path,
            tls_key_path,
            client_ca_path,
            allow_insecure_local,
            require_cert_tenant_claim,
            max_decoding_bytes,
        };
        cfg.validate(run_env)?;
        Ok(Some(cfg))
    }

    /// سياسة Fail-Closed لـ mTLS:
    /// خارج `local_dev` أو عندما لا يكون `GRPC_ALLOW_INSECURE_LOCAL=true` يُرفض الإقلاع بدون شهادات كاملة.
    pub fn validate(&self, run_env: &str) -> Result<(), String> {
        let insecure_allowed = run_env == "local_dev" && self.allow_insecure_local;
        if insecure_allowed {
            return Ok(());
        }
        if self.tls_cert_path.is_none()
            || self.tls_key_path.is_none()
            || self.client_ca_path.is_none()
        {
            return Err(
                "mTLS إلزامي لخادم gRPC: يجب ضبط GRPC_TLS_CERT_PATH وGRPC_TLS_KEY_PATH وGRPC_CLIENT_CA_PATH."
                    .to_string(),
            );
        }
        Ok(())
    }

    pub fn build_server_tls(&self) -> Result<ServerTlsConfig, String> {
        let cert_path = self
            .tls_cert_path
            .as_deref()
            .ok_or_else(|| "GRPC_TLS_CERT_PATH مفقود.".to_string())?;
        let key_path = self
            .tls_key_path
            .as_deref()
            .ok_or_else(|| "GRPC_TLS_KEY_PATH مفقود.".to_string())?;
        let ca_path = self
            .client_ca_path
            .as_deref()
            .ok_or_else(|| "GRPC_CLIENT_CA_PATH مفقود.".to_string())?;

        let cert_pem = fs::read(cert_path).map_err(|_| "تعذر قراءة ملف شهادة الخادم GRPC_TLS_CERT_PATH.")?;
        let key_pem = fs::read(key_path).map_err(|_| "تعذر قراءة ملف مفتاح الخادم GRPC_TLS_KEY_PATH.")?;
        let ca_pem = fs::read(ca_path).map_err(|_| "تعذر قراءة ملف شهادة CA للعملاء GRPC_CLIENT_CA_PATH.")?;

        Ok(ServerTlsConfig::new()
            .identity(Identity::from_pem(cert_pem, key_pem))
            .client_ca_root(Certificate::from_pem(ca_pem)))
    }
}

/// واجهة ربط السجل التشفيري ذرياً داخل نفس معاملة مزامنة الفاتورة (`begin_tenant_tx`).
#[tonic::async_trait]
pub trait AuditChainSink: Send + Sync {
    async fn append_offline_order_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        tenant_id: TenantId,
        order_id: Uuid,
        canonical_payload_json: &str,
        entry_epoch_ms: i64,
    ) -> Result<(), String>;
}

#[derive(Default)]
pub struct NoopAuditChainSink;

#[tonic::async_trait]
impl AuditChainSink for NoopAuditChainSink {
    async fn append_offline_order_in_tx(
        &self,
        _tx: &mut Transaction<'_, Postgres>,
        _tenant_id: TenantId,
        _order_id: Uuid,
        _canonical_payload_json: &str,
        _entry_epoch_ms: i64,
    ) -> Result<(), String> {
        Ok(())
    }
}

pub struct LedgerAuditChainSink {
    pub ledger: Arc<AuditLedgerService>,
}

#[tonic::async_trait]
impl AuditChainSink for LedgerAuditChainSink {
    async fn append_offline_order_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        tenant_id: TenantId,
        order_id: Uuid,
        canonical_payload_json: &str,
        entry_epoch_ms: i64,
    ) -> Result<(), String> {
        self.ledger
            .append_in_tx(
                tx,
                tenant_id,
                "OFFLINE_ORDER",
                order_id,
                canonical_payload_json,
                entry_epoch_ms,
            )
            .await
            .map(|_| ())
    }
}

/// قناة بث داخلية معزولة بـ `tenant_id` (جاهزة لاستقبال أحداث RabbitMQ لاحقاً في #16/#21).
#[derive(Clone)]
pub struct EventHub {
    kitchen_tx: broadcast::Sender<KitchenOrderEvent>,
    driver_tx: broadcast::Sender<DriverDispatchEvent>,
}

impl Default for EventHub {
    fn default() -> Self {
        let (kitchen_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let (driver_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Self {
            kitchen_tx,
            driver_tx,
        }
    }
}

impl EventHub {
    pub fn publish_kitchen(&self, event: KitchenOrderEvent) {
        let _ = self.kitchen_tx.send(event);
    }

    pub fn subscribe_kitchen(&self) -> broadcast::Receiver<KitchenOrderEvent> {
        self.kitchen_tx.subscribe()
    }

    pub fn publish_driver(&self, event: DriverDispatchEvent) {
        let _ = self.driver_tx.send(event);
    }

    pub fn subscribe_driver(&self) -> broadcast::Receiver<DriverDispatchEvent> {
        self.driver_tx.subscribe()
    }
}

fn authenticate_grpc_metadata(
    metadata: &MetadataMap,
    jwt_secret: Option<&str>,
    revocation: &dyn TokenRevocationStore,
    claimed_tenant_id: &str,
) -> Result<AuthenticatedUser, Status> {
    let secret = jwt_secret
        .filter(|s| s.len() >= crate::auth::MIN_JWT_SECRET_LEN)
        .ok_or_else(|| Status::internal("auth_not_configured"))?;

    let auth_header = metadata
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| Status::unauthenticated("missing authorization metadata"))?;

    let bearer = auth_header
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Status::unauthenticated("invalid authorization scheme"))?;

    // رفض refresh token تلقائياً لأن expected_type = TokenType::Access
    let user = verify_token(secret, bearer, TokenType::Access, revocation)
        .map_err(|_| Status::unauthenticated("invalid or expired access token"))?;

    let claimed = claimed_tenant_id.trim();
    if !claimed.is_empty() && claimed != user.tenant_id.to_string() {
        return Err(Status::permission_denied("tenant_id mismatch"));
    }

    Ok(user)
}

#[derive(Clone)]
pub struct OrderSyncSvc {
    pub state: AppState,
    pub audit_sink: Arc<dyn AuditChainSink>,
}

#[tonic::async_trait]
impl OrderSyncService for OrderSyncSvc {
    async fn sync_offline_orders(
        &self,
        request: Request<SyncOfflineOrdersRequest>,
    ) -> Result<Response<SyncOfflineOrdersResponse>, Status> {
        let user = authenticate_grpc_metadata(
            request.metadata(),
            self.state.config.jwt_secret.as_deref(),
            self.state.revocation.as_ref(),
            &request.get_ref().tenant_id,
        )?;
        let (allow_insecure, require_claim) = self
            .state
            .config
            .grpc
            .as_ref()
            .map(|g| (self.state.config.run_env == "local_dev" && g.allow_insecure_local, g.require_cert_tenant_claim))
            .unwrap_or((self.state.config.run_env == "local_dev", self.state.config.run_env != "local_dev"));
        cert_identity::verify_peer_cert_tenant(
            request.peer_certs().as_deref().map(|v| v.as_slice()),
            user.tenant_id.as_uuid(),
            allow_insecure,
            require_claim,
        )?;

        let req = request.into_inner();
        let device_id = req.device_id.trim().to_string();
        if device_id.is_empty() {
            return Err(Status::invalid_argument("device_id is required"));
        }
        if req.orders.len() > MAX_OFFLINE_SYNC_BATCH {
            return Err(Status::invalid_argument("batch size exceeds maximum limit (200)"));
        }

        let pool = self
            .state
            .pool
            .as_ref()
            .ok_or_else(|| Status::unavailable("database unavailable"))?;

        let mut tx = db::begin_tenant_tx(pool, user.tenant_id)
            .await
            .map_err(|_| Status::internal("transaction error"))?;

        // قفل رأس سلسلة الجهاز (FOR UPDATE) لمنع تشعّب المزامنة
        sqlx::query(
            "INSERT INTO device_sync_heads (tenant_id, device_id, last_seq, last_entry_hash) \
             VALUES ($1, $2, 0, $3) ON CONFLICT (tenant_id, device_id) DO NOTHING",
        )
        .bind(user.tenant_id.as_uuid())
        .bind(&device_id)
        .bind(GENESIS_HASH_HEX)
        .execute(&mut *tx)
        .await
        .map_err(|_| Status::internal("sync head init error"))?;

        let head_row = sqlx::query(
            "SELECT last_seq, last_entry_hash FROM device_sync_heads \
             WHERE tenant_id = $1 AND device_id = $2 FOR UPDATE",
        )
        .bind(user.tenant_id.as_uuid())
        .bind(&device_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| Status::internal("sync head lock error"))?;

        let mut last_seq: i64 = head_row
            .try_get("last_seq")
            .map_err(|_| Status::internal("sync head read error"))?;
        let mut last_hash: String = head_row
            .try_get::<String, _>("last_entry_hash")
            .map_err(|_| Status::internal("sync head read error"))?
            .trim()
            .to_string();

        let mut results = Vec::with_capacity(req.orders.len());
        let tenant_str = user.tenant_id.to_string();

        for item in req.orders {
            let Ok(idem_uuid) = Uuid::parse_str(item.idempotency_key.trim()) else {
                results.push(OfflineOrderSyncResult {
                    idempotency_key: item.idempotency_key,
                    local_seq: item.local_seq,
                    status: OfflineOrderSyncStatus::RejectedInvalid as i32,
                    reason: "invalid idempotency_key".to_string(),
                });
                continue;
            };

            let dup_exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM synced_offline_orders WHERE tenant_id = $1 AND idempotency_key = $2)",
            )
            .bind(user.tenant_id.as_uuid())
            .bind(idem_uuid)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| Status::internal("duplicate check error"))?;

            if dup_exists {
                results.push(OfflineOrderSyncResult {
                    idempotency_key: item.idempotency_key,
                    local_seq: item.local_seq,
                    status: OfflineOrderSyncStatus::DuplicateIgnored as i32,
                    reason: "already synced".to_string(),
                });
                continue;
            }

            let chain_ok = item.local_seq == last_seq + 1
                && verify_outbox_chain_item(
                    &tenant_str,
                    item.local_seq,
                    &item.idempotency_key,
                    &item.canonical_payload_json,
                    &item.payload_sha256,
                    &item.prev_hash,
                    &item.entry_hash,
                    &last_hash,
                );

            if !chain_ok {
                results.push(OfflineOrderSyncResult {
                    idempotency_key: item.idempotency_key,
                    local_seq: item.local_seq,
                    status: OfflineOrderSyncStatus::RejectedHashChainBroken as i32,
                    reason: "hash chain verification failed".to_string(),
                });
                continue;
            }

            let payload_val: serde_json::Value =
                match serde_json::from_str(&item.canonical_payload_json) {
                    Ok(v) => v,
                    Err(_) => {
                        results.push(OfflineOrderSyncResult {
                            idempotency_key: item.idempotency_key,
                            local_seq: item.local_seq,
                            status: OfflineOrderSyncStatus::RejectedInvalid as i32,
                            reason: "invalid payload json".to_string(),
                        });
                        continue;
                    }
                };

            let order_row_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO synced_offline_orders \
                 (id, tenant_id, device_id, idempotency_key, local_seq, invoice_number, payload_sha256, prev_hash, entry_hash, payload_json, total_amount) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::numeric)",
            )
            .bind(order_row_id)
            .bind(user.tenant_id.as_uuid())
            .bind(&device_id)
            .bind(idem_uuid)
            .bind(item.local_seq)
            .bind(item.invoice_number.trim())
            .bind(item.payload_sha256.trim().to_lowercase())
            .bind(item.prev_hash.trim().to_lowercase())
            .bind(item.entry_hash.trim().to_lowercase())
            .bind(payload_val)
            .bind(item.total_amount_decimal.trim())
            .execute(&mut *tx)
            .await
            .map_err(|_| Status::internal("failed to persist offline order"))?;

            last_seq = item.local_seq;
            last_hash = item.entry_hash.trim().to_lowercase();

            // إدراج سجل التدقيق التشفيري ذرياً داخل نفس معاملة الفاتورة
            self.audit_sink
                .append_offline_order_in_tx(
                    &mut tx,
                    user.tenant_id,
                    order_row_id,
                    &item.canonical_payload_json,
                    item.created_at_epoch_ms,
                )
                .await
                .map_err(|_| Status::internal("failed to append cryptographic audit entry"))?;

            results.push(OfflineOrderSyncResult {
                idempotency_key: item.idempotency_key,
                local_seq: item.local_seq,
                status: OfflineOrderSyncStatus::Accepted as i32,
                reason: "ok".to_string(),
            });
        }

        sqlx::query(
            "UPDATE device_sync_heads SET last_seq = $1, last_entry_hash = $2, updated_at = NOW() \
             WHERE tenant_id = $3 AND device_id = $4",
        )
        .bind(last_seq)
        .bind(&last_hash)
        .bind(user.tenant_id.as_uuid())
        .bind(&device_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| Status::internal("failed to update sync head"))?;

        tx.commit()
            .await
            .map_err(|_| Status::internal("failed to commit sync transaction"))?;

        Ok(Response::new(SyncOfflineOrdersResponse {
            results,
            last_accepted_seq: last_seq,
            last_entry_hash: last_hash,
        }))
    }
}

#[derive(Clone)]
pub struct KitchenStreamSvc {
    pub state: AppState,
    pub hub: EventHub,
}

type KitchenStream = Pin<Box<dyn Stream<Item = Result<KitchenOrderEvent, Status>> + Send>>;

#[tonic::async_trait]
impl KitchenStreamService for KitchenStreamSvc {
    type StreamKitchenOrdersStream = KitchenStream;

    async fn stream_kitchen_orders(
        &self,
        request: Request<StreamKitchenOrdersRequest>,
    ) -> Result<Response<Self::StreamKitchenOrdersStream>, Status> {
        let user = authenticate_grpc_metadata(
            request.metadata(),
            self.state.config.jwt_secret.as_deref(),
            self.state.revocation.as_ref(),
            &request.get_ref().tenant_id,
        )?;
        let (allow_insecure, require_claim) = self
            .state
            .config
            .grpc
            .as_ref()
            .map(|g| (self.state.config.run_env == "local_dev" && g.allow_insecure_local, g.require_cert_tenant_claim))
            .unwrap_or((self.state.config.run_env == "local_dev", self.state.config.run_env != "local_dev"));
        cert_identity::verify_peer_cert_tenant(
            request.peer_certs().as_deref().map(|v| v.as_slice()),
            user.tenant_id.as_uuid(),
            allow_insecure,
            require_claim,
        )?;
        let tenant_filter = user.tenant_id.to_string();
        let branch_filter = request.into_inner().branch_id.trim().to_string();

        let rx = self.hub.subscribe_kitchen();
        let stream = BroadcastStream::new(rx).filter_map(move |item| match item {
            Ok(ev)
                if ev.tenant_id == tenant_filter
                    && (branch_filter.is_empty() || ev.branch_id == branch_filter) =>
            {
                Some(Ok(ev))
            }
            _ => None,
        });
        Ok(Response::new(Box::pin(stream)))
    }
}

#[derive(Clone)]
pub struct DriverDispatchStreamSvc {
    pub state: AppState,
    pub hub: EventHub,
}

type DriverStream = Pin<Box<dyn Stream<Item = Result<DriverDispatchEvent, Status>> + Send>>;

#[tonic::async_trait]
impl DriverDispatchStreamService for DriverDispatchStreamSvc {
    type StreamDriverDispatchesStream = DriverStream;

    async fn stream_driver_dispatches(
        &self,
        request: Request<StreamDriverDispatchesRequest>,
    ) -> Result<Response<Self::StreamDriverDispatchesStream>, Status> {
        let user = authenticate_grpc_metadata(
            request.metadata(),
            self.state.config.jwt_secret.as_deref(),
            self.state.revocation.as_ref(),
            &request.get_ref().tenant_id,
        )?;
        let (allow_insecure, require_claim) = self
            .state
            .config
            .grpc
            .as_ref()
            .map(|g| (self.state.config.run_env == "local_dev" && g.allow_insecure_local, g.require_cert_tenant_claim))
            .unwrap_or((self.state.config.run_env == "local_dev", self.state.config.run_env != "local_dev"));
        cert_identity::verify_peer_cert_tenant(
            request.peer_certs().as_deref().map(|v| v.as_slice()),
            user.tenant_id.as_uuid(),
            allow_insecure,
            require_claim,
        )?;

        let is_driver = user.role.eq_ignore_ascii_case("DRIVER");
        let is_mgr = user.role.eq_ignore_ascii_case("MANAGER") || user.is_superdev;
        if !is_driver && !is_mgr {
            return Err(Status::permission_denied("driver or manager role required"));
        }

        let claimed_driver = request.into_inner().driver_id.trim().to_string();
        if is_driver && !is_mgr && !claimed_driver.is_empty() && claimed_driver != user.user_id.to_string() {
            return Err(Status::permission_denied("driver_id mismatch"));
        }

        let tenant_filter = user.tenant_id.to_string();
        let driver_filter = if is_driver && !is_mgr {
            user.user_id.to_string()
        } else {
            claimed_driver
        };

        let rx = self.hub.subscribe_driver();
        let stream = BroadcastStream::new(rx).filter_map(move |item| match item {
            Ok(ev)
                if ev.tenant_id == tenant_filter
                    && (driver_filter.is_empty()
                        || ev.driver_id.is_empty()
                        || ev.driver_id == driver_filter) =>
            {
                Some(Ok(ev))
            }
            _ => None,
        });
        Ok(Response::new(Box::pin(stream)))
    }
}

pub async fn serve_grpc(
    cfg: GrpcConfig,
    state: AppState,
    hub: EventHub,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let mut builder = Server::builder()
        .http2_keepalive_interval(Some(Duration::from_secs(30)))
        .concurrency_limit_per_connection(64);

    if !(state.config.run_env == "local_dev" && cfg.allow_insecure_local) {
        let tls = cfg.build_server_tls()?;
        builder = builder
            .tls_config(tls)
            .map_err(|_| "فشل تطبيق إعدادات mTLS على خادم gRPC.".to_string())?;
    }

    let audit_sink: Arc<dyn AuditChainSink> = match state.ledger.clone() {
        Some(ledger) => Arc::new(LedgerAuditChainSink { ledger }),
        None => Arc::new(NoopAuditChainSink),
    };
    let order_svc = OrderSyncServiceServer::new(OrderSyncSvc {
        state: state.clone(),
        audit_sink,
    })
    .max_decoding_message_size(cfg.max_decoding_bytes);

    let kitchen_svc = KitchenStreamServiceServer::new(KitchenStreamSvc {
        state: state.clone(),
        hub: hub.clone(),
    })
    .max_decoding_message_size(cfg.max_decoding_bytes);

    let driver_svc = DriverDispatchStreamServiceServer::new(DriverDispatchStreamSvc { state, hub })
        .max_decoding_message_size(cfg.max_decoding_bytes);

    builder
        .add_service(order_svc)
        .add_service(kitchen_svc)
        .add_service(driver_svc)
        .serve_with_shutdown(cfg.bind_addr, shutdown)
        .await
        .map_err(|_| "توقف خادم gRPC بسبب خطأ في النقل أو الربط.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{issue_token_pair, InMemoryRevocationStore, TokenType};
    use crate::config::AppConfig;
    use proto::kitchen_stream_service_client::KitchenStreamServiceClient;
    use proto::DriverDispatchEventType;
    use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
    use tokio::net::TcpListener;
    use tokio_stream::wrappers::TcpListenerStream;
    use tonic::transport::{Channel, ClientTlsConfig};

    const SECRET: &str = "0123456789abcdef0123456789abcdef_strong_secret";

    fn test_state() -> AppState {
        AppState::new(
            None,
            AppConfig {
                run_env: "local_dev".to_string(),
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                database_url: None,
                db_max_connections: 2,
                db_disable_prepared_cache: false,
                jwt_secret: Some(SECRET.to_string()),
                license_ed25519_public_key: None,
                superdev_master_passcode: None,
                cors_allowed_origins: vec![],
                openbao: None,
                grpc: None,
                delivery_qr: None,
            },
            None,
        )
    }

    fn make_ca_and_leaf(ca_cn: &str, leaf_san: &str) -> (String, String, String) {
        let mut ca_params = CertificateParams::new(vec![ca_cn.to_string()]).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_key = KeyPair::generate().unwrap();
        let ca_cert = ca_params.self_signed(&ca_key).unwrap();

        let leaf_params = CertificateParams::new(vec![leaf_san.to_string()]).unwrap();
        let leaf_key = KeyPair::generate().unwrap();
        let leaf_cert = leaf_params.signed_by(&leaf_key, &ca_cert, &ca_key).unwrap();
        (ca_cert.pem(), leaf_cert.pem(), leaf_key.serialize_pem())
    }

    #[test]
    fn grpc_mtls_config_fails_closed_outside_local_dev() {
        let cfg = GrpcConfig {
            bind_addr: "127.0.0.1:50051".parse().unwrap(),
            tls_cert_path: None,
            tls_key_path: None,
            client_ca_path: None,
            allow_insecure_local: true,
            require_cert_tenant_claim: false,
            max_decoding_bytes: DEFAULT_MAX_DECODING_BYTES,
        };
        assert!(cfg.validate("production").is_err());
        assert!(cfg.validate("staging").is_err());
        assert!(cfg.validate("local_dev").is_ok());
    }

    #[test]
    fn grpc_auth_rejects_missing_refresh_and_tenant_mismatch() {
        let rev = InMemoryRevocationStore::default();
        let uid = Uuid::new_v4();
        let tid = TenantId::new_v4();
        let (access, refresh) = issue_token_pair(SECRET, uid, tid, "CASHIER", false).unwrap();

        // 1) غياب JWT -> Unauthenticated
        let empty = MetadataMap::new();
        assert_eq!(
            authenticate_grpc_metadata(&empty, Some(SECRET), &rev, &tid.to_string())
                .unwrap_err()
                .code(),
            tonic::Code::Unauthenticated
        );

        // 2) استخدام refresh token -> Unauthenticated
        let mut ref_meta = MetadataMap::new();
        ref_meta.insert("authorization", format!("Bearer {refresh}").parse().unwrap());
        assert_eq!(
            authenticate_grpc_metadata(&ref_meta, Some(SECRET), &rev, &tid.to_string())
                .unwrap_err()
                .code(),
            tonic::Code::Unauthenticated
        );

        // 3) تباين tenant_id -> PermissionDenied
        let mut acc_meta = MetadataMap::new();
        acc_meta.insert("authorization", format!("Bearer {access}").parse().unwrap());
        let other_tid = TenantId::new_v4();
        assert_eq!(
            authenticate_grpc_metadata(&acc_meta, Some(SECRET), &rev, &other_tid.to_string())
                .unwrap_err()
                .code(),
            tonic::Code::PermissionDenied
        );

        // 4) تطابق تام -> Ok
        let ok_user =
            authenticate_grpc_metadata(&acc_meta, Some(SECRET), &rev, &tid.to_string()).unwrap();
        assert_eq!(ok_user.tenant_id, tid);
        let _ = TokenType::Access;
    }

    #[tokio::test]
    async fn mtls_handshake_enforces_client_ca_and_streams_isolate_tenants() {
        let (ca_pem, srv_cert_pem, srv_key_pem) = make_ca_and_leaf("RestoTestCA", "localhost");
        let (ca2_pem, cli_cert_pem, cli_key_pem) = make_ca_and_leaf("RestoTestCA", "localhost");
        let _ = ca2_pem;
        // Generate valid client cert signed by SAME CA using helper:
        let mut ca_params = CertificateParams::new(vec!["RestoSharedCA".to_string()]).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_key = KeyPair::generate().unwrap();
        let ca_cert = ca_params.self_signed(&ca_key).unwrap();

        let srv_cert = CertificateParams::new(vec!["localhost".to_string()])
            .unwrap()
            .signed_by(&KeyPair::generate().unwrap(), &ca_cert, &ca_key);
        drop(srv_cert);

        let srv_kp = KeyPair::generate().unwrap();
        let srv_c = CertificateParams::new(vec!["localhost".to_string()])
            .unwrap()
            .signed_by(&srv_kp, &ca_cert, &ca_key)
            .unwrap();
        let tid_a = TenantId::new_v4();
        let tid_b = TenantId::new_v4();
        let cli_kp = KeyPair::generate().unwrap();
        let cli_c = CertificateParams::new(vec![format!("tenant-{tid_a}")])
            .unwrap()
            .signed_by(&cli_kp, &ca_cert, &ca_key)
            .unwrap();
        let (_, bad_cli_c, bad_cli_kp) = make_ca_and_leaf("UntrustedCA", "evil-client");

        let tls_cfg = ServerTlsConfig::new()
            .identity(Identity::from_pem(srv_c.pem(), srv_kp.serialize_pem()))
            .client_ca_root(Certificate::from_pem(ca_cert.pem()));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = test_state();
        let hub = EventHub::default();
        let hub_clone = hub.clone();

        tokio::spawn(async move {
            let _ = Server::builder()
                .tls_config(tls_cfg)
                .unwrap()
                .add_service(KitchenStreamServiceServer::new(KitchenStreamSvc {
                    state,
                    hub: hub_clone,
                }))
                .serve_with_incoming(TcpListenerStream::new(listener))
                .await;
        });

        let endpoint_url = format!("https://127.0.0.1:{}", addr.port());

        // 1) عميل موثوق بشهادة من CA ينجح ويستقبل أحداث مستأجره فقط
        let valid_tls = ClientTlsConfig::new()
            .domain_name("localhost")
            .ca_certificate(Certificate::from_pem(ca_cert.pem()))
            .identity(Identity::from_pem(cli_c.pem(), cli_kp.serialize_pem()));
        let channel = Channel::from_shared(endpoint_url.clone())
            .unwrap()
            .tls_config(valid_tls)
            .unwrap()
            .connect()
            .await
            .expect("valid mTLS client should connect");

        let mut client = KitchenStreamServiceClient::new(channel);
        let (access_a, _) = issue_token_pair(SECRET, Uuid::new_v4(), tid_a, "MANAGER", false).unwrap();

        let mut req = Request::new(StreamKitchenOrdersRequest {
            tenant_id: tid_a.to_string(),
            branch_id: "".to_string(),
        });
        req.metadata_mut()
            .insert("authorization", format!("Bearer {access_a}").parse().unwrap());
        let mut stream = client.stream_kitchen_orders(req).await.unwrap().into_inner();

        // إرسال حدث لمستأجر B (يجب ألا يصل) ثم حدث لمستأجر A (يجب أن يصل)
        hub.publish_kitchen(KitchenOrderEvent {
            tenant_id: tid_b.to_string(),
            branch_id: "b1".to_string(),
            order_ref: "ORD-B".to_string(),
            status: 1,
            summary: "Secret B".to_string(),
            event_epoch_ms: 1,
        });
        hub.publish_kitchen(KitchenOrderEvent {
            tenant_id: tid_a.to_string(),
            branch_id: "a1".to_string(),
            order_ref: "ORD-A".to_string(),
            status: 1,
            summary: "Allowed A".to_string(),
            event_epoch_ms: 2,
        });
        let received = tokio::time::timeout(Duration::from_secs(2), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(received.order_ref, "ORD-A");

        // 2) عميل بشهادة من CA غير موثوق يُرفض عند المصافحة/أول طلب TLS 1.3
        let bad_tls = ClientTlsConfig::new()
            .domain_name("localhost")
            .ca_certificate(Certificate::from_pem(ca_cert.pem()))
            .identity(Identity::from_pem(bad_cli_c, bad_cli_kp));
        let bad_rejected = match Channel::from_shared(endpoint_url.clone())
            .unwrap()
            .tls_config(bad_tls)
            .unwrap()
            .connect()
            .await
        {
            Err(_) => true,
            Ok(ch) => {
                let mut c = KitchenStreamServiceClient::new(ch);
                let mut r = Request::new(StreamKitchenOrdersRequest {
                    tenant_id: tid_a.to_string(),
                    branch_id: "".to_string(),
                });
                r.metadata_mut()
                    .insert("authorization", format!("Bearer {access_a}").parse().unwrap());
                c.stream_kitchen_orders(r).await.is_err()
            }
        };
        assert!(bad_rejected, "client with untrusted CA cert must be rejected");

        // 3) عميل بدون شهادة عميل يُرفض
        let no_cert_tls = ClientTlsConfig::new()
            .domain_name("localhost")
            .ca_certificate(Certificate::from_pem(ca_cert.pem()));
        let no_cert_rejected = match Channel::from_shared(endpoint_url)
            .unwrap()
            .tls_config(no_cert_tls)
            .unwrap()
            .connect()
            .await
        {
            Err(_) => true,
            Ok(ch) => {
                let mut c = KitchenStreamServiceClient::new(ch);
                let mut r = Request::new(StreamKitchenOrdersRequest {
                    tenant_id: tid_a.to_string(),
                    branch_id: "".to_string(),
                });
                r.metadata_mut()
                    .insert("authorization", format!("Bearer {access_a}").parse().unwrap());
                c.stream_kitchen_orders(r).await.is_err()
            }
        };
        assert!(no_cert_rejected, "client without cert must be rejected");

        // 4) تأكيد خلو DriverDispatchEvent (ORDER_READY) من بيانات العميل الحساسة
        let ev = DriverDispatchEvent {
            tenant_id: tid_a.to_string(),
            driver_id: "".to_string(),
            event_type: DriverDispatchEventType::OrderReady as i32,
            order_ref: "ORD-READY-1".to_string(),
            branch_name: "Main".to_string(),
            approx_area: "Downtown".to_string(),
            approx_distance_km: "2.3".to_string(),
            delivery_fee_decimal: "5.00".to_string(),
            event_epoch_ms: 3,
        };
        let dbg = format!("{ev:?}").to_lowercase();
        assert!(!dbg.contains("phone") && !dbg.contains("lat") && !dbg.contains("lng"));

        let _ = (ca_pem, srv_cert_pem, srv_key_pem, cli_cert_pem, cli_key_pem);
    }
}
