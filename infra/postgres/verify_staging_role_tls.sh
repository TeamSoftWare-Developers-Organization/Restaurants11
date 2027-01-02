#!/usr/bin/env bash
# سكربت التحقق من دور PostgreSQL (resto_app_rw) وإلزامية TLS عبر Headscale لمناورة #31
# الاستخدام:
#   DATABASE_URL="postgres://resto_app_rw:<PASS>@<HEADSCALE_PG_IP>:5432/<DB>?sslmode=require" \
#     ./infra/postgres/verify_staging_role_tls.sh
set -euo pipefail

if [[ -z "${DATABASE_URL:-}" ]]; then
  echo "ERROR: يجب ضبط DATABASE_URL." >&2
  exit 1
fi

if [[ "${DATABASE_URL}" != *"sslmode=require"* && "${DATABASE_URL}" != *"sslmode=verify-full"* ]]; then
  echo "ERROR: يجب تفعيل sslmode=require أو sslmode=verify-full في DATABASE_URL." >&2
  exit 1
fi

if [[ "${DATABASE_URL}" != *"resto_app_rw"* ]]; then
  echo "ERROR: يجب أن يتصل التطبيق بدور resto_app_rw فقط." >&2
  exit 1
fi

echo "=== [1/3] لقطة pg_roles للدور الحالي ==="
psql "${DATABASE_URL}" -v ON_ERROR_STOP=1 -c "
  SELECT current_user, rolsuper, rolbypassrls, rolcreatedb, rolcreaterole
  FROM pg_roles
  WHERE rolname = current_user;
"

echo "=== [2/3] تأكيد تفعيل TLS على الاتصال الحالي (pg_stat_ssl) ==="
psql "${DATABASE_URL}" -v ON_ERROR_STOP=1 -c "
  SELECT pid, ssl, version, cipher
  FROM pg_stat_ssl
  WHERE pid = pg_backend_pid();
"

echo "=== [3/3] فحص ENABLE + FORCE RLS على كل جدول يحوي tenant_id ==="
psql "${DATABASE_URL}" -v ON_ERROR_STOP=1 -c "
  SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity
  FROM pg_class c
  JOIN pg_namespace n ON n.oid = c.relnamespace
  JOIN pg_attribute a ON a.attrelid = c.oid
  WHERE n.nspname = 'public' AND c.relkind = 'r' AND a.attname = 'tenant_id'
  ORDER BY c.relname;
"

echo "تم التحقق. احفظ هذا المخرج كدليل في محضر المناورة #31 (v3)."
