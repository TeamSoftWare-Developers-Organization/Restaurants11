use async_graphql::{
    Context, EmptySubscription, Error as GqlError, InputObject, Object, Result as GqlResult,
    Schema, SimpleObject,
};
use resto_core::license::{
    canonical_license_json, parse_and_verify_rs2_token, CanonicalLicensePayload,
};
use resto_core::TenantId;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::{
    issue_token_pair, verify_password, verify_token, AuthenticatedUser, TokenType,
};
use crate::db;
use crate::AppState;

pub type AppSchema = Schema<QueryRoot, MutationRoot, EmptySubscription>;

#[derive(SimpleObject)]
pub struct UserInfo {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub role: String,
    pub is_superdev: bool,
}

#[derive(SimpleObject)]
pub struct AuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub user: UserInfo,
}

#[derive(SimpleObject)]
pub struct TenantSettingsOut {
    pub tenant_id: Uuid,
    pub currency: String,
    pub timezone: String,
}

#[derive(SimpleObject)]
pub struct VerifiedLicenseOut {
    pub valid: bool,
    pub machine_id: String,
    pub tenant_id: String,
    pub tier: Option<String>,
    pub jti: Option<String>,
}

#[derive(SimpleObject)]
pub struct ChainVerificationOut {
    pub valid: bool,
    pub checked_count: i32,
    pub broken_at_seq: Option<i64>,
    pub reason: Option<String>,
}

#[derive(SimpleObject)]
pub struct DailyMerkleRootOut {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub anchor_date: String,
    pub first_seq_no: i64,
    pub last_seq_no: i64,
    pub entry_count: i32,
    pub merkle_root: String,
    pub signing_key_version: i32,
    pub signature_b64: String,
    pub ots_status: String,
}

#[derive(SimpleObject)]
pub struct SubscriptionPlanOut {
    pub id: Uuid,
    pub code: String,
    pub name_ar: String,
    pub price_lyd: String,
    pub billing_cycle_days: i32,
    pub max_branches: i32,
    pub max_devices: i32,
}

#[derive(SimpleObject)]
pub struct SubscriptionStatusOut {
    pub tenant_id: Uuid,
    pub status: String,
    pub is_write_allowed: bool,
    pub plan_code: Option<String>,
    pub trial_ends_at: Option<String>,
    pub current_period_end: Option<String>,
    pub grace_period_ends_at: Option<String>,
    pub suspended_at: Option<String>,
}

#[derive(SimpleObject)]
pub struct SubscriptionPaymentOut {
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

#[derive(SimpleObject)]
pub struct LoyaltyProgramOut {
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

#[derive(SimpleObject)]
pub struct LoyaltyAccountOut {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub customer_phone_normalized: String,
    pub display_name: Option<String>,
    pub points_balance: i64,
    pub lifetime_points_earned: i64,
    pub tier: String,
    pub is_active: bool,
}

#[derive(SimpleObject)]
pub struct LoyaltyTransactionOut {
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

#[derive(InputObject)]
pub struct OrderDeliveredLoyaltyInput {
    pub event_id: Uuid,
    pub idempotency_key: Uuid,
    pub tenant_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub customer_phone: Option<String>,
    pub order_id: Uuid,
    pub order_subtotal_minor: i64,
    pub delivery_fee_minor: i64,
    pub currency_minor_factor: i64,
    pub occurred_at_epoch_ms: i64,
}

#[derive(SimpleObject)]
pub struct RedactedDispatchOut {
    pub order_id: Uuid,
    pub branch_name: String,
    pub area_label: String,
    pub estimated_distance_m: Option<i32>,
    pub delivery_fee_minor: i64,
    pub payment_mode: String,
}

#[derive(SimpleObject)]
pub struct ActiveDeliveryOut {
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
    pub customer_address_full: Option<String>,
    pub customer_lat: Option<String>,
    pub customer_lng: Option<String>,
}

#[derive(SimpleObject)]
pub struct DriverSettlementOut {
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

#[derive(SimpleObject)]
pub struct PickupQrIssueOut {
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub invoice_number: String,
    pub qr_token: String,
    pub expires_at: String,
}

#[derive(SimpleObject)]
pub struct DriverOut {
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

#[derive(SimpleObject)]
pub struct CustodyItemOut {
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

#[derive(SimpleObject)]
pub struct DeliveryCompletionOut {
    pub assignment_id: Uuid,
    pub order_id: Uuid,
    pub status: String,
    pub custody_item_id: Uuid,
    pub loyalty_emitted: bool,
}

#[derive(InputObject)]
pub struct IssueLicenseInput {
    pub machine_id: String,
    pub tenant_id: String,
    pub tier: Option<String>,
    pub expires_at: Option<String>,
}

fn require_user<'a>(ctx: &'a Context<'_>) -> GqlResult<&'a AuthenticatedUser> {
    ctx.data_opt::<AuthenticatedUser>()
        .ok_or_else(|| GqlError::new("غير مصرح: يرجى تسجيل الدخول أولاً."))
}

fn require_jwt_secret<'a>(state: &'a AppState) -> GqlResult<&'a str> {
    state
        .config
        .jwt_secret
        .as_deref()
        .filter(|s| s.len() >= crate::auth::MIN_JWT_SECRET_LEN)
        .ok_or_else(|| GqlError::new("إعدادات المصادقة غير مكتملة."))
}

pub struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn me(&self, ctx: &Context<'_>) -> GqlResult<UserInfo> {
        let user = require_user(ctx)?;
        Ok(UserInfo {
            user_id: user.user_id,
            tenant_id: user.tenant_id.as_uuid(),
            role: user.role.clone(),
            is_superdev: user.is_superdev,
        })
    }

