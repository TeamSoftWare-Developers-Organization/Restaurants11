use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::{NaiveDate, TimeZone, Utc};
use resto_core::ledger::{
    audit_signing_message, compute_entry_hash, compute_merkle_root, constant_time_hex_eq,
    merkle_signing_message, verify_ed25519_raw_signature, GENESIS_PREV_HASH,
};
use resto_core::TenantId;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db;
use crate::openbao::OpenBaoClient;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// واجهة موقّع التدقيق لتسهيل استبدال OpenBao بمحاكٍ وهمي في اختبارات الوحدة.
pub trait AuditSigner: Send + Sync {
    fn sign_audit_message<'a>(&'a self, message: &'a [u8]) -> BoxFuture<'a, Result<(i32, String), String>>;
    fn fetch_audit_public_keys<'a>(&'a self) -> BoxFuture<'a, Result<BTreeMap<u64, String>, String>>;
}

pub struct OpenBaoAuditSigner {
    client: Arc<OpenBaoClient>,
}

impl OpenBaoAuditSigner {
    pub fn new(client: Arc<OpenBaoClient>) -> Self {
        Self { client }
    }
}

impl AuditSigner for OpenBaoAuditSigner {
    fn sign_audit_message<'a>(&'a self, message: &'a [u8]) -> BoxFuture<'a, Result<(i32, String), String>> {
        Box::pin(async move {
            self.client
                .sign_bytes_with_key(self.client.audit_transit_key(), message)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn fetch_audit_public_keys<'a>(&'a self) -> BoxFuture<'a, Result<BTreeMap<u64, String>, String>> {
        Box::pin(async move {
            self.client
                .fetch_public_keys_map_for(self.client.audit_transit_key())
                .await
                .map_err(|e| e.to_string())
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditChainEntry {
    pub seq_no: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub payload_sha256: String,
    pub prev_hash: String,
    pub entry_hash: String,
    pub entry_epoch_ms: i64,
    pub signing_key_version: i32,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainVerificationReport {
    pub valid: bool,
    pub checked_count: usize,
    pub broken_at_seq: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyMerkleRootRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub anchor_date: String,
    pub first_seq_no: i64,
    pub last_seq_no: i64,
    pub entry_count: i32,
    pub merkle_root: String,
    pub signing_key_version: i32,
    pub signature_b64: String,
    pub ots_status: String,
}

/// التحقق البرمجي الخالص من سلامة سلسلة سجلات التدقيق (دون فجوات seq_no، ربط prev_hash، وتوقيع متعدد الإصدارات).
pub fn verify_entries(
    tenant_id: TenantId,
    entries: &[AuditChainEntry],
    public_keys_by_version: &BTreeMap<u64, String>,
) -> ChainVerificationReport {
    if entries.is_empty() {
        return ChainVerificationReport {
            valid: true,
            checked_count: 0,
            broken_at_seq: None,
            reason: None,
        };
    }

    let tenant_str = tenant_id.to_string();
    let mut expected_prev = if entries[0].seq_no == 1 {
        GENESIS_PREV_HASH.to_string()
    } else {
        entries[0].prev_hash.trim().to_lowercase()
    };
    let mut expected_seq = entries[0].seq_no;

    for e in entries {
        if e.seq_no != expected_seq {
            return ChainVerificationReport {
                valid: false,
                checked_count: 0,
                broken_at_seq: Some(e.seq_no),
                reason: Some("seq_no gap detected".to_string()),
            };
        }
        if !constant_time_hex_eq(&e.prev_hash, &expected_prev) {
            return ChainVerificationReport {
                valid: false,
                checked_count: 0,
                broken_at_seq: Some(e.seq_no),
                reason: Some("prev_hash mismatch".to_string()),
            };
        }

        // إعادة حساب entry_hash من الأعمدة المخزّنة (type_sha + payload_sha256 + prev_hash + entry_epoch_ms)
        let type_sha = resto_core::ledger::sha256_hex(e.entity_type.trim().as_bytes());
        let canonical = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            tenant_str,
            e.seq_no,
            type_sha,
            e.entity_id.trim(),
            e.payload_sha256.trim().to_lowercase(),
            e.prev_hash.trim().to_lowercase(),
            e.entry_epoch_ms
        );
        let recomputed_entry = resto_core::ledger::sha256_hex(canonical.as_bytes());
        if !constant_time_hex_eq(&e.entry_hash, &recomputed_entry) {
            return ChainVerificationReport {
                valid: false,
                checked_count: 0,
                broken_at_seq: Some(e.seq_no),
                reason: Some("recomputed entry_hash mismatch".to_string()),
            };
        }

        let Some(pub_b64) = public_keys_by_version.get(&(e.signing_key_version as u64)) else {
            return ChainVerificationReport {
                valid: false,
                checked_count: 0,
                broken_at_seq: Some(e.seq_no),
                reason: Some("signing key version unavailable".to_string()),
            };
        };

        let msg = audit_signing_message(&tenant_str, e.seq_no, &e.entry_hash, &e.prev_hash);
        if verify_ed25519_raw_signature(msg.as_bytes(), &e.signature_b64, pub_b64).is_err() {
            return ChainVerificationReport {
                valid: false,
                checked_count: 0,
                broken_at_seq: Some(e.seq_no),
                reason: Some("invalid Ed25519 signature".to_string()),
            };
        }

        expected_prev = e.entry_hash.trim().to_lowercase();
        expected_seq += 1;
    }

    ChainVerificationReport {
        valid: true,
        checked_count: entries.len(),
        broken_at_seq: None,
        reason: None,
    }
}

#[derive(Clone)]
pub struct AuditLedgerService {
    pub pool: PgPool,
    pub signer: Arc<dyn AuditSigner>,
}

impl AuditLedgerService {
    pub fn new(pool: PgPool, signer: Arc<dyn AuditSigner>) -> Self {
        Self { pool, signer }
    }

    /// إدراج سجل تدقيق موقّع ذرياً داخل نفس معاملة المستأجر (`begin_tenant_tx`) مع مهلة قفل قصيرة.
    pub async fn append_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        tenant_id: TenantId,
        entity_type: &str,
        entity_id: Uuid,
        canonical_payload_json: &str,
        entry_epoch_ms: i64,
    ) -> Result<AuditChainEntry, String> {
        sqlx::query("SET LOCAL lock_timeout = '3s'")
            .execute(&mut **tx)
            .await
            .map_err(|_| "failed to set lock_timeout".to_string())?;

        sqlx::query(
            "INSERT INTO tenant_chain_heads (tenant_id) VALUES ($1) ON CONFLICT (tenant_id) DO NOTHING",
        )
        .bind(tenant_id.as_uuid())
        .execute(&mut **tx)
        .await
        .map_err(|_| "failed to init chain head".to_string())?;

        let head = sqlx::query(
            "SELECT last_seq_no, last_entry_hash FROM tenant_chain_heads WHERE tenant_id = $1 FOR UPDATE",
        )
        .bind(tenant_id.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(|_| "failed to lock chain head".to_string())?;

        let last_seq: i64 = head.try_get("last_seq_no").map_err(|_| "head read error".to_string())?;
        let prev_hash: String = head
            .try_get::<String, _>("last_entry_hash")
            .map_err(|_| "head read error".to_string())?
            .trim()
            .to_lowercase();

        let seq_no = last_seq + 1;
        let tenant_str = tenant_id.to_string();
        let entity_id_str = entity_id.to_string();
        let (payload_sha256, entry_hash) = compute_entry_hash(
            &tenant_str,
            seq_no,
            entity_type,
            &entity_id_str,
            canonical_payload_json,
            &prev_hash,
            entry_epoch_ms,
        );

        let sign_msg = audit_signing_message(&tenant_str, seq_no, &entry_hash, &prev_hash);
        let (signing_key_version, signature_b64) =
            self.signer.sign_audit_message(sign_msg.as_bytes()).await?;

        sqlx::query(
            "INSERT INTO audit_hash_chain \
             (tenant_id, seq_no, entity_type, entity_id, payload_sha256, prev_hash, entry_hash, entry_epoch_ms, signing_key_version, signature_b64) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(tenant_id.as_uuid())
        .bind(seq_no)
        .bind(entity_type.trim())
        .bind(entity_id)
        .bind(&payload_sha256)
        .bind(&prev_hash)
        .bind(&entry_hash)
        .bind(entry_epoch_ms)
        .bind(signing_key_version)
        .bind(&signature_b64)
        .execute(&mut **tx)
        .await
        .map_err(|_| "failed to append audit entry".to_string())?;

        sqlx::query(
            "UPDATE tenant_chain_heads SET last_seq_no = $1, last_entry_hash = $2, updated_at = NOW() \
             WHERE tenant_id = $3",
        )
        .bind(seq_no)
        .bind(&entry_hash)
        .bind(tenant_id.as_uuid())
        .execute(&mut **tx)
        .await
        .map_err(|_| "failed to update chain head".to_string())?;

        Ok(AuditChainEntry {
            seq_no,
            entity_type: entity_type.trim().to_string(),
            entity_id: entity_id_str,
            payload_sha256,
            prev_hash,
            entry_hash,
            entry_epoch_ms,
            signing_key_version,
            signature_b64,
        })
    }

    pub async fn verify_tenant_chain(
        &self,
        tenant_id: TenantId,
        from_seq: i64,
        to_seq: i64,
    ) -> Result<ChainVerificationReport, String> {
        let pub_keys = self.signer.fetch_audit_public_keys().await?;
        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| "transaction error".to_string())?;

        let rows = sqlx::query(
            "SELECT seq_no, entity_type, entity_id, payload_sha256, prev_hash, entry_hash, entry_epoch_ms, signing_key_version, signature_b64 \
             FROM audit_hash_chain WHERE tenant_id = $1 AND seq_no BETWEEN $2 AND $3 ORDER BY seq_no ASC",
        )
        .bind(tenant_id.as_uuid())
        .bind(from_seq)
        .bind(to_seq)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| "failed to read audit chain".to_string())?;
        let _ = tx.commit().await;

        let mut entries = Vec::with_capacity(rows.len());
        for r in rows {
            let eid: Uuid = r.try_get("entity_id").map_err(|_| "row error".to_string())?;
            entries.push(AuditChainEntry {
                seq_no: r.try_get("seq_no").map_err(|_| "row error".to_string())?,
                entity_type: r.try_get("entity_type").map_err(|_| "row error".to_string())?,
                entity_id: eid.to_string(),
                payload_sha256: r.try_get::<String, _>("payload_sha256").map_err(|_| "row error".to_string())?.trim().to_string(),
                prev_hash: r.try_get::<String, _>("prev_hash").map_err(|_| "row error".to_string())?.trim().to_string(),
                entry_hash: r.try_get::<String, _>("entry_hash").map_err(|_| "row error".to_string())?.trim().to_string(),
                entry_epoch_ms: r.try_get("entry_epoch_ms").map_err(|_| "row error".to_string())?,
                signing_key_version: r.try_get("signing_key_version").map_err(|_| "row error".to_string())?,
                signature_b64: r.try_get("signature_b64").map_err(|_| "row error".to_string())?,
            });
        }

        Ok(verify_entries(tenant_id, &entries, &pub_keys))
    }

    pub async fn get_daily_merkle_root(
        &self,
        tenant_id: TenantId,
        anchor_date: &str,
    ) -> Result<Option<DailyMerkleRootRecord>, String> {
        let date = NaiveDate::parse_from_str(anchor_date.trim(), "%Y-%m-%d")
            .map_err(|_| "invalid anchor_date format (YYYY-MM-DD)".to_string())?;

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| "transaction error".to_string())?;

        let row = sqlx::query(
            "SELECT id, tenant_id, anchor_date, first_seq_no, last_seq_no, entry_count, merkle_root, signing_key_version, signature_b64, ots_status \
             FROM daily_merkle_roots WHERE tenant_id = $1 AND anchor_date = $2",
        )
        .bind(tenant_id.as_uuid())
        .bind(date)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| "failed to query daily merkle root".to_string())?;
        let _ = tx.commit().await;

        let Some(r) = row else {
            return Ok(None);
        };
        Ok(Some(DailyMerkleRootRecord {
            id: r.try_get("id").map_err(|_| "row error".to_string())?,
            tenant_id: r.try_get("tenant_id").map_err(|_| "row error".to_string())?,
            anchor_date: date.format("%Y-%m-%d").to_string(),
            first_seq_no: r.try_get("first_seq_no").map_err(|_| "row error".to_string())?,
            last_seq_no: r.try_get("last_seq_no").map_err(|_| "row error".to_string())?,
            entry_count: r.try_get("entry_count").map_err(|_| "row error".to_string())?,
            merkle_root: r.try_get::<String, _>("merkle_root").map_err(|_| "row error".to_string())?.trim().to_string(),
            signing_key_version: r.try_get("signing_key_version").map_err(|_| "row error".to_string())?,
            signature_b64: r.try_get("signature_b64").map_err(|_| "row error".to_string())?,
            ots_status: r.try_get("ots_status").map_err(|_| "row error".to_string())?,
        }))
    }

    pub async fn compute_and_store_daily_merkle_root(
        &self,
        tenant_id: TenantId,
        anchor_date: &str,
    ) -> Result<DailyMerkleRootRecord, String> {
        let date = NaiveDate::parse_from_str(anchor_date.trim(), "%Y-%m-%d")
            .map_err(|_| "invalid anchor_date format (YYYY-MM-DD)".to_string())?;
        let date_str = date.format("%Y-%m-%d").to_string();

        if let Some(existing) = self.get_daily_merkle_root(tenant_id, &date_str).await? {
            if existing.ots_status == "ANCHORED" {
                return Err("daily merkle root already anchored and immutable".to_string());
            }
            return Ok(existing);
        }

        let start_ms = date
            .and_hms_opt(0, 0, 0)
            .map(|dt| Utc.from_utc_datetime(&dt).timestamp_millis())
            .ok_or_else(|| "invalid start date".to_string())?;
        let end_ms = start_ms + 86_400_000;

        let mut tx = db::begin_tenant_tx(&self.pool, tenant_id)
            .await
            .map_err(|_| "transaction error".to_string())?;

        let rows = sqlx::query(
            "SELECT seq_no, entry_hash FROM audit_hash_chain \
             WHERE tenant_id = $1 AND entry_epoch_ms >= $2 AND entry_epoch_ms < $3 ORDER BY seq_no ASC",
        )
        .bind(tenant_id.as_uuid())
        .bind(start_ms)
        .bind(end_ms)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| "failed to fetch day audit entries".to_string())?;

        if rows.is_empty() {
            return Err("no audit entries found for anchor_date".to_string());
        }

        let first_seq_no: i64 = rows[0].try_get("seq_no").map_err(|_| "row error".to_string())?;
        let last_seq_no: i64 = rows[rows.len() - 1].try_get("seq_no").map_err(|_| "row error".to_string())?;
        let mut hashes = Vec::with_capacity(rows.len());
        for r in &rows {
            hashes.push(r.try_get::<String, _>("entry_hash").map_err(|_| "row error".to_string())?.trim().to_lowercase());
        }
        let entry_count = hashes.len() as i32;
        let merkle_root = compute_merkle_root(&hashes).map_err(|_| "failed to compute merkle root".to_string())?;

        let sign_msg = merkle_signing_message(
            &tenant_id.to_string(),
            &date_str,
            first_seq_no,
            last_seq_no,
            entry_count,
            &merkle_root,
        );
        let (signing_key_version, signature_b64) = self.signer.sign_audit_message(sign_msg.as_bytes()).await?;

        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO daily_merkle_roots \
             (id, tenant_id, anchor_date, first_seq_no, last_seq_no, entry_count, merkle_root, signing_key_version, signature_b64, ots_status) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'PENDING')",
        )
        .bind(id)
        .bind(tenant_id.as_uuid())
        .bind(date)
        .bind(first_seq_no)
        .bind(last_seq_no)
        .bind(entry_count)
        .bind(&merkle_root)
        .bind(signing_key_version)
        .bind(&signature_b64)
        .execute(&mut *tx)
        .await
        .map_err(|_| "failed to insert daily merkle root".to_string())?;

