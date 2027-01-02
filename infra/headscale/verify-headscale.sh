#!/usr/bin/env bash
set -euo pipefail

echo "=== 1. Headscale Policy Check ==="
sudo headscale policy check

echo "=== 2. Headscale Nodes List ==="
sudo headscale nodes list

echo "=== 3. UFW Status ==="
sudo ufw status numbered
