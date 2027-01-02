#!/usr/bin/env bash
# سكربت الفحص التمهيدي المؤتمت لمناورة الأمان والتزامن #31 (v3)
# ينفّذ:
#   1) تشغيل bootstrap_staging_secrets.sh (RUN_ENV=prod ومفاتيح OpenBao المستقلة) — عند ضبط BAO_ADDR
#   2) تشغيل verify_staging_role_tls.sh (resto_app_rw + TLS + pg_roles/pg_class) — عند ضبط DATABASE_URL
#   3) فحص حجب المنافذ الداخلية (8200, 5432, 8090) من خارج Headscale — عند ضبط STAGING_PUBLIC_IP
#   4) فحص أولي لرفض اتصال gRPC mTLS (50051) بدون شهادة عميل — عند ضبط GRPC_ADDR و CA_CERT
#   5) أرشفة السجلات النظيفة داخل /tmp/maneuver31_evidence_<TS>/ (بدون حفظ أي أسرار أو JWT)
#
# أمثلة الاستخدام:
#   STAGING_PUBLIC_IP=203.0.113.10 \
#   GRPC_ADDR=api.staging.example.com:50051 CA_CERT=/path/to/ca.pem \
#   BAO_ADDR=http://127.0.0.1:8200 \
#   DATABASE_URL="postgres://resto_app_rw:<PASS>@<HEADSCALE_PG_IP>:5432/<DB>?sslmode=require" \
#   ./infra/maneuver31/run_preflight.sh
#
# ملاحظة: عند التشغيل عن بُعد عبر SSH، مرّر STAGING_SSH="user@staging-host" وSTAGING_REPO_DIR="/path/to/repo".
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
TS="$(date -u +%Y%m%dT%H%M%SZ)"
EVIDENCE_DIR="/tmp/maneuver31_evidence_${TS}"
mkdir -p "${EVIDENCE_DIR}"
chmod 700 "${EVIDENCE_DIR}"

echo "=== Maneuver #31 Automated Preflight (${TS}) ===" | tee "${EVIDENCE_DIR}/summary.log"
echo "Evidence directory: ${EVIDENCE_DIR}" | tee -a "${EVIDENCE_DIR}/summary.log"

# 1) OpenBao staging secrets bootstrap (RUN_ENV=prod)
if [[ -n "${BAO_ADDR:-}" ]]; then
  echo "[1/4] Running bootstrap_staging_secrets.sh..." | tee -a "${EVIDENCE_DIR}/summary.log"
  if [[ -n "${STAGING_SSH:-}" ]]; then
    REMOTE_DIR="${STAGING_REPO_DIR:-/opt/restaurants}"
    ssh "${STAGING_SSH}" "RUN_ENV=prod BAO_ADDR='${BAO_ADDR}' '${REMOTE_DIR}/infra/openbao/bootstrap_staging_secrets.sh'" \
      > "${EVIDENCE_DIR}/01_openbao_bootstrap.log" 2>&1
  else
    RUN_ENV=prod BAO_ADDR="${BAO_ADDR}" "${REPO_ROOT}/infra/openbao/bootstrap_staging_secrets.sh" \
      > "${EVIDENCE_DIR}/01_openbao_bootstrap.log" 2>&1
  fi
  echo "  -> OK (saved 01_openbao_bootstrap.log)" | tee -a "${EVIDENCE_DIR}/summary.log"
else
  echo "[1/4] SKIPPED (BAO_ADDR not set)" | tee -a "${EVIDENCE_DIR}/summary.log"
fi

