pub mod auth;
pub mod config;
pub mod db;
pub mod delivery;
pub mod error;
pub mod graphql;
pub mod grpc;
pub mod ledger;
pub mod loyalty;
pub mod openbao;
pub mod subscription;

use std::sync::Arc;
use std::time::Duration;

use async_graphql::http::GraphiQLSource;
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderMap, HeaderValue, Method};
use axum::response::{Html, IntoResponse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::auth::{verify_token, InMemoryRevocationStore, TokenRevocationStore, TokenType};
use crate::config::AppConfig;
use crate::error::AppError;
use crate::graphql::{build_schema, AppSchema};
use crate::delivery::DeliveryService;
use crate::ledger::AuditLedgerService;
use crate::loyalty::LoyaltyService;
use crate::openbao::OpenBaoClient;
use crate::subscription::{SubscriptionService, SubscriptionWriteGuard};

const MAX_GRAPHQL_BODY_BYTES: usize = 512 * 1024; // 512 KB
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const HEALTH_DB_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct AppState {
    pub pool: Option<PgPool>,
    pub config: AppConfig,
    pub revocation: Arc<dyn TokenRevocationStore>,
    pub openbao: Option<Arc<OpenBaoClient>>,
    pub ledger: Option<Arc<AuditLedgerService>>,
    pub subscriptions: Option<Arc<SubscriptionService>>,
    pub write_guard: Option<Arc<dyn SubscriptionWriteGuard>>,
    pub loyalty: Option<Arc<LoyaltyService>>,
    pub delivery: Option<Arc<DeliveryService>>,
}

impl AppState {
    pub fn new(
        pool: Option<PgPool>,
        config: AppConfig,
        openbao: Option<Arc<OpenBaoClient>>,
    ) -> Self {
        Self {
            pool,
            config,
            revocation: Arc::new(InMemoryRevocationStore::default()),
            openbao,
            ledger: None,
            subscriptions: None,
            write_guard: None,
            loyalty: None,
            delivery: None,
        }
    }
}

#[derive(Clone)]
struct GqlRouterState {
    app: AppState,
    schema: AppSchema,
}

async fn health_live() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "resto-cloud"
    }))
}

async fn health_ready(State(state): State<GqlRouterState>) -> Result<Json<Value>, AppError> {
    let Some(pool) = state.app.pool.as_ref() else {
        return Err(AppError::ServiceUnavailable);
    };

    if db::ping_db(pool, HEALTH_DB_TIMEOUT).await.is_err() {
        return Err(AppError::ServiceUnavailable);
    }

    Ok(Json(json!({
        "status": "ready",
        "database": "connected"
    })))
}

async fn graphql_handler(
    State(state): State<GqlRouterState>,
    headers: HeaderMap,
    req: GraphQLRequest,
) -> GraphQLResponse {
    let mut gql_req = req.into_inner();

    if let Some(auth_val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth_val.strip_prefix("Bearer ") {
            if let Some(secret) = state.app.config.jwt_secret.as_deref() {
                if let Ok(user) = verify_token(
                    secret,
                    bearer,
                    TokenType::Access,
                    state.app.revocation.as_ref(),
                ) {
                    gql_req = gql_req.data(user);
                }
            }
        }
    }

    state.schema.execute(gql_req).await.into()
}

async fn graphiql() -> impl IntoResponse {
    Html(GraphiQLSource::build().endpoint("/graphql").finish())
}

fn build_cors_layer(origins: &[String]) -> CorsLayer {
    let parsed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| o.parse::<HeaderValue>().ok())
        .collect();

    let allow_origin = AllowOrigin::list(parsed);
    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .allow_credentials(true)
}

