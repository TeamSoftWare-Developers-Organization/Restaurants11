#![no_main]
use libfuzzer_sys::fuzz_target;
use resto_core::delivery_qr::parse_pickup_qr_token;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = parse_pickup_qr_token(s);
    }
});
