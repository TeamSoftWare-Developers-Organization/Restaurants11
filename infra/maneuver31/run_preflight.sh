#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# RestoERP — Staging Deployment & Maneuver #31 Live Evidence Script
# Baseline : origin/main @ 486b44a (includes bc310e4 scripts + maneuver_31_runbook.md)
# Purpose  : Orchestrate Staging verification and collect sanitized evidence logs
#            for Maneuver #31 (v3) without storing secrets, passwords, or JWTs.
# ==============================================================================

# --- Configurable Environment Variables (override before running) ---
STAGING_HOST="${STAGING_HOST:-}"                 # Headscale IP or hostname of Staging server
STAGING_SSH_USER="${STAGING_SSH_USER:-}"         # SSH user for Staging host
STAGING_REPO_DIR="${STAGING_REPO_DIR:-/opt/restoerp}"
STAGING_PUBLIC_IP="${STAGING_PUBLIC_IP:-}"       # External/non-Headscale IP to verify port blocking

GRPC_ADDR="${GRPC_ADDR:-}"                       # e.g. <staging-headscale-ip>:50051
CA_CERT="${CA_CERT:-}"                           # Path to Staging CA cert (.crt/.pem)
UNTRUSTED_CA="${UNTRUSTED_CA:-}"                 # Path to rogue/untrusted CA cert (optional)
ROGUE_CLIENT_CERT="${ROGUE_CLIENT_CERT:-}"       # Client cert signed by UNTRUSTED_CA (optional)
ROGUE_CLIENT_KEY="${ROGUE_CLIENT_KEY:-}"         # Client key for ROGUE_CLIENT_CERT (optional)
TENANT_A_CERT="${TENANT_A_CERT:-}"               # Client cert for Tenant A (step-ca identity)
TENANT_A_KEY="${TENANT_A_KEY:-}"                 # Client key for TENANT_A_CERT (optional)
GRPC_AUTHORITY="${GRPC_AUTHORITY:-}"             # Optional TLS authority override if connecting by IP

TS="$(date -u +%Y%m%dT%H%M%SZ)"
EVIDENCE_DIR="${EVIDENCE_DIR:-/tmp/maneuver31_evidence_${TS}}"
mkdir -p "$EVIDENCE_DIR"
chmod 700 "$EVIDENCE_DIR"

SUMMARY_LOG="${EVIDENCE_DIR}/summary.log"
OPENBAO_LOG="${EVIDENCE_DIR}/01_openbao_bootstrap.log"
PG_LOG="${EVIDENCE_DIR}/02_postgres_role_tls.log"
PORTS_LOG="${EVIDENCE_DIR}/03_port_block_check.log"
GRPC_LOG="${EVIDENCE_DIR}/04_grpc_mtls_check.log"

: > "$SUMMARY_LOG"

log_summary() {
  echo "$1" | tee -a "$SUMMARY_LOG"
}

redact_line() {
  # Strip potential secret/token/url patterns before saving evidence lines
  sed -E \
    -e 's|(postgres://)[^[:space:]]+|\1[REDACTED]|gi' \
    -e 's|(DATABASE_URL|POSTGRES_URL|JWT_SECRET|DELIVERY_QR_HMAC_SECRET|SUPERDEV_MASTER_PASSCODE)[[:space:]]*[:=][[:space:]]*[^[:space:]]+|\1=[REDACTED]|gi' \
    -e 's|(Bearer )[A-Za-z0-9._-]+|\1[REDACTED]|gi'
}

log_summary "=== RestoERP Maneuver #31 — Staging Runner ==="
log_summary "Timestamp (UTC) : ${TS}"
log_summary "Evidence Dir    : ${EVIDENCE_DIR}"

# ------------------------------------------------------------------------------
# Step 1 & 2: OpenBao Bootstrap (p2) + PostgreSQL Role & TLS Check (p3 / a1_1)
# ------------------------------------------------------------------------------
if [[ -n "$STAGING_HOST" && -n "$STAGING_SSH_USER" ]]; then
  log_summary "[1/4] Executing remote Staging bootstrap & PostgreSQL checks via SSH (${STAGING_SSH_USER}@${STAGING_HOST})..."

  {
    echo "=== Remote Git Commit ==="
    ssh "${STAGING_SSH_USER}@${STAGING_HOST}" "git -C '${STAGING_REPO_DIR}' rev-parse --short HEAD 2>/dev/null || true"
    echo "=== Running infra/openbao/bootstrap_staging_secrets.sh ==="
    ssh "${STAGING_SSH_USER}@${STAGING_HOST}" "RUN_ENV=prod bash '${STAGING_REPO_DIR}/infra/openbao/bootstrap_staging_secrets.sh'"
  } 2>&1 | redact_line | tee "$OPENBAO_LOG"
  log_summary "Saved: $OPENBAO_LOG (feeds p2)"

  {
    echo "=== Running infra/postgres/verify_staging_role_tls.sh ==="
    ssh "${STAGING_SSH_USER}@${STAGING_HOST}" "bash '${STAGING_REPO_DIR}/infra/postgres/verify_staging_role_tls.sh'"
  } 2>&1 | redact_line | tee "$PG_LOG"
  log_summary "Saved: $PG_LOG (feeds p3 / a1_1)"
