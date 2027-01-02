#!/usr/bin/env bash
set -euo pipefail

# RestoERP Maneuver #31 — Staging Session Starter & Sanitized Log Collector
# Baseline: origin/main @ aa0c070 (includes 15a30ff run_preflight.sh + d90b591 improvements)
# Usage:
#   1) Run preflight & collect evidence:
#      bash infra/maneuver31/maneuver31_staging_session.sh run
#   2) Inspect/print sanitized logs from an existing evidence directory:
#      bash infra/maneuver31/maneuver31_staging_session.sh inspect /tmp/maneuver31_evidence_<TS>

MODE="${1:-run}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="${REPO_DIR:-$(cd "${SCRIPT_DIR}/../.." && pwd)}"

sanitize_stream() {
  sed -E \
    -e 's#(postgres://)[^[:space:]]+#\1[REDACTED]#gi' \
    -e 's#(DATABASE_URL|POSTGRES_URL|JWT_SECRET|DELIVERY_QR_HMAC_SECRET|SUPERDEV_MASTER_PASSCODE|password|secret|token)[[:space:]]*[:=][[:space:]]*[^[:space:]]+#\1=[REDACTED]#gi' \
    -e 's#(Bearer )[A-Za-z0-9._-]+#\1[REDACTED]#gi'
}

print_evidence_dir() {
  local dir="$1"
  if [[ ! -d "$dir" ]]; then
    echo "ERROR: Evidence directory not found: $dir" >&2
    exit 1
  fi
  echo "============================================================"
  echo "Maneuver #31 Sanitized Evidence Dump: $dir"
  echo "============================================================"
  for fname in summary.log 01_openbao_bootstrap.log 02_postgres_role_tls.log 03_port_block_check.log 04_grpc_mtls_check.log 05_optional_improvements.log; do
    local fpath="${dir}/${fname}"
    echo ""
    echo ">>> FILE: ${fname} <<<"
    if [[ -f "$fpath" ]]; then
      sanitize_stream < "$fpath"
    else
      echo "(not present in ${dir})"
    fi
  done
}

case "$MODE" in
  run)
    PREFLIGHT="${REPO_DIR}/infra/maneuver31/run_preflight.sh"
    if [[ ! -f "$PREFLIGHT" ]]; then
      echo "ERROR: run_preflight.sh not found at $PREFLIGHT" >&2
      exit 1
    fi
    echo "Running preflight from: $PREFLIGHT"
    bash "$PREFLIGHT"
    LATEST_DIR="$(ls -1dt /tmp/maneuver31_evidence_* 2>/dev/null | head -n 1 || true)"
    if [[ -n "$LATEST_DIR" ]]; then
      print_evidence_dir "$LATEST_DIR"
    fi
    ;;
  inspect)
    if [[ -z "${2:-}" ]]; then
      echo "Usage: $0 inspect /tmp/maneuver31_evidence_<TS>" >&2
      exit 1
    fi
    print_evidence_dir "$2"
    ;;
  *)
    echo "Usage: $0 {run|inspect <evidence_dir>}" >&2
    exit 1
    ;;
esac
