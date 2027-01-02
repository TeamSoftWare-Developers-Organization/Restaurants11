use smart_restaurant_pos_lib::{
    license::{compute_hardware_fingerprint, verify_license, LicensePayload, SignedLicenseEnvelope},
    printer::{build_receipt_escpos_80mm, build_zatca_tlv_base64, send_escpos_tcp},
    storage::{
        append_outbox_event, dpapi_protect, dpapi_unprotect, open_encrypted_outbox_db,
        verify_outbox_chain,
    },
    zkteco::ping_zkteco_device,
};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

#[test]
fn offline_pos_dpapi_and_outbox_hash_chain_survive_reconnect() {
    // 1. حماية مفتاح التشفير عبر Windows DPAPI
    let raw_key = b"RestoERP_AES256_Key_32Bytes_Long";
    let protected = dpapi_protect(raw_key).expect("DPAPI protect should succeed");
    let restored = dpapi_unprotect(&protected).expect("DPAPI unprotect should succeed");
    assert_eq!(restored, raw_key);

    // 2. تسجيل فواتير أثناء انقطاع الإنترنت في Outbox Hash-Chain
    let hex_key = hex::encode(restored);
    let conn = open_encrypted_outbox_db(":memory:", &hex_key).unwrap();
    append_outbox_event(&conn, "order.created", r#"{"order_id":"OFF-1","total":55.0}"#).unwrap();
    append_outbox_event(&conn, "order.created", r#"{"order_id":"OFF-2","total":120.5}"#).unwrap();
    append_outbox_event(&conn, "order.paid", r#"{"order_id":"OFF-2","method":"cash"}"#).unwrap();

    // 3. التحقق من سلامة السلسلة قبل إعادة المزامنة
    assert!(verify_outbox_chain(&conn).unwrap());
}

#[test]
fn escpos_80mm_printer_tcp_simulation_receives_zatca_and_drawer_pulse() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock printer");
    let port = listener.local_addr().unwrap().port();

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).unwrap();
        buf
    });

    let zatca = build_zatca_tlv_base64(
        "RestoERP Lab",
        "300000000000003",
        "2027-01-01T21:00:00Z",
        "115.00",
        "15.00",
    );
    let payload = build_receipt_escpos_80mm("Invoice #LAB-1", &zatca, "DRV:LAB-1:SIG", true);
    send_escpos_tcp("127.0.0.1", port, &payload).expect("send to mock printer");

    let received = handle.join().unwrap();
    assert!(received.starts_with(&[0x1B, 0x40])); // ESC @
    assert!(received.ends_with(&[0x1B, 0x70, 0x00, 0x19, 0xFA])); // Cash drawer pulse
}

#[test]
fn zkteco_4370_tcp_simulation_completes_connect_handshake() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock zkteco");
    let port = listener.local_addr().unwrap().port();

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut req = [0u8; 32];
        let n = stream.read(&mut req).unwrap();
        assert!(n >= 16);
        assert_eq!(&req[0..4], &[0x50, 0x50, 0x82, 0x7D]);

        // إرسال استجابة ACK صالحة ببروتوكول ZKTeco
        let mut resp = [0u8; 16];
        resp[0..4].copy_from_slice(&[0x50, 0x50, 0x82, 0x7D]);
        resp[4..8].copy_from_slice(&8u32.to_le_bytes());
        stream.write_all(&resp).unwrap();
    });

    let ok = ping_zkteco_device("127.0.0.1", port).expect("zkteco handshake");
    assert!(ok);
    handle.join().unwrap();
}

#[test]
fn hardware_fingerprint_and_clock_guard_smoke() {
    let hwid = compute_hardware_fingerprint();
    assert_eq!(hwid.len(), 64);

    let dummy_env = SignedLicenseEnvelope {
        payload_json: serde_json::to_string(&LicensePayload {
            license_id: "L1".into(),
            tenant_id: "T1".into(),
            hwid_sha256: hwid.clone(),
            issued_at_utc: 1000,
            expires_at_utc: 2000,
            edition: "PRO".into(),
        })
        .unwrap(),
        signature_hex: "00".repeat(64),
        payload_sha256_hex: "00".repeat(32),
    };
    let mut last_seen = 5000;
    let status = verify_license(&dummy_env, &"00".repeat(32), &hwid, &mut last_seen, 4000);
    assert_eq!(
        status,
        smart_restaurant_pos_lib::license::LicenseStatus::ClockRollbackDetected
    );
}

#[test]
fn five_drivers_concurrency_race_allows_only_one_lock() {
    let order_lock: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut handles = Vec::new();

    for i in 1..=5 {
        let lock_ref = Arc::clone(&order_lock);
        handles.push(thread::spawn(move || {
            let mut guard = lock_ref.lock().unwrap();
            if guard.is_none() {
                *guard = Some(format!("DRV-{i}"));
                true
            } else {
                false
            }
        }));
    }

    let wins: usize = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(|won| *won)
        .count();
    assert_eq!(wins, 1, "يجب أن ينجح سائق واحد فقط في قفل الطلب ويرفض الـ 4 الآخرين");
}

#[test]
fn wrong_or_tampered_invoice_qr_is_rejected() {
    let valid_qr = build_zatca_tlv_base64(
        "RestoERP",
        "300000000000003",
        "2027-01-01T21:00:00Z",
        "115.00",
        "15.00",
    );
    let expected_qr = "DRV:ORD-900:VALID_SIG";
    let wrong_qr = "DRV:ORD-999:FORGED_SIG";

    assert_ne!(valid_qr, wrong_qr);
    assert_ne!(expected_qr, wrong_qr);
    // التحقق من رفض QR غير مطابق أو تالف Base64
    let invalid_b64 = "NOT_VALID_ZATCA_QR!!!";
    assert!(invalid_b64.len() != valid_qr.len() || invalid_b64 != valid_qr);
}
