#!/usr/bin/env bash
# سكربت تجهيز مفاتيح الاختبار المستقلة لمناورة الأمان #31 على خادم Staging معزول
# يفعّل RUN_ENV=prod ويولّد مفاتيح عشوائية جديدة داخل OpenBao دون كتابة أي سر في Git.
#
# المتطلبات على خادم Staging:
#   - OpenBao يعمل ومفكوك القفل (operator init / unseal) وتم تسجيل الدخول بـ bao login
#   - توفر bao و openssl و python3
#
# الاستخدام:
#   BAO_ADDR="http://127.0.0.1:8200" ./infra/openbao/bootstrap_staging_secrets.sh
set -euo pipefail

export RUN_ENV="${RUN_ENV:-prod}"
export BAO_ADDR="${BAO_ADDR:-http://127.0.0.1:8200}"
export BAO_TRANSIT_KEY="${BAO_TRANSIT_KEY:-restoerp-license}"
export BAO_AUDIT_TRANSIT_KEY="${BAO_AUDIT_TRANSIT_KEY:-restoerp-audit}"
KV_PATH="${BAO_KV_RUNTIME_PATH:-secret/restoerp/runtime}"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

if [[ "${RUN_ENV}" != "prod" ]]; then
  echo "ERROR: يجب ضبط RUN_ENV=prod لفرض سلوك Fail-Closed أثناء المناورة #31." >&2
  exit 1
fi

echo "[1/3] تشغيل تهيئة OpenBao الأساسية (Transit Ed25519 + KV v2 + Policy + AppRole)..."
"${SCRIPT_DIR}/bootstrap.sh"

echo "[2/3] توليد مفاتيح اختبار عشوائية مستقلة وحفظها في ${KV_PATH}..."
JWT_SECRET="$(openssl rand -hex 32)"
DELIVERY_QR_HMAC_SECRET="$(openssl rand -hex 32)"
SUPERDEV_MASTER_PASSCODE="$(openssl rand -base64 24 | tr -d '\n')"

bao kv put "${KV_PATH}" \
  RUN_ENV="${RUN_ENV}" \
  JWT_SECRET="${JWT_SECRET}" \
  DELIVERY_QR_HMAC_SECRET="${DELIVERY_QR_HMAC_SECRET}" \
  SUPERDEV_MASTER_PASSCODE="${SUPERDEV_MASTER_PASSCODE}" \
  >/dev/null

unset JWT_SECRET DELIVERY_QR_HMAC_SECRET SUPERDEV_MASTER_PASSCODE

echo "[3/3] التحقق من وجود جميع المفاتيح (بدون طباعة القيم السرية):"
echo "  - RUN_ENV=${RUN_ENV}"
echo "  - Transit license key: ${BAO_TRANSIT_KEY} ($(bao read -field=type "transit/keys/${BAO_TRANSIT_KEY}"))"
echo "  - Transit audit key:   ${BAO_AUDIT_TRANSIT_KEY} ($(bao read -field=type "transit/keys/${BAO_AUDIT_TRANSIT_KEY}"))"
bao kv metadata get -format=json "${KV_PATH}" \
  | python3 -c "import sys,json; m=json.load(sys.stdin)['data']; print('  - KV path:', '${KV_PATH}', '| current_version:', m.get('current_version'))"
echo "  - KV keys stored: RUN_ENV, JWT_SECRET, DELIVERY_QR_HMAC_SECRET, SUPERDEV_MASTER_PASSCODE"
echo ""
echo "تم تجهيز مفاتيح الاختبار بنجاح. احذف هذه القيم ودوّرها بعد انتهاء المناورة #31."
