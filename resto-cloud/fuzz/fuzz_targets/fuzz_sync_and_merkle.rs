#![no_main]
use libfuzzer_sys::fuzz_target;
use resto_core::ledger::{compute_merkle_root, verify_merkle_proof, MerkleProof};

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = compute_merkle_root(&[s.to_string()]);
        let _ = verify_merkle_proof(s, &MerkleProof { steps: vec![] }, s);
    }
});
