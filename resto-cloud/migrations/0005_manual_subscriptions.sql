CREATE TABLE IF NOT EXISTS subscription_plans (
    id                 UUID PRIMARY KEY,
    code               VARCHAR(40) NOT NULL UNIQUE,
    name_ar            TEXT NOT NULL,
    price_lyd          NUMERIC(12, 2) NOT NULL CHECK (price_lyd >= 0),
    billing_cycle_days INT NOT NULL CHECK (billing_cycle_days > 0),
    max_branches       INT NOT NULL DEFAULT 1,
    max_devices        INT NOT NULL DEFAULT 3,
    features           JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_active          BOOLEAN NOT NULL DEFAULT TRUE,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO subscription_plans (id, code, name_ar, price_lyd, billing_cycle_days, max_branches, max_devices)
VALUES
    ('00000000-0000-0000-0000-000000000101', 'STARTER', 'الباقة الأساسية', 150.00, 30, 1, 3),
    ('00000000-0000-0000-0000-000000000102', 'PRO', 'الباقة الاحترافية', 350.00, 30, 3, 10),
    ('00000000-0000-0000-0000-000000000103', 'ENTERPRISE', 'باقة المؤسسات', 750.00, 30, 10, 50)
ON CONFLICT (code) DO NOTHING;

CREATE TABLE IF NOT EXISTS subscriptions (
    id                   UUID PRIMARY KEY,
    tenant_id            UUID NOT NULL UNIQUE REFERENCES tenants(id) ON DELETE RESTRICT,
    plan_id              UUID REFERENCES subscription_plans(id),
    status               VARCHAR(20) NOT NULL CHECK (status IN ('TRIAL', 'ACTIVE', 'GRACE_PERIOD', 'SUSPENDED')),
    trial_ends_at        TIMESTAMPTZ,
    current_period_start TIMESTAMPTZ,
    current_period_end   TIMESTAMPTZ,
    grace_period_ends_at TIMESTAMPTZ,
    grace_days           INT NOT NULL DEFAULT 7 CHECK (grace_days >= 0 AND grace_days <= 30),
    suspended_at         TIMESTAMPTZ,
    suspension_reason    TEXT,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- مدفوعات الاشتراكات اليدوية فقط (CASH و BANK_TRANSFER)
CREATE TABLE IF NOT EXISTS subscription_payments (
    id                   UUID PRIMARY KEY,
    tenant_id            UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    subscription_id      UUID NOT NULL REFERENCES subscriptions(id) ON DELETE RESTRICT,
    plan_id              UUID NOT NULL REFERENCES subscription_plans(id),
    payment_method       VARCHAR(20) NOT NULL CHECK (payment_method IN ('CASH', 'BANK_TRANSFER')),
    amount_lyd           NUMERIC(12, 2) NOT NULL CHECK (amount_lyd > 0),
    period_days          INT NOT NULL CHECK (period_days > 0),
    bank_name            TEXT,
    sender_name          TEXT,
    transfer_reference   TEXT,
    receipt_r2_key       TEXT,
    cash_receipt_no      TEXT,
    status               VARCHAR(20) NOT NULL CHECK (status IN ('PENDING', 'APPROVED', 'REJECTED')),
    submitted_by_user_id UUID,
    reviewed_by_user_id  UUID,
    review_note          TEXT,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reviewed_at          TIMESTAMPTZ,
    CONSTRAINT chk_sub_pay_bank_fields CHECK (
        payment_method <> 'BANK_TRANSFER'
        OR (transfer_reference IS NOT NULL AND char_length(btrim(transfer_reference)) >= 4 AND bank_name IS NOT NULL AND char_length(btrim(bank_name)) >= 2)
    ),
    CONSTRAINT chk_sub_pay_cash_fields CHECK (
        payment_method <> 'CASH' OR transfer_reference IS NULL
    )
);

-- فهرس فريد جزئي عبر جميع المستأجرين لمنع إعادة استخدام نفس مرجع الحوالة في مطعمين
CREATE UNIQUE INDEX IF NOT EXISTS uq_sub_payments_active_bank_ref
    ON subscription_payments (UPPER(BTRIM(transfer_reference)))
    WHERE payment_method = 'BANK_TRANSFER' AND transfer_reference IS NOT NULL AND status IN ('PENDING', 'APPROVED');

-- Trigger لمزامنة حالة tenants.status تلقائياً عند تغيير subscriptions.status
CREATE OR REPLACE FUNCTION sync_tenant_status_from_subscription()
RETURNS TRIGGER
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    UPDATE public.tenants
    SET status = NEW.status, updated_at = NOW()
    WHERE id = NEW.tenant_id;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_sync_tenant_status ON subscriptions;
CREATE TRIGGER trg_sync_tenant_status
    AFTER INSERT OR UPDATE OF status ON subscriptions
    FOR EACH ROW
    EXECUTE FUNCTION sync_tenant_status_from_subscription();

ALTER TABLE subscriptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE subscriptions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS subscriptions_tenant_isolation ON subscriptions;
CREATE POLICY subscriptions_tenant_isolation ON subscriptions
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE subscription_payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE subscription_payments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS subscription_payments_tenant_isolation ON subscription_payments;
CREATE POLICY subscription_payments_tenant_isolation ON subscription_payments
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

-- دوال SECURITY DEFINER مقيّدة لمراجعة SuperDev والمسح الدوري دون تعطيل RLS
CREATE OR REPLACE FUNCTION superdev_get_payment_tenant(p_payment_id UUID)
RETURNS UUID
LANGUAGE sql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tenant_id FROM public.subscription_payments WHERE id = p_payment_id LIMIT 1;
$$;

CREATE OR REPLACE FUNCTION superdev_list_subscription_payments(
    p_status TEXT,
    p_limit  INT,
    p_offset INT
)
RETURNS TABLE (
    id                 UUID,
    tenant_id          UUID,
    tenant_slug        TEXT,
    plan_code          VARCHAR(40),
    payment_method     VARCHAR(20),
    amount_lyd         NUMERIC(12, 2),
    bank_name          TEXT,
    transfer_reference TEXT,
    status             VARCHAR(20),
    created_at         TIMESTAMPTZ
)
LANGUAGE sql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT
        p.id,
        p.tenant_id,
        t.slug,
        pl.code,
        p.payment_method,
        p.amount_lyd,
        p.bank_name,
        p.transfer_reference,
        p.status,
        p.created_at
    FROM public.subscription_payments p
    INNER JOIN public.tenants t ON t.id = p.tenant_id
    INNER JOIN public.subscription_plans pl ON pl.id = p.plan_id
    WHERE (p_status IS NULL OR btrim(p_status) = '' OR p.status = UPPER(btrim(p_status)))
    ORDER BY p.created_at DESC
    LIMIT LEAST(GREATEST(COALESCE(p_limit, 50), 1), 200)
    OFFSET GREATEST(COALESCE(p_offset, 0), 0);
$$;

CREATE OR REPLACE FUNCTION superdev_list_due_subscription_tenants(
    p_now   TIMESTAMPTZ,
    p_limit INT
)
RETURNS TABLE (tenant_id UUID)
LANGUAGE sql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT s.tenant_id
    FROM public.subscriptions s
    WHERE (s.status = 'TRIAL' AND s.trial_ends_at IS NOT NULL AND s.trial_ends_at <= p_now)
       OR (s.status = 'ACTIVE' AND s.current_period_end IS NOT NULL AND s.current_period_end <= p_now)
       OR (s.status = 'GRACE_PERIOD' AND COALESCE(s.grace_period_ends_at, s.current_period_end, s.trial_ends_at) <= p_now)
    LIMIT LEAST(GREATEST(COALESCE(p_limit, 100), 1), 500);
$$;

REVOKE ALL ON FUNCTION superdev_get_payment_tenant(UUID) FROM PUBLIC;
REVOKE ALL ON FUNCTION superdev_list_subscription_payments(TEXT, INT, INT) FROM PUBLIC;
REVOKE ALL ON FUNCTION superdev_list_due_subscription_tenants(TIMESTAMPTZ, INT) FROM PUBLIC;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        REVOKE INSERT, UPDATE, DELETE, TRUNCATE ON subscription_plans FROM resto_app_rw;
        GRANT SELECT ON subscription_plans TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON subscriptions FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON subscriptions TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON subscription_payments FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON subscription_payments TO resto_app_rw;

        GRANT EXECUTE ON FUNCTION superdev_get_payment_tenant(UUID) TO resto_app_rw;
        GRANT EXECUTE ON FUNCTION superdev_list_subscription_payments(TEXT, INT, INT) TO resto_app_rw;
        GRANT EXECUTE ON FUNCTION superdev_list_due_subscription_tenants(TIMESTAMPTZ, INT) TO resto_app_rw;
    END IF;
END $$;
