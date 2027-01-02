#!/usr/bin/env bash
set -euo pipefail

MIN_INDEX="${MIN_LYNIS_INDEX:-75}"

echo "=== Running Lynis System Security Audit ==="
sudo lynis audit system --quick --quiet

INDEX=$(sudo grep -E "^hardening_index=" /var/log/lynis-report.dat | cut -d'=' -f2 || echo "0")
echo "Lynis Hardening Index: ${INDEX} (minimum required: ${MIN_INDEX})"

if [ "${INDEX}" -lt "${MIN_INDEX}" ]; then
  echo "[FAIL] Lynis hardening index (${INDEX}) is below ${MIN_INDEX}!"
  exit 1
fi

echo "[PASS] Lynis hardening baseline verified."
