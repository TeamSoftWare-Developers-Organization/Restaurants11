CREATE TABLE IF NOT EXISTS synced_offline_orders (
    id              UUID PRIMARY KEY,
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    device_id       TEXT NOT NULL,
    idempotency_key UUID NOT NULL,
    local_seq       BIGINT NOT NULL,
    invoice_number  TEXT NOT NULL,
    payload_sha256  CHAR(64) NOT NULL,
    prev_hash       CHAR(64) NOT NULL,
    entry_hash      CHAR(64) NOT NULL,
    payload_json    JSONB NOT NULL,
    total_amount    NUMERIC(12, 2) NOT NULL,
    synced_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT synced_offline_orders_idem_unique UNIQUE (tenant_id, idempotency_key),
    CONSTRAINT synced_offline_orders_seq_unique UNIQUE (tenant_id, device_id, local_seq)
);

CREATE TABLE IF NOT EXISTS device_sync_heads (
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    device_id       TEXT NOT NULL,
    last_seq        BIGINT NOT NULL DEFAULT 0,
    last_entry_hash CHAR(64) NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (tenant_id, device_id)
);

ALTER TABLE synced_offline_orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE synced_offline_orders FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS synced_offline_orders_isolation ON synced_offline_orders;
CREATE POLICY synced_offline_orders_isolation ON synced_offline_orders
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE device_sync_heads ENABLE ROW LEVEL SECURITY;
ALTER TABLE device_sync_heads FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS device_sync_heads_isolation ON device_sync_heads;
CREATE POLICY device_sync_heads_isolation ON device_sync_heads
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        GRANT SELECT, INSERT ON synced_offline_orders TO resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON device_sync_heads TO resto_app_rw;
    END IF;
END $$;
