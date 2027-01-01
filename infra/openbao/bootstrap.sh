#!/usr/bin/env bash
# سكربت تهيئة غير تدميري لـ OpenBao (Transit Ed25519 + KV v2 + Policy + AppRole)
# المتطلبات: تشغيل docker compose up -d وتنفيذ operator init / unseal وتسجيل الدخول بـ bao login
set -euo pipefail

export BAO_ADDR="${BAO_ADDR:-http://127.0.0.1:8200}"
KEY_NAME="${BAO_TRANSIT_KEY:-restoerp-license}"
POLICY_FILE="$(cd "$(dirname "$0")" && pwd)/policies/resto-backend.hcl"

echo "[1/4] التحقق من جاهزية OpenBao على ${BAO_ADDR}..."
bao status >/dev/null

echo "[2/4] تفعيل محرك Transit وإنشاء مفتاح Ed25519 (${KEY_NAME}) إن لم يكن موجوداً..."
if ! bao secrets list -format=json | grep -q '"transit/"'; then
  bao secrets enable transit
fi
if ! bao read "transit/keys/${KEY_NAME}" >/dev/null 2>&1; then
  bao write -f "transit/keys/${KEY_NAME}" type=ed25519
fi

AUDIT_KEY_NAME="${BAO_AUDIT_TRANSIT_KEY:-restoerp-audit}"
if ! bao read "transit/keys/${AUDIT_KEY_NAME}" >/dev/null 2>&1; then
  bao write -f "transit/keys/${AUDIT_KEY_NAME}" type=ed25519
fi

echo "[3/4] تفعيل KV v2 وتثبيت سياسة أقل الصلاحيات (resto-backend)..."
if ! bao secrets list -format=json | grep -q '"secret/"'; then
  bao secrets enable -path=secret kv-v2
fi
bao policy write resto-backend "${POLICY_FILE}"

echo "[4/4] تفعيل AppRole وإنشاء الدور resto-backend..."
if ! bao auth list -format=json | grep -q '"approle/"'; then
  bao auth enable approle
fi
bao write auth/approle/role/resto-backend \
  token_policies="resto-backend" \
  token_ttl="1h" \
  token_max_ttl="4h"

echo ""
echo "=== اكتملت التهيئة بنجاح ==="
echo "المفتاح العام (LICENSE_ED25519_PUBLIC_KEY):"
bao read -format=json "transit/keys/${KEY_NAME}" | python3 -c "import sys,json; ks=json.load(sys.stdin)['data']['keys']; latest=max(ks, key=int); print(ks[latest]['public_key'])"
echo ""
echo "لجلب بيانات AppRole لوضعها في بيئة التشغيل (لا تحفظها في Git):"
echo "  bao read auth/approle/role/resto-backend/role-id"
echo "  bao write -f auth/approle/role/resto-backend/secret-id"
