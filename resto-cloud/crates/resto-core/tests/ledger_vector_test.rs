use resto_core::ledger::{compute_entry_hash, compute_merkle_root};
use serde_json::Value;

#[test]
fn shared_ledger_v1_test_vectors_match_exactly() {
    let raw = include_str!("../../../../docs/test-vectors/ledger_v1.json");
    let vec: Value = serde_json::from_str(raw).expect("valid ledger_v1.json");

    let e = &vec["entry_hash_vector"];
    let (p_sha, e_sha) = compute_entry_hash(
        e["tenant_id"].as_str().unwrap(),
        e["seq_no"].as_i64().unwrap(),
        e["entity_type"].as_str().unwrap(),
        e["entity_id"].as_str().unwrap(),
        e["payload_canonical_json"].as_str().unwrap(),
        e["prev_hash_hex"].as_str().unwrap(),
        e["entry_epoch_ms"].as_i64().unwrap(),
    );
    assert_eq!(p_sha, e["expected_payload_sha256"].as_str().unwrap());
    assert_eq!(e_sha, e["expected_entry_hash"].as_str().unwrap());

    for case in vec["merkle_root_vectors"].as_array().unwrap() {
        let leaves: Vec<String> = case["leaves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let expected = case["expected_root"].as_str().unwrap();
        let actual = compute_merkle_root(&leaves).expect("merkle root");
        assert_eq!(actual, expected, "mismatch for {} leaves", leaves.len());
    }
}
