#!/usr/bin/env bash
set -euo pipefail

# التحقق من وجود واجهة tailscale0 قبل إغلاق منفذ SSH العام
if ! ip link show tailscale0 >/dev/null 2>&1; then
  echo "[ERROR] tailscale0 interface not found. Connect to Headscale first before locking down SSH!"
  exit 1
fi

sudo ufw default deny incoming
sudo ufw default allow outgoing

# المنفذ العام الوحيد لـ NGinx HTTPS
sudo ufw allow 443/tcp comment 'Public HTTPS via NGinx'

# عزل المنافذ الحساسة خلف واجهة WireGuard (tailscale0) فقط
sudo ufw allow in on tailscale0 to any port 22 proto tcp comment 'SSH over WireGuard'
sudo ufw allow in on tailscale0 to any port 5432 proto tcp comment 'PostgreSQL over WireGuard'
sudo ufw allow in on tailscale0 to any port 6379 proto tcp comment 'Redis over WireGuard'
sudo ufw allow in on tailscale0 to any port 5672,15672 proto tcp comment 'RabbitMQ over WireGuard'
sudo ufw allow in on tailscale0 to any port 8200 proto tcp comment 'OpenBao over WireGuard'
sudo ufw allow in on tailscale0 to any port 8080 proto tcp comment 'Jenkins over WireGuard'

# إزالة قاعدة SSH العامة إن وجدت
sudo ufw delete allow 22/tcp || true
sudo ufw --force enable
sudo ufw status verbose
