#!/usr/bin/env bash
set -euo pipefail

STAGING_URL="${1:-https://staging.restoerp.com}"

echo "=== 1. OWASP ZAP Baseline Scan on Staging ==="
docker run --rm -t ghcr.io/zaproxy/zaproxy:stable zap-baseline.py \
  -t "${STAGING_URL}" -m 3 -I

echo "=== 2. Nuclei Vulnerability Scan (Critical/High/Medium) ==="
nuclei -u "${STAGING_URL}" -severity critical,high,medium -silent

echo "=== 3. SpotBugs Static Analysis (if JVM artifacts exist) ==="
if command -v spotbugs >/dev/null 2>&1 && [ -d "./target/classes" ]; then
  spotbugs -textui -effort:max -high ./target/classes
else
  echo "SpotBugs skipped: no JVM artifacts in Ayoub scope."
fi
