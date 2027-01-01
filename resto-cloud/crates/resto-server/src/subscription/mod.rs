use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use resto_core::subscription::{
    can_perform_write, compute_renewal_window, evaluate_subscription_state,
    normalize_transfer_reference, validate_receipt_r2_key, SubscriptionSnapshot,
    SubscriptionStatus,
};
use resto_core::TenantId;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db;
use crate::ledger::AuditLedgerService;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubscriptionError {
    DuplicateReference,
    Conflict(&'static str),
    NotFound(&'static str),
    InvalidInput(&'static str),
    Suspended,
    Database,
}

impl SubscriptionError {
    pub fn public_message(&self) -> &'static str {
        match self {
            Self::DuplicateReference => "مرجع الحوالة مسجل مسبقاً.",
            Self::Conflict(msg) => msg,
            Self::NotFound(msg) => msg,
            Self::InvalidInput(msg) => msg,
            Self::Suspended => "انتهت صلاحية الاشتراك؛ الحساب في وضع القراءة فقط لحين التجديد.",
            Self::Database => "تعذر تنفيذ العملية على قاعدة البيانات.",
        }
    }
}

pub fn map_db_error(err: &sqlx::Error) -> SubscriptionError {
    if let sqlx::Error::Database(db_err) = err {
        if db_err.code().as_deref() == Some("23505") {
            return SubscriptionError::DuplicateReference;
        }
    }
    SubscriptionError::Database
}

/// واجهة حارس الكتابة للاشتراك (تسمح بمحاكاة `SUSPENDED` في اختبارات الوحدة).
pub trait SubscriptionWriteGuard: Send + Sync {
    fn ensure_write_allowed<'a>(
        &'a self,
        tenant_id: TenantId,
        now_utc: DateTime<Utc>,
    ) -> BoxFuture<'a, Result<(), SubscriptionError>>;
}

pub struct PgSubscriptionWriteGuard {
    pool: PgPool,
}

impl PgSubscriptionWriteGuard {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl SubscriptionWriteGuard for PgSubscriptionWriteGuard {
    fn ensure_write_allowed<'a>(
        &'a self,
        tenant_id: TenantId,
        now_utc: DateTime<Utc>,
    ) -> BoxFuture<'a, Result<(), SubscriptionError>> {
        Box::pin(async move {
            let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
                .await
                .map_err(|_| SubscriptionError::Database)?;

            let row = sqlx::query(
                "SELECT status, trial_ends_at, current_period_end, grace_period_ends_at, grace_days \
                 FROM subscriptions WHERE tenant_id = $1",
            )
            .bind(tenant_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| SubscriptionError::Database)?;
            let _ = tx.commit().await;

            // إذا لم يُسجّل صف اشتراك بعد في بيئة التهيئة، نُبقي السماح الافتراضي لتفادي القفل المفاجئ
            let Some(r) = row else {
                return Ok(());
            };

            let status_raw: String = r.try_get("status").map_err(|_| SubscriptionError::Database)?;
            let status = SubscriptionStatus::from_db(&status_raw).map_err(|_| SubscriptionError::Database)?;
            let snap = SubscriptionSnapshot {
                status,
                trial_ends_at: r.try_get("trial_ends_at").ok().flatten(),
                current_period_end: r.try_get("current_period_end").ok().flatten(),
                grace_period_ends_at: r.try_get("grace_period_ends_at").ok().flatten(),
                grace_days: r.try_get::<i32, _>("grace_days").unwrap_or(7) as i64,
            };

            let effective = evaluate_subscription_state(&snap, now_utc);
            if can_perform_write(effective) {
                Ok(())
            } else {
                Err(SubscriptionError::Suspended)
            }
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionPlanDto {
    pub id: Uuid,
    pub code: String,
    pub name_ar: String,
    pub price_lyd: String,
    pub billing_cycle_days: i32,
    pub max_branches: i32,
    pub max_devices: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionStatusDto {
    pub tenant_id: Uuid,
    pub status: String,
    pub is_write_allowed: bool,
    pub plan_code: Option<String>,
    pub trial_ends_at: Option<String>,
    pub current_period_end: Option<String>,
    pub grace_period_ends_at: Option<String>,
    pub suspended_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionPaymentDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_slug: Option<String>,
    pub plan_code: String,
    pub payment_method: String,
    pub amount_lyd: String,
    pub bank_name: Option<String>,
    pub transfer_reference: Option<String>,
    pub status: String,
    pub created_at: String,
}

#[derive(Clone)]
pub struct SubscriptionService {
    pub pool: PgPool,
    pub ledger: Option<Arc<AuditLedgerService>>,
}

impl SubscriptionService {
    pub fn new(pool: PgPool, ledger: Option<Arc<AuditLedgerService>>) -> Self {
        Self { pool, ledger }
    }

    pub async fn list_plans(&self) -> Result<Vec<SubscriptionPlanDto>, SubscriptionError> {
        let rows = sqlx::query(
            "SELECT id, code, name_ar, price_lyd::text AS price_txt, billing_cycle_days, max_branches, max_devices \
             FROM subscription_plans WHERE is_active = TRUE ORDER BY price_lyd ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(SubscriptionPlanDto {
                id: r.try_get("id").map_err(|_| SubscriptionError::Database)?,
                code: r.try_get("code").map_err(|_| SubscriptionError::Database)?,
                name_ar: r.try_get("name_ar").map_err(|_| SubscriptionError::Database)?,
                price_lyd: r.try_get("price_txt").map_err(|_| SubscriptionError::Database)?,
                billing_cycle_days: r.try_get("billing_cycle_days").map_err(|_| SubscriptionError::Database)?,
                max_branches: r.try_get("max_branches").map_err(|_| SubscriptionError::Database)?,
                max_devices: r.try_get("max_devices").map_err(|_| SubscriptionError::Database)?,
            });
        }
        Ok(out)
    }

    pub async fn get_status(
        &self,
        tenant_id: TenantId,
        now_utc: DateTime<Utc>,
    ) -> Result<SubscriptionStatusDto, SubscriptionError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        let row = sqlx::query(
            "SELECT s.status, s.trial_ends_at, s.current_period_end, s.grace_period_ends_at, s.grace_days, s.suspended_at, p.code AS plan_code \
             FROM subscriptions s LEFT JOIN subscription_plans p ON p.id = s.plan_id \
             WHERE s.tenant_id = $1",
        )
        .bind(tenant_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let _ = tx.commit().await;

        let Some(r) = row else {
            return Err(SubscriptionError::NotFound("لا يوجد اشتراك مسجل لهذا المطعم."));
        };
        let status_raw: String = r.try_get("status").map_err(|_| SubscriptionError::Database)?;
        let status = SubscriptionStatus::from_db(&status_raw).map_err(|_| SubscriptionError::Database)?;
        let trial_ends_at: Option<DateTime<Utc>> = r.try_get("trial_ends_at").ok().flatten();
        let current_period_end: Option<DateTime<Utc>> = r.try_get("current_period_end").ok().flatten();
        let grace_period_ends_at: Option<DateTime<Utc>> = r.try_get("grace_period_ends_at").ok().flatten();
        let suspended_at: Option<DateTime<Utc>> = r.try_get("suspended_at").ok().flatten();
        let grace_days: i32 = r.try_get("grace_days").unwrap_or(7);

        let effective = evaluate_subscription_state(
            &SubscriptionSnapshot {
                status,
                trial_ends_at,
                current_period_end,
                grace_period_ends_at,
                grace_days: grace_days as i64,
            },
            now_utc,
        );

        Ok(SubscriptionStatusDto {
            tenant_id: tenant_id.as_uuid(),
            status: effective.as_str().to_string(),
            is_write_allowed: can_perform_write(effective),
            plan_code: r.try_get("plan_code").ok().flatten(),
            trial_ends_at: trial_ends_at.map(|d| d.to_rfc3339()),
            current_period_end: current_period_end.map(|d| d.to_rfc3339()),
            grace_period_ends_at: grace_period_ends_at.map(|d| d.to_rfc3339()),
            suspended_at: suspended_at.map(|d| d.to_rfc3339()),
        })
    }

    pub async fn list_my_payments(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<SubscriptionPaymentDto>, SubscriptionError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        let rows = sqlx::query(
            "SELECT p.id, p.tenant_id, pl.code AS plan_code, p.payment_method, p.amount_lyd::text AS amount_txt, \
             p.bank_name, p.transfer_reference, p.status, p.created_at \
             FROM subscription_payments p INNER JOIN subscription_plans pl ON pl.id = p.plan_id \
             WHERE p.tenant_id = $1 ORDER BY p.created_at DESC LIMIT 100",
        )
        .bind(tenant_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let created_at: DateTime<Utc> = r.try_get("created_at").map_err(|_| SubscriptionError::Database)?;
            out.push(SubscriptionPaymentDto {
                id: r.try_get("id").map_err(|_| SubscriptionError::Database)?,
                tenant_id: r.try_get("tenant_id").map_err(|_| SubscriptionError::Database)?,
                tenant_slug: None,
                plan_code: r.try_get("plan_code").map_err(|_| SubscriptionError::Database)?,
                payment_method: r.try_get("payment_method").map_err(|_| SubscriptionError::Database)?,
                amount_lyd: r.try_get("amount_txt").map_err(|_| SubscriptionError::Database)?,
                bank_name: r.try_get("bank_name").ok().flatten(),
                transfer_reference: r.try_get("transfer_reference").ok().flatten(),
                status: r.try_get("status").map_err(|_| SubscriptionError::Database)?,
                created_at: created_at.to_rfc3339(),
            });
        }
        Ok(out)
    }

    pub async fn superdev_list_payments(
        &self,
        status: Option<&str>,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<SubscriptionPaymentDto>, SubscriptionError> {
        let rows = sqlx::query(
            "SELECT id, tenant_id, tenant_slug, plan_code, payment_method, amount_lyd::text AS amount_txt, \
             bank_name, transfer_reference, status, created_at \
             FROM superdev_list_subscription_payments($1, $2, $3)",
        )
        .bind(status.unwrap_or(""))
        .bind(limit.clamp(1, 200))
        .bind(offset.max(0))
        .fetch_all(&self.pool)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let created_at: DateTime<Utc> = r.try_get("created_at").map_err(|_| SubscriptionError::Database)?;
            out.push(SubscriptionPaymentDto {
                id: r.try_get("id").map_err(|_| SubscriptionError::Database)?,
                tenant_id: r.try_get("tenant_id").map_err(|_| SubscriptionError::Database)?,
                tenant_slug: r.try_get("tenant_slug").ok().flatten(),
                plan_code: r.try_get("plan_code").map_err(|_| SubscriptionError::Database)?,
                payment_method: r.try_get("payment_method").map_err(|_| SubscriptionError::Database)?,
                amount_lyd: r.try_get("amount_txt").map_err(|_| SubscriptionError::Database)?,
                bank_name: r.try_get("bank_name").ok().flatten(),
                transfer_reference: r.try_get("transfer_reference").ok().flatten(),
                status: r.try_get("status").map_err(|_| SubscriptionError::Database)?,
                created_at: created_at.to_rfc3339(),
            });
        }
        Ok(out)
    }

    pub async fn submit_bank_transfer(
        &self,
        tenant_id: TenantId,
        submitted_by: Uuid,
        plan_code: &str,
        bank_name: &str,
        transfer_reference: &str,
        sender_name: Option<&str>,
        receipt_r2_key: Option<&str>,
    ) -> Result<Uuid, SubscriptionError> {
        let norm_ref = normalize_transfer_reference(transfer_reference)
            .map_err(|_| SubscriptionError::InvalidInput("مرجع الحوالة غير صالح (4–80 حرفاً مسموحاً)."))?;
        let clean_bank = bank_name.trim();
        if clean_bank.len() < 2 {
            return Err(SubscriptionError::InvalidInput("اسم المصرف مطلوب."));
        }
        let validated_r2 = match receipt_r2_key.map(str::trim).filter(|s| !s.is_empty()) {
            Some(k) => Some(
                validate_receipt_r2_key(k, tenant_id)
                    .map_err(|_| SubscriptionError::InvalidInput("مسار إيصال الحوالة غير صالح أو لا يخص هذا المطعم."))?,
            ),
            None => None,
        };

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        // السعر والمدة من الخادم فقط — لا نثق بأي مبلغ من العميل
        let plan_row = sqlx::query(
            "SELECT id, price_lyd::text AS price_txt, billing_cycle_days FROM subscription_plans WHERE code = UPPER(BTRIM($1)) AND is_active = TRUE",
        )
        .bind(plan_code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let Some(plan_row) = plan_row else {
            return Err(SubscriptionError::NotFound("الباقة المطلوبة غير موجودة أو غير مفعّلة."));
        };
        let plan_id: Uuid = plan_row.try_get("id").map_err(|_| SubscriptionError::Database)?;
        let price_txt: String = plan_row.try_get("price_txt").map_err(|_| SubscriptionError::Database)?;
        let period_days: i32 = plan_row.try_get("billing_cycle_days").map_err(|_| SubscriptionError::Database)?;

        let sub_id: Uuid = sqlx::query_scalar("SELECT id FROM subscriptions WHERE tenant_id = $1")
            .bind(tenant_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| SubscriptionError::Database)?
            .ok_or(SubscriptionError::NotFound("لا يوجد اشتراك مسجل لهذا المطعم."))?;

        let payment_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO subscription_payments \
             (id, tenant_id, subscription_id, plan_id, payment_method, amount_lyd, period_days, bank_name, sender_name, transfer_reference, receipt_r2_key, status, submitted_by_user_id) \
             VALUES ($1, $2, $3, $4, 'BANK_TRANSFER', $5::numeric, $6, $7, $8, $9, $10, 'PENDING', $11)",
        )
        .bind(payment_id)
        .bind(tenant_id.as_uuid())
        .bind(sub_id)
        .bind(plan_id)
        .bind(&price_txt)
        .bind(period_days)
        .bind(clean_bank)
        .bind(sender_name.map(str::trim))
        .bind(&norm_ref)
        .bind(validated_r2.as_deref())
        .bind(submitted_by)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_db_error(&e))?;

        tx.commit().await.map_err(|e| map_db_error(&e))?;
        Ok(payment_id)
    }

    pub async fn superdev_record_cash_payment(
        &self,
        reviewer_id: Uuid,
        target_tenant_id: TenantId,
        plan_code: &str,
        cash_receipt_no: Option<&str>,
        note: Option<&str>,
    ) -> Result<Uuid, SubscriptionError> {
        let now = Utc::now();
        let mut tx = db::begin_tenant_tx(&self.pool, target_tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        let plan_row = sqlx::query(
            "SELECT id, price_lyd::text AS price_txt, billing_cycle_days FROM subscription_plans WHERE code = UPPER(BTRIM($1)) AND is_active = TRUE",
        )
        .bind(plan_code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let Some(plan_row) = plan_row else {
            return Err(SubscriptionError::NotFound("الباقة المطلوبة غير موجودة."));
        };
        let plan_id: Uuid = plan_row.try_get("id").map_err(|_| SubscriptionError::Database)?;
        let price_txt: String = plan_row.try_get("price_txt").map_err(|_| SubscriptionError::Database)?;
        let period_days: i32 = plan_row.try_get("billing_cycle_days").map_err(|_| SubscriptionError::Database)?;

        let sub_row = sqlx::query(
            "SELECT id, current_period_end, grace_days FROM subscriptions WHERE tenant_id = $1 FOR UPDATE",
        )
        .bind(target_tenant_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let Some(sub_row) = sub_row else {
            return Err(SubscriptionError::NotFound("الاشتراك غير موجود."));
        };
        let sub_id: Uuid = sub_row.try_get("id").map_err(|_| SubscriptionError::Database)?;
        let current_end: Option<DateTime<Utc>> = sub_row.try_get("current_period_end").ok().flatten();
        let grace_days: i32 = sub_row.try_get("grace_days").unwrap_or(7);

        let (start, end, grace_end) =
            compute_renewal_window(current_end, now, period_days as i64, grace_days as i64);

        let payment_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO subscription_payments \
             (id, tenant_id, subscription_id, plan_id, payment_method, amount_lyd, period_days, cash_receipt_no, status, reviewed_by_user_id, review_note, reviewed_at) \
             VALUES ($1, $2, $3, $4, 'CASH', $5::numeric, $6, $7, 'APPROVED', $8, $9, $10)",
        )
        .bind(payment_id)
        .bind(target_tenant_id.as_uuid())
        .bind(sub_id)
        .bind(plan_id)
        .bind(&price_txt)
        .bind(period_days)
        .bind(cash_receipt_no.map(str::trim))
        .bind(reviewer_id)
        .bind(note.map(str::trim))
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_db_error(&e))?;

        sqlx::query(
            "UPDATE subscriptions SET plan_id = $1, status = 'ACTIVE', current_period_start = $2, current_period_end = $3, \
             grace_period_ends_at = $4, suspended_at = NULL, suspension_reason = NULL, updated_at = NOW() WHERE id = $5",
        )
        .bind(plan_id)
        .bind(start)
        .bind(end)
        .bind(grace_end)
        .bind(sub_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        if let Some(ref ledger) = self.ledger {
            let audit_json = serde_json::json!({
                "action": "CASH_APPROVED",
                "amount_lyd": price_txt,
                "payment_id": payment_id.to_string(),
                "period_days": period_days,
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, target_tenant_id, "SUB_PAYMENT", payment_id, &audit_json, now.timestamp_millis())
                .await
                .map_err(|_| SubscriptionError::Database)?;
        }

        tx.commit().await.map_err(|_| SubscriptionError::Database)?;
        Ok(payment_id)
    }

    pub async fn superdev_approve_bank_transfer(
        &self,
        reviewer_id: Uuid,
        payment_id: Uuid,
        note: Option<&str>,
    ) -> Result<(), SubscriptionError> {
        let target_uuid: Uuid = sqlx::query_scalar("SELECT superdev_get_payment_tenant($1)")
            .bind(payment_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| SubscriptionError::Database)?
            .flatten()
            .ok_or(SubscriptionError::NotFound("الدفعة غير موجودة."))?;
        let target_tenant_id = TenantId::new(target_uuid);
        let now = Utc::now();

        let mut tx = db::begin_tenant_tx(&self.pool, target_tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        let pay_row = sqlx::query(
            "SELECT subscription_id, plan_id, amount_lyd::text AS amount_txt, period_days, status \
             FROM subscription_payments WHERE id = $1 FOR UPDATE",
        )
        .bind(payment_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let Some(pay_row) = pay_row else {
            return Err(SubscriptionError::NotFound("الدفعة غير موجودة."));
        };
        let status: String = pay_row.try_get("status").map_err(|_| SubscriptionError::Database)?;
        if status != "PENDING" {
            return Err(SubscriptionError::Conflict("تمت مراجعة هذه الدفعة مسبقاً."));
        }
        let sub_id: Uuid = pay_row.try_get("subscription_id").map_err(|_| SubscriptionError::Database)?;
        let plan_id: Uuid = pay_row.try_get("plan_id").map_err(|_| SubscriptionError::Database)?;
        let amount_txt: String = pay_row.try_get("amount_txt").map_err(|_| SubscriptionError::Database)?;
        let period_days: i32 = pay_row.try_get("period_days").map_err(|_| SubscriptionError::Database)?;

        let sub_row = sqlx::query(
            "SELECT current_period_end, grace_days FROM subscriptions WHERE id = $1 FOR UPDATE",
        )
        .bind(sub_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;
        let current_end: Option<DateTime<Utc>> = sub_row.try_get("current_period_end").ok().flatten();
        let grace_days: i32 = sub_row.try_get("grace_days").unwrap_or(7);

        let (start, end, grace_end) =
            compute_renewal_window(current_end, now, period_days as i64, grace_days as i64);

        sqlx::query(
            "UPDATE subscription_payments SET status = 'APPROVED', reviewed_by_user_id = $1, review_note = $2, reviewed_at = $3 WHERE id = $4",
        )
        .bind(reviewer_id)
        .bind(note.map(str::trim))
        .bind(now)
        .bind(payment_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        sqlx::query(
            "UPDATE subscriptions SET plan_id = $1, status = 'ACTIVE', current_period_start = $2, current_period_end = $3, \
             grace_period_ends_at = $4, suspended_at = NULL, suspension_reason = NULL, updated_at = NOW() WHERE id = $5",
        )
        .bind(plan_id)
        .bind(start)
        .bind(end)
        .bind(grace_end)
        .bind(sub_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        if let Some(ref ledger) = self.ledger {
            let audit_json = serde_json::json!({
                "action": "BANK_TRANSFER_APPROVED",
                "amount_lyd": amount_txt,
                "payment_id": payment_id.to_string(),
                "period_days": period_days,
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, target_tenant_id, "SUB_PAYMENT", payment_id, &audit_json, now.timestamp_millis())
                .await
                .map_err(|_| SubscriptionError::Database)?;
        }

        tx.commit().await.map_err(|_| SubscriptionError::Database)?;
        Ok(())
    }

    pub async fn superdev_reject_bank_transfer(
        &self,
        reviewer_id: Uuid,
        payment_id: Uuid,
        note: &str,
    ) -> Result<(), SubscriptionError> {
        let clean_note = note.trim();
        if clean_note.is_empty() {
            return Err(SubscriptionError::InvalidInput("يجب إدخال سبب الرفض."));
        }

        let target_uuid: Uuid = sqlx::query_scalar("SELECT superdev_get_payment_tenant($1)")
            .bind(payment_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| SubscriptionError::Database)?
            .flatten()
            .ok_or(SubscriptionError::NotFound("الدفعة غير موجودة."))?;
        let target_tenant_id = TenantId::new(target_uuid);
        let now = Utc::now();

        let mut tx = db::begin_tenant_tx(&self.pool, target_tenant_id)
            .await
            .map_err(|_| SubscriptionError::Database)?;

        let status: Option<String> = sqlx::query_scalar(
            "SELECT status FROM subscription_payments WHERE id = $1 FOR UPDATE",
        )
        .bind(payment_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        let Some(status) = status else {
            return Err(SubscriptionError::NotFound("الدفعة غير موجودة."));
        };
        if status != "PENDING" {
            return Err(SubscriptionError::Conflict("تمت مراجعة هذه الدفعة مسبقاً."));
        }

        sqlx::query(
            "UPDATE subscription_payments SET status = 'REJECTED', reviewed_by_user_id = $1, review_note = $2, reviewed_at = $3 WHERE id = $4",
        )
        .bind(reviewer_id)
        .bind(clean_note)
        .bind(now)
        .bind(payment_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| SubscriptionError::Database)?;

        if let Some(ref ledger) = self.ledger {
            let audit_json = serde_json::json!({
                "action": "REJECTED",
                "payment_id": payment_id.to_string(),
                "reason": clean_note,
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, target_tenant_id, "SUB_PAYMENT", payment_id, &audit_json, now.timestamp_millis())
                .await
                .map_err(|_| SubscriptionError::Database)?;
        }

        tx.commit().await.map_err(|_| SubscriptionError::Database)?;
        Ok(())
    }

    pub async fn superdev_sweep_due_subscriptions(
        &self,
        now_utc: DateTime<Utc>,
    ) -> Result<i32, SubscriptionError> {
        let due_ids: Vec<Uuid> =
            sqlx::query_scalar("SELECT tenant_id FROM superdev_list_due_subscription_tenants($1, 200)")
                .bind(now_utc)
                .fetch_all(&self.pool)
                .await
                .map_err(|_| SubscriptionError::Database)?;

        let mut updated = 0i32;
        for tid_uuid in due_ids {
            let tid = TenantId::new(tid_uuid);
            let mut tx = db::begin_tenant_tx(&self.pool, tid)
                .await
                .map_err(|_| SubscriptionError::Database)?;

            if let Some(r) = sqlx::query(
                "SELECT id, status, trial_ends_at, current_period_end, grace_period_ends_at, grace_days \
                 FROM subscriptions WHERE tenant_id = $1 FOR UPDATE",
            )
            .bind(tid_uuid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| SubscriptionError::Database)?
            {
                let sub_id: Uuid = r.try_get("id").map_err(|_| SubscriptionError::Database)?;
                let status_raw: String = r.try_get("status").map_err(|_| SubscriptionError::Database)?;
                let current_status = SubscriptionStatus::from_db(&status_raw).map_err(|_| SubscriptionError::Database)?;
                let snap = SubscriptionSnapshot {
                    status: current_status,
                    trial_ends_at: r.try_get("trial_ends_at").ok().flatten(),
                    current_period_end: r.try_get("current_period_end").ok().flatten(),
                    grace_period_ends_at: r.try_get("grace_period_ends_at").ok().flatten(),
                    grace_days: r.try_get::<i32, _>("grace_days").unwrap_or(7) as i64,
                };
                let next_status = evaluate_subscription_state(&snap, now_utc);
                if next_status != current_status {
                    let suspended_at = if next_status == SubscriptionStatus::Suspended {
                        Some(now_utc)
                    } else {
                        None
                    };
                    let reason = if next_status == SubscriptionStatus::Suspended {
                        Some("انتهاء فترة الاشتراك وفترة السماح")
                    } else {
                        None
                    };
                    sqlx::query(
                        "UPDATE subscriptions SET status = $1, suspended_at = COALESCE($2, suspended_at), \
                         suspension_reason = COALESCE($3, suspension_reason), updated_at = NOW() WHERE id = $4",
                    )
                    .bind(next_status.as_str())
                    .bind(suspended_at)
                    .bind(reason)
                    .bind(sub_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| SubscriptionError::Database)?;
                    updated += 1;
                }
            }
            let _ = tx.commit().await;
        }
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_hide_internal_details() {
        assert_eq!(SubscriptionError::DuplicateReference.public_message(), "مرجع الحوالة مسجل مسبقاً.");
        assert_eq!(
            SubscriptionError::Suspended.public_message(),
            "انتهت صلاحية الاشتراك؛ الحساب في وضع القراءة فقط لحين التجديد."
        );
        assert!(!SubscriptionError::Database.public_message().to_lowercase().contains("sql"));
    }
}
