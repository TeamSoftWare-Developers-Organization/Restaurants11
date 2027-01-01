use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::CoreError;

/// بصمة البداية لسلسلة التدقيق (64 صفراً).
pub const GENESIS_PREV_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256_bytes(data))
}

pub fn constant_time_hex_eq(a: &str, b: &str) -> bool {
    let na = a.trim().to_lowercase();
    let nb = b.trim().to_lowercase();
    if na.len() != 64 || nb.len() != 64 {
        return false;
    }
    na.as_bytes().ct_eq(nb.as_bytes()).into()
}

/// حساب `(payload_sha256_hex, entry_hash_hex)` بنفس المعادلة المتوافقة مع Scala 3 في المهمة #17:
/// `type_sha = sha256_hex(entity_type)`
/// `payload_sha = sha256_hex(payload_canonical_json)`
/// `canonical = "{tenant_id}|{seq_no}|{type_sha}|{entity_id}|{payload_sha}|{prev_hash_hex}|{entry_epoch_ms}"`
/// `entry_hash = sha256_hex(canonical)`
pub fn compute_entry_hash(
    tenant_id: &str,
    seq_no: i64,
    entity_type: &str,
    entity_id: &str,
    payload_canonical_json: &str,
    prev_hash_hex: &str,
    entry_epoch_ms: i64,
) -> (String, String) {
    let type_sha = sha256_hex(entity_type.trim().as_bytes());
    let payload_sha = sha256_hex(payload_canonical_json.as_bytes());
    let canonical = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        tenant_id.trim(),
        seq_no,
        type_sha,
        entity_id.trim(),
        payload_sha,
        prev_hash_hex.trim().to_lowercase(),
        entry_epoch_ms
    );
    let entry_hash = sha256_hex(canonical.as_bytes());
    (payload_sha, entry_hash)
}

/// رسالة توقيع سجل التدقيق بفصل نطاق صريح (`RESTOERP_AUDIT_V1:`).
pub fn audit_signing_message(
    tenant_id: &str,
    seq_no: i64,
    entry_hash_hex: &str,
    prev_hash_hex: &str,
) -> String {
    format!(
        "RESTOERP_AUDIT_V1:{}:{}:{}:{}",
        tenant_id.trim(),
        seq_no,
        entry_hash_hex.trim().to_lowercase(),
        prev_hash_hex.trim().to_lowercase()
    )
}

/// رسالة توقيع جذر Merkle اليومي بفصل نطاق صريح (`RESTOERP_MERKLE_V1:`).
pub fn merkle_signing_message(
    tenant_id: &str,
    anchor_date: &str,
    first_seq: i64,
    last_seq: i64,
    entry_count: i32,
    merkle_root_hex: &str,
) -> String {
    format!(
        "RESTOERP_MERKLE_V1:{}:{}:{}:{}:{}:{}",
        tenant_id.trim(),
        anchor_date.trim(),
        first_seq,
        last_seq,
        entry_count,
        merkle_root_hex.trim().to_lowercase()
    )
}

fn decode_hex_32(hex_str: &str) -> Result<[u8; 32], CoreError> {
    let bytes = hex::decode(hex_str.trim().to_lowercase()).map_err(|_| CoreError::InvalidLicenseToken)?;
    bytes.try_into().map_err(|_| CoreError::InvalidLicenseToken)
}

fn hash_merkle_leaf(raw_32: &[u8; 32]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update([0x00u8]);
    hasher.update(raw_32);
    hasher.finalize().into()
}

fn hash_merkle_node(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update([0x01u8]);
    hasher.update(left);
    hasher.update(right);
    hasher.finalize().into()
}

