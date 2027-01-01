CREATE TABLE IF NOT EXISTS tenant_chain_heads (
    tenant_id       UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE RESTRICT,
    last_seq_no     BIGINT NOT NULL DEFAULT 0,
    last_entry_hash CHAR(64) NOT NULL DEFAULT repeat('0', 64),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- سجل تدقيق تشفيري Append-Only (يُمنع UPDATE / DELETE / TRUNCATE على دور التطبيق)
CREATE TABLE IF NOT EXISTS audit_hash_chain (
    id                  BIGSERIAL PRIMARY KEY,
    tenant_id           UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    seq_no              BIGINT NOT NULL,
    entity_type         VARCHAR(50) NOT NULL,
    entity_id           UUID NOT NULL,
    payload_sha256      CHAR(64) NOT NULL,
    prev_hash           CHAR(64) NOT NULL,
    entry_hash          CHAR(64) NOT NULL,
    entry_epoch_ms      BIGINT NOT NULL,
    signing_key_version INT NOT NULL DEFAULT 1,
    signature_b64       TEXT NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT audit_hash_chain_tenant_seq_unique UNIQUE (tenant_id, seq_no)
);

-- جذور Merkle اليومية (تهيئة للمهمة #17: Spring Batch + OpenTimestamps + R2)
CREATE TABLE IF NOT EXISTS daily_merkle_roots (
    id                  UUID PRIMARY KEY,
    tenant_id           UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    anchor_date         DATE NOT NULL,
    first_seq_no        BIGINT NOT NULL,
    last_seq_no         BIGINT NOT NULL,
    entry_count         INT NOT NULL,
    merkle_root         CHAR(64) NOT NULL,
    signing_key_version INT NOT NULL DEFAULT 1,
    signature_b64       TEXT NOT NULL,
    ots_status          VARCHAR(20) NOT NULL DEFAULT 'PENDING' CHECK (ots_status IN ('PENDING', 'ANCHORED', 'FAILED')),
    ots_r2_key          TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    anchored_at         TIMESTAMPTZ,
    CONSTRAINT daily_merkle_roots_tenant_date_unique UNIQUE (tenant_id, anchor_date)
);

ALTER TABLE tenant_chain_heads ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_chain_heads FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_chain_heads_isolation ON tenant_chain_heads;
CREATE POLICY tenant_chain_heads_isolation ON tenant_chain_heads
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE audit_hash_chain ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_hash_chain FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS audit_hash_chain_isolation ON audit_hash_chain;
CREATE POLICY audit_hash_chain_isolation ON audit_hash_chain
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE daily_merkle_roots ENABLE ROW LEVEL SECURITY;
ALTER TABLE daily_merkle_roots FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS daily_merkle_roots_isolation ON daily_merkle_roots;
CREATE POLICY daily_merkle_roots_isolation ON daily_merkle_roots
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

-- سحب صريح لصلاحيات التعديل والحذف والتفريغ لضمان Append-Only فعلياً
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        REVOKE UPDATE, DELETE, TRUNCATE ON audit_hash_chain FROM resto_app_rw;
        GRANT SELECT, INSERT ON audit_hash_chain TO resto_app_rw;
        GRANT USAGE, SELECT ON SEQUENCE audit_hash_chain_id_seq TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON tenant_chain_heads FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON tenant_chain_heads TO resto_app_rw;

        REVOKE DELETE, TRUNCATE ON daily_merkle_roots FROM resto_app_rw;
        GRANT SELECT, INSERT, UPDATE ON daily_merkle_roots TO resto_app_rw;
    END IF;
END $$;
