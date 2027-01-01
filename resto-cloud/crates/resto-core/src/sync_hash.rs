use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// بصمة البداية لسلسلة التجزئة (Genesis Hash) عند `local_seq = 1`.
pub const GENESIS_HASH_HEX: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// حساب بصمة SHA-256 (أحرف صغيرة hex) لمحتوى الحمولة القياسية.
pub fn compute_payload_sha256(payload_json: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(payload_json.as_bytes());
    hex::encode(hasher.finalize())
}

/// حساب بصمة سجل الـ Outbox المترابط بالسجل السابق:
/// `SHA256(tenant_id | local_seq | idempotency_key | payload_sha256 | prev_hash_hex)`
/// تُعاد استخدام هذه الدالة في المهمة #14 ولاحقاً داخل عميل Tauri v2 (#24).
pub fn compute_outbox_hash(
    tenant_id: &str,
    local_seq: i64,
    idempotency_key: &str,
    payload_json: &str,
    prev_hash_hex: &str,
) -> String {
    let payload_sha256 = compute_payload_sha256(payload_json);
    let mut hasher = Sha256::new();
    hasher.update(tenant_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(local_seq.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(idempotency_key.trim().to_lowercase().as_bytes());
    hasher.update(b"|");
    hasher.update(payload_sha256.as_bytes());
    hasher.update(b"|");
    hasher.update(prev_hash_hex.trim().to_lowercase().as_bytes());
    hex::encode(hasher.finalize())
}

/// مقارنة ثابتة زمنياً لبصمات SHA-256 بصيغة hex.
pub fn constant_time_hex_eq(a: &str, b: &str) -> bool {
    let norm_a = a.trim().to_lowercase();
    let norm_b = b.trim().to_lowercase();
    if norm_a.len() != 64 || norm_b.len() != 64 {
        return false;
    }
    norm_a.as_bytes().ct_eq(norm_b.as_bytes()).into()
}

/// التحقق الكامل من سلامة حلقة واحدة ضمن سلسلة الـ Outbox.
pub fn verify_outbox_chain_item(
    tenant_id: &str,
    local_seq: i64,
    idempotency_key: &str,
    payload_json: &str,
    claimed_payload_sha256: &str,
    claimed_prev_hash: &str,
    claimed_entry_hash: &str,
    expected_prev_hash: &str,
) -> bool {
    if !constant_time_hex_eq(claimed_prev_hash, expected_prev_hash) {
        return false;
    }
    let actual_payload_sha = compute_payload_sha256(payload_json);
    if !constant_time_hex_eq(claimed_payload_sha256, &actual_payload_sha) {
        return false;
    }
    let actual_entry = compute_outbox_hash(
        tenant_id,
        local_seq,
        idempotency_key,
        payload_json,
        expected_prev_hash,
    );
    constant_time_hex_eq(claimed_entry_hash, &actual_entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_chain_passes_and_tampering_fails() {
        let tid = "550e8400-e29b-41d4-a716-446655440000";
        let idem1 = "11111111-1111-1111-1111-111111111111";
        let p1 = r#"{"invoice":"INV-1","total":"25.50"}"#;
        let sha1 = compute_payload_sha256(p1);
        let h1 = compute_outbox_hash(tid, 1, idem1, p1, GENESIS_HASH_HEX);

        assert!(verify_outbox_chain_item(
            tid,
            1,
            idem1,
            p1,
            &sha1,
            GENESIS_HASH_HEX,
            &h1,
            GENESIS_HASH_HEX
        ));

        // تعديل الحمولة
        let tampered_p = r#"{"invoice":"INV-1","total":"0.01"}"#;
        assert!(!verify_outbox_chain_item(
            tid,
            1,
            idem1,
            tampered_p,
            &sha1,
            GENESIS_HASH_HEX,
            &h1,
            GENESIS_HASH_HEX
        ));

        // prev_hash خاطئ
        let idem2 = "22222222-2222-2222-2222-222222222222";
        let p2 = r#"{"invoice":"INV-2","total":"10.00"}"#;
        let sha2 = compute_payload_sha256(p2);
        let h2 = compute_outbox_hash(tid, 2, idem2, p2, &h1);
        assert!(verify_outbox_chain_item(tid, 2, idem2, p2, &sha2, &h1, &h2, &h1));
        assert!(!verify_outbox_chain_item(
            tid,
            2,
            idem2,
            p2,
            &sha2,
            GENESIS_HASH_HEX,
            &h2,
            &h1
        ));
    }
}
