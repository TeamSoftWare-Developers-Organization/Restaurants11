use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutboxEntry {
    pub id: String,
    pub event_type: String,
    pub payload_json: String,
    pub prev_hash: String,
    pub entry_hash: String,
    pub synced: bool,
}

/// حماية مفتاح قاعدة البيانات عبر Windows DPAPI (CryptProtectData)
#[cfg(windows)]
pub fn dpapi_protect(plain_key: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_LOCAL_MACHINE, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain_key.len() as u32,
        pbData: plain_key.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_LOCAL_MACHINE,
            &mut output,
        )
    };
    if ok.is_err() {
        return Err("DPAPI CryptProtectData failed".into());
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let protected = slice.to_vec();
    unsafe {
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(output.pbData as *mut _));
    }
    Ok(protected)
}

#[cfg(windows)]
pub fn dpapi_unprotect(protected_blob: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let input = CRYPT_INTEGER_BLOB {
        cbData: protected_blob.len() as u32,
        pbData: protected_blob.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe { CryptUnprotectData(&input, None, None, None, None, 0, &mut output) };
    if ok.is_err() {
        return Err("DPAPI CryptUnprotectData failed".into());
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let plain = slice.to_vec();
    unsafe {
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(output.pbData as *mut _));
    }
    Ok(plain)
}

#[cfg(not(windows))]
pub fn dpapi_protect(plain_key: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plain_key.to_vec())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(protected_blob: &[u8]) -> Result<Vec<u8>, String> {
    Ok(protected_blob.to_vec())
}

/// حساب التجزئة التراكمية لسلسلة Outbox لمنع تعديل أو حذف الفواتير قبل المزامنة
pub fn compute_outbox_hash(id: &str, event_type: &str, payload_json: &str, prev_hash: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(id.as_bytes());
    hasher.update(b"|");
    hasher.update(event_type.as_bytes());
    hasher.update(b"|");
    hasher.update(payload_json.as_bytes());
    hasher.update(b"|");
    hasher.update(prev_hash.as_bytes());
    hex::encode(hasher.finalize())
}

/// فتح قاعدة البيانات المحلية وتطبيق إعدادات SQLCipher AES-256 وإنشاء جدول Outbox
pub fn open_encrypted_outbox_db(db_path: &str, hex_aes256_key: &str) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    // تطبيق مفتاح SQLCipher AES-256 (يُفعّل تلقائياً عند الربط مع محرك SQLCipher)
    let pragma_key = format!("PRAGMA key = \"x'{}'\";", hex_aes256_key);
    let _ = conn.execute_batch(&pragma_key);
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         CREATE TABLE IF NOT EXISTS local_outbox (
             seq INTEGER PRIMARY KEY AUTOINCREMENT,
             id TEXT NOT NULL UNIQUE,
             event_type TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             prev_hash TEXT NOT NULL,
             entry_hash TEXT NOT NULL,
             synced INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

pub fn append_outbox_event(
    conn: &Connection,
    event_type: &str,
    payload_json: &str,
) -> Result<OutboxEntry, String> {
    let prev_hash: String = conn
        .query_row(
            "SELECT entry_hash FROM local_outbox ORDER BY seq DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "GENESIS_0000000000000000".to_string());

    let id = Uuid::new_v4().to_string();
    let entry_hash = compute_outbox_hash(&id, event_type, payload_json, &prev_hash);

    conn.execute(
        "INSERT INTO local_outbox (id, event_type, payload_json, prev_hash, entry_hash, synced)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![id, event_type, payload_json, prev_hash, entry_hash],
    )
    .map_err(|e| e.to_string())?;

    Ok(OutboxEntry {
        id,
        event_type: event_type.to_string(),
        payload_json: payload_json.to_string(),
        prev_hash,
        entry_hash,
        synced: false,
    })
}

/// التحقق من سلامة سلسلة التجزئة بالكامل واكتشاف أي تعديل أو حذف
pub fn verify_outbox_chain(conn: &Connection) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("SELECT id, event_type, payload_json, prev_hash, entry_hash FROM local_outbox ORDER BY seq ASC")
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut expected_prev = "GENESIS_0000000000000000".to_string();
    for row in rows {
        let (id, event_type, payload_json, prev_hash, entry_hash) = row.map_err(|e| e.to_string())?;
        if prev_hash != expected_prev {
            return Ok(false);
        }
        let recomputed = compute_outbox_hash(&id, &event_type, &payload_json, &prev_hash);
        if recomputed != entry_hash {
            return Ok(false);
        }
        expected_prev = entry_hash;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_protects_and_restores_aes256_key() {
        let aes256_key = b"0123456789abcdef0123456789abcdef";
        let protected = dpapi_protect(aes256_key).unwrap();
        assert_ne!(protected.as_slice(), aes256_key);
        let restored = dpapi_unprotect(&protected).unwrap();
        assert_eq!(restored.as_slice(), aes256_key);
    }

    #[test]
    fn outbox_hash_chain_detects_tampering() {
        let conn = open_encrypted_outbox_db(":memory:", &"aa".repeat(32)).unwrap();
        append_outbox_event(&conn, "order.created", r#"{"id":1,"total":45.0}"#).unwrap();
        append_outbox_event(&conn, "order.paid", r#"{"id":1,"paid":45.0}"#).unwrap();
        assert!(verify_outbox_chain(&conn).unwrap());

        // محاولة التلاعب بقيمة الفاتورة في قاعدة البيانات
        conn.execute(
            "UPDATE local_outbox SET payload_json = '{\"id\":1,\"total\":1.0}' WHERE seq = 1",
            [],
        )
        .unwrap();
        assert!(!verify_outbox_chain(&conn).unwrap());
    }
}