        tx.commit().await.map_err(|_| "commit failed".to_string())?;

        Ok(DailyMerkleRootRecord {
            id,
            tenant_id: tenant_id.as_uuid(),
            anchor_date: date_str,
            first_seq_no,
            last_seq_no,
            entry_count,
            merkle_root,
            signing_key_version,
            signature_b64,
            ots_status: "PENDING".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
    use base64::Engine;
    use ed25519_dalek::{Signer, SigningKey};

    fn make_signed_entry(
        tid: TenantId,
        seq: i64,
        prev: &str,
        sk: &SigningKey,
        key_ver: i32,
    ) -> AuditChainEntry {
        let eid = Uuid::new_v4().to_string();
        let (p_sha, entry_hash) = compute_entry_hash(
            &tid.to_string(),
            seq,
            "OFFLINE_ORDER",
            &eid,
            r#"{"total":"50.00"}"#,
            prev,
            1735747200000 + seq,
        );
        let msg = audit_signing_message(&tid.to_string(), seq, &entry_hash, prev);
        let sig = URL_SAFE_NO_PAD.encode(sk.sign(msg.as_bytes()).to_bytes());
        AuditChainEntry {
            seq_no: seq,
            entity_type: "OFFLINE_ORDER".to_string(),
            entity_id: eid,
            payload_sha256: p_sha,
            prev_hash: prev.to_string(),
            entry_hash,
            entry_epoch_ms: 1735747200000 + seq,
            signing_key_version: key_ver,
            signature_b64: sig,
        }
    }

    #[test]
    fn verify_entries_supports_multi_key_version_and_detects_breaks() {
        let tid = TenantId::new_v4();
        let sk1 = SigningKey::from_bytes(&[1u8; 32]);
        let sk2 = SigningKey::from_bytes(&[2u8; 32]);
        let mut keys = BTreeMap::new();
        keys.insert(1u64, STANDARD.encode(sk1.verifying_key().to_bytes()));
        keys.insert(2u64, STANDARD.encode(sk2.verifying_key().to_bytes()));

        let e1 = make_signed_entry(tid, 1, GENESIS_PREV_HASH, &sk1, 1);
        let e2 = make_signed_entry(tid, 2, &e1.entry_hash, &sk2, 2);

        let ok = verify_entries(tid, &[e1.clone(), e2.clone()], &keys);
        assert!(ok.valid);
        assert_eq!(ok.checked_count, 2);

        // فجوة seq_no
        let e3_gap = make_signed_entry(tid, 4, &e2.entry_hash, &sk2, 2);
        let gap_res = verify_entries(tid, &[e1.clone(), e2.clone(), e3_gap], &keys);
        assert!(!gap_res.valid);
        assert_eq!(gap_res.broken_at_seq, Some(4));

        // prev_hash مكسور
        let mut bad_prev = e2.clone();
        bad_prev.prev_hash = GENESIS_PREV_HASH.to_string();
        assert!(!verify_entries(tid, &[e1.clone(), bad_prev], &keys).valid);

        // توقيع غير صالح
        let mut bad_sig = e2;
        bad_sig.signature_b64 = e1.signature_b64.clone();
        assert!(!verify_entries(tid, &[e1, bad_sig], &keys).valid);
    }
}
