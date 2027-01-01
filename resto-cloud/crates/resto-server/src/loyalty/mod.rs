use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::Utc;
use resto_core::loyalty::{
    compute_eligible_amount_minor, compute_points_earned, compute_tier, normalize_customer_phone,
    parse_decimal_to_minor, validate_redemption, OrderDeliveredLoyaltyEvent,
};
use resto_core::TenantId;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db;
use crate::ledger::AuditLedgerService;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoyaltyError {
    Duplicate,
    NotFound(&'static str),
    InvalidInput(&'static str),
    Forbidden(&'static str),
    Database,
}

impl LoyaltyError {
    pub fn public_message(&self) -> &'static str {
        match self {
            Self::Duplicate => "السجل أو العملية مسجلة مسبقاً.",
            Self::NotFound(m) => m,
            Self::InvalidInput(m) => m,
            Self::Forbidden(m) => m,
            Self::Database => "تعذر تنفيذ عملية الولاء على قاعدة البيانات.",
        }
    }
}

fn map_loyalty_db_err(err: &sqlx::Error) -> LoyaltyError {
    if let sqlx::Error::Database(db_err) = err {
        if db_err.code().as_deref() == Some("23505") {
            return LoyaltyError::Duplicate;
        }
    }
    LoyaltyError::Database
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoyaltyEventOutcome {
    Awarded,
    DuplicateIgnored,
    SkippedNoProgramOrInactive,
    SkippedNoCustomer,
    SkippedZeroPoints,
}

/// واجهة مستهلك أحداث RabbitMQ (#16) لربط `order.delivered.loyalty` مباشرةً بخدمة الولاء.
pub trait LoyaltyEventConsumer: Send + Sync {
    fn handle_order_delivered<'a>(
        &'a self,
        event: OrderDeliveredLoyaltyEvent,
    ) -> BoxFuture<'a, Result<LoyaltyEventOutcome, LoyaltyError>>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoyaltyProgramDto {
    pub tenant_id: Uuid,
    pub is_active: bool,
    pub points_per_currency_unit: i32,
    pub point_redemption_value_minor: i64,
    pub earn_on_delivery_fee: bool,
    pub min_redeem_points: i64,
    pub max_redeem_percent: i32,
    pub max_points_per_order: i64,
    pub max_manual_adjustment_abs: i64,
    pub silver_threshold: i64,
    pub gold_threshold: i64,
    pub platinum_threshold: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoyaltyAccountDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub customer_phone_normalized: String,
    pub display_name: Option<String>,
    pub points_balance: i64,
    pub lifetime_points_earned: i64,
    pub tier: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoyaltyTransactionDto {
    pub id: Uuid,
    pub account_id: Uuid,
    pub order_id: Option<Uuid>,
    pub tx_type: String,
    pub points_delta: i64,
    pub balance_after: i64,
    pub idempotency_key: Uuid,
    pub reason: Option<String>,
    pub created_at: String,
}

#[derive(Clone)]
pub struct LoyaltyService {
    pub pool: PgPool,
    pub ledger: Option<Arc<AuditLedgerService>>,
}

impl LoyaltyService {
    pub fn new(pool: PgPool, ledger: Option<Arc<AuditLedgerService>>) -> Self {
        Self { pool, ledger }
    }

    /// تسجيل حركة LOYALTY في `audit_hash_chain` **بدون أي بيانات شخصية (PII)** —
    /// لا يُسجَّل رقم الهاتف ولا اسم الزبون أبداً.
    async fn append_loyalty_audit(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        tenant_id: TenantId,
        tx_id: Uuid,
        account_id: Uuid,
        order_id: Option<Uuid>,
        tx_type: &str,
        points_delta: i64,
        balance_after: i64,
        idempotency_key: Uuid,
    ) -> Result<(), LoyaltyError> {
        let Some(ref ledger) = self.ledger else {
            return Ok(());
        };
        let payload = serde_json::json!({
            "account_id": account_id.to_string(),
            "order_id": order_id.map(|u| u.to_string()),
            "tx_type": tx_type,
            "points_delta": points_delta,
            "balance_after": balance_after,
            "idempotency_key": idempotency_key.to_string(),
        })
        .to_string();
        ledger
            .append_in_tx(
                tx,
                tenant_id,
                "LOYALTY",
                tx_id,
                &payload,
                Utc::now().timestamp_millis(),
            )
            .await
            .map(|_| ())
            .map_err(|_| LoyaltyError::Database)
    }

    pub async fn get_program(&self, tenant_id: TenantId) -> Result<Option<LoyaltyProgramDto>, LoyaltyError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        let row = sqlx::query(
            "SELECT tenant_id, is_active, points_per_currency_unit, point_redemption_value_minor, \
             earn_on_delivery_fee, min_redeem_points, max_redeem_percent, max_points_per_order, \
             max_manual_adjustment_abs, silver_threshold, gold_threshold, platinum_threshold \
             FROM loyalty_programs WHERE tenant_id = $1",
        )
        .bind(tenant_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        let _ = tx.commit().await;

        let Some(r) = row else {
            return Ok(None);
        };
        Ok(Some(LoyaltyProgramDto {
            tenant_id: r.try_get("tenant_id").map_err(|_| LoyaltyError::Database)?,
            is_active: r.try_get("is_active").map_err(|_| LoyaltyError::Database)?,
            points_per_currency_unit: r.try_get("points_per_currency_unit").map_err(|_| LoyaltyError::Database)?,
            point_redemption_value_minor: r.try_get("point_redemption_value_minor").map_err(|_| LoyaltyError::Database)?,
            earn_on_delivery_fee: r.try_get("earn_on_delivery_fee").map_err(|_| LoyaltyError::Database)?,
            min_redeem_points: r.try_get("min_redeem_points").map_err(|_| LoyaltyError::Database)?,
            max_redeem_percent: r.try_get("max_redeem_percent").map_err(|_| LoyaltyError::Database)?,
            max_points_per_order: r.try_get("max_points_per_order").map_err(|_| LoyaltyError::Database)?,
            max_manual_adjustment_abs: r.try_get("max_manual_adjustment_abs").map_err(|_| LoyaltyError::Database)?,
            silver_threshold: r.try_get("silver_threshold").map_err(|_| LoyaltyError::Database)?,
            gold_threshold: r.try_get("gold_threshold").map_err(|_| LoyaltyError::Database)?,
            platinum_threshold: r.try_get("platinum_threshold").map_err(|_| LoyaltyError::Database)?,
        }))
    }

    pub async fn upsert_program(
        &self,
        tenant_id: TenantId,
        dto: &LoyaltyProgramDto,
    ) -> Result<LoyaltyProgramDto, LoyaltyError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query(
            "INSERT INTO loyalty_programs \
             (tenant_id, is_active, points_per_currency_unit, point_redemption_value_minor, earn_on_delivery_fee, \
              min_redeem_points, max_redeem_percent, max_points_per_order, max_manual_adjustment_abs, \
              silver_threshold, gold_threshold, platinum_threshold) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) \
             ON CONFLICT (tenant_id) DO UPDATE SET \
              is_active = EXCLUDED.is_active, points_per_currency_unit = EXCLUDED.points_per_currency_unit, \
              point_redemption_value_minor = EXCLUDED.point_redemption_value_minor, \
              earn_on_delivery_fee = EXCLUDED.earn_on_delivery_fee, min_redeem_points = EXCLUDED.min_redeem_points, \
              max_redeem_percent = EXCLUDED.max_redeem_percent, max_points_per_order = EXCLUDED.max_points_per_order, \
              max_manual_adjustment_abs = EXCLUDED.max_manual_adjustment_abs, \
              silver_threshold = EXCLUDED.silver_threshold, gold_threshold = EXCLUDED.gold_threshold, \
              platinum_threshold = EXCLUDED.platinum_threshold, updated_at = NOW()",
        )
        .bind(tenant_id.as_uuid())
        .bind(dto.is_active)
        .bind(dto.points_per_currency_unit.clamp(0, 1000))
        .bind(dto.point_redemption_value_minor.max(0))
        .bind(dto.earn_on_delivery_fee)
        .bind(dto.min_redeem_points.max(0))
        .bind(dto.max_redeem_percent.clamp(0, 100))
        .bind(dto.max_points_per_order.max(0))
        .bind(dto.max_manual_adjustment_abs.max(0))
        .bind(dto.silver_threshold.max(0))
        .bind(dto.gold_threshold.max(0))
        .bind(dto.platinum_threshold.max(0))
        .execute(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        tx.commit().await.map_err(|_| LoyaltyError::Database)?;
        Ok(LoyaltyProgramDto {
            tenant_id: tenant_id.as_uuid(),
            ..dto.clone()
        })
    }

    pub async fn register_customer(
        &self,
        tenant_id: TenantId,
        raw_phone: &str,
        display_name: Option<&str>,
    ) -> Result<LoyaltyAccountDto, LoyaltyError> {
        let phone = normalize_customer_phone(raw_phone)
            .map_err(|_| LoyaltyError::InvalidInput("رقم هاتف العميل غير صالح."))?;
        let id = Uuid::new_v4();
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query(
            "INSERT INTO customer_loyalty_accounts (id, tenant_id, customer_phone_normalized, display_name) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(tenant_id.as_uuid())
        .bind(&phone)
        .bind(display_name.map(str::trim))
        .execute(&mut *tx)
        .await
        .map_err(|e| map_loyalty_db_err(&e))?;
        tx.commit().await.map_err(|e| map_loyalty_db_err(&e))?;

        Ok(LoyaltyAccountDto {
            id,
            tenant_id: tenant_id.as_uuid(),
            customer_phone_normalized: phone,
            display_name: display_name.map(|s| s.trim().to_string()),
            points_balance: 0,
            lifetime_points_earned: 0,
            tier: "BRONZE".to_string(),
            is_active: true,
        })
    }

    pub async fn get_account(
        &self,
        tenant_id: TenantId,
        account_id: Option<Uuid>,
        raw_phone: Option<&str>,
    ) -> Result<Option<LoyaltyAccountDto>, LoyaltyError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        let row = if let Some(aid) = account_id {
            sqlx::query(
                "SELECT id, tenant_id, customer_phone_normalized, display_name, points_balance, lifetime_points_earned, tier, is_active \
                 FROM customer_loyalty_accounts WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id.as_uuid())
            .bind(aid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?
        } else if let Some(p) = raw_phone {
            let norm = normalize_customer_phone(p)
                .map_err(|_| LoyaltyError::InvalidInput("رقم هاتف العميل غير صالح."))?;
            sqlx::query(
                "SELECT id, tenant_id, customer_phone_normalized, display_name, points_balance, lifetime_points_earned, tier, is_active \
                 FROM customer_loyalty_accounts WHERE tenant_id = $1 AND customer_phone_normalized = $2",
            )
            .bind(tenant_id.as_uuid())
            .bind(norm)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?
        } else {
            return Err(LoyaltyError::InvalidInput("يجب تحديد معرّف الحساب أو رقم الهاتف."));
        };
        let _ = tx.commit().await;

        let Some(r) = row else {
            return Ok(None);
        };
        Ok(Some(LoyaltyAccountDto {
            id: r.try_get("id").map_err(|_| LoyaltyError::Database)?,
            tenant_id: r.try_get("tenant_id").map_err(|_| LoyaltyError::Database)?,
            customer_phone_normalized: r.try_get("customer_phone_normalized").map_err(|_| LoyaltyError::Database)?,
            display_name: r.try_get("display_name").ok().flatten(),
            points_balance: r.try_get("points_balance").map_err(|_| LoyaltyError::Database)?,
            lifetime_points_earned: r.try_get("lifetime_points_earned").map_err(|_| LoyaltyError::Database)?,
            tier: r.try_get("tier").map_err(|_| LoyaltyError::Database)?,
            is_active: r.try_get("is_active").map_err(|_| LoyaltyError::Database)?,
        }))
    }

    pub async fn list_transactions(
        &self,
        tenant_id: TenantId,
        account_id: Uuid,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<LoyaltyTransactionDto>, LoyaltyError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        let rows = sqlx::query(
            "SELECT id, account_id, order_id, tx_type, points_delta, balance_after, idempotency_key, reason, created_at \
             FROM loyalty_transactions WHERE tenant_id = $1 AND account_id = $2 \
             ORDER BY created_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .bind(limit.clamp(1, 100) as i64)
        .bind(offset.max(0) as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let dt: chrono::DateTime<Utc> = r.try_get("created_at").map_err(|_| LoyaltyError::Database)?;
            out.push(LoyaltyTransactionDto {
                id: r.try_get("id").map_err(|_| LoyaltyError::Database)?,
                account_id: r.try_get("account_id").map_err(|_| LoyaltyError::Database)?,
                order_id: r.try_get("order_id").ok().flatten(),
                tx_type: r.try_get("tx_type").map_err(|_| LoyaltyError::Database)?,
                points_delta: r.try_get("points_delta").map_err(|_| LoyaltyError::Database)?,
                balance_after: r.try_get("balance_after").map_err(|_| LoyaltyError::Database)?,
                idempotency_key: r.try_get("idempotency_key").map_err(|_| LoyaltyError::Database)?,
                reason: r.try_get("reason").ok().flatten(),
                created_at: dt.to_rfc3339(),
            });
        }
        Ok(out)
    }

    pub async fn handle_order_delivered_loyalty(
        &self,
        event: OrderDeliveredLoyaltyEvent,
    ) -> Result<LoyaltyEventOutcome, LoyaltyError> {
        let tenant_id = TenantId::new(event.tenant_id);
        if event.customer_id.is_none() && event.customer_phone.as_deref().unwrap_or("").trim().is_empty() {
            return Ok(LoyaltyEventOutcome::SkippedNoCustomer);
        }

        let Some(program) = self.get_program(tenant_id).await? else {
            return Ok(LoyaltyEventOutcome::SkippedNoProgramOrInactive);
        };
        if !program.is_active {
            return Ok(LoyaltyEventOutcome::SkippedNoProgramOrInactive);
        }

        let eligible = compute_eligible_amount_minor(&event, program.earn_on_delivery_fee)
            .map_err(|_| LoyaltyError::InvalidInput("قيمة الطلب غير صالحة."))?;
        let earned = compute_points_earned(
            eligible,
            program.points_per_currency_unit as i64,
            event.currency_minor_factor,
            program.max_points_per_order,
        )
        .map_err(|_| LoyaltyError::InvalidInput("تعذر احتساب نقاط الولاء."))?;
        if earned <= 0 {
            return Ok(LoyaltyEventOutcome::SkippedZeroPoints);
        }

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        // فحص التكرار أولاً لمنع مضاعفة النقاط عند إعادة تسليم RabbitMQ
        let dup: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM loyalty_transactions WHERE tenant_id = $1 AND (idempotency_key = $2 OR (tx_type = 'EARN' AND order_id = $3)))",
        )
        .bind(event.tenant_id)
        .bind(event.idempotency_key)
        .bind(event.order_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        if dup {
            return Ok(LoyaltyEventOutcome::DuplicateIgnored);
        }

        // ترتيب الأقفال الثابت: customer_loyalty_accounts أولاً ثم tenant_chain_heads
        let acc_row = if let Some(cid) = event.customer_id {
            sqlx::query(
                "SELECT id, points_balance, lifetime_points_earned FROM customer_loyalty_accounts WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(event.tenant_id)
            .bind(cid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?
        } else {
            let norm = normalize_customer_phone(event.customer_phone.as_deref().unwrap_or(""))
                .map_err(|_| LoyaltyError::InvalidInput("رقم الهاتف غير صالح."))?;
            sqlx::query(
                "SELECT id, points_balance, lifetime_points_earned FROM customer_loyalty_accounts WHERE tenant_id = $1 AND customer_phone_normalized = $2 FOR UPDATE",
            )
            .bind(event.tenant_id)
            .bind(norm)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?
        };

        let Some(acc_row) = acc_row else {
            return Ok(LoyaltyEventOutcome::SkippedNoCustomer);
        };
        let account_id: Uuid = acc_row.try_get("id").map_err(|_| LoyaltyError::Database)?;
        let balance: i64 = acc_row.try_get("points_balance").map_err(|_| LoyaltyError::Database)?;
        let lifetime: i64 = acc_row.try_get("lifetime_points_earned").map_err(|_| LoyaltyError::Database)?;

        let new_balance = balance.checked_add(earned).ok_or(LoyaltyError::Database)?;
        let new_lifetime = lifetime.checked_add(earned).ok_or(LoyaltyError::Database)?;
        let new_tier = compute_tier(
            new_lifetime,
            program.silver_threshold,
            program.gold_threshold,
            program.platinum_threshold,
        );

        let tx_id = Uuid::new_v4();
        sqlx::query(
            "UPDATE customer_loyalty_accounts SET points_balance = $1, lifetime_points_earned = $2, tier = $3, updated_at = NOW() WHERE id = $4",
        )
        .bind(new_balance)
        .bind(new_lifetime)
        .bind(new_tier.as_str())
        .bind(account_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;

        sqlx::query(
            "INSERT INTO loyalty_transactions (id, tenant_id, account_id, order_id, tx_type, points_delta, balance_after, idempotency_key) \
             VALUES ($1, $2, $3, $4, 'EARN', $5, $6, $7)",
        )
        .bind(tx_id)
        .bind(event.tenant_id)
        .bind(account_id)
        .bind(event.order_id)
        .bind(earned)
        .bind(new_balance)
        .bind(event.idempotency_key)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_loyalty_db_err(&e))?;

        self.append_loyalty_audit(
            &mut tx,
            tenant_id,
            tx_id,
            account_id,
            Some(event.order_id),
            "EARN",
            earned,
            new_balance,
            event.idempotency_key,
        )
        .await?;

        tx.commit().await.map_err(|_| LoyaltyError::Database)?;
        Ok(LoyaltyEventOutcome::Awarded)
    }

    pub async fn redeem_points(
        &self,
        tenant_id: TenantId,
        actor_id: Uuid,
        account_id: Uuid,
        points: i64,
        order_id: Option<Uuid>,
        order_amount_raw: &str,
        idempotency_key: Uuid,
    ) -> Result<i64, LoyaltyError> {
        let order_minor = parse_decimal_to_minor(order_amount_raw, 2)
            .map_err(|_| LoyaltyError::InvalidInput("قيمة الطلب غير صالحة."))?;
        let program = self
            .get_program(tenant_id)
            .await?
            .ok_or(LoyaltyError::NotFound("برنامج الولاء غير مفعّل."))?;
        if !program.is_active {
            return Err(LoyaltyError::Forbidden("برنامج الولاء متوقف حالياً."));
        }

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        let dup: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM loyalty_transactions WHERE tenant_id = $1 AND idempotency_key = $2)",
        )
        .bind(tenant_id.as_uuid())
        .bind(idempotency_key)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        if dup {
            return Err(LoyaltyError::Duplicate);
        }

        let acc_row = sqlx::query(
            "SELECT points_balance FROM customer_loyalty_accounts WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?
        .ok_or(LoyaltyError::NotFound("حساب ولاء العميل غير موجود."))?;
        let current_balance: i64 = acc_row.try_get("points_balance").map_err(|_| LoyaltyError::Database)?;

        let discount_minor = validate_redemption(
            points,
            current_balance,
            order_minor,
            program.point_redemption_value_minor,
            program.min_redeem_points,
            program.max_redeem_percent as i64,
        )
        .map_err(|_| LoyaltyError::Forbidden("طلب الاستبدال يخالف حدود الرصيد أو النسبة المسموحة."))?;

        let new_balance = current_balance - points;
        let tx_id = Uuid::new_v4();
        sqlx::query("UPDATE customer_loyalty_accounts SET points_balance = $1, updated_at = NOW() WHERE id = $2")
            .bind(new_balance)
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        sqlx::query(
            "INSERT INTO loyalty_transactions (id, tenant_id, account_id, order_id, tx_type, points_delta, balance_after, idempotency_key, actor_user_id) \
             VALUES ($1, $2, $3, $4, 'REDEEM', $5, $6, $7, $8)",
        )
        .bind(tx_id)
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .bind(order_id)
        .bind(-points)
        .bind(new_balance)
        .bind(idempotency_key)
        .bind(actor_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_loyalty_db_err(&e))?;

        self.append_loyalty_audit(
            &mut tx,
            tenant_id,
            tx_id,
            account_id,
            order_id,
            "REDEEM",
            -points,
            new_balance,
            idempotency_key,
        )
        .await?;

        tx.commit().await.map_err(|_| LoyaltyError::Database)?;
        Ok(discount_minor)
    }

    pub async fn adjust_points(
        &self,
        tenant_id: TenantId,
        actor_id: Uuid,
        account_id: Uuid,
        delta: i64,
        reason: &str,
        idempotency_key: Uuid,
    ) -> Result<i64, LoyaltyError> {
        let clean_reason = reason.trim();
        if clean_reason.is_empty() || delta == 0 {
            return Err(LoyaltyError::InvalidInput("يجب تحديد قيمة التعديل وسبب واضح."));
        }
        let program = self
            .get_program(tenant_id)
            .await?
            .ok_or(LoyaltyError::NotFound("برنامج الولاء غير مفعّل."))?;
        if delta.saturating_abs() > program.max_manual_adjustment_abs {
            return Err(LoyaltyError::Forbidden("قيمة التعديل تتجاوز السقف المسموح للمدير."));
        }

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        let acc_row = sqlx::query(
            "SELECT points_balance FROM customer_loyalty_accounts WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?
        .ok_or(LoyaltyError::NotFound("حساب الولاء غير موجود."))?;
        let current_balance: i64 = acc_row.try_get("points_balance").map_err(|_| LoyaltyError::Database)?;
        let new_balance = current_balance
            .checked_add(delta)
            .ok_or(LoyaltyError::InvalidInput("تجاوز حدود الرصيد."))?;
        if new_balance < 0 {
            return Err(LoyaltyError::Forbidden("لا يمكن أن يصبح رصيد النقاط سالباً."));
        }

        let tx_id = Uuid::new_v4();
        sqlx::query("UPDATE customer_loyalty_accounts SET points_balance = $1, updated_at = NOW() WHERE id = $2")
            .bind(new_balance)
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        sqlx::query(
            "INSERT INTO loyalty_transactions (id, tenant_id, account_id, tx_type, points_delta, balance_after, idempotency_key, reason, actor_user_id) \
             VALUES ($1, $2, $3, 'ADJUSTMENT', $4, $5, $6, $7, $8)",
        )
        .bind(tx_id)
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .bind(delta)
        .bind(new_balance)
        .bind(idempotency_key)
        .bind(clean_reason)
        .bind(actor_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_loyalty_db_err(&e))?;

        self.append_loyalty_audit(
            &mut tx,
            tenant_id,
            tx_id,
            account_id,
            None,
            "ADJUSTMENT",
            delta,
            new_balance,
            idempotency_key,
        )
        .await?;

        tx.commit().await.map_err(|_| LoyaltyError::Database)?;
        Ok(new_balance)
    }

    pub async fn reverse_order_earn(
        &self,
        tenant_id: TenantId,
        actor_id: Uuid,
        order_id: Uuid,
        reason: &str,
        idempotency_key: Uuid,
    ) -> Result<i64, LoyaltyError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| LoyaltyError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        let earn_row = sqlx::query(
            "SELECT id, account_id, points_delta FROM loyalty_transactions WHERE tenant_id = $1 AND order_id = $2 AND tx_type = 'EARN' LIMIT 1",
        )
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?
        .ok_or(LoyaltyError::NotFound("لا توجد حركة اكتساب نقاط لهذا الطلب."))?;

        let ref_tx_id: Uuid = earn_row.try_get("id").map_err(|_| LoyaltyError::Database)?;
        let account_id: Uuid = earn_row.try_get("account_id").map_err(|_| LoyaltyError::Database)?;
        let earned_pts: i64 = earn_row.try_get("points_delta").map_err(|_| LoyaltyError::Database)?;

        let acc_row = sqlx::query(
            "SELECT points_balance FROM customer_loyalty_accounts WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| LoyaltyError::Database)?;
        let current_balance: i64 = acc_row.try_get("points_balance").map_err(|_| LoyaltyError::Database)?;
        if current_balance < earned_pts {
            return Err(LoyaltyError::Forbidden("رصيد العميل غير كافٍ لعكس نقاط الطلب (تم استبدال جزء منها)."));
        }

        let new_balance = current_balance - earned_pts;
        let tx_id = Uuid::new_v4();
        sqlx::query("UPDATE customer_loyalty_accounts SET points_balance = $1, updated_at = NOW() WHERE id = $2")
            .bind(new_balance)
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| LoyaltyError::Database)?;

        sqlx::query(
            "INSERT INTO loyalty_transactions (id, tenant_id, account_id, order_id, tx_type, points_delta, balance_after, idempotency_key, reference_tx_id, reason, actor_user_id) \
             VALUES ($1, $2, $3, $4, 'REVERSAL', $5, $6, $7, $8, $9, $10)",
        )
        .bind(tx_id)
        .bind(tenant_id.as_uuid())
        .bind(account_id)
        .bind(order_id)
        .bind(-earned_pts)
        .bind(new_balance)
        .bind(idempotency_key)
        .bind(ref_tx_id)
        .bind(reason.trim())
        .bind(actor_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_loyalty_db_err(&e))?;

        self.append_loyalty_audit(
            &mut tx,
            tenant_id,
            tx_id,
            account_id,
            Some(order_id),
            "REVERSAL",
            -earned_pts,
            new_balance,
            idempotency_key,
        )
        .await?;

        tx.commit().await.map_err(|_| LoyaltyError::Database)?;
        Ok(new_balance)
    }
}

impl LoyaltyEventConsumer for LoyaltyService {
    fn handle_order_delivered<'a>(
        &'a self,
        event: OrderDeliveredLoyaltyEvent,
    ) -> BoxFuture<'a, Result<LoyaltyEventOutcome, LoyaltyError>> {
        Box::pin(async move { self.handle_order_delivered_loyalty(event).await })
    }
}