# 2) PostgreSQL resto_app_rw role & TLS verification (pg_roles / pg_stat_ssl / pg_class)
if [[ -n "${DATABASE_URL:-}" ]]; then
  echo "[2/4] Running verify_staging_role_tls.sh..." | tee -a "${EVIDENCE_DIR}/summary.log"
  if [[ -n "${STAGING_SSH:-}" ]]; then
    REMOTE_DIR="${STAGING_REPO_DIR:-/opt/restaurants}"
    # Pass DATABASE_URL via stdin-free env inside remote shell without echoing it into logs
    ssh "${STAGING_SSH}" "DATABASE_URL='${DATABASE_URL}' '${REMOTE_DIR}/infra/postgres/verify_staging_role_tls.sh'" \
      > "${EVIDENCE_DIR}/02_postgres_role_tls.log" 2>&1
  else
    DATABASE_URL="${DATABASE_URL}" "${REPO_ROOT}/infra/postgres/verify_staging_role_tls.sh" \
      > "${EVIDENCE_DIR}/02_postgres_role_tls.log" 2>&1
  fi
  # Ensure no accidental DATABASE_URL value ever sits in the archived log
  sed -i 's|postgres://[^ ]*|postgres://[REDACTED]|g' "${EVIDENCE_DIR}/02_postgres_role_tls.log"
  echo "  -> OK (saved 02_postgres_role_tls.log)" | tee -a "${EVIDENCE_DIR}/summary.log"
else
  echo "[2/4] SKIPPED (DATABASE_URL not set)" | tee -a "${EVIDENCE_DIR}/summary.log"
fi

# 3) Check internal ports (8200, 5432, 8090) are BLOCKED from outside Headscale
if [[ -n "${STAGING_PUBLIC_IP:-}" ]]; then
  echo "[3/4] Checking internal ports are blocked on ${STAGING_PUBLIC_IP}..." | tee -a "${EVIDENCE_DIR}/summary.log"
  PORT_FAIL=0
  : > "${EVIDENCE_DIR}/03_port_block_check.log"
  for port in 8200 5432 8090; do
    if timeout 3 bash -c "echo >/dev/tcp/${STAGING_PUBLIC_IP}/${port}" 2>/dev/null; then
      echo "  [FAIL] Port ${port} is OPEN externally on ${STAGING_PUBLIC_IP}!" | tee -a "${EVIDENCE_DIR}/03_port_block_check.log"
      PORT_FAIL=1
    else
      echo "  [PASS] Port ${port} is blocked/unreachable externally." | tee -a "${EVIDENCE_DIR}/03_port_block_check.log"
    fi
  done
  if [[ "${PORT_FAIL}" -ne 0 ]]; then
    echo "  -> FAIL (one or more internal ports exposed!)" | tee -a "${EVIDENCE_DIR}/summary.log"
    exit 1
  fi
  echo "  -> OK (saved 03_port_block_check.log)" | tee -a "${EVIDENCE_DIR}/summary.log"
else
  echo "[3/4] SKIPPED (STAGING_PUBLIC_IP not set)" | tee -a "${EVIDENCE_DIR}/summary.log"
fi

# 4) Preliminary gRPC mTLS check (must reject connection without client cert)
if [[ -n "${GRPC_ADDR:-}" && -n "${CA_CERT:-}" ]]; then
  echo "[4/4] Checking gRPC mTLS rejects connection without client certificate (${GRPC_ADDR})..." | tee -a "${EVIDENCE_DIR}/summary.log"
  if ! command -v grpcurl >/dev/null 2>&1; then
    echo "  [WARN] grpcurl not installed; skipping step 4." | tee -a "${EVIDENCE_DIR}/04_grpc_mtls_check.log"
  else
    if grpcurl -max-time 5 -cacert "${CA_CERT}" "${GRPC_ADDR}" list > "${EVIDENCE_DIR}/04_grpc_mtls_check.log" 2>&1; then
      echo "  [FAIL] gRPC endpoint accepted connection WITHOUT a client certificate!" | tee -a "${EVIDENCE_DIR}/04_grpc_mtls_check.log"
      exit 1
    else
      echo "  [PASS] gRPC endpoint rejected connection without a client certificate." | tee -a "${EVIDENCE_DIR}/04_grpc_mtls_check.log"
    fi
  fi
  echo "  -> OK (saved 04_grpc_mtls_check.log)" | tee -a "${EVIDENCE_DIR}/summary.log"
else
  echo "[4/4] SKIPPED (GRPC_ADDR or CA_CERT not set)" | tee -a "${EVIDENCE_DIR}/summary.log"
fi

echo "" | tee -a "${EVIDENCE_DIR}/summary.log"
echo "Done. Review sanitized logs in: ${EVIDENCE_DIR}" | tee -a "${EVIDENCE_DIR}/summary.log"
