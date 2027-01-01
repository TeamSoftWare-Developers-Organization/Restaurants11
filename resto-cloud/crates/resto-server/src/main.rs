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
    let grpc_cfg = config.grpc.clone();
    let ledger = match (&pool, &openbao) {
        (Some(p), Some(bao)) => Some(Arc::new(resto_server::ledger::AuditLedgerService::new(
            p.clone(),
            Arc::new(resto_server::ledger::OpenBaoAuditSigner::new(bao.clone())),
        ))),
        _ => None,
    };
    let subscriptions = pool.as_ref().map(|p| {
        Arc::new(resto_server::subscription::SubscriptionService::new(
            p.clone(),
            ledger.clone(),
        ))
    });
    let write_guard = pool.as_ref().map(|p| {
        Arc::new(resto_server::subscription::PgSubscriptionWriteGuard::new(
            p.clone(),
        )) as Arc<dyn resto_server::subscription::SubscriptionWriteGuard>
    });
    let loyalty = pool.as_ref().map(|p| {
        Arc::new(resto_server::loyalty::LoyaltyService::new(
            p.clone(),
            ledger.clone(),
        ))
    });
    let qr_signer = config
        .delivery_qr
        .clone()
        .map(|c| Arc::new(resto_server::delivery::qr::DeliveryQrSigner::new(c)));
    let delivery = pool.as_ref().map(|p| {
        let mut svc = resto_server::delivery::DeliveryService::new(
            p.clone(),
            None,
            ledger.clone(),
            None,
        );
        svc.qr_signer = qr_signer;
        svc.loyalty_consumer = loyalty.clone().map(|l| l as Arc<dyn resto_server::loyalty::LoyaltyEventConsumer>);
        Arc::new(svc)
    });
    let mut state = AppState::new(pool, config, openbao);
    state.ledger = ledger;
    state.subscriptions = subscriptions;
    state.write_guard = write_guard;
    state.loyalty = loyalty;
    state.delivery = delivery;
    let app = build_router(state.clone());

    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(_) => {
            tracing::error!(bind_addr = %bind_addr, "failed to bind TCP listener");
            std::process::exit(1);
        }
    };

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let mut http_rx = shutdown_rx.clone();
    let http_fut = axum::serve(listener, app).with_graceful_shutdown(async move {
        let _ = http_rx.changed().await;
    });

    if let Some(grpc_cfg) = grpc_cfg {
        tracing::info!(grpc_bind_addr = %grpc_cfg.bind_addr, "starting Tonic gRPC server");
        let hub = resto_server::grpc::EventHub::default();
        let mut grpc_rx = shutdown_rx;
        let grpc_fut = resto_server::grpc::serve_grpc(grpc_cfg, state, hub, async move {
            let _ = grpc_rx.changed().await;
        });

        let (http_res, grpc_res) = tokio::join!(http_fut, grpc_fut);
        if let Err(err) = http_res {
            tracing::error!(reason = %err, "HTTP server exited with error");
        }
        if let Err(err) = grpc_res {
            tracing::error!(reason = %err, "gRPC server exited with error");
        }
    } else {
        http_fut.await.expect("server exited with error");
    }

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
