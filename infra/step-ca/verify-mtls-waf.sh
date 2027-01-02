#!/usr/bin/env bash
set -euo pipefail

echo "=== 1. step-ca Health Check ==="
step ca health --ca-url https://100.64.0.20:9000 --root /etc/step-ca/certs/root_ca.crt

echo "=== 2. Issue Short-Lived 24h Test Client Certificate ==="
step ca certificate "pos-device-verify-01" /tmp/test-client.crt /tmp/test-client.key \
  --ca-url https://100.64.0.20:9000 --root /etc/step-ca/certs/root_ca.crt --not-after 24h --force

echo "=== 3. NGinx Syntax & CrowdSec Bouncer Check ==="
sudo nginx -t
sudo cscli bouncers list

echo "=== 4. Negative Test: mTLS without client cert (expect rejection) ==="
NO_CERT_CODE=$(curl -sk -o /dev/null -w "%{http_code}" https://mtls-grpc.restoerp.com/ || echo "TLS_REJECTED")
echo "Without cert -> ${NO_CERT_CODE}"

echo "=== 5. Positive Test: mTLS with valid step-ca client cert ==="
WITH_CERT_CODE=$(curl -sk --cert /tmp/test-client.crt --key /tmp/test-client.key -o /dev/null -w "%{http_code}" https://mtls-grpc.restoerp.com/)
echo "With valid cert -> HTTP ${WITH_CERT_CODE}"

echo "=== 6. Negative Test: Coraza WAF SQLi payload (expect 403) ==="
WAF_CODE=$(curl -s -o /dev/null -w "%{http_code}" "https://app.restoerp.com/?id=1%27%20OR%201%3D1--")
echo "WAF SQLi -> HTTP ${WAF_CODE}"

rm -f /tmp/test-client.crt /tmp/test-client.key
