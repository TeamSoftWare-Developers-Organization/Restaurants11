use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// السماح بهامش 60 ثانية لتزامن NTP قبل اعتبار الوقت متلاعباً به
const CLOCK_SKEW_GRACE_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LicensePayload {
    pub license_id: String,
    pub tenant_id: String,
    pub hwid_sha256: String,
    pub issued_at_utc: i64,
    pub expires_at_utc: i64,
    pub edition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedLicenseEnvelope {
    pub payload_json: String,
    pub signature_hex: String,
    pub payload_sha256_hex: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum LicenseStatus {
    Valid(LicensePayload),
    InvalidSignature,
    IntegrityMismatch,
    HardwareMismatch,
    ClockRollbackDetected,
    Expired,
}

pub fn current_utc_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(target_arch = "x86_64")]
fn read_cpuid_signature() -> String {
    let leaf1 = std::arch::x86_64::__cpuid(1);
    format!("{:08x}-{:08x}", leaf1.eax, leaf1.edx)
}

#[cfg(not(target_arch = "x86_64"))]
fn read_cpuid_signature() -> String {
    "non-x86_64".to_string()
}

#[cfg(windows)]
fn read_machine_guid() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey("SOFTWARE\\Microsoft\\Cryptography")
        .and_then(|key| key.get_value::<String, _>("MachineGuid"))
        .unwrap_or_else(|_| "unknown-machine-guid".to_string())
}

#[cfg(not(windows))]
fn read_machine_guid() -> String {
    std::fs::read_to_string("/etc/machine-id")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown-machine-id".to_string())
}

#[cfg(windows)]
fn read_system_disk_serial() -> String {
    use windows::core::w;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;

    let mut serial: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            w!("C:\\"),
            None,
            Some(&mut serial),
            None,
            None,
            None,
        )
    };
    if ok.is_ok() {
        format!("{:08X}", serial)
    } else {
        "00000000".to_string()
    }
}

#[cfg(not(windows))]
fn read_system_disk_serial() -> String {
    "posix-disk".to_string()
}

