pub mod lock;
pub mod qr;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use resto_core::delivery::{
    compute_custody_amounts, compute_driver_commission_minor, compute_settlement_variance,
    CommissionType, CustodySettlementMode, OrderPaymentMode,
};
use resto_core::loyalty::{normalize_customer_phone, parse_decimal_to_minor};
use resto_core::TenantId;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db;
use crate::delivery::lock::{DistributedLock, LockAcquireOutcome, NoopDistributedLock};
use crate::ledger::AuditLedgerService;
use crate::grpc::proto::{DriverDispatchEvent, DriverDispatchEventType};
use crate::grpc::EventHub;
use resto_core::delivery_qr::PickupQrClaims;
use resto_core::loyalty::OrderDeliveredLoyaltyEvent;
use crate::delivery::qr::DeliveryQrSigner;
use crate::loyalty::LoyaltyEventConsumer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryError {
    Conflict(&'static str),
    Duplicate,
    NotFound(&'static str),
    InvalidInput(&'static str),
    Forbidden(&'static str),
    Database,
}

impl DeliveryError {
    pub fn public_message(&self) -> &'static str {
        match self {
            Self::Conflict(m) => m,
            Self::Duplicate => "السجل أو رقم الإيصال مسجل مسبقاً.",
            Self::NotFound(m) => m,
            Self::InvalidInput(m) => m,
            Self::Forbidden(m) => m,
            Self::Database => "تعذر تنفيذ عملية التوصيل على قاعدة البيانات.",
        }
    }
}

fn map_delivery_db_err(err: &sqlx::Error) -> DeliveryError {
    if let sqlx::Error::Database(db_err) = err {
        if db_err.code().as_deref() == Some("23505") {
            return DeliveryError::Duplicate;
        }
    }
    DeliveryError::Database
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactedDispatchDto {
    pub order_id: Uuid,
    pub branch_name: String,
    pub area_label: String,
    pub estimated_distance_m: Option<i32>,
    pub delivery_fee_minor: i64,
    pub payment_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveDeliveryDto {
    pub order_id: Uuid,
    pub invoice_number: String,
    pub status: String,
    pub branch_name: String,
    pub area_label: String,
    pub payment_mode: String,
    pub order_total_minor: i64,
    pub delivery_fee_minor: i64,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    /// يُملأ فقط في حالة `OUT_FOR_DELIVERY` بعد مسح QR الاستلام (#20).
    pub customer_address_full: Option<String>,
    pub customer_lat: Option<String>,
    pub customer_lng: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustodyItemDto {
    pub id: Uuid,
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub driver_id: Uuid,
    pub payment_mode: String,
    pub cod_expected_minor: i64,
    pub commission_earned_minor: i64,
    pub settlement_mode: String,
    pub expected_cash_handover_minor: i64,
    pub driver_payout_due_minor: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverSettlementDto {
    pub id: Uuid,
    pub driver_id: Uuid,
    pub settlement_mode: String,
    pub item_count: i32,
    pub expected_cash_handover_minor: i64,
    pub actual_cash_received_minor: i64,
    pub total_commission_minor: i64,
    pub driver_payout_due_minor: i64,
    pub variance_minor: i64,
    pub treasury_receipt_no: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickupQrIssueDto {
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub invoice_number: String,
    pub qr_token: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub full_name: String,
    pub phone_normalized: String,
    pub vehicle_type: String,
    pub commission_type: String,
    pub commission_value: i64,
    pub is_available: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryCompletionDto {
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub status: String,
    pub custody_item_id: Uuid,
    pub loyalty_emitted: bool,
}

#[derive(Clone)]
pub struct DeliveryService {
    pub pool: PgPool,
    pub dist_lock: Arc<dyn DistributedLock>,
    pub ledger: Option<Arc<AuditLedgerService>>,
    pub hub: Option<EventHub>,
    pub qr_signer: Option<Arc<DeliveryQrSigner>>,
    pub loyalty_consumer: Option<Arc<dyn LoyaltyEventConsumer>>,
}

impl DeliveryService {
    pub fn new(
        pool: PgPool,
        dist_lock: Option<Arc<dyn DistributedLock>>,
        ledger: Option<Arc<AuditLedgerService>>,
        hub: Option<EventHub>,
    ) -> Self {
        Self {
            pool,
            dist_lock: dist_lock.unwrap_or_else(|| Arc::new(NoopDistributedLock)),
            ledger,
            hub,
            qr_signer: None,
            loyalty_consumer: None,
        }
    }

    pub async fn list_available_dispatches(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<RedactedDispatchDto>, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let rows = sqlx::query(
            "SELECT order_id, branch_name, area_label, estimated_distance_m, delivery_fee_minor, payment_mode \
             FROM delivery_assignments WHERE tenant_id = $1 AND status = 'READY' ORDER BY created_at ASC LIMIT 100",
        )
        .bind(tenant_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(RedactedDispatchDto {
                order_id: r.try_get("order_id").map_err(|_| DeliveryError::Database)?,
                branch_name: r.try_get("branch_name").map_err(|_| DeliveryError::Database)?,
                area_label: r.try_get("area_label").map_err(|_| DeliveryError::Database)?,
                estimated_distance_m: r.try_get("estimated_distance_m").ok().flatten(),
                delivery_fee_minor: r.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?,
                payment_mode: r.try_get("payment_mode").map_err(|_| DeliveryError::Database)?,
            });
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_driver(
        &self,
        tenant_id: TenantId,
        user_id: Uuid,
        full_name: &str,
        raw_phone: &str,
        vehicle_type: &str,
        commission_type: &str,
        commission_value: i64,
        is_available: bool,
        is_active: bool,
    ) -> Result<Uuid, DeliveryError> {
        let phone = normalize_customer_phone(raw_phone)
            .map_err(|_| DeliveryError::InvalidInput("رقم هاتف السائق غير صالح."))?;
        let driver_id = Uuid::new_v4();
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let row_id: Uuid = sqlx::query_scalar(
            "INSERT INTO drivers (id, tenant_id, user_id, full_name, phone_normalized, vehicle_type, commission_type, commission_value, is_available, is_active) \
             VALUES ($1,$2,$3,$4,$5,UPPER($6),UPPER($7),$8,$9,$10) \
             ON CONFLICT (tenant_id, user_id) DO UPDATE SET \
              full_name = EXCLUDED.full_name, phone_normalized = EXCLUDED.phone_normalized, \
              vehicle_type = EXCLUDED.vehicle_type, commission_type = EXCLUDED.commission_type, \
              commission_value = EXCLUDED.commission_value, is_available = EXCLUDED.is_available, \
              is_active = EXCLUDED.is_active, updated_at = NOW() \
             RETURNING id",
        )
        .bind(driver_id)
        .bind(tenant_id.as_uuid())
        .bind(user_id)
        .bind(full_name.trim())
        .bind(phone)
        .bind(vehicle_type.trim())
        .bind(commission_type.trim())
        .bind(commission_value.max(0))
        .bind(is_available)
        .bind(is_active)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| map_delivery_db_err(&e))?;
        tx.commit().await.map_err(|e| map_delivery_db_err(&e))?;
        Ok(row_id)
    }

    /// قبول الطلب بقفل ذري مزدوج (Redis Lua + PostgreSQL conditional UPDATE).
    /// لا يُبث حدث `ORDER_LOCKED` إلا بعد نجاح `COMMIT`.
    pub async fn claim_delivery_order(
        &self,
        tenant_id: TenantId,
        driver_user_id: Uuid,
        order_id: Uuid,
    ) -> Result<ActiveDeliveryDto, DeliveryError> {
        let lock_key = format!("lock:delivery:order:{tenant_id}:{order_id}");
        let lock_token = Uuid::new_v4();
        let lock_tok_str = lock_token.to_string();

        let acquired = self
            .dist_lock
            .acquire(&lock_key, &lock_tok_str, Duration::from_secs(10))
            .await;
        if acquired == LockAcquireOutcome::AlreadyLocked {
            return Err(DeliveryError::Conflict("تم قبول الطلب مسبقاً أو لم يعد متاحاً."));
        }

        let res = self
            .claim_in_postgres(tenant_id, driver_user_id, order_id, lock_token)
            .await;

        if acquired == LockAcquireOutcome::Acquired {
            self.dist_lock.release(&lock_key, &lock_tok_str).await;
        }

        let dto = res?;
        if let Some(ref hub) = self.hub {
            hub.publish_driver(DriverDispatchEvent {
                tenant_id: tenant_id.to_string(),
                driver_id: driver_user_id.to_string(),
                event_type: DriverDispatchEventType::OrderLocked as i32,
                order_ref: dto.invoice_number.clone(),
                branch_name: dto.branch_name.clone(),
                approx_area: dto.area_label.clone(),
                approx_distance_km: String::new(),
                delivery_fee_decimal: String::new(),
                event_epoch_ms: Utc::now().timestamp_millis(),
            });
        }
        Ok(dto)
    }

    async fn claim_in_postgres(
        &self,
        tenant_id: TenantId,
        driver_user_id: Uuid,
        order_id: Uuid,
        lock_token: Uuid,
    ) -> Result<ActiveDeliveryDto, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?;

        let driver_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE AND is_available = TRUE FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير متاح حالياً."))?;

        // تحديث شرطي ذري يحسم التنافس نهائياً في PostgreSQL
        let row = sqlx::query(
            "UPDATE delivery_assignments \
             SET driver_id = $1, status = 'LOCKED', lock_token = $2, locked_at = NOW(), version = version + 1, updated_at = NOW() \
             WHERE tenant_id = $3 AND order_id = $4 AND status = 'READY' AND driver_id IS NULL \
             RETURNING order_id, invoice_number, branch_name, area_label, payment_mode, order_total_minor, delivery_fee_minor, customer_name, customer_phone",
        )
        .bind(driver_id)
        .bind(lock_token)
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;

        let Some(r) = row else {
            return Err(DeliveryError::Conflict("تم قبول الطلب مسبقاً أو لم يعد متاحاً."));
        };

        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        // حجب lat/lng والعنوان الكامل حتى مسح QR الاستلام (#20)
        Ok(ActiveDeliveryDto {
            order_id: r.try_get("order_id").map_err(|_| DeliveryError::Database)?,
            invoice_number: r.try_get("invoice_number").map_err(|_| DeliveryError::Database)?,
            status: "LOCKED".to_string(),
            branch_name: r.try_get("branch_name").map_err(|_| DeliveryError::Database)?,
            area_label: r.try_get("area_label").map_err(|_| DeliveryError::Database)?,
            payment_mode: r.try_get("payment_mode").map_err(|_| DeliveryError::Database)?,
            order_total_minor: r.try_get("order_total_minor").map_err(|_| DeliveryError::Database)?,
            delivery_fee_minor: r.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?,
            customer_name: r.try_get("customer_name").ok().flatten(),
            customer_phone: r.try_get("customer_phone").ok().flatten(),
            customer_address_full: None,
            customer_lat: None,
            customer_lng: None,
        })
    }

    /// دالة مشتركة مجهزة للمهمة #20 لإنشاء بند عهدة `OPEN` ذرياً فور تحوّل الطلب إلى `DELIVERED`.
    pub async fn create_custody_item_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        tenant_id: TenantId,
        assignment_id: Uuid,
        settlement_mode: CustodySettlementMode,
    ) -> Result<CustodyItemDto, DeliveryError> {
        let a_row = sqlx::query(
            "SELECT order_id, driver_id, status, payment_mode, order_subtotal_minor, delivery_fee_minor, order_total_minor \
             FROM delivery_assignments WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::NotFound("طلب التوصيل غير موجود."))?;

        let status: String = a_row.try_get("status").map_err(|_| DeliveryError::Database)?;
        if status != "DELIVERED" {
            return Err(DeliveryError::Conflict("لا يمكن إنشاء العهدة قبل إتمام التسليم."));
        }
        let order_id: Uuid = a_row.try_get("order_id").map_err(|_| DeliveryError::Database)?;
        let driver_id: Uuid = a_row.try_get("driver_id").map_err(|_| DeliveryError::Database)?;
        let pm_raw: String = a_row.try_get("payment_mode").map_err(|_| DeliveryError::Database)?;
        let subtotal: i64 = a_row.try_get("order_subtotal_minor").map_err(|_| DeliveryError::Database)?;
        let fee: i64 = a_row.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?;
        let total: i64 = a_row.try_get("order_total_minor").map_err(|_| DeliveryError::Database)?;

        let d_row = sqlx::query(
            "SELECT commission_type, commission_value FROM drivers WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let c_type_raw: String = d_row.try_get("commission_type").map_err(|_| DeliveryError::Database)?;
        let c_val: i64 = d_row.try_get("commission_value").map_err(|_| DeliveryError::Database)?;

        let c_type = match c_type_raw.as_str() {
            "PERCENT_OF_DELIVERY_FEE" => CommissionType::PercentOfDeliveryFee,
            "PERCENT_OF_ORDER_SUBTOTAL" => CommissionType::PercentOfOrderSubtotal,
            _ => CommissionType::FixedPerOrder,
        };
        let pm = if pm_raw == "PREPAID" {
            OrderPaymentMode::Prepaid
        } else {
            OrderPaymentMode::Cod
        };

        let commission = compute_driver_commission_minor(subtotal, fee, c_type, c_val)
            .map_err(|_| DeliveryError::InvalidInput("إعدادات عمولة السائق غير صالحة."))?;
        let amounts = compute_custody_amounts(pm, total, commission, settlement_mode)
            .map_err(|_| DeliveryError::InvalidInput("تعذر احتساب مبالغ العهدة."))?;

        let custody_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO driver_custody_items \
             (id, tenant_id, assignment_id, order_id, driver_id, payment_mode, cod_expected_minor, commission_earned_minor, settlement_mode, expected_cash_handover_minor, driver_payout_due_minor, status) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'OPEN')",
        )
        .bind(custody_id)
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .bind(order_id)
        .bind(driver_id)
        .bind(pm.as_str())
        .bind(amounts.cod_expected_minor)
        .bind(commission)
        .bind(settlement_mode.as_str())
        .bind(amounts.expected_cash_handover_minor)
        .bind(amounts.driver_payout_due_minor)
        .execute(&mut **tx)
        .await
        .map_err(|e| map_delivery_db_err(&e))?;

        Ok(CustodyItemDto {
            id: custody_id,
            assignment_id,
            order_id,
            driver_id,
            payment_mode: pm.as_str().to_string(),
            cod_expected_minor: amounts.cod_expected_minor,
            commission_earned_minor: commission,
            settlement_mode: settlement_mode.as_str().to_string(),
            expected_cash_handover_minor: amounts.expected_cash_handover_minor,
            driver_payout_due_minor: amounts.driver_payout_due_minor,
            status: "OPEN".to_string(),
        })
    }

    pub async fn release_delivery_lock(
        &self,
        tenant_id: TenantId,
        order_id: Uuid,
        reason: &str,
    ) -> Result<(), DeliveryError> {
        let clean_reason = reason.trim();
        if clean_reason.is_empty() {
            return Err(DeliveryError::InvalidInput("يجب إدخال سبب فك القفل."));
        }
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let res = sqlx::query(
            "UPDATE delivery_assignments SET status = 'READY', driver_id = NULL, lock_token = NULL, locked_at = NULL, \
             cancelled_reason = $1, version = version + 1, updated_at = NOW() \
             WHERE tenant_id = $2 AND order_id = $3 AND status = 'LOCKED'",
        )
        .bind(clean_reason)
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        if res.rows_affected() == 0 {
            return Err(DeliveryError::Conflict("الطلب ليس في حالة قفل قابلة للفك."));
        }
        tx.commit().await.map_err(|_| DeliveryError::Database)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn settle_driver_custody(
        &self,
        tenant_id: TenantId,
        settled_by_user_id: Uuid,
        driver_id: Uuid,
        custody_item_ids: &[Uuid],
        actual_cash_received_raw: &str,
        settlement_mode: CustodySettlementMode,
        treasury_receipt_no: &str,
        note: Option<&str>,
    ) -> Result<DriverSettlementDto, DeliveryError> {
        let clean_receipt = treasury_receipt_no.trim();
        if clean_receipt.is_empty() || custody_item_ids.is_empty() {
            return Err(DeliveryError::InvalidInput("معرّفات العهدة ورقم إيصال الخزينة مطلوبان."));
        }
        let unique_ids: HashSet<Uuid> = custody_item_ids.iter().copied().collect();
        if unique_ids.len() != custody_item_ids.len() {
            return Err(DeliveryError::InvalidInput("يوجد تكرار في قائمة بنود العهدة."));
        }
        let actual_cash_minor = parse_decimal_to_minor(actual_cash_received_raw, 2)
            .map_err(|_| DeliveryError::InvalidInput("المبلغ النقدي المستلم غير صالح."))?;

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?;

        // ترتيب الأقفال الثابت: drivers -> driver_custody_items (ORDER BY id) -> tenant_chain_heads
        let exists_driver: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM drivers WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        if exists_driver.is_none() {
            return Err(DeliveryError::NotFound("السائق غير موجود."));
        }

        let rows = sqlx::query(
            "SELECT id, expected_cash_handover_minor, commission_earned_minor, driver_payout_due_minor, status, driver_id \
             FROM driver_custody_items WHERE tenant_id = $1 AND id = ANY($2) ORDER BY id ASC FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(custody_item_ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;

        if rows.len() != custody_item_ids.len() {
            return Err(DeliveryError::Conflict("بعض بنود العهدة غير موجودة أو تمت تسويتها مسبقاً."));
        }

        let mut expected_total = 0i64;
        let mut comm_total = 0i64;
        let mut payout_total = 0i64;
        for r in &rows {
            let st: String = r.try_get("status").map_err(|_| DeliveryError::Database)?;
            let did: Uuid = r.try_get("driver_id").map_err(|_| DeliveryError::Database)?;
            if st != "OPEN" || did != driver_id {
                return Err(DeliveryError::Conflict("بنود العهدة المختارة ليست مفتوحة أو لا تخص هذا السائق."));
            }
            expected_total += r.try_get::<i64, _>("expected_cash_handover_minor").map_err(|_| DeliveryError::Database)?;
            comm_total += r.try_get::<i64, _>("commission_earned_minor").map_err(|_| DeliveryError::Database)?;
            payout_total += r.try_get::<i64, _>("driver_payout_due_minor").map_err(|_| DeliveryError::Database)?;
        }

        let variance_minor = compute_settlement_variance(expected_total, actual_cash_minor);
        let settlement_id = Uuid::new_v4();
        let item_count = custody_item_ids.len() as i32;

        sqlx::query(
            "INSERT INTO driver_settlements \
             (id, tenant_id, driver_id, settled_by_user_id, settlement_mode, item_count, expected_cash_handover_minor, actual_cash_received_minor, total_commission_minor, driver_payout_due_minor, variance_minor, treasury_receipt_no, note) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(settlement_id)
        .bind(tenant_id.as_uuid())
        .bind(driver_id)
        .bind(settled_by_user_id)
        .bind(settlement_mode.as_str())
        .bind(item_count)
        .bind(expected_total)
        .bind(actual_cash_minor)
        .bind(comm_total)
        .bind(payout_total)
        .bind(variance_minor)
        .bind(clean_receipt)
        .bind(note.map(str::trim))
        .execute(&mut *tx)
        .await
        .map_err(|e| map_delivery_db_err(&e))?;

        sqlx::query(
            "UPDATE driver_custody_items SET status = 'SETTLED', settlement_id = $1, settled_at = NOW() \
             WHERE tenant_id = $2 AND id = ANY($3)",
        )
        .bind(settlement_id)
        .bind(tenant_id.as_uuid())
        .bind(custody_item_ids)
        .execute(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;

        // تسجيل CUSTODY ذرياً في السجل التشفيري بدون أي PII
        if let Some(ref ledger) = self.ledger {
            let payload = serde_json::json!({
                "settlement_id": settlement_id.to_string(),
                "driver_id": driver_id.to_string(),
                "item_count": item_count,
                "expected_cash_handover_minor": expected_total,
                "actual_cash_received_minor": actual_cash_minor,
                "total_commission_minor": comm_total,
                "variance_minor": variance_minor,
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, tenant_id, "CUSTODY", settlement_id, &payload, Utc::now().timestamp_millis())
                .await
                .map_err(|_| DeliveryError::Database)?;
        }

        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        Ok(DriverSettlementDto {
            id: settlement_id,
            driver_id,
            settlement_mode: settlement_mode.as_str().to_string(),
            item_count,
            expected_cash_handover_minor: expected_total,
            actual_cash_received_minor: actual_cash_minor,
            total_commission_minor: comm_total,
            driver_payout_due_minor: payout_total,
            variance_minor,
            treasury_receipt_no: clean_receipt.to_string(),
        })
    }

    /// إصدار رمز QR الاستلام للطباعة الحرارية 80mm (حصرياً لـ CASHIER / MANAGER — لا يُعاد للسائق أبداً).
    pub async fn issue_pickup_qr(
        &self,
        tenant_id: TenantId,
        order_id: Uuid,
    ) -> Result<PickupQrIssueDto, DeliveryError> {
        let signer = self
            .qr_signer
            .as_ref()
            .ok_or(DeliveryError::Forbidden("مفتاح توقيع QR الاستلام غير مهيأ."))?;
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(signer.config.ttl_seconds);

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let row = sqlx::query(
            "SELECT id, invoice_number, status, pickup_qr_nonce, pickup_qr_consumed_at, pickup_qr_locked \
             FROM delivery_assignments WHERE tenant_id = $1 AND order_id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::NotFound("طلب التوصيل غير موجود."))?;

        let status: String = row.try_get("status").map_err(|_| DeliveryError::Database)?;
        let consumed: Option<chrono::DateTime<Utc>> = row.try_get("pickup_qr_consumed_at").ok().flatten();
        let locked: bool = row.try_get("pickup_qr_locked").unwrap_or(false);
        if !(status == "READY" || status == "LOCKED") || consumed.is_some() || locked {
            return Err(DeliveryError::Conflict("لا يمكن إصدار رمز QR لهذا الطلب في حالته الحالية."));
        }

        let assignment_id: Uuid = row.try_get("id").map_err(|_| DeliveryError::Database)?;
        let invoice_number: String = row.try_get("invoice_number").map_err(|_| DeliveryError::Database)?;
        let nonce: Uuid = row.try_get("pickup_qr_nonce").map_err(|_| DeliveryError::Database)?;

        sqlx::query(
            "UPDATE delivery_assignments SET pickup_qr_key_version = $1, pickup_qr_expires_at = $2, updated_at = NOW() \
             WHERE tenant_id = $3 AND id = $4",
        )
        .bind(signer.config.active_version as i32)
        .bind(expires_at)
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        let claims = PickupQrClaims {
            tenant_id: tenant_id.as_uuid(),
            assignment_id,
            order_id,
            invoice_number: invoice_number.clone(),
            pickup_qr_nonce: nonce,
            expires_at_epoch_s: expires_at.timestamp(),
        };
        let qr_token = signer
            .sign(&claims)
            .map_err(|_| DeliveryError::InvalidInput("تعذر توقيع رمز QR."))?;

        Ok(PickupQrIssueDto {
            assignment_id,
            order_id,
            invoice_number,
            qr_token,
            expires_at: expires_at.to_rfc3339(),
        })
    }

    /// تدوير nonce رمز QR لإبطال أي إيصال مسرّب أو فك قفل المحاولات الفاشلة (MANAGER فقط).
    pub async fn rotate_pickup_qr(
        &self,
        tenant_id: TenantId,
        order_id: Uuid,
        reason: &str,
    ) -> Result<PickupQrIssueDto, DeliveryError> {
        let clean_reason = reason.trim();
        if clean_reason.is_empty() {
            return Err(DeliveryError::InvalidInput("يجب إدخال سبب تدوير رمز QR."));
        }
        let signer = self
            .qr_signer
            .as_ref()
            .ok_or(DeliveryError::Forbidden("مفتاح توقيع QR غير مهيأ."))?;
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(signer.config.ttl_seconds);
        let new_nonce = Uuid::new_v4();

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let row = sqlx::query(
            "UPDATE delivery_assignments \
             SET pickup_qr_nonce = $1, pickup_qr_key_version = $2, pickup_qr_expires_at = $3, \
                 pickup_qr_failed_attempts = 0, pickup_qr_locked = FALSE, updated_at = NOW() \
             WHERE tenant_id = $4 AND order_id = $5 AND status IN ('READY', 'LOCKED') AND pickup_qr_consumed_at IS NULL \
             RETURNING id, invoice_number",
        )
        .bind(new_nonce)
        .bind(signer.config.active_version as i32)
        .bind(expires_at)
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::Conflict("لا يمكن تدوير رمز QR لهذا الطلب."))?;

        let assignment_id: Uuid = row.try_get("id").map_err(|_| DeliveryError::Database)?;
        let invoice_number: String = row.try_get("invoice_number").map_err(|_| DeliveryError::Database)?;

        if let Some(ref ledger) = self.ledger {
            let payload = serde_json::json!({
                "action": "QR_ROTATED",
                "assignment_id": assignment_id.to_string(),
                "order_id": order_id.to_string(),
                "reason": clean_reason,
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, tenant_id, "DELIVERY", assignment_id, &payload, now.timestamp_millis())
                .await
                .map_err(|_| DeliveryError::Database)?;
        }
        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        let claims = PickupQrClaims {
            tenant_id: tenant_id.as_uuid(),
            assignment_id,
            order_id,
            invoice_number: invoice_number.clone(),
            pickup_qr_nonce: new_nonce,
            expires_at_epoch_s: expires_at.timestamp(),
        };
        let qr_token = signer
            .sign(&claims)
            .map_err(|_| DeliveryError::InvalidInput("تعذر توقيع رمز QR."))?;

        Ok(PickupQrIssueDto {
            assignment_id,
            order_id,
            invoice_number,
            qr_token,
            expires_at: expires_at.to_rfc3339(),
        })
    }

    /// مسح رمز QR الاستلام -> الانتقال إلى `OUT_FOR_DELIVERY` وكشف موقع الزبون (`lat/lng`) للسائق الفائز فقط.
    /// مُستثنى من `Write-Guard` لعدم تعليق طلب `LOCKED` فعلي عند تحوّل الاشتراك إلى `SUSPENDED`.
    pub async fn verify_pickup_qr_and_start_delivery(
        &self,
        tenant_id: TenantId,
        driver_user_id: Uuid,
        order_id: Uuid,
        scanned_qr_token: &str,
    ) -> Result<ActiveDeliveryDto, DeliveryError> {
        let signer = self
            .qr_signer
            .as_ref()
            .ok_or(DeliveryError::Forbidden("مفتاح التحقق من QR غير مهيأ."))?;
        let now = Utc::now();

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?;

        let driver_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير فعّال."))?;

        let r = sqlx::query(
            "SELECT id, invoice_number, branch_name, area_label, payment_mode, order_total_minor, delivery_fee_minor, \
                    status, driver_id, pickup_qr_nonce, pickup_qr_expires_at, pickup_qr_consumed_at, \
                    pickup_qr_failed_attempts, pickup_qr_locked, customer_name, customer_phone, \
                    customer_address_full, customer_lat::text AS lat_txt, customer_lng::text AS lng_txt \
             FROM delivery_assignments WHERE tenant_id = $1 AND order_id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::NotFound("طلب التوصيل غير موجود."))?;

        let assignment_id: Uuid = r.try_get("id").map_err(|_| DeliveryError::Database)?;
        let status: String = r.try_get("status").map_err(|_| DeliveryError::Database)?;
        let assigned_driver: Option<Uuid> = r.try_get("driver_id").ok().flatten();
        if status != "LOCKED" || assigned_driver != Some(driver_id) {
            return Err(DeliveryError::Conflict("الطلب غير محجوز لهذا السائق أو تم استلامه مسبقاً."));
        }

        let consumed: Option<chrono::DateTime<Utc>> = r.try_get("pickup_qr_consumed_at").ok().flatten();
        let locked: bool = r.try_get("pickup_qr_locked").unwrap_or(false);
        if consumed.is_some() || locked {
            return Err(DeliveryError::Conflict("تم استهلاك أو قفل رمز QR لهذا الطلب. راجع المدير لتدويره."));
        }

        let invoice_number: String = r.try_get("invoice_number").map_err(|_| DeliveryError::Database)?;
        let nonce: Uuid = r.try_get("pickup_qr_nonce").map_err(|_| DeliveryError::Database)?;
        let exp: Option<chrono::DateTime<Utc>> = r.try_get("pickup_qr_expires_at").ok().flatten();
        let failed_attempts: i32 = r.try_get("pickup_qr_failed_attempts").unwrap_or(0);

        let expected_claims = PickupQrClaims {
            tenant_id: tenant_id.as_uuid(),
            assignment_id,
            order_id,
            invoice_number: invoice_number.clone(),
            pickup_qr_nonce: nonce,
            expires_at_epoch_s: exp.map(|e| e.timestamp()).unwrap_or(0),
        };

        if signer.verify(scanned_qr_token, &expected_claims, now.timestamp()).is_err() {
            let new_attempts = failed_attempts + 1;
            let lock_now = new_attempts >= signer.config.max_failed_attempts;
            sqlx::query(
                "UPDATE delivery_assignments SET pickup_qr_failed_attempts = $1, pickup_qr_locked = $2, updated_at = NOW() \
                 WHERE tenant_id = $3 AND id = $4",
            )
            .bind(new_attempts)
            .bind(lock_now)
            .bind(tenant_id.as_uuid())
            .bind(assignment_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?;
            // COMMIT للعداد قبل إرجاع الخطأ حتى لا يتراجع القفل مع rollback!
            let _ = tx.commit().await;
            return Err(DeliveryError::InvalidInput("رمز QR غير مطابق لهذا الطلب أو منتهي الصلاحية."));
        }

        sqlx::query(
            "UPDATE delivery_assignments \
             SET status = 'OUT_FOR_DELIVERY', picked_up_at = NOW(), pickup_qr_consumed_at = NOW(), version = version + 1, updated_at = NOW() \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;

        if let Some(ref ledger) = self.ledger {
            let payload = serde_json::json!({
                "action": "PICKED_UP",
                "assignment_id": assignment_id.to_string(),
                "order_id": order_id.to_string(),
                "driver_id": driver_id.to_string(),
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, tenant_id, "DELIVERY", assignment_id, &payload, now.timestamp_millis())
                .await
                .map_err(|_| DeliveryError::Database)?;
        }

        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        let branch_name: String = r.try_get("branch_name").map_err(|_| DeliveryError::Database)?;
        let area_label: String = r.try_get("area_label").map_err(|_| DeliveryError::Database)?;
        if let Some(ref hub) = self.hub {
            hub.publish_driver(DriverDispatchEvent {
                tenant_id: tenant_id.to_string(),
                driver_id: driver_user_id.to_string(),
                event_type: DriverDispatchEventType::OrderPickedUp as i32,
                order_ref: invoice_number.clone(),
                branch_name: branch_name.clone(),
                approx_area: area_label.clone(),
                approx_distance_km: String::new(),
                delivery_fee_decimal: String::new(),
                event_epoch_ms: now.timestamp_millis(),
            });
        }

        Ok(ActiveDeliveryDto {
            order_id,
            invoice_number,
            status: "OUT_FOR_DELIVERY".to_string(),
            branch_name,
            area_label,
            payment_mode: r.try_get("payment_mode").map_err(|_| DeliveryError::Database)?,
            order_total_minor: r.try_get("order_total_minor").map_err(|_| DeliveryError::Database)?,
            delivery_fee_minor: r.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?,
            customer_name: r.try_get("customer_name").ok().flatten(),
            customer_phone: r.try_get("customer_phone").ok().flatten(),
            customer_address_full: r.try_get("customer_address_full").ok().flatten(),
            customer_lat: r.try_get("lat_txt").ok().flatten(),
            customer_lng: r.try_get("lng_txt").ok().flatten(),
        })
    }

    /// إتمام التسليم (`OUT_FOR_DELIVERY -> DELIVERED`) + إنشاء العهدة ذرياً + إطلاق حدث الولاء بعد COMMIT.
    /// مُستثنى من `Write-Guard` لعدم تعليق عهدة طلب جارٍ عند `SUSPENDED`.
    pub async fn complete_delivery_order(
        &self,
        tenant_id: TenantId,
        driver_user_id: Uuid,
        order_id: Uuid,
        completion_note: Option<&str>,
    ) -> Result<DeliveryCompletionDto, DeliveryError> {
        let now = Utc::now();
        let loyalty_idem = Uuid::new_v4();

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?;

        // ترتيب الأقفال الثابت: drivers -> delivery_assignments -> driver_custody_items -> tenant_chain_heads
        let driver_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير فعّال."))?;

        let a_row = sqlx::query(
            "SELECT id, status, driver_id, order_subtotal_minor, delivery_fee_minor, customer_id, customer_phone, default_settlement_mode \
             FROM delivery_assignments WHERE tenant_id = $1 AND order_id = $2 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::NotFound("طلب التوصيل غير موجود."))?;

        let assignment_id: Uuid = a_row.try_get("id").map_err(|_| DeliveryError::Database)?;
        let status: String = a_row.try_get("status").map_err(|_| DeliveryError::Database)?;
        let assigned_driver: Option<Uuid> = a_row.try_get("driver_id").ok().flatten();
        if status != "OUT_FOR_DELIVERY" || assigned_driver != Some(driver_id) {
            return Err(DeliveryError::Conflict("لا يمكن إتمام هذا الطلب في حالته الحالية."));
        }

        let subtotal: i64 = a_row.try_get("order_subtotal_minor").map_err(|_| DeliveryError::Database)?;
        let fee: i64 = a_row.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?;
        let customer_id: Option<Uuid> = a_row.try_get("customer_id").ok().flatten();
        let customer_phone: Option<String> = a_row.try_get("customer_phone").ok().flatten();
        let sm_raw: String = a_row.try_get("default_settlement_mode").unwrap_or_else(|_| "GROSS_COD".to_string());
        let settlement_mode = if sm_raw == "NET_AFTER_COMMISSION" {
            CustodySettlementMode::NetAfterCommission
        } else {
            CustodySettlementMode::GrossCod
        };

        sqlx::query(
            "UPDATE delivery_assignments \
             SET status = 'DELIVERED', delivered_at = NOW(), loyalty_idempotency_key = $1, \
                 delivery_completion_note = $2, version = version + 1, updated_at = NOW() \
             WHERE tenant_id = $3 AND id = $4",
        )
        .bind(loyalty_idem)
        .bind(completion_note.map(str::trim))
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;

        let custody = Self::create_custody_item_in_tx(&mut tx, tenant_id, assignment_id, settlement_mode).await?;

        if let Some(ref ledger) = self.ledger {
            let payload = serde_json::json!({
                "action": "DELIVERED",
                "assignment_id": assignment_id.to_string(),
                "order_id": order_id.to_string(),
                "driver_id": driver_id.to_string(),
                "custody_item_id": custody.id.to_string(),
            })
            .to_string();
            ledger
                .append_in_tx(&mut tx, tenant_id, "DELIVERY", assignment_id, &payload, now.timestamp_millis())
                .await
                .map_err(|_| DeliveryError::Database)?;
        }

        tx.commit().await.map_err(|_| DeliveryError::Database)?;

        // إطلاق حدث الولاء بعد نجاح COMMIT فقط (ولا يتراجع التسليم عند تعذر الولاء مؤقتاً)
        let mut loyalty_emitted = false;
        if let Some(ref consumer) = self.loyalty_consumer {
            let ev = OrderDeliveredLoyaltyEvent {
                event_id: Uuid::new_v4(),
                idempotency_key: loyalty_idem,
                tenant_id: tenant_id.as_uuid(),
                customer_id,
                customer_phone,
                order_id,
                order_subtotal_minor: subtotal,
                delivery_fee_minor: fee,
                currency_minor_factor: 100,
                occurred_at_epoch_ms: now.timestamp_millis(),
            };
            match consumer.handle_order_delivered(ev).await {
                Ok(_) => {
                    loyalty_emitted = true;
                    if let Ok(mut mark_tx) = db::begin_tenant_tx(&self.pool, tenant_id).await {
                        let _ = sqlx::query(
                            "UPDATE delivery_assignments SET loyalty_emitted_at = NOW() WHERE tenant_id = $1 AND id = $2",
                        )
                        .bind(tenant_id.as_uuid())
                        .bind(assignment_id)
                        .execute(&mut *mark_tx)
                        .await;
                        let _ = mark_tx.commit().await;
                    }
                }
                Err(_) => {
                    tracing::warn!(order_id = %order_id, "loyalty event emission deferred for retry");
                }
            }
        }

        Ok(DeliveryCompletionDto {
            assignment_id,
            order_id,
            status: "DELIVERED".to_string(),
            custody_item_id: custody.id,
            loyalty_emitted,
        })
    }

    pub async fn list_drivers(&self, tenant_id: TenantId) -> Result<Vec<DriverDto>, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let rows = sqlx::query(
            "SELECT id, user_id, full_name, phone_normalized, vehicle_type, commission_type, commission_value, is_available, is_active \
             FROM drivers WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 200",
        )
        .bind(tenant_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(DriverDto {
                id: r.try_get("id").map_err(|_| DeliveryError::Database)?,
                user_id: r.try_get("user_id").map_err(|_| DeliveryError::Database)?,
                full_name: r.try_get("full_name").map_err(|_| DeliveryError::Database)?,
                phone_normalized: r.try_get("phone_normalized").map_err(|_| DeliveryError::Database)?,
                vehicle_type: r.try_get("vehicle_type").map_err(|_| DeliveryError::Database)?,
                commission_type: r.try_get("commission_type").map_err(|_| DeliveryError::Database)?,
                commission_value: r.try_get("commission_value").map_err(|_| DeliveryError::Database)?,
                is_available: r.try_get("is_available").map_err(|_| DeliveryError::Database)?,
                is_active: r.try_get("is_active").map_err(|_| DeliveryError::Database)?,
            });
        }
        Ok(out)
    }

    /// قائمة الطلبات الجارية للسائق الحالي مع فرض التكشف التدريجي للخصوصية:
    /// - `LOCKED`: يعرض الاسم والهاتف ورقم الفاتورة ويخفي العنوان الكامل و`lat/lng`.
    /// - `OUT_FOR_DELIVERY`: يكشف العنوان الكامل و`lat/lng` بعد مسح QR الاستلام.
    pub async fn list_my_active_deliveries(
        &self,
        tenant_id: TenantId,
        driver_user_id: Uuid,
    ) -> Result<Vec<ActiveDeliveryDto>, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let driver_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير فعّال."))?;

        let rows = sqlx::query(
            "SELECT order_id, invoice_number, status, branch_name, area_label, payment_mode, \
                    order_total_minor, delivery_fee_minor, customer_name, customer_phone, \
                    customer_address_full, customer_lat::text AS lat_txt, customer_lng::text AS lng_txt \
             FROM delivery_assignments \
             WHERE tenant_id = $1 AND driver_id = $2 AND status IN ('LOCKED', 'OUT_FOR_DELIVERY') \
             ORDER BY locked_at DESC NULLS LAST, created_at DESC LIMIT 50",
        )
        .bind(tenant_id.as_uuid())
        .bind(driver_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let status: String = r.try_get("status").map_err(|_| DeliveryError::Database)?;
            let reveal_location = status == "OUT_FOR_DELIVERY";
            out.push(ActiveDeliveryDto {
                order_id: r.try_get("order_id").map_err(|_| DeliveryError::Database)?,
                invoice_number: r.try_get("invoice_number").map_err(|_| DeliveryError::Database)?,
                status,
                branch_name: r.try_get("branch_name").map_err(|_| DeliveryError::Database)?,
                area_label: r.try_get("area_label").map_err(|_| DeliveryError::Database)?,
                payment_mode: r.try_get("payment_mode").map_err(|_| DeliveryError::Database)?,
                order_total_minor: r.try_get("order_total_minor").map_err(|_| DeliveryError::Database)?,
                delivery_fee_minor: r.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?,
                customer_name: r.try_get("customer_name").ok().flatten(),
                customer_phone: r.try_get("customer_phone").ok().flatten(),
                customer_address_full: if reveal_location {
                    r.try_get("customer_address_full").ok().flatten()
                } else {
                    None
                },
                customer_lat: if reveal_location {
                    r.try_get("lat_txt").ok().flatten()
                } else {
                    None
                },
                customer_lng: if reveal_location {
                    r.try_get("lng_txt").ok().flatten()
                } else {
                    None
                },
            });
        }
        Ok(out)
    }

    pub async fn list_driver_custody_items(
        &self,
        tenant_id: TenantId,
        driver_id_filter: Option<Uuid>,
        requester_driver_user_id: Option<Uuid>,
        status_filter: Option<&str>,
    ) -> Result<Vec<CustodyItemDto>, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;

        let effective_driver_id = if let Some(user_id) = requester_driver_user_id {
            let own_id: Uuid = sqlx::query_scalar(
                "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE",
            )
            .bind(tenant_id.as_uuid())
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?
            .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير فعّال."))?;
            Some(own_id)
        } else {
            driver_id_filter
        };

        let status_norm = status_filter
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| matches!(s.as_str(), "OPEN" | "SETTLED" | "DISPUTED"));

        let rows = sqlx::query(
            "SELECT id, assignment_id, order_id, driver_id, payment_mode, cod_expected_minor, \
                    commission_earned_minor, settlement_mode, expected_cash_handover_minor, \
                    driver_payout_due_minor, status \
             FROM driver_custody_items \
             WHERE tenant_id = $1 \
               AND ($2::uuid IS NULL OR driver_id = $2) \
               AND ($3::text IS NULL OR status = $3) \
             ORDER BY created_at DESC LIMIT 100",
        )
        .bind(tenant_id.as_uuid())
        .bind(effective_driver_id)
        .bind(status_norm)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(CustodyItemDto {
                id: r.try_get("id").map_err(|_| DeliveryError::Database)?,
                assignment_id: r.try_get("assignment_id").map_err(|_| DeliveryError::Database)?,
                order_id: r.try_get("order_id").map_err(|_| DeliveryError::Database)?,
                driver_id: r.try_get("driver_id").map_err(|_| DeliveryError::Database)?,
                payment_mode: r.try_get("payment_mode").map_err(|_| DeliveryError::Database)?,
                cod_expected_minor: r.try_get("cod_expected_minor").map_err(|_| DeliveryError::Database)?,
                commission_earned_minor: r.try_get("commission_earned_minor").map_err(|_| DeliveryError::Database)?,
                settlement_mode: r.try_get("settlement_mode").map_err(|_| DeliveryError::Database)?,
                expected_cash_handover_minor: r.try_get("expected_cash_handover_minor").map_err(|_| DeliveryError::Database)?,
                driver_payout_due_minor: r.try_get("driver_payout_due_minor").map_err(|_| DeliveryError::Database)?,
                status: r.try_get("status").map_err(|_| DeliveryError::Database)?,
            });
        }
        Ok(out)
    }

    pub async fn list_driver_settlements(
        &self,
        tenant_id: TenantId,
        driver_id_filter: Option<Uuid>,
        requester_driver_user_id: Option<Uuid>,
    ) -> Result<Vec<DriverSettlementDto>, DeliveryError> {
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;

        let effective_driver_id = if let Some(user_id) = requester_driver_user_id {
            let own_id: Uuid = sqlx::query_scalar(
                "SELECT id FROM drivers WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE",
            )
            .bind(tenant_id.as_uuid())
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| DeliveryError::Database)?
            .ok_or(DeliveryError::Forbidden("حساب السائق غير مسجل أو غير فعّال."))?;
            Some(own_id)
        } else {
            driver_id_filter
        };

        let rows = sqlx::query(
            "SELECT id, driver_id, settlement_mode, item_count, expected_cash_handover_minor, \
                    actual_cash_received_minor, total_commission_minor, driver_payout_due_minor, \
                    variance_minor, treasury_receipt_no \
             FROM driver_settlements \
             WHERE tenant_id = $1 \
               AND ($2::uuid IS NULL OR driver_id = $2) \
             ORDER BY settled_at DESC LIMIT 100",
        )
        .bind(tenant_id.as_uuid())
        .bind(effective_driver_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        let _ = tx.commit().await;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(DriverSettlementDto {
                id: r.try_get("id").map_err(|_| DeliveryError::Database)?,
                driver_id: r.try_get("driver_id").map_err(|_| DeliveryError::Database)?,
                settlement_mode: r.try_get("settlement_mode").map_err(|_| DeliveryError::Database)?,
                item_count: r.try_get("item_count").map_err(|_| DeliveryError::Database)?,
                expected_cash_handover_minor: r.try_get("expected_cash_handover_minor").map_err(|_| DeliveryError::Database)?,
                actual_cash_received_minor: r.try_get("actual_cash_received_minor").map_err(|_| DeliveryError::Database)?,
                total_commission_minor: r.try_get("total_commission_minor").map_err(|_| DeliveryError::Database)?,
                driver_payout_due_minor: r.try_get("driver_payout_due_minor").map_err(|_| DeliveryError::Database)?,
                variance_minor: r.try_get("variance_minor").map_err(|_| DeliveryError::Database)?,
                treasury_receipt_no: r.try_get("treasury_receipt_no").map_err(|_| DeliveryError::Database)?,
            });
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_ready_dispatch(
        &self,
        tenant_id: TenantId,
        order_id: Uuid,
        branch_name: &str,
        invoice_number: &str,
        payment_mode: &str,
        order_subtotal_minor: i64,
        delivery_fee_minor: i64,
        area_label: &str,
        estimated_distance_m: Option<i32>,
        customer_name: Option<&str>,
        customer_phone: Option<&str>,
        customer_address_full: Option<&str>,
        customer_lat: Option<&str>,
        customer_lng: Option<&str>,
        customer_id: Option<Uuid>,
    ) -> Result<RedactedDispatchDto, DeliveryError> {
        let pm = payment_mode.trim().to_ascii_uppercase();
        if pm != "COD" && pm != "PREPAID" {
            return Err(DeliveryError::InvalidInput("نوع الدفع يجب أن يكون COD أو PREPAID."));
        }
        if order_subtotal_minor < 0 || delivery_fee_minor < 0 {
            return Err(DeliveryError::InvalidInput("المبالغ المالية لا يمكن أن تكون سالبة."));
        }
        let order_total_minor = order_subtotal_minor
            .checked_add(delivery_fee_minor)
            .ok_or(DeliveryError::InvalidInput("تجاوز المبلغ الحد المسموح."))?;

        let assignment_id = Uuid::new_v4();
        let now = Utc::now();
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;

        sqlx::query(
            "INSERT INTO delivery_assignments ( \
                id, tenant_id, order_id, branch_name, invoice_number, status, payment_mode, \
                order_subtotal_minor, delivery_fee_minor, order_total_minor, area_label, \
                estimated_distance_m, customer_name, customer_phone, customer_address_full, \
                customer_lat, customer_lng, customer_id \
             ) VALUES ( \
                $1,$2,$3,$4,$5,'READY',$6,$7,$8,$9,$10,$11,$12,$13,$14,$15::numeric,$16::numeric,$17 \
             )",
        )
        .bind(assignment_id)
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .bind(branch_name.trim())
        .bind(invoice_number.trim())
        .bind(&pm)
        .bind(order_subtotal_minor)
        .bind(delivery_fee_minor)
        .bind(order_total_minor)
        .bind(area_label.trim())
        .bind(estimated_distance_m)
        .bind(customer_name.map(str::trim))
        .bind(customer_phone.map(str::trim))
        .bind(customer_address_full.map(str::trim))
        .bind(customer_lat.map(str::trim).filter(|s| !s.is_empty()))
        .bind(customer_lng.map(str::trim).filter(|s| !s.is_empty()))
        .bind(customer_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| map_delivery_db_err(&e))?;

        tx.commit().await.map_err(|e| map_delivery_db_err(&e))?;

        if let Some(ref hub) = self.hub {
            hub.publish_driver(DriverDispatchEvent {
                tenant_id: tenant_id.to_string(),
                driver_id: String::new(),
                event_type: DriverDispatchEventType::OrderReady as i32,
                order_ref: order_id.to_string(),
                branch_name: branch_name.trim().to_string(),
                approx_area: area_label.trim().to_string(),
                approx_distance_km: estimated_distance_m
                    .map(|m| format!("{}.{}", m / 1000, (m % 1000) / 100))
                    .unwrap_or_default(),
                delivery_fee_decimal: format!("{}.{:02}", delivery_fee_minor / 100, delivery_fee_minor % 100),
                event_epoch_ms: now.timestamp_millis(),
            });
        }

        Ok(RedactedDispatchDto {
            order_id,
            branch_name: branch_name.trim().to_string(),
            area_label: area_label.trim().to_string(),
            estimated_distance_m,
            delivery_fee_minor,
            payment_mode: pm,
        })
    }

    /// إعادة محاولة إطلاق حدث الولاء لطلب `DELIVERED` لم يُسجَّل له `loyalty_emitted_at`.
    pub async fn retry_pending_loyalty_event(
        &self,
        tenant_id: TenantId,
        order_id: Uuid,
    ) -> Result<bool, DeliveryError> {
        let consumer = self
            .loyalty_consumer
            .as_ref()
            .ok_or(DeliveryError::Forbidden("خدمة الولاء غير مفعلة."))?;
        let now = Utc::now();

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        let r = sqlx::query(
            "SELECT id, status, order_subtotal_minor, delivery_fee_minor, customer_id, customer_phone, \
                    loyalty_idempotency_key, loyalty_emitted_at \
             FROM delivery_assignments WHERE tenant_id = $1 AND order_id = $2",
        )
        .bind(tenant_id.as_uuid())
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| DeliveryError::Database)?
        .ok_or(DeliveryError::NotFound("طلب التوصيل غير موجود."))?;
        let _ = tx.commit().await;

        let status: String = r.try_get("status").map_err(|_| DeliveryError::Database)?;
        if status != "DELIVERED" {
            return Err(DeliveryError::Conflict("لا يمكن إعادة إرسال الولاء إلا لطلب مكتمل التسليم."));
        }
        let already_emitted: Option<chrono::DateTime<Utc>> =
            r.try_get("loyalty_emitted_at").ok().flatten();
        if already_emitted.is_some() {
            return Ok(true);
        }

        let assignment_id: Uuid = r.try_get("id").map_err(|_| DeliveryError::Database)?;
        let subtotal: i64 = r.try_get("order_subtotal_minor").map_err(|_| DeliveryError::Database)?;
        let fee: i64 = r.try_get("delivery_fee_minor").map_err(|_| DeliveryError::Database)?;
        let customer_id: Option<Uuid> = r.try_get("customer_id").ok().flatten();
        let customer_phone: Option<String> = r.try_get("customer_phone").ok().flatten();
        let loyalty_idem: Uuid = r
            .try_get::<Option<Uuid>, _>("loyalty_idempotency_key")
            .ok()
            .flatten()
            .unwrap_or_else(Uuid::new_v4);

        let ev = OrderDeliveredLoyaltyEvent {
            event_id: Uuid::new_v4(),
            idempotency_key: loyalty_idem,
            tenant_id: tenant_id.as_uuid(),
            customer_id,
            customer_phone,
            order_id,
            order_subtotal_minor: subtotal,
            delivery_fee_minor: fee,
            currency_minor_factor: 100,
            occurred_at_epoch_ms: now.timestamp_millis(),
        };

        consumer
            .handle_order_delivered(ev)
            .await
            .map_err(|_| DeliveryError::Database)?;

        let mut mark_tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| DeliveryError::Database)?;
        sqlx::query(
            "UPDATE delivery_assignments SET loyalty_emitted_at = NOW(), loyalty_idempotency_key = COALESCE(loyalty_idempotency_key, $1), updated_at = NOW() \
             WHERE tenant_id = $2 AND id = $3",
        )
        .bind(loyalty_idem)
        .bind(tenant_id.as_uuid())
        .bind(assignment_id)
        .execute(&mut *mark_tx)
        .await
        .map_err(|_| DeliveryError::Database)?;
        mark_tx.commit().await.map_err(|_| DeliveryError::Database)?;
        Ok(true)
    }
}