else
  log_summary "[1/4] STAGING_HOST / STAGING_SSH_USER not set — running local checks if repo scripts exist..."
  LOCAL_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"

  if [[ -f "${LOCAL_ROOT}/infra/openbao/bootstrap_staging_secrets.sh" ]]; then
    {
      echo "=== Local Git Commit ==="
      git -C "$LOCAL_ROOT" rev-parse --short HEAD 2>/dev/null || true
      echo "=== Running infra/openbao/bootstrap_staging_secrets.sh ==="
      RUN_ENV=prod bash "${LOCAL_ROOT}/infra/openbao/bootstrap_staging_secrets.sh"
    } 2>&1 | redact_line | tee "$OPENBAO_LOG"
    log_summary "Saved: $OPENBAO_LOG (feeds p2)"
  else
    echo "SKIPPED: infra/openbao/bootstrap_staging_secrets.sh not found in $LOCAL_ROOT (run on Staging host)." | tee "$OPENBAO_LOG"
    log_summary "Skipped local bootstrap_staging_secrets.sh (not present locally)."
  fi

  if [[ -f "${LOCAL_ROOT}/infra/postgres/verify_staging_role_tls.sh" ]]; then
    {
      echo "=== Running infra/postgres/verify_staging_role_tls.sh ==="
      bash "${LOCAL_ROOT}/infra/postgres/verify_staging_role_tls.sh"
    } 2>&1 | redact_line | tee "$PG_LOG"
    log_summary "Saved: $PG_LOG (feeds p3 / a1_1)"
  else
    echo "SKIPPED: infra/postgres/verify_staging_role_tls.sh not found in $LOCAL_ROOT (run on Staging host)." | tee "$PG_LOG"
    log_summary "Skipped local verify_staging_role_tls.sh (not present locally)."
  fi
fi

# ------------------------------------------------------------------------------
# Step 3: External Port Block Check Outside Headscale (a1_4: 8200, 5432, 8090)
# ------------------------------------------------------------------------------
log_summary "[2/4] Checking internal ports (8200, 5432, 8090) from outside Headscale..."
{
  if [[ -n "$STAGING_PUBLIC_IP" ]]; then
    for port in 8200 5432 8090; do
      echo "--- Port ${port} on ${STAGING_PUBLIC_IP} ---"
      if command -v nc >/dev/null 2>&1; then
        timeout 5 nc -zv -w 3 "$STAGING_PUBLIC_IP" "$port" 2>&1 || echo "RESULT: BLOCKED/UNREACHABLE on port ${port}"
      else
        timeout 5 bash -c "</dev/tcp/${STAGING_PUBLIC_IP}/${port}" 2>&1 || echo "RESULT: BLOCKED/UNREACHABLE on port ${port}"
      fi
    done
  else
    echo "INFO: STAGING_PUBLIC_IP is not set; skipping external port probe (8200, 5432, 8090)."
  fi
} 2>&1 | redact_line | tee "$PORTS_LOG"
log_summary "Saved: $PORTS_LOG (feeds a1_4)"

# ------------------------------------------------------------------------------
# Step 4: gRPC mTLS Handshake & Identity Inspection (a5_1: port 50051)
# ------------------------------------------------------------------------------
log_summary "[3/4] Checking gRPC mTLS (50051) without client cert and inspecting cert identity..."
{
  if [[ -n "$TENANT_A_CERT" && -f "$TENANT_A_CERT" ]] && command -v openssl >/dev/null 2>&1; then
    echo "--- Inspecting TENANT_A_CERT subject & subjectAltName ---"
    openssl x509 -in "$TENANT_A_CERT" -noout -subject -ext subjectAltName 2>&1 || true
  fi

  if [[ -n "$GRPC_ADDR" && -n "$CA_CERT" && -f "$CA_CERT" ]] && command -v grpcurl >/dev/null 2>&1; then
    AUTH_ARGS=()
    if [[ -n "$GRPC_AUTHORITY" ]]; then
      AUTH_ARGS=(-authority "$GRPC_AUTHORITY")
    fi

    echo "--- Test A: Connect to gRPC without client certificate (must fail TLS handshake) ---"
    grpcurl -cacert "$CA_CERT" "${AUTH_ARGS[@]}" "$GRPC_ADDR" list 2>&1 || echo "RESULT: Rejected without client cert (expected)"

    if [[ -n "$UNTRUSTED_CA" && -f "$UNTRUSTED_CA" && -n "$ROGUE_CLIENT_CERT" && -f "$ROGUE_CLIENT_CERT" && -n "$ROGUE_CLIENT_KEY" && -f "$ROGUE_CLIENT_KEY" ]]; then
      echo "--- Test B: Connect with client cert from untrusted CA ---"
      grpcurl -cacert "$CA_CERT" -cert "$ROGUE_CLIENT_CERT" -key "$ROGUE_CLIENT_KEY" "${AUTH_ARGS[@]}" "$GRPC_ADDR" list 2>&1 || echo "RESULT: Rejected untrusted CA client cert (expected)"
    fi
  else
    echo "INFO: Set GRPC_ADDR and CA_CERT (with grpcurl installed) to execute live gRPC mTLS check on :50051."
  fi
} 2>&1 | redact_line | tee "$GRPC_LOG"
log_summary "Saved: $GRPC_LOG (feeds a5_1)"

log_summary "[4/4] Completed preflight & staging evidence collection."
log_summary "Review logs in ${EVIDENCE_DIR} and paste sanitized outputs here to populate Maneuver #31 (v3)."