    async fn tenant_settings(&self, ctx: &Context<'_>) -> GqlResult<TenantSettingsOut> {
        let user = require_user(ctx)?;
        let state = ctx.data::<AppState>()?;
        let pool = state
            .pool
            .as_ref()
            .ok_or_else(|| GqlError::new("قاعدة البيانات غير متاحة حالياً."))?;

        let mut tx = db::begin_tenant_tx(pool, user.tenant_id)
            .await
            .map_err(|_| GqlError::new("تعذر فتح معاملة آمنة للمستأجر."))?;

        let row = sqlx::query(
            "SELECT tenant_id, currency, timezone FROM tenant_settings WHERE tenant_id = $1",
        )
        .bind(user.tenant_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| GqlError::new("تعذر قراءة إعدادات المطعم."))?;

        let _ = tx.commit().await;

        let Some(row) = row else {
            return Err(GqlError::new("إعدادات المطعم غير موجودة."));
        };

        Ok(TenantSettingsOut {
            tenant_id: row.try_get("tenant_id").map_err(|_| GqlError::new("خطأ داخلي."))?,
            currency: row.try_get("currency").map_err(|_| GqlError::new("خطأ داخلي."))?,
            timezone: row.try_get("timezone").map_err(|_| GqlError::new("خطأ داخلي."))?,
        })
    }

    async fn verify_license_token(
        &self,
        ctx: &Context<'_>,
        token: String,
    ) -> GqlResult<VerifiedLicenseOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للإدارة فقط."))?;

        let state = ctx.data::<AppState>()?;
        let pub_key = if let Some(ref pk) = state.config.license_ed25519_public_key {
            pk.clone()
        } else if let Some(ref bao) = state.openbao {
            bao.fetch_public_key_b64()
                .await
                .map_err(|_| GqlError::new("تعذر جلب المفتاح العام من OpenBao."))?
        } else {
            return Err(GqlError::new("المفتاح العام للتراخيص غير مهيأ."));
        };

        let payload = parse_and_verify_rs2_token(&token, &pub_key)
            .map_err(|_| GqlError::new("رمز الترخيص غير صالح."))?;

        if !user.is_superdev && payload.tenant_id != user.tenant_id.to_string() {
            return Err(GqlError::new("الوصول مرفوض: الترخيص لا يخص هذا المطعم."));
        }

        Ok(VerifiedLicenseOut {
            valid: true,
            machine_id: payload.machine_id,
            tenant_id: payload.tenant_id,
            tier: payload.tier,
            jti: payload.jti,
        })
    }

    async fn verify_audit_chain(
        &self,
        ctx: &Context<'_>,
        from_seq: i64,
        to_seq: i64,
    ) -> GqlResult<ChainVerificationOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للإدارة فقط."))?;

        let state = ctx.data::<AppState>()?;
        let ledger = state
            .ledger
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة السجل التشفيري غير مهيأة."))?;

        let report = ledger
            .verify_tenant_chain(user.tenant_id, from_seq, to_seq)
            .await
            .map_err(|_| GqlError::new("تعذر التحقق من سلسلة التدقيق."))?;

        Ok(ChainVerificationOut {
            valid: report.valid,
            checked_count: report.checked_count as i32,
            broken_at_seq: report.broken_at_seq,
            reason: report.reason,
        })
    }

    async fn daily_merkle_root(
        &self,
        ctx: &Context<'_>,
        anchor_date: String,
    ) -> GqlResult<Option<DailyMerkleRootOut>> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للإدارة فقط."))?;

        let state = ctx.data::<AppState>()?;
        let ledger = state
            .ledger
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة السجل التشفيري غير مهيأة."))?;

        let rec = ledger
            .get_daily_merkle_root(user.tenant_id, &anchor_date)
            .await
            .map_err(|_| GqlError::new("تعذر قراءة جذر Merkle اليومي."))?;

        Ok(rec.map(|r| DailyMerkleRootOut {
            id: r.id,
            tenant_id: r.tenant_id,
            anchor_date: r.anchor_date,
            first_seq_no: r.first_seq_no,
            last_seq_no: r.last_seq_no,
            entry_count: r.entry_count,
            merkle_root: r.merkle_root,
            signing_key_version: r.signing_key_version,
            signature_b64: r.signature_b64,
            ots_status: r.ots_status,
        }))
    }

    async fn subscription_plans(&self, ctx: &Context<'_>) -> GqlResult<Vec<SubscriptionPlanOut>> {
        let _ = require_user(ctx)?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        let plans = svc.list_plans().await.map_err(|e| GqlError::new(e.public_message()))?;
        Ok(plans
            .into_iter()
            .map(|p| SubscriptionPlanOut {
                id: p.id,
                code: p.code,
                name_ar: p.name_ar,
                price_lyd: p.price_lyd,
                billing_cycle_days: p.billing_cycle_days,
                max_branches: p.max_branches,
                max_devices: p.max_devices,
            })
            .collect())
    }

