use std::str::FromStr;
use std::time::Duration;

use resto_core::TenantId;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Postgres, Transaction};

use crate::config::AppConfig;

/// إنشاء Pool لـ PostgreSQL مع دعم تعطيل كاش الاستعلامات المحضّرة لـ PgBouncer (وضع transaction).
pub async fn create_pg_pool(config: &AppConfig) -> Result<PgPool, sqlx::Error> {
    let url = config
        .database_url
        .as_deref()
        .ok_or_else(|| sqlx::Error::Configuration("DATABASE_URL is missing".into()))?;

    let mut connect_opts = PgConnectOptions::from_str(url)?;
    if config.db_disable_prepared_cache {
        connect_opts = connect_opts.statement_cache_capacity(0);
    }

    PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(connect_opts)
        .await
}

/// فتح معاملة معزولة لمستأجر واحد عبر `set_config(..., true)` (is_local) فقط.
/// يُحظر تماماً استخدام `SET` على مستوى الجلسة لمنع تسريب المستأجر عبر PgBouncer أو PgPool.
pub async fn begin_tenant_tx<'a>(
    pool: &'a PgPool,
    tenant_id: TenantId,
) -> Result<Transaction<'a, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// فحص سريع لاتصال قاعدة البيانات بمهلة قصيرة لنقطة `/health/ready`.
pub async fn ping_db(pool: &PgPool, timeout: Duration) -> Result<(), String> {
    let fut = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool);
    match tokio::time::timeout(timeout, fut).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(_)) => Err("query_failed".to_string()),
        Err(_) => Err("timeout".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// اختبار تكامل RLS حقيقي على PostgreSQL (يُشغَّل عند توفر TEST_DATABASE_URL):
    /// يتوقع دوراً غير مالك وبدون BYPASSRLS مع تطبيق migrations/0001_tenant_rls_foundation.sql.
    #[tokio::test]
    #[ignore = "requires live PostgreSQL via TEST_DATABASE_URL using non-owner role without BYPASSRLS"]
    async fn rls_enforces_fail_closed_and_tenant_isolation() {
        let db_url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be set");
        let cfg = AppConfig {
            run_env: "test".to_string(),
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            database_url: Some(db_url),
            db_max_connections: 4,
            db_disable_prepared_cache: true,
            jwt_secret: None,
            license_ed25519_public_key: None,
            superdev_master_passcode: None,
            cors_allowed_origins: vec![],
            openbao: None,
            grpc: None,
            delivery_qr: None,
        };
        let pool = create_pg_pool(&cfg).await.expect("connect test db");

        let tenant_a = TenantId::new(Uuid::new_v4());
        let tenant_b = TenantId::new(Uuid::new_v4());

        // 1) غياب set_config يرجع 0 صفوف ويرفض INSERT (Fail-Closed)
        let rows_without_tenant: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tenant_settings")
            .fetch_one(&pool)
            .await
            .expect("count query should succeed with 0 rows");
        assert_eq!(rows_without_tenant, 0);

        let insert_without_tenant = sqlx::query(
            "INSERT INTO tenant_settings (tenant_id, currency) VALUES ($1, 'LYD')",
        )
        .bind(tenant_a.as_uuid())
        .execute(&pool)
        .await;
        assert!(insert_without_tenant.is_err());

        // 2) مستأجر A يُرفض عند محاولة INSERT بمعرّف مستأجر B (WITH CHECK)
        let mut tx_a = begin_tenant_tx(&pool, tenant_a).await.expect("tx_a");
        let cross_insert = sqlx::query(
            "INSERT INTO tenant_settings (tenant_id, currency) VALUES ($1, 'USD')",
        )
        .bind(tenant_b.as_uuid())
        .execute(&mut *tx_a)
        .await;
        assert!(cross_insert.is_err());
        tx_a.rollback().await.expect("rollback tx_a");

        // 3) إعادة استخدام الاتصال بعد ROLLBACK لا تسرّب tenant_id السابق
        let leaked: Option<String> =
            sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
                .fetch_one(&pool)
                .await
                .expect("check current_setting");
        assert!(leaked.is_none());
    }
}