/// حساب جذر Merkle مع فصل نطاق الأوراق (`0x00`) والعقد الداخلية (`0x01`).
/// عند العدد الفردي تُكرّر العقدة الأخيرة. المصفوفة الفارغة ترجع `sha256_hex(b"")`.
pub fn compute_merkle_root(entry_hashes_hex: &[String]) -> Result<String, CoreError> {
    if entry_hashes_hex.is_empty() {
        return Ok(sha256_hex(b""));
    }

    let mut level: Vec<[u8; 32]> = Vec::with_capacity(entry_hashes_hex.len());
    for h in entry_hashes_hex {
        level.push(hash_merkle_leaf(&decode_hex_32(h)?));
    }

    while level.len() > 1 {
        let mut next_level = Vec::with_capacity((level.len() + 1) / 2);
        let mut idx = 0;
        while idx < level.len() {
            let left = level[idx];
            let right = if idx + 1 < level.len() {
                level[idx + 1]
            } else {
                left
            };
            next_level.push(hash_merkle_node(&left, &right));
            idx += 2;
        }
        level = next_level;
    }

    Ok(hex::encode(level[0]))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerkleProofStep {
    pub sibling_hex: String,
    pub is_left: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerkleProof {
    pub steps: Vec<MerkleProofStep>,
}

pub fn build_merkle_proof(entry_hashes_hex: &[String], target_index: usize) -> Result<MerkleProof, CoreError> {
    if entry_hashes_hex.is_empty() || target_index >= entry_hashes_hex.len() {
        return Err(CoreError::NotFound);
    }

    let mut level: Vec<[u8; 32]> = Vec::with_capacity(entry_hashes_hex.len());
    for h in entry_hashes_hex {
        level.push(hash_merkle_leaf(&decode_hex_32(h)?));
    }

    let mut idx = target_index;
    let mut steps = Vec::new();
    while level.len() > 1 {
        let (sibling, is_left) = if idx % 2 == 0 {
            let right = if idx + 1 < level.len() {
                level[idx + 1]
            } else {
                level[idx]
            };
            (right, false)
        } else {
            (level[idx - 1], true)
        };
        steps.push(MerkleProofStep {
            sibling_hex: hex::encode(sibling),
            is_left,
        });

        let mut next_level = Vec::with_capacity((level.len() + 1) / 2);
        let mut i = 0;
        while i < level.len() {
            let left = level[i];
            let right = if i + 1 < level.len() { level[i + 1] } else { left };
            next_level.push(hash_merkle_node(&left, &right));
            i += 2;
        }
        level = next_level;
        idx /= 2;
    }

    Ok(MerkleProof { steps })
}

pub fn verify_merkle_proof(
    entry_hash_hex: &str,
    proof: &MerkleProof,
    expected_root_hex: &str,
) -> Result<bool, CoreError> {
    let mut current = hash_merkle_leaf(&decode_hex_32(entry_hash_hex)?);
    for step in &proof.steps {
        let sibling = decode_hex_32(&step.sibling_hex)?;
        current = if step.is_left {
            hash_merkle_node(&sibling, &current)
        } else {
            hash_merkle_node(&current, &sibling)
        };
    }
    Ok(constant_time_hex_eq(&hex::encode(current), expected_root_hex))
}

/// التحقق من توقيع OpenBao Transit Ed25519 خام (`sig_b64url_nopad` على `message_bytes` مباشرةً).
pub fn verify_ed25519_raw_signature(
    message_bytes: &[u8],
    sig_b64url_nopad: &str,
    public_key_b64: &str,
) -> Result<(), CoreError> {
    let pub_bytes = STANDARD
        .decode(public_key_b64.trim())
        .map_err(|_| CoreError::InvalidPublicKey)?;
    let pub_array: [u8; 32] = pub_bytes
        .try_into()
        .map_err(|_| CoreError::InvalidPublicKey)?;
    let verifying_key =
        VerifyingKey::from_bytes(&pub_array).map_err(|_| CoreError::InvalidPublicKey)?;

    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64url_nopad.trim())
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| CoreError::InvalidLicenseToken)?;
    let signature = Signature::from_bytes(&sig_array);

    verifying_key
        .verify(message_bytes, &signature)
        .map_err(|_| CoreError::InvalidLicenseToken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn compute_entry_hash_deterministic_vector() {
        let (p_sha, entry) = compute_entry_hash(
            "550e8400-e29b-41d4-a716-446655440000",
            1,
            "OFFLINE_ORDER",
            "11111111-1111-1111-1111-111111111111",
            r#"{"total":"12.50"}"#,
            GENESIS_PREV_HASH,
            1735747200000,
        );
        assert_eq!(p_sha.len(), 64);
        assert_eq!(entry.len(), 64);
        assert_eq!(
            p_sha,
            sha256_hex(br#"{"total":"12.50"}"#)
        );
        let expected_canonical = format!(
            "550e8400-e29b-41d4-a716-446655440000|1|{}|11111111-1111-1111-1111-111111111111|{}|{}|1735747200000",
            sha256_hex(b"OFFLINE_ORDER"),
            p_sha,
            GENESIS_PREV_HASH
        );
        assert_eq!(entry, sha256_hex(expected_canonical.as_bytes()));
    }

    #[test]
    fn merkle_root_and_proofs_for_0_1_2_3_4_leaves() {
        assert_eq!(compute_merkle_root(&[]).unwrap(), sha256_hex(b""));

        for n in 1..=4usize {
            let leaves: Vec<String> = (0..n)
                .map(|i| sha256_hex(format!("leaf-{i}").as_bytes()))
                .collect();
            let root = compute_merkle_root(&leaves).unwrap();
            assert_eq!(root.len(), 64);

            for idx in 0..n {
                let proof = build_merkle_proof(&leaves, idx).unwrap();
                assert!(verify_merkle_proof(&leaves[idx], &proof, &root).unwrap());
                // ورقة معدّلة تفشل
                let bad_leaf = sha256_hex(b"tampered");
                assert!(!verify_merkle_proof(&bad_leaf, &proof, &root).unwrap());
            }

            // شقيق معدّل يفشل عندما توجد خطوات
            if n >= 2 {
                let mut bad_proof = build_merkle_proof(&leaves, 0).unwrap();
                bad_proof.steps[0].sibling_hex = sha256_hex(b"evil-sibling");
                assert!(!verify_merkle_proof(&leaves[0], &bad_proof, &root).unwrap());
            }
        }
    }

    #[test]
    fn domain_separated_signatures_reject_cross_domain_and_tamper() {
        let sk = SigningKey::from_bytes(&[33u8; 32]);
        let pub_b64 = STANDARD.encode(sk.verifying_key().to_bytes());
        let h = sha256_hex(b"entry-1");

        let audit_msg = audit_signing_message("t1", 1, &h, GENESIS_PREV_HASH);
        let merkle_msg = merkle_signing_message("t1", "2027-01-01", 1, 1, 1, &h);
        let sig_b64url = URL_SAFE_NO_PAD.encode(sk.sign(audit_msg.as_bytes()).to_bytes());

        assert!(verify_ed25519_raw_signature(audit_msg.as_bytes(), &sig_b64url, &pub_b64).is_ok());
        assert!(verify_ed25519_raw_signature(merkle_msg.as_bytes(), &sig_b64url, &pub_b64).is_err());

        let tampered_audit = audit_signing_message("t1", 2, &h, GENESIS_PREV_HASH);
        assert!(verify_ed25519_raw_signature(tampered_audit.as_bytes(), &sig_b64url, &pub_b64).is_err());
    }
}