/// توليد بصمة العتاد الحتمية (MachineGuid + CPUID + Disk Serial) عبر SHA-256
pub fn compute_hardware_fingerprint() -> String {
    let raw = format!(
        "guid={}|cpu={}|disk={}",
        read_machine_guid(),
        read_cpuid_signature(),
        read_system_disk_serial()
    );
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

/// التحقق الكامل من الترخيص: سلامة SHA-256 + توقيع Ed25519 + تطابق العتاد + منع إرجاع الساعة
pub fn verify_license(
    envelope: &SignedLicenseEnvelope,
    openbao_pubkey_hex: &str,
    expected_hwid: &str,
    last_seen_utc: &mut i64,
    now_utc: i64,
) -> LicenseStatus {
    // 1. فحص التلاعب بالساعة (إرجاع وقت النظام)
    if now_utc + CLOCK_SKEW_GRACE_SECS < *last_seen_utc {
        return LicenseStatus::ClockRollbackDetected;
    }

    // 2. فحص سلامة البيانات عبر SHA-256
    let computed_hash = hex::encode(Sha256::digest(envelope.payload_json.as_bytes()));
    if computed_hash != envelope.payload_sha256_hex {
        return LicenseStatus::IntegrityMismatch;
    }

    // 3. التحقق التشفيري عبر Ed25519 باستخدام المفتاح العام القادم من OpenBao فقط
    let Ok(pk_bytes) = hex::decode(openbao_pubkey_hex) else {
        return LicenseStatus::InvalidSignature;
    };
    let Ok(pk_array): Result<[u8; 32], _> = pk_bytes.try_into() else {
        return LicenseStatus::InvalidSignature;
    };
    let Ok(verifying_key) = VerifyingKey::from_bytes(&pk_array) else {
        return LicenseStatus::InvalidSignature;
    };
    let Ok(sig_bytes) = hex::decode(&envelope.signature_hex) else {
        return LicenseStatus::InvalidSignature;
    };
    let Ok(sig_array): Result<[u8; 64], _> = sig_bytes.try_into() else {
        return LicenseStatus::InvalidSignature;
    };
    let signature = Signature::from_bytes(&sig_array);

    if verifying_key
        .verify(envelope.payload_json.as_bytes(), &signature)
        .is_err()
    {
        return LicenseStatus::InvalidSignature;
    }

    let Ok(payload) = serde_json::from_str::<LicensePayload>(&envelope.payload_json) else {
        return LicenseStatus::IntegrityMismatch;
    };

    // 4. فحص ربط العتاد
    if payload.hwid_sha256 != expected_hwid {
        return LicenseStatus::HardwareMismatch;
    }

    // 5. فحص انتهاء الصلاحية وتحديث last_seen_utc للأمام فقط
    if now_utc > payload.expires_at_utc {
        return LicenseStatus::Expired;
    }
    if now_utc > *last_seen_utc {
        *last_seen_utc = now_utc;
    }

    LicenseStatus::Valid(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use rand_core::OsRng;

    fn make_signed_envelope(
        signing_key: &SigningKey,
        hwid: &str,
        expires_at_utc: i64,
    ) -> SignedLicenseEnvelope {
        let payload = LicensePayload {
            license_id: "LIC-2027-001".into(),
            tenant_id: "TENANT-RESTO-1".into(),
            hwid_sha256: hwid.into(),
            issued_at_utc: 1_798_761_600,
            expires_at_utc,
            edition: "PRO".into(),
        };
        let payload_json = serde_json::to_string(&payload).unwrap();
        let sig = signing_key.sign(payload_json.as_bytes());
        let hash = hex::encode(Sha256::digest(payload_json.as_bytes()));
        SignedLicenseEnvelope {
            payload_json,
            signature_hex: hex::encode(sig.to_bytes()),
            payload_sha256_hex: hash,
        }
    }

    #[test]
    fn hwid_fingerprint_is_deterministic_and_sha256() {
        let h1 = compute_hardware_fingerprint();
        let h2 = compute_hardware_fingerprint();
        assert_eq!(h1.len(), 64);
        assert_eq!(h1, h2);
    }

    #[test]
    fn ed25519_license_accepts_valid_and_rejects_forged() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_bytes());
        let hwid = compute_hardware_fingerprint();
        let mut env = make_signed_envelope(&signing_key, &hwid, 1_900_000_000);
        let mut last_seen = 1_800_000_000;

        assert!(matches!(
            verify_license(&env, &pubkey_hex, &hwid, &mut last_seen, 1_800_000_100),
            LicenseStatus::Valid(_)
        ));
        assert_eq!(last_seen, 1_800_000_100);

        // تزوير التوقيع
        env.signature_hex = "00".repeat(64);
        assert_eq!(
            verify_license(&env, &pubkey_hex, &hwid, &mut last_seen, 1_800_000_200),
            LicenseStatus::InvalidSignature
        );
    }

    #[test]
    fn clock_rollback_and_hardware_mismatch_are_rejected() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_bytes());
        let hwid = compute_hardware_fingerprint();
        let env = make_signed_envelope(&signing_key, &hwid, 1_900_000_000);
        let mut last_seen = 1_800_010_000;

        // محاولة إرجاع ساعة النظام للخلف بـ 10 دقائق
        assert_eq!(
            verify_license(&env, &pubkey_hex, &hwid, &mut last_seen, 1_800_009_400),
            LicenseStatus::ClockRollbackDetected
        );

        // محاولة تشغيل الترخيص على عتاد مختلف
        assert_eq!(
            verify_license(&env, &pubkey_hex, "different-hwid", &mut last_seen, 1_800_010_100),
            LicenseStatus::HardwareMismatch
        );
    }
}
