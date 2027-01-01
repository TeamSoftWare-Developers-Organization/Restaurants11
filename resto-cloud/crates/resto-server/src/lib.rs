pub mod config;
pub mod db;
pub mod error;

use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::config::AppConfig;
use crate::error::AppError;

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024; // 2 MB
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const HEALTH_DB_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct AppState {
    pub pool: Option<PgPool>,
    pub config: AppConfig,
}

async fn health_live() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "resto-cloud"
    }))
}

async fn health_ready(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let Some(pool) = state.pool.as_ref() else {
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

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health/live", get(health_live))
        .route("/health/ready", get(health_ready))
        .with_state(state)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(TraceLayer::new_for_http())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn test_state() -> AppState {
        AppState {
            pool: None,
            config: AppConfig {
                run_env: "test".to_string(),
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                database_url: None,
                db_max_connections: 2,
                db_disable_prepared_cache: false,
            },
        }
    }

    #[tokio::test]
    async fn health_live_returns_200() {
        let app = build_router(test_state());
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/health/live")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn health_ready_returns_503_without_db() {
        let app = build_router(test_state());
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/health/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
