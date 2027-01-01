#![no_main]
use libfuzzer_sys::fuzz_target;
use resto_core::license::parse_and_verify_rs2_token;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = parse_and_verify_rs2_token(s, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=");
    }
});