    async fn subscription_status(&self, ctx: &Context<'_>) -> GqlResult<SubscriptionStatusOut> {
        let user = require_user(ctx)?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        let s = svc
            .get_status(user.tenant_id, chrono::Utc::now())
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(SubscriptionStatusOut {
            tenant_id: s.tenant_id,
            status: s.status,
            is_write_allowed: s.is_write_allowed,
            plan_code: s.plan_code,
            trial_ends_at: s.trial_ends_at,
            current_period_end: s.current_period_end,
            grace_period_ends_at: s.grace_period_ends_at,
            suspended_at: s.suspended_at,
        })
    }

    async fn my_subscription_payments(
        &self,
        ctx: &Context<'_>,
    ) -> GqlResult<Vec<SubscriptionPaymentOut>> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        let rows = svc
            .list_my_payments(user.tenant_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(rows
            .into_iter()
            .map(|p| SubscriptionPaymentOut {
                id: p.id,
                tenant_id: p.tenant_id,
                tenant_slug: p.tenant_slug,
                plan_code: p.plan_code,
                payment_method: p.payment_method,
                amount_lyd: p.amount_lyd,
                bank_name: p.bank_name,
                transfer_reference: p.transfer_reference,
                status: p.status,
                created_at: p.created_at,
            })
            .collect())
    }

