use std::sync::Arc;

use resto_server::config::AppConfig;
use resto_server::openbao::OpenBaoClient;
use resto_server::{build_router, db, AppState};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,resto_server=debug"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_current_span(false)
        .init();

    let config = match AppConfig::from_env() {
        Ok(cfg) => cfg,
        Err(msg) => {
            tracing::error!(reason = %msg, "invalid configuration");
            std::process::exit(1);
        }
    };

    tracing::info!(
        run_env = %config.run_env,
        bind_addr = %config.bind_addr,
        db_max_connections = config.db_max_connections,
        db_disable_prepared_cache = config.db_disable_prepared_cache,
        openbao_configured = config.openbao.is_some(),
        "starting resto-cloud server"
    );

    let pool = if config.database_url.is_some() {
        match db::create_pg_pool(&config).await {
            Ok(p) => {
                tracing::info!("connected to PostgreSQL pool");
                Some(p)
            }
            Err(_) => {
                tracing::error!("failed to initialize PostgreSQL pool");
                if config.run_env == "production" {
                    std::process::exit(1);
                }
                None
            }
        }
    } else {
        None
    };

    let openbao = if let Some(ref bao_cfg) = config.openbao {
        match OpenBaoClient::new(bao_cfg.clone()) {
            Ok(c) => Some(Arc::new(c)),
            Err(err) => {
                tracing::error!(reason = %err, "failed to initialize OpenBao client");
                if config.run_env == "production" {
                    std::process::exit(1);
                }
                None
            }
        }
    } else {
        None
    };

    let bind_addr = config.bind_addr;
    let state = AppState::new(pool, config, openbao);
    let app = build_router(state);

    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(_) => {
            tracing::error!(bind_addr = %bind_addr, "failed to bind TCP listener");
            std::process::exit(1);
        }
    };

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server exited with error");

    tracing::info!("resto-cloud server shut down gracefully");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
