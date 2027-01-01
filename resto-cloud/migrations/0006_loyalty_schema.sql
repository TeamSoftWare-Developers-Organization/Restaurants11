CREATE TABLE IF NOT EXISTS loyalty_programs (
    tenant_id                   UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE RESTRICT,
    is_active                   BOOLEAN NOT NULL DEFAULT TRUE,
    points_per_currency_unit    INT NOT NULL DEFAULT 1 CHECK (points_per_currency_unit >= 0 AND points_per_currency_unit <= 1000),
    point_redemption_value_minor BIGINT NOT NULL DEFAULT 10 CHECK (point_redemption_value_minor >= 0),
    earn_on_delivery_fee        BOOLEAN NOT NULL DEFAULT FALSE,
    min_redeem_points           BIGINT NOT NULL DEFAULT 100 CHECK (min_redeem_points >= 0),
    max_redeem_percent          INT NOT NULL DEFAULT 50 CHECK (max_redeem_percent >= 0 AND max_redeem_percent <= 100),
    max_points_per_order        BIGINT NOT NULL DEFAULT 10000 CHECK (max_points_per_order >= 0),
    max_manual_adjustment_abs   BIGINT NOT NULL DEFAULT 5000 CHECK (max_manual_adjustment_abs >= 0),
    silver_threshold            BIGINT NOT NULL DEFAULT 500 CHECK (silver_threshold >= 0),
    gold_threshold              BIGINT NOT NULL DEFAULT 2000 CHECK (gold_threshold >= 0),
    platinum_threshold          BIGINT NOT NULL DEFAULT 5000 CHECK (platinum_threshold >= 0),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS customer_loyalty_accounts (
    id                        UUID PRIMARY KEY,
    tenant_id                 UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    customer_phone_normalized VARCHAR(20) NOT NULL,
    display_name              TEXT,
    points_balance            BIGINT NOT NULL DEFAULT 0 CHECK (points_balance >= 0),
    lifetime_points_earned    BIGINT NOT NULL DEFAULT 0 CHECK (lifetime_points_earned >= 0),
    tier                      VARCHAR(20) NOT NULL DEFAULT 'BRONZE' CHECK (tier IN ('BRONZE', 'SILVER', 'GOLD', 'PLATINUM')),
    is_active                 BOOLEAN NOT NULL DEFAULT TRUE,
    created_at                TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at                TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT customer_loyalty_tenant_phone_unique UNIQUE (tenant_id, customer_phone_normalized)
);

-- دفتر حركات الولاء (Append-Only Ledger)
CREATE TABLE IF NOT EXISTS loyalty_transactions (
    id              UUID PRIMARY KEY,
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    account_id      UUID NOT NULL REFERENCES customer_loyalty_accounts(id) ON DELETE RESTRICT,
    order_id        UUID,
    tx_type         VARCHAR(20) NOT NULL CHECK (tx_type IN ('EARN', 'REDEEM', 'REVERSAL', 'ADJUSTMENT', 'EXPIRE')),
    points_delta    BIGINT NOT NULL CHECK (points_delta <> 0),
    balance_after   BIGINT NOT NULL CHECK (balance_after >= 0),
    idempotency_key UUID NOT NULL,
    reference_tx_id UUID REFERENCES loyalty_transactions(id),
    reason          TEXT,
    actor_user_id   UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT loyalty_tx_tenant_idem_unique UNIQUE (tenant_id, idempotency_key),
    CONSTRAINT chk_loyalty_tx_sign CHECK (
        (tx_type = 'EARN' AND points_delta > 0)
        OR (tx_type IN ('REDEEM', 'REVERSAL', 'EXPIRE') AND points_delta < 0)
        OR (tx_type = 'ADJUSTMENT')
    ),
    CONSTRAINT chk_loyalty_adjustment_reason CHECK (
        tx_type <> 'ADJUSTMENT' OR (reason IS NOT NULL AND char_length(btrim(reason)) > 0)
    )
);

CREATE INDEX IF NOT EXISTS idx_loyalty_tx_account_created
    ON loyalty_transactions (tenant_id, account_id, created_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS uq_loyalty_earn_per_order
    ON loyalty_transactions (tenant_id, order_id)
    WHERE tx_type = 'EARN' AND order_id IS NOT NULL;

ALTER TABLE loyalty_programs ENABLE ROW LEVEL SECURITY;
ALTER TABLE loyalty_programs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS loyalty_programs_isolation ON loyalty_programs;
CREATE POLICY loyalty_programs_isolation ON loyalty_programs
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE customer_loyalty_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_loyalty_accounts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS customer_loyalty_accounts_isolation ON customer_loyalty_accounts;
CREATE POLICY customer_loyalty_accounts_isolation ON customer_loyalty_accounts
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE loyalty_transactions ENABLE ROW LEVEL SECURITY;
ALTER TABLE loyalty_transactions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS loyalty_transactions_isolation ON loyalty_transactions;
CREATE POLICY loyalty_transactions_isolation ON loyalty_transactions
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        REVOKE UPDATE, DELETE, TRUNCATE ON loyalty_transactions FROM resto_app_rw;
        GRANT SELECT, INSERT ON loyalty_transactions TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON loyalty_programs FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON loyalty_programs TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON customer_loyalty_accounts FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON customer_loyalty_accounts TO resto_app_rw;
    END IF;
END $$;
