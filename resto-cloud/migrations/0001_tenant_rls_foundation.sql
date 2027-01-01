CREATE TABLE IF NOT EXISTS tenants (
    id          UUID PRIMARY KEY,
    slug        TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'TRIAL',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- إلغاء نمط السجل الوحيد (pk=1): كل مطعم يملك صف إعدادات معزولاً بمعرّفه
CREATE TABLE IF NOT EXISTS tenant_settings (
    tenant_id   UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE RESTRICT,
    currency    TEXT NOT NULL DEFAULT 'LYD',
    timezone    TEXT NOT NULL DEFAULT 'Africa/Tripoli',
    settings    JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE tenant_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_settings FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_settings_isolation ON tenant_settings;
CREATE POLICY tenant_settings_isolation ON tenant_settings
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

-- منح الحد الأدنى فقط لدور التطبيق وقت التشغيل إذا كان موجوداً
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        GRANT SELECT, INSERT, UPDATE ON tenant_settings TO resto_app_rw;
        GRANT SELECT ON tenants TO resto_app_rw;
    END IF;
END $$;
