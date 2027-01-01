CREATE TABLE IF NOT EXISTS users (
    id            UUID PRIMARY KEY,
    tenant_id     UUID NOT NULL REFERENCES tenants(id) ON DELETE RESTRICT,
    username      TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL CHECK (role IN ('CASHIER', 'WAITER', 'DRIVER', 'MANAGER')),
    is_superdev   BOOLEAN NOT NULL DEFAULT FALSE,
    is_active     BOOLEAN NOT NULL DEFAULT TRUE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT users_tenant_username_unique UNIQUE (tenant_id, username)
);

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS users_tenant_isolation ON users;
CREATE POLICY users_tenant_isolation ON users
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

-- جدول إلغاء رموز JWT (jti) لدعم الإبطال الفوري وتكامله لاحقاً مع Redis (المهمة #9)
CREATE TABLE IF NOT EXISTS revoked_tokens (
    jti        UUID PRIMARY KEY,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- دالة مقيّدة (SECURITY DEFINER) لتسجيل الدخول فقط دون كشف جدول users أو تعطيل RLS
CREATE OR REPLACE FUNCTION auth_lookup_login_user(
    p_tenant_slug TEXT,
    p_username    TEXT
)
RETURNS TABLE (
    user_id       UUID,
    tenant_id     UUID,
    username      TEXT,
    password_hash TEXT,
    role          TEXT,
    is_superdev   BOOLEAN,
    is_active     BOOLEAN
)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    RETURN QUERY
    SELECT
        u.id,
        u.tenant_id,
        u.username,
        u.password_hash,
        u.role,
        u.is_superdev,
        u.is_active
    FROM public.users u
    INNER JOIN public.tenants t ON t.id = u.tenant_id
    WHERE lower(t.slug) = lower(btrim(p_tenant_slug))
      AND lower(u.username) = lower(btrim(p_username))
    LIMIT 1;
END;
$$;

REVOKE ALL ON FUNCTION auth_lookup_login_user(TEXT, TEXT) FROM PUBLIC;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'resto_app_rw') THEN
        GRANT SELECT, INSERT, UPDATE ON users TO resto_app_rw;
        GRANT SELECT, INSERT ON revoked_tokens TO resto_app_rw;
        GRANT EXECUTE ON FUNCTION auth_lookup_login_user(TEXT, TEXT) TO resto_app_rw;
    END IF;
END $$;
