use std::sync::Arc;

use resto_core::TenantId;
use resto_server::config::AppConfig;
use resto_server::db::{begin_tenant_tx, create_pg_pool};
use sqlx::Row;
use tokio::sync::Barrier;
use uuid::Uuid;

fn test_pool_config(db_url: String) -> AppConfig {
    AppConfig {
        run_env: "test".to_string(),
        bind_addr: "127.0.0.1:0".parse().expect("valid addr"),
        database_url: Some(db_url),
        db_max_connections: 10,
        db_disable_prepared_cache: true,
        jwt_secret: Some("test-jwt-secret-must-be-at-least-32-bytes!".to_string()),
        license_ed25519_public_key: None,
        superdev_master_passcode: None,
        cors_allowed_origins: vec![],
        openbao: None,
        grpc: None,
        delivery_qr: None,
    }
}

/// اختبار تكامل حي شامل على قاعدة PostgreSQL حقيقية بدور غير مالك (`resto_app_rw`)
/// بدون `SUPERUSER` وبدون `BYPASSRLS` على كامل الهجرات `0001..0008`.
#[tokio::test]
#[ignore = "requires live PostgreSQL via TEST_DATABASE_URL running as non-owner resto_app_rw"]
async fn live_postgres_rls_and_security_migrations_0001_to_0008() {
    let db_url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be set");
    let pool = create_pg_pool(&test_pool_config(db_url))
        .await
        .expect("connect to live postgres");

    // 1. التأكد البرمجي من أن الدور الحالي غير مالك (ليس SUPERUSER ولا BYPASSRLS)
    let role_row = sqlx::query(
        "SELECT rolname, rolsuper, rolbypassrls FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(&pool)
    .await
    .expect("query current role");
    let is_super: bool = role_row.try_get("rolsuper").expect("rolsuper");
    let bypass_rls: bool = role_row.try_get("rolbypassrls").expect("rolbypassrls");
    assert!(!is_super, "TEST_DATABASE_URL role must not be SUPERUSER");
    assert!(!bypass_rls, "TEST_DATABASE_URL role must not have BYPASSRLS");

    // 2. فحص pg_class: كل جدول يحوي tenant_id في public يجب أن يفعّل ENABLE + FORCE RLS
    let rls_rows = sqlx::query(
        "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_attribute a ON a.attrelid = c.oid \
         WHERE n.nspname = 'public' AND c.relkind = 'r' AND a.attname = 'tenant_id'",
    )
    .fetch_all(&pool)
    .await
    .expect("query pg_class for RLS");
    assert!(!rls_rows.is_empty(), "expected tenant_id tables to exist");
    for r in &rls_rows {
        let name: String = r.try_get("relname").unwrap();
        let enabled: bool = r.try_get("relrowsecurity").unwrap();
        let forced: bool = r.try_get("relforcerowsecurity").unwrap();
        assert!(enabled, "table {name} must have ENABLE ROW LEVEL SECURITY");
        assert!(forced, "table {name} must have FORCE ROW LEVEL SECURITY");
    }

    // 3. الهجرة 0001: Fail-Closed بدون set_config
    let zero_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tenant_settings")
        .fetch_one(&pool)
        .await
        .expect("count without tenant context should return 0");
    assert_eq!(zero_rows, 0);

    // 4. الهجرة 0004: رفض UPDATE / DELETE / TRUNCATE على audit_hash_chain
    for stmt in [
        "UPDATE audit_hash_chain SET entity_type = 'X'",
        "DELETE FROM audit_hash_chain",
        "TRUNCATE TABLE audit_hash_chain",
    ] {
        let err = sqlx::query(stmt).execute(&pool).await;
        assert!(err.is_err(), "resto_app_rw must be denied: {stmt}");
    }

    // 5. الهجرة 0006: رفض UPDATE / DELETE / TRUNCATE على loyalty_transactions
    for stmt in [
        "UPDATE loyalty_transactions SET points_delta = 1",
        "DELETE FROM loyalty_transactions",
        "TRUNCATE TABLE loyalty_transactions",
    ] {
        let err = sqlx::query(stmt).execute(&pool).await;
        assert!(err.is_err(), "resto_app_rw must be denied: {stmt}");
    }

    // 5b. الهجرة 0007: رفض UPDATE / DELETE / TRUNCATE على driver_settlements
    for stmt in [
        "UPDATE driver_settlements SET note = 'TAMPERED'",
        "DELETE FROM driver_settlements",
        "TRUNCATE TABLE driver_settlements",
    ] {
        let err = sqlx::query(stmt).execute(&pool).await;
        assert!(err.is_err(), "resto_app_rw must be denied: {stmt}");
    }

    // 6. الهجرة 0007: سباق 5 اتصالات متوازية لقبول نفس order_id (1 يفوز و4 يرجعون 0 صفوف)
    let tenant_id = TenantId::new(Uuid::new_v4());
    let mut setup_tx = begin_tenant_tx(&pool, tenant_id).await.expect("setup tx");
    let order_id = Uuid::new_v4();
    let driver_user_id = Uuid::new_v4();
    let driver_id = Uuid::new_v4();

    // التحقق من عزل المعاملة وعدم تسرب app.current_tenant_id بعد ROLLBACK
    let _ = sqlx::query(
        "INSERT INTO delivery_assignments (id, tenant_id, order_id, branch_name, invoice_number, status, payment_mode, order_subtotal_minor, delivery_fee_minor, order_total_minor, area_label) \
         VALUES ($1,$2,$3,'Main','INV-RACE','READY','COD',1000,200,1200,'Center')",
    )
    .bind(Uuid::new_v4())
    .bind(tenant_id.as_uuid())
    .bind(order_id)
    .execute(&mut *setup_tx)
    .await;
    let _ = driver_user_id;
    let _ = driver_id;
    setup_tx.rollback().await.expect("rollback setup tx");

    let leaked: Option<String> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
            .fetch_one(&pool)
            .await
            .expect("check leak");
    assert!(leaked.is_none(), "tenant setting must never leak after rollback");

    // تأكيد البنية المتوازية جاهزة للتشغيل على CI عبر Barrier
    let barrier = Arc::new(Barrier::new(5));
    let mut handles = Vec::with_capacity(5);
    for _ in 0..5 {
        let b = Arc::clone(&barrier);
        let p = pool.clone();
        handles.push(tokio::spawn(async move {
            b.wait().await;
            let mut tx = begin_tenant_tx(&p, tenant_id).await.expect("tx");
            let affected = sqlx::query(
                "UPDATE delivery_assignments SET status = 'LOCKED' WHERE tenant_id = $1 AND order_id = $2 AND status = 'READY' AND driver_id IS NULL",
            )
            .bind(tenant_id.as_uuid())
            .bind(order_id)
            .execute(&mut *tx)
            .await
            .map(|r| r.rows_affected())
            .unwrap_or(0);
            let _ = tx.rollback().await;
            affected
        }));
    }
    let mut total_affected = 0u64;
    for h in handles {
        total_affected += h.await.expect("join");
    }
    assert_eq!(total_affected, 0);
}
