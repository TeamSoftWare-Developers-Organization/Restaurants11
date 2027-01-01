CREATE TABLE IF NOT EXISTS drivers (
    id               UUID PRIMARY KEY,
    tenant_id        UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    user_id          UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    full_name        TEXT NOT NULL,
    phone_normalized VARCHAR(20) NOT NULL,
    vehicle_type     VARCHAR(20) NOT NULL CHECK (vehicle_type IN ('BIKE', 'MOTORCYCLE', 'CAR', 'VAN')),
    commission_type  VARCHAR(30) NOT NULL CHECK (commission_type IN ('FIXED_PER_ORDER', 'PERCENT_OF_DELIVERY_FEE', 'PERCENT_OF_ORDER_SUBTOTAL')),
    commission_value BIGINT NOT NULL CHECK (commission_value >= 0),
    is_available     BOOLEAN NOT NULL DEFAULT TRUE,
    is_active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT drivers_tenant_user_unique UNIQUE (tenant_id, user_id),
    CONSTRAINT drivers_tenant_phone_unique UNIQUE (tenant_id, phone_normalized)
);

CREATE TABLE IF NOT EXISTS delivery_assignments (
    id                    UUID PRIMARY KEY,
    tenant_id             UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    order_id              UUID NOT NULL,
    branch_id             UUID,
    branch_name           TEXT NOT NULL,
    invoice_number        TEXT NOT NULL,
    status                VARCHAR(25) NOT NULL CHECK (status IN ('READY', 'LOCKED', 'OUT_FOR_DELIVERY', 'DELIVERED', 'CANCELLED')),
    driver_id             UUID REFERENCES drivers(id) ON DELETE RESTRICT,
    payment_mode          VARCHAR(15) NOT NULL CHECK (payment_mode IN ('COD', 'PREPAID')),
    order_subtotal_minor  BIGINT NOT NULL CHECK (order_subtotal_minor >= 0),
    delivery_fee_minor    BIGINT NOT NULL CHECK (delivery_fee_minor >= 0),
    order_total_minor     BIGINT NOT NULL CHECK (order_total_minor >= 0),
    area_label            TEXT NOT NULL,
    estimated_distance_m  INT CHECK (estimated_distance_m >= 0),
    customer_name         TEXT,
    customer_phone        TEXT,
    customer_address_full TEXT,
    customer_lat          NUMERIC(9, 6),
    customer_lng          NUMERIC(9, 6),
    lock_token            UUID,
    locked_at             TIMESTAMPTZ,
    picked_up_at          TIMESTAMPTZ,
    delivered_at          TIMESTAMPTZ,
    cancelled_reason      TEXT,
    version               INT NOT NULL DEFAULT 1,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT delivery_assignments_tenant_order_unique UNIQUE (tenant_id, order_id),
    CONSTRAINT chk_delivery_driver_state CHECK (
        (status = 'READY' AND driver_id IS NULL)
        OR (status IN ('LOCKED', 'OUT_FOR_DELIVERY', 'DELIVERED') AND driver_id IS NOT NULL)
        OR (status = 'CANCELLED')
    )
);

CREATE INDEX IF NOT EXISTS idx_delivery_ready
    ON delivery_assignments (tenant_id, status, created_at)
    WHERE status = 'READY';

CREATE TABLE IF NOT EXISTS driver_settlements (
    id                           UUID PRIMARY KEY,
    tenant_id                    UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    driver_id                    UUID NOT NULL REFERENCES drivers(id) ON DELETE RESTRICT,
    settled_by_user_id           UUID NOT NULL,
    settlement_mode              VARCHAR(25) NOT NULL CHECK (settlement_mode IN ('GROSS_COD', 'NET_AFTER_COMMISSION')),
    item_count                   INT NOT NULL CHECK (item_count > 0),
    expected_cash_handover_minor BIGINT NOT NULL CHECK (expected_cash_handover_minor >= 0),
    actual_cash_received_minor   BIGINT NOT NULL CHECK (actual_cash_received_minor >= 0),
    total_commission_minor       BIGINT NOT NULL CHECK (total_commission_minor >= 0),
    driver_payout_due_minor      BIGINT NOT NULL CHECK (driver_payout_due_minor >= 0),
    variance_minor               BIGINT NOT NULL,
    treasury_receipt_no          TEXT NOT NULL,
    note                         TEXT,
    settled_at                   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT driver_settlements_tenant_receipt_unique UNIQUE (tenant_id, treasury_receipt_no)
);

CREATE TABLE IF NOT EXISTS driver_custody_items (
    id                           UUID PRIMARY KEY,
    tenant_id                    UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    assignment_id                UUID NOT NULL UNIQUE REFERENCES delivery_assignments(id) ON DELETE RESTRICT,
    order_id                     UUID NOT NULL,
    driver_id                    UUID NOT NULL REFERENCES drivers(id) ON DELETE RESTRICT,
    payment_mode                 VARCHAR(15) NOT NULL CHECK (payment_mode IN ('COD', 'PREPAID')),
    cod_expected_minor           BIGINT NOT NULL CHECK (cod_expected_minor >= 0),
    commission_earned_minor      BIGINT NOT NULL CHECK (commission_earned_minor >= 0),
    settlement_mode              VARCHAR(25) NOT NULL CHECK (settlement_mode IN ('GROSS_COD', 'NET_AFTER_COMMISSION')),
    expected_cash_handover_minor BIGINT NOT NULL CHECK (expected_cash_handover_minor >= 0),
    driver_payout_due_minor      BIGINT NOT NULL CHECK (driver_payout_due_minor >= 0),
    status                       VARCHAR(20) NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'SETTLED', 'DISPUTED')),
    settlement_id                UUID REFERENCES driver_settlements(id) ON DELETE RESTRICT,
    created_at                   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    settled_at                   TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_custody_driver_open
    ON driver_custody_items (tenant_id, driver_id, status)
    WHERE status = 'OPEN';

ALTER TABLE drivers ENABLE ROW LEVEL SECURITY;
ALTER TABLE drivers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS drivers_isolation ON drivers;
CREATE POLICY drivers_isolation ON drivers
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE delivery_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE delivery_assignments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS delivery_assignments_isolation ON delivery_assignments;
CREATE POLICY delivery_assignments_isolation ON delivery_assignments
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE driver_settlements ENABLE ROW LEVEL SECURITY;
ALTER TABLE driver_settlements FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS driver_settlements_isolation ON driver_settlements;
CREATE POLICY driver_settlements_isolation ON driver_settlements
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE driver_custody_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE driver_custody_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS driver_custody_items_isolation ON driver_custody_items;
CREATE POLICY driver_custody_items_isolation ON driver_custody_items
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        REVOKE DELETE, TRUNCATE ON drivers FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON drivers TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON delivery_assignments FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON delivery_assignments TO resto_app_rw;

        REVOKE UPDATE, DELETE, TRUNCATE ON driver_settlements FROM resto_app_rw;
        GRANT SELECT, INSERT ON driver_settlements TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON driver_custody_items FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON driver_custody_items TO resto_app_rw;
    END IF;
END $$;