    async fn superdev_subscription_payments(
        &self,
        ctx: &Context<'_>,
        status: Option<String>,
        limit: Option<i32>,
        offset: Option<i32>,
    ) -> GqlResult<Vec<SubscriptionPaymentOut>> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        let rows = svc
            .superdev_list_payments(status.as_deref(), limit.unwrap_or(50), offset.unwrap_or(0))
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(rows
            .into_iter()
            .map(|p| SubscriptionPaymentOut {
                id: p.id,
                tenant_id: p.tenant_id,
                tenant_slug: p.tenant_slug,
                plan_code: p.plan_code,
                payment_method: p.payment_method,
                amount_lyd: p.amount_lyd,
                bank_name: p.bank_name,
                transfer_reference: p.transfer_reference,
                status: p.status,
                created_at: p.created_at,
            })
            .collect())
    }

    async fn loyalty_program(&self, ctx: &Context<'_>) -> GqlResult<Option<LoyaltyProgramOut>> {
        let user = require_user(ctx)?;
        if user.role.eq_ignore_ascii_case("DRIVER") && !user.is_superdev {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let prog = svc
            .get_program(user.tenant_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(prog.map(|p| LoyaltyProgramOut {
            tenant_id: p.tenant_id,
            is_active: p.is_active,
            points_per_currency_unit: p.points_per_currency_unit,
            point_redemption_value_minor: p.point_redemption_value_minor,
            earn_on_delivery_fee: p.earn_on_delivery_fee,
            min_redeem_points: p.min_redeem_points,
            max_redeem_percent: p.max_redeem_percent,
            max_points_per_order: p.max_points_per_order,
            max_manual_adjustment_abs: p.max_manual_adjustment_abs,
            silver_threshold: p.silver_threshold,
            gold_threshold: p.gold_threshold,
            platinum_threshold: p.platinum_threshold,
        }))
    }

    async fn customer_loyalty_account(
        &self,
        ctx: &Context<'_>,
        account_id: Option<Uuid>,
        phone: Option<String>,
    ) -> GqlResult<Option<LoyaltyAccountOut>> {
        let user = require_user(ctx)?;
        let allowed = user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER");
        if !allowed {
            return Err(GqlError::new("الوصول مرفوض: غير مصرح لك بقراءة بيانات ولاء العملاء."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let acc = svc
            .get_account(user.tenant_id, account_id, phone.as_deref())
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(acc.map(|a| LoyaltyAccountOut {
            id: a.id,
            tenant_id: a.tenant_id,
            customer_phone_normalized: a.customer_phone_normalized,
            display_name: a.display_name,
            points_balance: a.points_balance,
            lifetime_points_earned: a.lifetime_points_earned,
            tier: a.tier,
            is_active: a.is_active,
        }))
    }

    async fn loyalty_transactions(
        &self,
        ctx: &Context<'_>,
        account_id: Uuid,
        limit: Option<i32>,
        offset: Option<i32>,
    ) -> GqlResult<Vec<LoyaltyTransactionOut>> {
        let user = require_user(ctx)?;
        let allowed = user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER");
        if !allowed {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let rows = svc
            .list_transactions(user.tenant_id, account_id, limit.unwrap_or(50), offset.unwrap_or(0))
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(rows
            .into_iter()
            .map(|t| LoyaltyTransactionOut {
                id: t.id,
                account_id: t.account_id,
                order_id: t.order_id,
                tx_type: t.tx_type,
                points_delta: t.points_delta,
                balance_after: t.balance_after,
                idempotency_key: t.idempotency_key,
                reason: t.reason,
                created_at: t.created_at,
            })
            .collect())
    }

    async fn available_delivery_dispatches(
        &self,
        ctx: &Context<'_>,
    ) -> GqlResult<Vec<RedactedDispatchOut>> {
        let user = require_user(ctx)?;
        let allowed = user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("DRIVER");
        if !allowed {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let list = svc
            .list_available_dispatches(user.tenant_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(list
            .into_iter()
            .map(|d| RedactedDispatchOut {
                order_id: d.order_id,
                branch_name: d.branch_name,
                area_label: d.area_label,
                estimated_distance_m: d.estimated_distance_m,
                delivery_fee_minor: d.delivery_fee_minor,
                payment_mode: d.payment_mode,
            })
            .collect())
    }

    async fn drivers(&self, ctx: &Context<'_>) -> GqlResult<Vec<DriverOut>> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let list = svc
            .list_drivers(user.tenant_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(list
            .into_iter()
            .map(|d| DriverOut {
                id: d.id,
                user_id: d.user_id,
                full_name: d.full_name,
                phone_normalized: d.phone_normalized,
                vehicle_type: d.vehicle_type,
                commission_type: d.commission_type,
                commission_value: d.commission_value,
                is_available: d.is_available,
                is_active: d.is_active,
            })
            .collect())
    }

    async fn my_active_deliveries(&self, ctx: &Context<'_>) -> GqlResult<Vec<ActiveDeliveryOut>> {
        let user = require_user(ctx)?;
        if !user.role.eq_ignore_ascii_case("DRIVER") {
            return Err(GqlError::new("الوصول مرفوض: للسائقين فقط."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let list = svc
            .list_my_active_deliveries(user.tenant_id, user.user_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(list
            .into_iter()
            .map(|d| ActiveDeliveryOut {
                order_id: d.order_id,
                invoice_number: d.invoice_number,
                status: d.status,
                branch_name: d.branch_name,
                area_label: d.area_label,
                payment_mode: d.payment_mode,
                order_total_minor: d.order_total_minor,
                delivery_fee_minor: d.delivery_fee_minor,
                customer_name: d.customer_name,
                customer_phone: d.customer_phone,
                customer_address_full: d.customer_address_full,
                customer_lat: d.customer_lat,
                customer_lng: d.customer_lng,
            })
            .collect())
    }

    async fn driver_custody_items(
        &self,
        ctx: &Context<'_>,
        driver_id: Option<Uuid>,
        status: Option<String>,
    ) -> GqlResult<Vec<CustodyItemOut>> {
        let user = require_user(ctx)?;
        let is_driver = user.role.eq_ignore_ascii_case("DRIVER");
        let is_manager = user.is_superdev || user.role.eq_ignore_ascii_case("MANAGER");
        if !is_driver && !is_manager {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let list = svc
            .list_driver_custody_items(
                user.tenant_id,
                if is_manager { driver_id } else { None },
                if is_driver && !is_manager {
                    Some(user.user_id)
                } else {
                    None
                },
                status.as_deref(),
            )
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(list
            .into_iter()
            .map(|c| CustodyItemOut {
                id: c.id,
                assignment_id: c.assignment_id,
                order_id: c.order_id,
                driver_id: c.driver_id,
                payment_mode: c.payment_mode,
                cod_expected_minor: c.cod_expected_minor,
                commission_earned_minor: c.commission_earned_minor,
                settlement_mode: c.settlement_mode,
                expected_cash_handover_minor: c.expected_cash_handover_minor,
                driver_payout_due_minor: c.driver_payout_due_minor,
                status: c.status,
            })
            .collect())
    }

    async fn driver_settlements(
        &self,
        ctx: &Context<'_>,
        driver_id: Option<Uuid>,
    ) -> GqlResult<Vec<DriverSettlementOut>> {
        let user = require_user(ctx)?;
        let is_driver = user.role.eq_ignore_ascii_case("DRIVER");
        let is_manager = user.is_superdev || user.role.eq_ignore_ascii_case("MANAGER");
        if !is_driver && !is_manager {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let list = svc
            .list_driver_settlements(
                user.tenant_id,
                if is_manager { driver_id } else { None },
                if is_driver && !is_manager {
                    Some(user.user_id)
                } else {
                    None
                },
            )
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(list
            .into_iter()
            .map(|s| DriverSettlementOut {
                id: s.id,
                driver_id: s.driver_id,
                settlement_mode: s.settlement_mode,
                item_count: s.item_count,
                expected_cash_handover_minor: s.expected_cash_handover_minor,
                actual_cash_received_minor: s.actual_cash_received_minor,
                total_commission_minor: s.total_commission_minor,
                driver_payout_due_minor: s.driver_payout_due_minor,
                variance_minor: s.variance_minor,
                treasury_receipt_no: s.treasury_receipt_no,
            })
            .collect())
    }
}

pub struct MutationRoot;

#[Object]
impl MutationRoot {
    async fn login(
        &self,
        ctx: &Context<'_>,
        tenant_slug: String,
        username: String,
        password: String,
    ) -> GqlResult<AuthTokens> {
        let state = ctx.data::<AppState>()?;
        let secret = require_jwt_secret(state)?;
        let pool = state
            .pool
            .as_ref()
            .ok_or_else(|| GqlError::new("قاعدة البيانات غير متاحة حالياً."))?;

        let row = sqlx::query(
            "SELECT user_id, tenant_id, password_hash, role, is_superdev, is_active FROM auth_lookup_login_user($1, $2)",
        )
        .bind(tenant_slug.trim())
        .bind(username.trim())
        .fetch_optional(pool)
        .await
        .map_err(|_| GqlError::new("تعذر التحقق من بيانات الدخول."))?;

        let Some(row) = row else {
            return Err(GqlError::new("بيانات الدخول غير صحيحة."));
        };

        let is_active: bool = row
            .try_get("is_active")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;
        let hash: String = row
            .try_get("password_hash")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;

        if !is_active || !verify_password(&password, &hash) {
            return Err(GqlError::new("بيانات الدخول غير صحيحة."));
        }

        let user_id: Uuid = row
            .try_get("user_id")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;
        let tenant_uuid: Uuid = row
            .try_get("tenant_id")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;
        let role: String = row
            .try_get("role")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;
        let is_superdev: bool = row
            .try_get("is_superdev")
            .map_err(|_| GqlError::new("خطأ داخلي."))?;
        let tenant_id = TenantId::new(tenant_uuid);

        let (access_token, refresh_token) =
            issue_token_pair(secret, user_id, tenant_id, &role, is_superdev)
                .map_err(|_| GqlError::new("تعذر إصدار رمز الدخول."))?;

        Ok(AuthTokens {
            access_token,
            refresh_token,
            user: UserInfo {
                user_id,
                tenant_id: tenant_uuid,
                role,
                is_superdev,
            },
        })
    }

    async fn refresh_token(&self, ctx: &Context<'_>, refresh_token: String) -> GqlResult<AuthTokens> {
        let state = ctx.data::<AppState>()?;
        let secret = require_jwt_secret(state)?;
        let user = verify_token(
            secret,
            &refresh_token,
            TokenType::Refresh,
            state.revocation.as_ref(),
        )
        .map_err(|_| GqlError::new("رمز التحديث غير صالح أو منتهي الصلاحية."))?;

        // إبطال jti القديم فوراً عند التدوير
        state.revocation.revoke(user.jti);

        // إعادة قراءة is_active وrole وis_superdev من قاعدة البيانات إن كانت متاحة
        let (mut role, mut is_superdev) = (user.role, user.is_superdev);
        if let Some(pool) = state.pool.as_ref() {
            let mut tx = db::begin_tenant_tx(pool, user.tenant_id)
                .await
                .map_err(|_| GqlError::new("تعذر التحقق من حالة الحساب."))?;
            let row = sqlx::query(
                "SELECT role, is_superdev, is_active FROM users WHERE id = $1 AND tenant_id = $2",
            )
            .bind(user.user_id)
            .bind(user.tenant_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| GqlError::new("تعذر التحقق من حالة الحساب."))?;
            let _ = tx.commit().await;

            let Some(row) = row else {
                return Err(GqlError::new("الحساب غير متاح."));
            };
            let is_active: bool = row
                .try_get("is_active")
                .map_err(|_| GqlError::new("خطأ داخلي."))?;
            if !is_active {
                return Err(GqlError::new("الحساب معطّل."));
            }
            role = row
                .try_get("role")
                .map_err(|_| GqlError::new("خطأ داخلي."))?;
            is_superdev = row
                .try_get("is_superdev")
                .map_err(|_| GqlError::new("خطأ داخلي."))?;
        }

        let (access_token, new_refresh_token) = issue_token_pair(
            secret,
            user.user_id,
            user.tenant_id,
            &role,
            is_superdev,
        )
        .map_err(|_| GqlError::new("تعذر تجديد رمز الدخول."))?;

        Ok(AuthTokens {
            access_token,
            refresh_token: new_refresh_token,
            user: UserInfo {
                user_id: user.user_id,
                tenant_id: user.tenant_id.as_uuid(),
                role,
                is_superdev,
            },
        })
    }

    async fn update_tenant_settings(
        &self,
        ctx: &Context<'_>,
        currency: String,
        timezone: String,
    ) -> GqlResult<TenantSettingsOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للمدير فقط."))?;

        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let pool = state
            .pool
            .as_ref()
            .ok_or_else(|| GqlError::new("قاعدة البيانات غير متاحة حالياً."))?;

        let mut tx = db::begin_tenant_tx(pool, user.tenant_id)
            .await
            .map_err(|_| GqlError::new("تعذر فتح معاملة آمنة للمستأجر."))?;

        sqlx::query(
            "INSERT INTO tenant_settings (tenant_id, currency, timezone) VALUES ($1, $2, $3) \
             ON CONFLICT (tenant_id) DO UPDATE SET currency = EXCLUDED.currency, timezone = EXCLUDED.timezone, updated_at = NOW()",
        )
        .bind(user.tenant_id.as_uuid())
        .bind(currency.trim())
        .bind(timezone.trim())
        .execute(&mut *tx)
        .await
        .map_err(|_| GqlError::new("تعذر تحديث إعدادات المطعم."))?;

        tx.commit()
            .await
            .map_err(|_| GqlError::new("تعذر حفظ التغييرات."))?;

        Ok(TenantSettingsOut {
            tenant_id: user.tenant_id.as_uuid(),
            currency: currency.trim().to_string(),
            timezone: timezone.trim().to_string(),
        })
    }

    async fn superdev_issue_license(
        &self,
        ctx: &Context<'_>,
        input: IssueLicenseInput,
    ) -> GqlResult<String> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;

        let state = ctx.data::<AppState>()?;
        let bao = state
            .openbao
            .as_ref()
            .ok_or_else(|| GqlError::new("عميل OpenBao غير مهيأ."))?;

        let payload = CanonicalLicensePayload {
            machine_id: input.machine_id.trim().to_uppercase(),
            tenant_id: input.tenant_id.trim().to_string(),
            tier: Some(input.tier.unwrap_or_else(|| "LIFETIME".to_string())),
            issued_at: Some(chrono::Utc::now().to_rfc3339()),
            expires_at: input.expires_at,
            jti: Some(Uuid::new_v4().to_string()),
        };

        let canon = canonical_license_json(&payload)
            .map_err(|_| GqlError::new("حمولة الترخيص غير صالحة."))?;

        bao.sign_license_payload(&canon)
            .await
            .map_err(|_| GqlError::new("تعذر توقيع الترخيص عبر OpenBao Transit."))
    }

    async fn compute_daily_merkle_root(
        &self,
        ctx: &Context<'_>,
        anchor_date: String,
    ) -> GqlResult<DailyMerkleRootOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للإدارة فقط."))?;

        let state = ctx.data::<AppState>()?;
        let ledger = state
            .ledger
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة السجل التشفيري غير مهيأة."))?;

        let r = ledger
            .compute_and_store_daily_merkle_root(user.tenant_id, &anchor_date)
            .await
            .map_err(|_| GqlError::new("تعذر حساب وتخزين جذر Merkle اليومي."))?;

        Ok(DailyMerkleRootOut {
            id: r.id,
            tenant_id: r.tenant_id,
            anchor_date: r.anchor_date,
            first_seq_no: r.first_seq_no,
            last_seq_no: r.last_seq_no,
            entry_count: r.entry_count,
            merkle_root: r.merkle_root,
            signing_key_version: r.signing_key_version,
            signature_b64: r.signature_b64,
            ots_status: r.ots_status,
        })
    }

    async fn submit_bank_transfer_payment(
        &self,
        ctx: &Context<'_>,
        plan_code: String,
        bank_name: String,
        transfer_reference: String,
        sender_name: Option<String>,
        receipt_r2_key: Option<String>,
    ) -> GqlResult<Uuid> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: هذه العملية متاحة للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        svc.submit_bank_transfer(
            user.tenant_id,
            user.user_id,
            &plan_code,
            &bank_name,
            &transfer_reference,
            sender_name.as_deref(),
            receipt_r2_key.as_deref(),
        )
        .await
        .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn superdev_record_cash_payment(
        &self,
        ctx: &Context<'_>,
        tenant_id: Uuid,
        plan_code: String,
        cash_receipt_no: Option<String>,
        note: Option<String>,
    ) -> GqlResult<Uuid> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        svc.superdev_record_cash_payment(
            user.user_id,
            TenantId::new(tenant_id),
            &plan_code,
            cash_receipt_no.as_deref(),
            note.as_deref(),
        )
        .await
        .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn superdev_approve_payment(
        &self,
        ctx: &Context<'_>,
        payment_id: Uuid,
        note: Option<String>,
    ) -> GqlResult<bool> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        svc.superdev_approve_bank_transfer(user.user_id, payment_id, note.as_deref())
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(true)
    }

    async fn superdev_reject_payment(
        &self,
        ctx: &Context<'_>,
        payment_id: Uuid,
        note: String,
    ) -> GqlResult<bool> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        svc.superdev_reject_bank_transfer(user.user_id, payment_id, &note)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(true)
    }

    async fn superdev_sweep_subscriptions(&self, ctx: &Context<'_>) -> GqlResult<i32> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .subscriptions
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الاشتراكات غير متاحة."))?;
        svc.superdev_sweep_due_subscriptions(chrono::Utc::now())
            .await
            .map_err(|e| GqlError::new(e.public_message()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn upsert_loyalty_program(
        &self,
        ctx: &Context<'_>,
        is_active: bool,
        points_per_currency_unit: i32,
        point_redemption_value_minor: i64,
        earn_on_delivery_fee: bool,
        min_redeem_points: i64,
        max_redeem_percent: i32,
        max_points_per_order: i64,
        max_manual_adjustment_abs: i64,
        silver_threshold: i64,
        gold_threshold: i64,
        platinum_threshold: i64,
    ) -> GqlResult<LoyaltyProgramOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let dto = crate::loyalty::LoyaltyProgramDto {
            tenant_id: user.tenant_id.as_uuid(),
            is_active,
            points_per_currency_unit,
            point_redemption_value_minor,
            earn_on_delivery_fee,
            min_redeem_points,
            max_redeem_percent,
            max_points_per_order,
            max_manual_adjustment_abs,
            silver_threshold,
            gold_threshold,
            platinum_threshold,
        };
        let p = svc
            .upsert_program(user.tenant_id, &dto)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(LoyaltyProgramOut {
            tenant_id: p.tenant_id,
            is_active: p.is_active,
            points_per_currency_unit: p.points_per_currency_unit,
            point_redemption_value_minor: p.point_redemption_value_minor,
            earn_on_delivery_fee: p.earn_on_delivery_fee,
            min_redeem_points: p.min_redeem_points,
            max_redeem_percent: p.max_redeem_percent,
            max_points_per_order: p.max_points_per_order,
            max_manual_adjustment_abs: p.max_manual_adjustment_abs,
            silver_threshold: p.silver_threshold,
            gold_threshold: p.gold_threshold,
            platinum_threshold: p.platinum_threshold,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn upsert_driver(
        &self,
        ctx: &Context<'_>,
        user_id: Uuid,
        full_name: String,
        phone: String,
        vehicle_type: String,
        commission_type: String,
        commission_value: i64,
        is_available: bool,
        is_active: bool,
    ) -> GqlResult<Uuid> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        svc.upsert_driver(
            user.tenant_id,
            user_id,
            &full_name,
            &phone,
            &vehicle_type,
            &commission_type,
            commission_value,
            is_available,
            is_active,
        )
        .await
        .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn claim_delivery_order(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
    ) -> GqlResult<ActiveDeliveryOut> {
        let user = require_user(ctx)?;
        if !user.role.eq_ignore_ascii_case("DRIVER") {
            return Err(GqlError::new("الوصول مرفوض: قبول الطلب متاح للسائقين فقط."));
        }
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let d = svc
            .claim_delivery_order(user.tenant_id, user.user_id, order_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(ActiveDeliveryOut {
            order_id: d.order_id,
            invoice_number: d.invoice_number,
            status: d.status,
            branch_name: d.branch_name,
            area_label: d.area_label,
            payment_mode: d.payment_mode,
            order_total_minor: d.order_total_minor,
            delivery_fee_minor: d.delivery_fee_minor,
            customer_name: d.customer_name,
            customer_phone: d.customer_phone,
            customer_address_full: d.customer_address_full,
            customer_lat: d.customer_lat,
            customer_lng: d.customer_lng,
        })
    }

    async fn release_delivery_lock(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        reason: String,
    ) -> GqlResult<bool> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        svc.release_delivery_lock(user.tenant_id, order_id, &reason)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    async fn settle_driver_custody(
        &self,
        ctx: &Context<'_>,
        driver_id: Uuid,
        custody_item_ids: Vec<Uuid>,
        actual_cash_received: String,
        settlement_mode: String,
        treasury_receipt_no: String,
        note: Option<String>,
    ) -> GqlResult<DriverSettlementOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let mode = if settlement_mode.trim().eq_ignore_ascii_case("NET_AFTER_COMMISSION") {
            resto_core::delivery::CustodySettlementMode::NetAfterCommission
        } else {
            resto_core::delivery::CustodySettlementMode::GrossCod
        };
        let s = svc
            .settle_driver_custody(
                user.tenant_id,
                user.user_id,
                driver_id,
                &custody_item_ids,
                &actual_cash_received,
                mode,
                &treasury_receipt_no,
                note.as_deref(),
            )
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(DriverSettlementOut {
            id: s.id,
            driver_id: s.driver_id,
            settlement_mode: s.settlement_mode,
            item_count: s.item_count,
            expected_cash_handover_minor: s.expected_cash_handover_minor,
            actual_cash_received_minor: s.actual_cash_received_minor,
            total_commission_minor: s.total_commission_minor,
            driver_payout_due_minor: s.driver_payout_due_minor,
            variance_minor: s.variance_minor,
            treasury_receipt_no: s.treasury_receipt_no,
        })
    }

    async fn issue_delivery_pickup_qr(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
    ) -> GqlResult<PickupQrIssueOut> {
        let user = require_user(ctx)?;
        if !(user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER"))
        {
            return Err(GqlError::new("الوصول مرفوض: إصدار QR متاح للكاشير والمدير فقط."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let r = svc
            .issue_pickup_qr(user.tenant_id, order_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(PickupQrIssueOut {
            assignment_id: r.assignment_id,
            order_id: r.order_id,
            invoice_number: r.invoice_number,
            qr_token: r.qr_token,
            expires_at: r.expires_at,
        })
    }

    async fn rotate_delivery_pickup_qr(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        reason: String,
    ) -> GqlResult<PickupQrIssueOut> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let r = svc
            .rotate_pickup_qr(user.tenant_id, order_id, &reason)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(PickupQrIssueOut {
            assignment_id: r.assignment_id,
            order_id: r.order_id,
            invoice_number: r.invoice_number,
            qr_token: r.qr_token,
            expires_at: r.expires_at,
        })
    }

    async fn scan_delivery_pickup_qr(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        qr_token: String,
    ) -> GqlResult<ActiveDeliveryOut> {
        let user = require_user(ctx)?;
        if !user.role.eq_ignore_ascii_case("DRIVER") {
            return Err(GqlError::new("الوصول مرفوض: مسح QR متاح للسائقين فقط."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let d = svc
            .verify_pickup_qr_and_start_delivery(user.tenant_id, user.user_id, order_id, &qr_token)
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(ActiveDeliveryOut {
            order_id: d.order_id,
            invoice_number: d.invoice_number,
            status: d.status,
            branch_name: d.branch_name,
            area_label: d.area_label,
            payment_mode: d.payment_mode,
            order_total_minor: d.order_total_minor,
            delivery_fee_minor: d.delivery_fee_minor,
            customer_name: d.customer_name,
            customer_phone: d.customer_phone,
            customer_address_full: d.customer_address_full,
            customer_lat: d.customer_lat,
            customer_lng: d.customer_lng,
        })
    }

    async fn complete_delivery_order(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        note: Option<String>,
    ) -> GqlResult<DeliveryCompletionOut> {
        let user = require_user(ctx)?;
        if !user.role.eq_ignore_ascii_case("DRIVER") {
            return Err(GqlError::new("الوصول مرفوض: إتمام التسليم متاح للسائقين فقط."));
        }
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let r = svc
            .complete_delivery_order(user.tenant_id, user.user_id, order_id, note.as_deref())
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(DeliveryCompletionOut {
            assignment_id: r.assignment_id,
            order_id: r.order_id,
            status: r.status,
            custody_item_id: r.custody_item_id,
            loyalty_emitted: r.loyalty_emitted,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn create_ready_delivery_dispatch(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        branch_name: String,
        invoice_number: String,
        payment_mode: String,
        order_subtotal_minor: i64,
        delivery_fee_minor: i64,
        area_label: String,
        estimated_distance_m: Option<i32>,
        customer_name: Option<String>,
        customer_phone: Option<String>,
        customer_address_full: Option<String>,
        customer_lat: Option<String>,
        customer_lng: Option<String>,
        customer_id: Option<Uuid>,
    ) -> GqlResult<RedactedDispatchOut> {
        let user = require_user(ctx)?;
        if !(user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER"))
        {
            return Err(GqlError::new("الوصول مرفوض: إنشاء طلب التوصيل للكاشير والمدير فقط."));
        }
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        let d = svc
            .create_ready_dispatch(
                user.tenant_id,
                order_id,
                &branch_name,
                &invoice_number,
                &payment_mode,
                order_subtotal_minor,
                delivery_fee_minor,
                &area_label,
                estimated_distance_m,
                customer_name.as_deref(),
                customer_phone.as_deref(),
                customer_address_full.as_deref(),
                customer_lat.as_deref(),
                customer_lng.as_deref(),
                customer_id,
            )
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(RedactedDispatchOut {
            order_id: d.order_id,
            branch_name: d.branch_name,
            area_label: d.area_label,
            estimated_distance_m: d.estimated_distance_m,
            delivery_fee_minor: d.delivery_fee_minor,
            payment_mode: d.payment_mode,
        })
    }

    async fn retry_pending_delivery_loyalty(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
    ) -> GqlResult<bool> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .delivery
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة التوصيل غير متاحة."))?;
        svc.retry_pending_loyalty_event(user.tenant_id, order_id)
            .await
            .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn register_loyalty_customer(
        &self,
        ctx: &Context<'_>,
        phone: String,
        display_name: Option<String>,
    ) -> GqlResult<LoyaltyAccountOut> {
        let user = require_user(ctx)?;
        if !(user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER"))
        {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let a = svc
            .register_customer(user.tenant_id, &phone, display_name.as_deref())
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(LoyaltyAccountOut {
            id: a.id,
            tenant_id: a.tenant_id,
            customer_phone_normalized: a.customer_phone_normalized,
            display_name: a.display_name,
            points_balance: a.points_balance,
            lifetime_points_earned: a.lifetime_points_earned,
            tier: a.tier,
            is_active: a.is_active,
        })
    }

    async fn redeem_loyalty_points(
        &self,
        ctx: &Context<'_>,
        account_id: Uuid,
        points: i64,
        order_id: Option<Uuid>,
        order_amount: String,
        idempotency_key: Uuid,
    ) -> GqlResult<i64> {
        let user = require_user(ctx)?;
        if !(user.is_superdev
            || user.role.eq_ignore_ascii_case("MANAGER")
            || user.role.eq_ignore_ascii_case("CASHIER"))
        {
            return Err(GqlError::new("الوصول مرفوض."));
        }
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        svc.redeem_points(
            user.tenant_id,
            user.user_id,
            account_id,
            points,
            order_id,
            &order_amount,
            idempotency_key,
        )
        .await
        .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn adjust_loyalty_points(
        &self,
        ctx: &Context<'_>,
        account_id: Uuid,
        points_delta: i64,
        reason: String,
        idempotency_key: Uuid,
    ) -> GqlResult<i64> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        svc.adjust_points(
            user.tenant_id,
            user.user_id,
            account_id,
            points_delta,
            &reason,
            idempotency_key,
        )
        .await
        .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn reverse_loyalty_order_earn(
        &self,
        ctx: &Context<'_>,
        order_id: Uuid,
        reason: String,
        idempotency_key: Uuid,
    ) -> GqlResult<i64> {
        let user = require_user(ctx)?;
        user.require_manager()
            .map_err(|_| GqlError::new("الوصول مرفوض: للمدير فقط."))?;
        let state = ctx.data::<AppState>()?;
        if let Some(ref guard) = state.write_guard {
            guard
                .ensure_write_allowed(user.tenant_id, chrono::Utc::now())
                .await
                .map_err(|e| GqlError::new(e.public_message()))?;
        }
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        svc.reverse_order_earn(user.tenant_id, user.user_id, order_id, &reason, idempotency_key)
            .await
            .map_err(|e| GqlError::new(e.public_message()))
    }

    async fn superdev_process_order_delivered_loyalty(
        &self,
        ctx: &Context<'_>,
        input: OrderDeliveredLoyaltyInput,
    ) -> GqlResult<String> {
        let user = require_user(ctx)?;
        user.require_superdev()
            .map_err(|_| GqlError::new("الوصول مرفوض: مخصص حصرياً لـ SuperDev."))?;
        let state = ctx.data::<AppState>()?;
        let svc = state
            .loyalty
            .as_ref()
            .ok_or_else(|| GqlError::new("خدمة الولاء غير متاحة."))?;
        let outcome = svc
            .handle_order_delivered_loyalty(resto_core::loyalty::OrderDeliveredLoyaltyEvent {
                event_id: input.event_id,
                idempotency_key: input.idempotency_key,
                tenant_id: input.tenant_id,
                customer_id: input.customer_id,
                customer_phone: input.customer_phone,
                order_id: input.order_id,
                order_subtotal_minor: input.order_subtotal_minor,
                delivery_fee_minor: input.delivery_fee_minor,
                currency_minor_factor: input.currency_minor_factor,
                occurred_at_epoch_ms: input.occurred_at_epoch_ms,
            })
            .await
            .map_err(|e| GqlError::new(e.public_message()))?;
        Ok(format!("{outcome:?}"))
    }
}

pub fn build_schema(state: AppState) -> AppSchema {
    let mut builder = Schema::build(QueryRoot, MutationRoot, EmptySubscription)
        .data(state.clone())
        .limit_depth(6)
        .limit_complexity(100);

    // Fail-Closed: تعطيل Introspection في جميع البيئات ما عدا local_dev الصريح
    if state.config.run_env != "local_dev" {
        builder = builder.disable_introspection();
    }

    builder.finish()
}
