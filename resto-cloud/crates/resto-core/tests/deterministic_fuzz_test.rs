use resto_core::delivery_qr::parse_pickup_qr_token;
use resto_core::ledger::{compute_merkle_root, verify_merkle_proof, MerkleProof};
use resto_core::license::parse_and_verify_rs2_token;
use resto_core::loyalty::{normalize_customer_phone, parse_decimal_to_minor};
use resto_core::subscription::{normalize_transfer_reference, validate_receipt_r2_key};
use uuid::Uuid;

/// اختبارات ضبابية حتمية تعمل على Rust stable للتأكد من عدم حدوث أي panic أو overflow
/// عند تمرير مدخلات شاذة (بما أن `profile.release` يعمل بـ `panic = "abort"`).
#[test]
fn parsers_never_panic_on_malformed_or_extreme_inputs() {
    let tricky_inputs = [
        "",
        " ",
        ".",
        "..",
        "RS2.",
        "RS2.a.b",
        "RQR1.",
        "RQR1.1.2.3.4",
        "RQR1.not-a-uuid.1.99999999999999999999999999.sig",
        "receipts/../../etc/passwd",
        "receipts/11111111-1111-1111-1111-111111111111/a|b:c.jpg",
        "999999999999999999999999999999.99",
        "-0.01",
        "NaN",
        "Infinity",
        "0.001",
        "+218 91-234-5678",
        "00000000000000000000000000000000000000000000",
        "TR   123   ABC\t\n",
        "日本語🚀\0\r\n",
    ];
    let dummy_tid = Uuid::nil();
    let long_str = "A".repeat(4096);

    for s in tricky_inputs.iter().copied().chain([long_str.as_str()]) {
        let _ = parse_and_verify_rs2_token(s, "invalid-key");
        let _ = parse_pickup_qr_token(s);
        let _ = parse_decimal_to_minor(s, 2);
        let _ = normalize_customer_phone(s);
        let _ = normalize_transfer_reference(s);
        let _ = validate_receipt_r2_key(s, dummy_tid.into());
        let _ = compute_merkle_root(&[s.to_string()]);
        let _ = verify_merkle_proof(
            s,
            &MerkleProof { steps: vec![] },
            s,
        );
    }
}
