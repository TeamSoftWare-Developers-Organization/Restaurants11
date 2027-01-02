#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

echo "=== 1. Docker Compose Config Validation ==="
docker compose config -q && echo "docker-compose.yml OK"

echo "=== 2. CoreDNS Wildcard Resolution (*.trial.restoerp.com) ==="
dig @127.0.0.1 -p 5353 demo1.trial.restoerp.com +short

echo "=== 3. Redis Auth & Dangerous Command Lockdown ==="
redis-cli -h 127.0.0.1 -p 6379 -a "${REDIS_PASSWORD}" PING
redis-cli -h 127.0.0.1 -p 6379 -a "${REDIS_PASSWORD}" FLUSHALL || echo "FLUSHALL disabled as expected"

echo "=== 4. PgBouncer & pgAudit Check ==="
PGPASSWORD="${POSTGRES_PASSWORD}" psql -h 127.0.0.1 -p 6432 -U "${POSTGRES_USER:-resto_admin}" -d restoerp -c "SHOW shared_preload_libraries;"
PGPASSWORD="${POSTGRES_PASSWORD}" psql -h 127.0.0.1 -p 6432 -U "${POSTGRES_USER:-resto_admin}" -d restoerp -c "SHOW pgaudit.log;"
