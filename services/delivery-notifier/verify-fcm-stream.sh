#!/usr/bin/env bash
set -euo pipefail

echo "=== 1. Publish order.delivery.ready & order.delivery.locked to RabbitMQ ==="
sudo rabbitmqadmin -V /restoerp publish exchange=resto.events.topic routing_key=order.delivery.ready \
  payload='{"event_id":"ev-ready-1","order_id":"ORD-101","branch_id":"BR-1","kind":"order_ready","locked_by_driver_id":null,"fcm_topic":"drivers_br_1"}'

sudo rabbitmqadmin -V /restoerp publish exchange=resto.events.topic routing_key=order.delivery.locked \
  payload='{"event_id":"ev-lock-1","order_id":"ORD-101","branch_id":"BR-1","kind":"order_locked","locked_by_driver_id":"DRV-7","fcm_topic":"drivers_br_1"}'

echo "=== 2. Verify Duplicate Event Idempotency in Redis ==="
redis-cli -h 127.0.0.1 -p 6379 -a "${REDIS_PASSWORD}" EXISTS "delivery:notif:idemp:ev-lock-1"