pub fn build_router(state: AppState) -> Router {
    let schema = build_schema(state.clone());
    let is_local_dev = state.config.run_env == "local_dev";
    let cors = build_cors_layer(&state.config.cors_allowed_origins);
    let router_state = GqlRouterState { app: state, schema };

    let gql_route = post(graphql_handler).layer(DefaultBodyLimit::max(MAX_GRAPHQL_BODY_BYTES));
    let mut router = Router::new()
        .route("/health/live", get(health_live))
        .route("/health/ready", get(health_ready))
        .route("/graphql", gql_route);

    if is_local_dev {
        router = router.route("/graphiql", get(graphiql));
    }

    // تسجيل الطلبات دون تسجيل ترويسات Authorization أو Cookie أو أجسام الطلبات
    let trace_layer = TraceLayer::new_for_http().make_span_with(|req: &axum::http::Request<_>| {
        tracing::info_span!(
            "http_request",
            method = %req.method(),
            path = %req.uri().path()
        )
    });

    router
        .with_state(router_state)
        .layer(cors)
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(trace_layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthenticatedUser;
    use crate::openbao::OpenBaoConfig;
    use async_graphql::Request as GqlRequest;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use ed25519_dalek::{Signer, SigningKey};
    use resto_core::license::parse_and_verify_rs2_token;
    use resto_core::TenantId;
    use tokio::net::TcpListener;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn test_state(run_env: &str) -> AppState {
        AppState::new(
            None,
            AppConfig {
                run_env: run_env.to_string(),
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                database_url: None,
                db_max_connections: 2,
                db_disable_prepared_cache: false,
                jwt_secret: Some("0123456789abcdef0123456789abcdef_strong_secret".to_string()),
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

    #[tokio::test]
    async fn health_live_and_ready() {
        let app = build_router(test_state("production"));
        let live = app
            .clone()
            .oneshot(Request::builder().uri("/health/live").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(live.status(), StatusCode::OK);

        let ready = app
            .oneshot(Request::builder().uri("/health/ready").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn graphql_disables_introspection_and_enforces_limits_and_rbac() {
        let schema = build_schema(test_state("production"));

        // 1) تعطيل Introspection في وضع الإنتاج (async-graphql يرجع خطأ أو __schema = null)
        let intro = schema.execute("{ __schema { types { name } } }").await;
        let intro_json = intro.data.into_json().unwrap_or(serde_json::Value::Null);
        let schema_leaked = intro_json
            .get("__schema")
            .map(|v| !v.is_null())
            .unwrap_or(false);
        assert!(
            !intro.errors.is_empty() || !schema_leaked,
            "introspection must be disabled in production: {intro_json}"
        );

        // 2) رفض استعلام يتجاوز limit_depth (6)
        let deep = schema
            .execute("{ a { b { c { d { e { f { g { h } } } } } } } }")
            .await;
        assert!(!deep.errors.is_empty());

        // 3) رفض الوصول بدون مصادقة إلى me وtenantSettings وupdateTenantSettings وsuperdevIssueLicense
        for q in [
            "{ me { userId } }",
            "{ tenantSettings { currency } }",
            "{ subscriptionPlans { code } }",
            "{ subscriptionStatus { status } }",
            "{ mySubscriptionPayments { id } }",
            r#"{ superdevSubscriptionPayments(status: "PENDING") { id } }"#,
            r#"{ verifyAuditChain(fromSeq: 1, toSeq: 10) { valid } }"#,
            r#"{ dailyMerkleRoot(anchorDate: "2027-01-01") { merkleRoot } }"#,
            r#"mutation { updateTenantSettings(currency: "USD", timezone: "UTC") { currency } }"#,
            r#"mutation { superdevIssueLicense(input: { machineId: "M1", tenantId: "T1" }) }"#,
            r#"mutation { computeDailyMerkleRoot(anchorDate: "2027-01-01") { merkleRoot } }"#,
            r#"mutation { submitBankTransferPayment(planCode: "PRO", bankName: "Jumhouria", transferReference: "TRX-1001") }"#,
            r#"mutation { superdevRecordCashPayment(tenantId: "00000000-0000-0000-0000-000000000001", planCode: "PRO") }"#,
            r#"mutation { superdevApprovePayment(paymentId: "00000000-0000-0000-0000-000000000001") }"#,
            r#"mutation { superdevRejectPayment(paymentId: "00000000-0000-0000-0000-000000000001", note: "bad") }"#,
            r#"mutation { superdevSweepSubscriptions }"#,
        ] {
            let resp = schema.execute(q).await;
            assert!(!resp.errors.is_empty(), "expected auth error for {q}");
        }

        // 4) رفض مستخدم cashier عند استدعاء superdevIssueLicense أو updateTenantSettings
        let cashier = AuthenticatedUser {
            user_id: Uuid::new_v4(),
            tenant_id: TenantId::new_v4(),
            role: "CASHIER".to_string(),
            is_superdev: false,
            jti: Uuid::new_v4(),
        };
        let deny_update = schema
            .execute(
                GqlRequest::new(
                    r#"mutation { updateTenantSettings(currency: "USD", timezone: "UTC") { currency } }"#,
                )
                .data(cashier.clone()),
            )
            .await;
        assert!(!deny_update.errors.is_empty());

        let deny_issue = schema
            .execute(
                GqlRequest::new(
                    r#"mutation { superdevIssueLicense(input: { machineId: "M1", tenantId: "T1" }) }"#,
                )
                .data(cashier),
            )
            .await;
        assert!(!deny_issue.errors.is_empty());
    }

    #[tokio::test]
    async fn graphql_superdev_issue_license_produces_verifiable_rs2_token() {
        let sk = SigningKey::from_bytes(&[12u8; 32]);
        let pub_b64 = STANDARD.encode(sk.verifying_key().to_bytes());
        let sk_clone = sk.clone();

        let mock_bao = Router::new()
            .route(
                "/v1/auth/approle/login",
                post(|| async {
                    Json(json!({ "auth": { "client_token": "tok-1", "lease_duration": 3600 } }))
                }),
            )
            .route(
                "/v1/transit/sign/restoerp-license",
                post(move |Json(body): Json<Value>| {
                    let sk_inner = sk_clone.clone();
                    async move {
                        let input = body.get("input").and_then(|v| v.as_str()).unwrap_or("");
                        let bytes = STANDARD.decode(input).unwrap_or_default();
                        let sig = sk_inner.sign(&bytes);
                        Json(json!({
                            "data": { "signature": format!("vault:v1:{}", STANDARD.encode(sig.to_bytes())) }
                        }))
                    }
                }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock_bao).await;
        });

        let bao_client = Arc::new(
            OpenBaoClient::new(OpenBaoConfig {
                addr: format!("http://{addr}"),
                role_id: "r".to_string(),
                secret_id: "s".to_string(),
                transit_key: "restoerp-license".to_string(),
                audit_transit_key: "restoerp-audit".to_string(),
            })
            .unwrap(),
        );

        let mut st = test_state("production");
        st.openbao = Some(bao_client);
        let schema = build_schema(st);

        let dev = AuthenticatedUser {
            user_id: Uuid::new_v4(),
            tenant_id: TenantId::new_v4(),
            role: "MANAGER".to_string(),
            is_superdev: true,
            jti: Uuid::new_v4(),
        };

        let resp = schema
            .execute(
                GqlRequest::new(
                    r#"mutation { superdevIssueLicense(input: { machineId: "E165-594A-81A8-FF6F", tenantId: "tenant-99", tier: "LIFETIME" }) }"#,
                )
                .data(dev),
            )
            .await;
        assert!(resp.errors.is_empty(), "errors: {:?}", resp.errors);
        let token = resp.data.into_json().unwrap()["superdevIssueLicense"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(token.starts_with("RS2."));

        let verified = parse_and_verify_rs2_token(&token, &pub_b64).expect("rs2 verifies");
        assert_eq!(verified.tenant_id, "tenant-99");
        assert_eq!(verified.machine_id, "E165-594A-81A8-FF6F");
    }

    struct AlwaysSuspendedGuard;

    impl SubscriptionWriteGuard for AlwaysSuspendedGuard {
        fn ensure_write_allowed<'a>(
            &'a self,
            _tenant_id: TenantId,
            _now_utc: chrono::DateTime<chrono::Utc>,
        ) -> crate::subscription::BoxFuture<'a, Result<(), crate::subscription::SubscriptionError>> {
            Box::pin(async { Err(crate::subscription::SubscriptionError::Suspended) })
        }
    }

    #[tokio::test]
    async fn suspended_write_guard_blocks_mutations_and_rbac_protects_superdev_subs() {
        let mut st = test_state("production");
        st.write_guard = Some(Arc::new(AlwaysSuspendedGuard));
        let schema = build_schema(st);

        let manager = AuthenticatedUser {
            user_id: Uuid::new_v4(),
            tenant_id: TenantId::new_v4(),
            role: "MANAGER".to_string(),
            is_superdev: false,
            jti: Uuid::new_v4(),
        };

        // 1) حارس الكتابة يمنع updateTenantSettings عند SUSPENDED
        let blocked = schema
            .execute(
                GqlRequest::new(
                    r#"mutation { updateTenantSettings(currency: "USD", timezone: "UTC") { currency } }"#,
                )
                .data(manager.clone()),
            )
            .await;
        assert!(!blocked.errors.is_empty());
        assert!(blocked.errors[0].message.contains("القراءة فقط"));

        // 2) MANAGER يُرفض على مسارات superdev*
        for q in [
            r#"{ superdevSubscriptionPayments { id } }"#,
            r#"mutation { superdevRecordCashPayment(tenantId: "00000000-0000-0000-0000-000000000001", planCode: "PRO") }"#,
            r#"mutation { superdevApprovePayment(paymentId: "00000000-0000-0000-0000-000000000001") }"#,
            r#"mutation { superdevRejectPayment(paymentId: "00000000-0000-0000-0000-000000000001", note: "x") }"#,
            r#"mutation { superdevSweepSubscriptions }"#,
            r#"mutation { superdevProcessOrderDeliveredLoyalty(input: { eventId: "00000000-0000-0000-0000-000000000001", idempotencyKey: "00000000-0000-0000-0000-000000000002", tenantId: "00000000-0000-0000-0000-000000000003", orderId: "00000000-0000-0000-0000-000000000004", orderSubtotalMinor: 1000, deliveryFeeMinor: 0, currencyMinorFactor: 100, occurredAtEpochMs: 1735747200000 }) }"#,
        ] {
            let resp = schema.execute(GqlRequest::new(q).data(manager.clone())).await;
            assert!(!resp.errors.is_empty(), "manager must be denied on {q}");
        }

        // 3) DRIVER ممنوع من قراءة أرصدة وهواتف العملاء في الولاء
        let driver = AuthenticatedUser {
            user_id: Uuid::new_v4(),
            tenant_id: TenantId::new_v4(),
            role: "DRIVER".to_string(),
            is_superdev: false,
            jti: Uuid::new_v4(),
        };
        for q in [
            r#"{ customerLoyaltyAccount(phone: "0911234567") { id } }"#,
            r#"{ loyaltyTransactions(accountId: "00000000-0000-0000-0000-000000000001") { id } }"#,
            r#"mutation { releaseDeliveryLock(orderId: "00000000-0000-0000-0000-000000000001", reason: "x") }"#,
            r#"mutation { settleDriverCustody(driverId: "00000000-0000-0000-0000-000000000001", custodyItemIds: ["00000000-0000-0000-0000-000000000002"], actualCashReceived: "10.00", settlementMode: "GROSS_COD", treasuryReceiptNo: "RCP-1") { id } }"#,
            r#"mutation { issueDeliveryPickupQr(orderId: "00000000-0000-0000-0000-000000000001") { qrToken } }"#,
            r#"mutation { rotateDeliveryPickupQr(orderId: "00000000-0000-0000-0000-000000000001", reason: "lost") { qrToken } }"#,
        ] {
            let resp = schema.execute(GqlRequest::new(q).data(driver.clone())).await;
            assert!(!resp.errors.is_empty(), "driver must be denied on {q}");
        }

        // 4) CASHIER ممنوع من claimDeliveryOrder وupsertLoyaltyProgram وscan/complete delivery
        let cashier = AuthenticatedUser {
            user_id: Uuid::new_v4(),
            tenant_id: TenantId::new_v4(),
            role: "CASHIER".to_string(),
            is_superdev: false,
            jti: Uuid::new_v4(),
        };
        for q in [
            r#"mutation { claimDeliveryOrder(orderId: "00000000-0000-0000-0000-000000000001") { orderId } }"#,
            r#"mutation { scanDeliveryPickupQr(orderId: "00000000-0000-0000-0000-000000000001", qrToken: "RQR1.x") { orderId } }"#,
            r#"mutation { completeDeliveryOrder(orderId: "00000000-0000-0000-0000-000000000001") { status } }"#,
            r#"mutation { upsertLoyaltyProgram(isActive: true, pointsPerCurrencyUnit: 1, pointRedemptionValueMinor: 10, earnOnDeliveryFee: false, minRedeemPoints: 100, maxRedeemPercent: 50, maxPointsPerOrder: 10000, maxManualAdjustmentAbs: 5000, silverThreshold: 500, goldThreshold: 2000, platinumThreshold: 5000) { isActive } }"#,
        ] {
            let resp = schema.execute(GqlRequest::new(q).data(cashier.clone())).await;
            assert!(!resp.errors.is_empty(), "cashier must be denied on {q}");
        }
    }
}
