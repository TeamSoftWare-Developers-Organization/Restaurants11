use futures_lite::StreamExt;
use hmac::{Hmac, Mac};
use lapin::{
    options::{BasicAckOptions, BasicConsumeOptions, BasicNackOptions},
    types::FieldTable,
    Connection, ConnectionProperties,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::time::Duration;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Deserialize, Serialize)]
pub struct WebhookEvent {
    pub event_id: String,
    pub event_type: String,
    pub target_url: String,
    pub payload: serde_json::Value,
}

/// توقيع حمولة الـ Webhook عبر HMAC-SHA256 بصيغة sha256=<hex>
pub fn sign_payload(secret: &[u8], body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC key length is always valid");
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

/// التحقق الثابت زمنياً من التوقيع
pub fn verify_signature(secret: &[u8], body: &[u8], header_sig: &str) -> bool {
    let Some(hex_sig) = header_sig.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(sig_bytes) = hex::decode(hex_sig) else {
        return false;
    };
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC key length is always valid");
    mac.update(body);
    mac.verify_slice(&sig_bytes).is_ok()
}

/// التحقق من عدم تكرار معالجة نفس الحدث (Idempotency) عبر Redis SET NX EX
async fn claim_idempotency(
    redis_conn: &mut redis::aio::MultiplexedConnection,
    event_id: &str,
) -> Result<bool, redis::RedisError> {
    let key = format!("webhook:idemp:{event_id}");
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let amqp_url = std::env::var("RABBITMQ_URL")
        .unwrap_or_else(|_| "amqp://127.0.0.1:5672/%2frestoerp".to_string());
    let redis_url =
        std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379/".to_string());
    let webhook_secret =
        std::env::var("WEBHOOK_HMAC_SECRET").expect("WEBHOOK_HMAC_SECRET must be set");

    let conn = Connection::connect(&amqp_url, ConnectionProperties::default()).await?;
    let channel = conn.create_channel().await?;
    let mut consumer = channel
        .basic_consume(
            "q.order.webhook.dispatch",
            "webhook-dispatcher-worker",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;

    let redis_client = redis::Client::open(redis_url)?;
    let mut redis_conn = redis_client.get_multiplexed_async_connection().await?;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    tracing::info!("Webhook Dispatcher listening on q.order.webhook.dispatch");

    while let Some(delivery_res) = consumer.next().await {
        let delivery = match delivery_res {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("AMQP delivery error: {e}");
                continue;
            }
        };

        let event: WebhookEvent = match serde_json::from_slice(&delivery.data) {
            Ok(ev) => ev,
            Err(e) => {
                tracing::warn!("Invalid JSON payload -> routing to DLQ: {e}");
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
            tracing::info!("Duplicate webhook event_id={}, acking", event.event_id);
            let _ = delivery.ack(BasicAckOptions::default()).await;
            continue;
        }

        let body_bytes = serde_json::to_vec(&event.payload)?;
        let signature = sign_payload(webhook_secret.as_bytes(), &body_bytes);

        let mut delivered = false;
        for attempt in 0..3 {
            let res = http
                .post(&event.target_url)
                .header("Content-Type", "application/json")
                .header("X-RestoERP-Event", &event.event_type)
                .header("X-RestoERP-Delivery", &event.event_id)
                .header("X-RestoERP-Signature-256", &signature)
                .body(body_bytes.clone())
                .send()
                .await;

            if matches!(res, Ok(ref r) if r.status().is_success()) {
                delivered = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(500 * (1 << attempt))).await;
        }

        if delivered {
            let _ = delivery.ack(BasicAckOptions::default()).await;
        } else {
            tracing::error!("Webhook delivery failed after retries -> routing to DLQ");
            let _ = delivery
                .nack(BasicNackOptions {
                    requeue: false,
                    ..Default::default()
                })
                .await;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_signature_roundtrip() {
        let secret = b"test-signing-key";
        let payload = br#"{"order_id":42,"total":95.5}"#;
        let sig = sign_payload(secret, payload);
        assert!(sig.starts_with("sha256="));
        assert!(verify_signature(secret, payload, &sig));
        assert!(!verify_signature(b"wrong-key", payload, &sig));
    }
}
