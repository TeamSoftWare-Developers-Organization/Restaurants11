use futures_lite::StreamExt;
use lapin::{
    options::{BasicAckOptions, BasicConsumeOptions, BasicNackOptions},
    types::FieldTable,
    Connection, ConnectionProperties,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryEventKind {
    OrderReady,
    OrderLocked,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DeliveryRabbitEvent {
    pub event_id: String,
    pub order_id: String,
    pub branch_id: String,
    pub kind: DeliveryEventKind,
    pub locked_by_driver_id: Option<String>,
    pub fcm_topic: String,
}

/// بناء حمولة FCM HTTP v1: إشعار ظاهر عند الجاهزية، ورسالة بيانات صامتة لإخفاء البطاقة فوراً عند القفل
pub fn build_fcm_v1_payload(event: &DeliveryRabbitEvent) -> serde_json::Value {
    match event.kind {
        DeliveryEventKind::OrderReady => serde_json::json!({
            "message": {
                "topic": event.fcm_topic,
                "notification": {
                    "title": "طلب توصيل جديد جاهز",
                    "body": format!("الطلب #{} جاهز للاستلام الآن", event.order_id)
                },
                "data": {
                    "action": "SHOW_ORDER_CARD",
                    "event_id": event.event_id,
                    "order_id": event.order_id,
                    "branch_id": event.branch_id
                },
                "android": { "priority": "HIGH" }
            }
        }),
        DeliveryEventKind::OrderLocked => serde_json::json!({
            "message": {
                "topic": event.fcm_topic,
                "data": {
                    "action": "HIDE_ORDER_CARD",
                    "event_id": event.event_id,
                    "order_id": event.order_id,
                    "branch_id": event.branch_id,
                    "locked_by_driver_id": event.locked_by_driver_id.clone().unwrap_or_default()
                },
                "android": { "priority": "HIGH" },
                "apns": {
                    "headers": { "apns-priority": "10" },
                    "payload": { "aps": { "content-available": 1 } }
                }
            }
        }),
    }
}

async fn claim_idempotency(
    redis_conn: &mut redis::aio::MultiplexedConnection,
    event_id: &str,
) -> Result<bool, redis::RedisError> {
    let key = format!("delivery:notif:idemp:{event_id}");
    let claimed: Option<String> = redis::cmd("SET")
        .arg(&key)
        .arg("1")
        .arg("NX")
        .arg("EX")
        .arg(86400)
        .query_async(redis_conn)
        .await?;
    Ok(claimed.is_some())
}

async fn send_fcm_v1(
    http: &reqwest::Client,
    project_id: &str,
    access_token: &str,
    payload: &serde_json::Value,
) -> Result<(), reqwest::Error> {
    let url = format!("https://fcm.googleapis.com/v1/projects/{project_id}/messages:send");
    http.post(url)
        .bearer_auth(access_token)
        .json(payload)
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let amqp_url = std::env::var("RABBITMQ_URL")
        .unwrap_or_else(|_| "amqp://127.0.0.1:5672/%2frestoerp".to_string());
    let redis_url =
        std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379/".to_string());
    let fcm_project_id =
        std::env::var("FCM_PROJECT_ID").expect("FCM_PROJECT_ID must be set via OpenBao/env");
    let fcm_access_token =
        std::env::var("FCM_ACCESS_TOKEN").expect("FCM_ACCESS_TOKEN must be set via OpenBao/env");

    let (stream_tx, _rx) = broadcast::channel::<DeliveryRabbitEvent>(1024);

    let conn = Connection::connect(&amqp_url, ConnectionProperties::default()).await?;
    let channel = conn.create_channel().await?;
    let mut ready_consumer = channel
        .basic_consume(
            "q.order.delivery.ready",
            "delivery-notifier-ready",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;
    let mut locked_consumer = channel
        .basic_consume(
            "q.order.delivery.locked",
            "delivery-notifier-locked",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;

    let redis_client = redis::Client::open(redis_url)?;
    let mut redis_conn = redis_client.get_multiplexed_async_connection().await?;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?;

    tracing::info!("Delivery Notifier listening on q.order.delivery.ready & q.order.delivery.locked");

    loop {
        let delivery = tokio::select! {
            Some(Ok(d)) = ready_consumer.next() => d,
            Some(Ok(d)) = locked_consumer.next() => d,
            else => break,
        };

        let event: DeliveryRabbitEvent = match serde_json::from_slice(&delivery.data) {
            Ok(ev) => ev,
            Err(e) => {
                tracing::warn!("Invalid delivery event JSON -> DLQ: {e}");
                let _ = delivery
                    .nack(BasicNackOptions {
                        requeue: false,
                        ..Default::default()
                    })
                    .await;
                continue;
            }
        };

        if !claim_idempotency(&mut redis_conn, &event.event_id)
            .await
            .unwrap_or(false)
        {
            let _ = delivery.ack(BasicAckOptions::default()).await;
            continue;
        }

        // 1. بث لحظي لقناة gRPC Stream لإخفاء أو إظهار البطاقة فوراً
        let _ = stream_tx.send(event.clone());

        // 2. إرسال إشعار FCM HTTP v1
        let payload = build_fcm_v1_payload(&event);
        match send_fcm_v1(&http, &fcm_project_id, &fcm_access_token, &payload).await {
            Ok(()) => {
                let _ = delivery.ack(BasicAckOptions::default()).await;
            }
            Err(e) => {
                tracing::error!("FCM send failed -> DLQ: {e}");
                let _ = delivery
                    .nack(BasicNackOptions {
                        requeue: false,
                        ..Default::default()
                    })
                    .await;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fcm_payloads_match_ready_and_locked_actions() {
        let ready_ev = DeliveryRabbitEvent {
            event_id: "ev-1".into(),
            order_id: "ORD-500".into(),
            branch_id: "BR-1".into(),
            kind: DeliveryEventKind::OrderReady,
            locked_by_driver_id: None,
            fcm_topic: "drivers_branch_1".into(),
        };
        let ready_json = build_fcm_v1_payload(&ready_ev);
        assert_eq!(ready_json["message"]["data"]["action"], "SHOW_ORDER_CARD");
        assert!(ready_json["message"]["notification"]["title"].is_string());

        let locked_ev = DeliveryRabbitEvent {
            event_id: "ev-2".into(),
            order_id: "ORD-500".into(),
            branch_id: "BR-1".into(),
            kind: DeliveryEventKind::OrderLocked,
            locked_by_driver_id: Some("DRV-9".into()),
            fcm_topic: "drivers_branch_1".into(),
        };
        let locked_json = build_fcm_v1_payload(&locked_ev);
        assert_eq!(locked_json["message"]["data"]["action"], "HIDE_ORDER_CARD");
        assert_eq!(locked_json["message"]["data"]["locked_by_driver_id"], "DRV-9");
        assert!(locked_json["message"].get("notification").is_none());
    }

    #[tokio::test]
    async fn broadcast_stream_notifies_all_drivers_on_lock() {
        let (tx, mut driver_a) = broadcast::channel::<DeliveryRabbitEvent>(16);
        let mut driver_b = tx.subscribe();

        tx.send(DeliveryRabbitEvent {
            event_id: "ev-lock-99".into(),
            order_id: "ORD-777".into(),
            branch_id: "BR-1".into(),
            kind: DeliveryEventKind::OrderLocked,
            locked_by_driver_id: Some("DRV-1".into()),
            fcm_topic: "drivers_branch_1".into(),
        })
        .unwrap();

        let msg_a = driver_a.recv().await.unwrap();
        let msg_b = driver_b.recv().await.unwrap();
        assert_eq!(msg_a.kind, DeliveryEventKind::OrderLocked);
        assert_eq!(msg_b.order_id, "ORD-777");
    }
}
