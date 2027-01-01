#![no_main]
use libfuzzer_sys::fuzz_target;
use resto_core::loyalty::{normalize_customer_phone, parse_decimal_to_minor};
use resto_core::subscription::{normalize_transfer_reference, validate_receipt_r2_key};
use uuid::Uuid;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = parse_decimal_to_minor(s, 2);
        let _ = normalize_customer_phone(s);
        let _ = normalize_transfer_reference(s);
        let _ = validate_receipt_r2_key(s, Uuid::nil().into());
    }
});
