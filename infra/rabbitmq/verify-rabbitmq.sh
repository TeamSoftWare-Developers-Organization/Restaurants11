#!/usr/bin/env bash
set -euo pipefail

echo "=== 1. Verify RabbitMQ Topic Exchange & All 7 Queues ==="
sudo rabbitmqctl list_exchanges -p /restoerp name type durable | grep -E "resto\.events\.(topic|dlx)"
sudo rabbitmqctl list_queues -p /restoerp name durable arguments | grep -E "q\.order\.|q\.resto\.events\.dlq"

echo "=== 2. Verify All 7 Routing Bindings ==="
sudo rabbitmqctl list_bindings -p /restoerp source_name destination_name routing_key | grep "resto.events.topic"

echo "=== 3. Publish Test Event & Verify Routing ==="
sudo rabbitmqadmin -V /restoerp publish exchange=resto.events.topic routing_key=order.kitchen payload='{"order_id":101}'
sudo rabbitmqctl list_queues -p /restoerp name messages | grep "q.order.kitchen"
