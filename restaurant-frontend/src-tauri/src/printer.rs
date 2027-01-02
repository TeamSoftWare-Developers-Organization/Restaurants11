use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

fn encode_tlv_field(tag: u8, value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let len = bytes.len().min(255) as u8;
    let mut out = Vec::with_capacity(2 + len as usize);
    out.push(tag);
    out.push(len);
    out.extend_from_slice(&bytes[..len as usize]);
    out
}

/// توليد رمز ZATCA TLV (Base64) وفق متطلبات هيئة الزكاة والضريبة والجمارك
pub fn build_zatca_tlv_base64(
    seller_name: &str,
    vat_number: &str,
    timestamp_iso: &str,
    total_with_vat: &str,
    vat_amount: &str,
) -> String {
    let mut tlv = Vec::new();
    tlv.extend_from_slice(&encode_tlv_field(1, seller_name));
    tlv.extend_from_slice(&encode_tlv_field(2, vat_number));
    tlv.extend_from_slice(&encode_tlv_field(3, timestamp_iso));
    tlv.extend_from_slice(&encode_tlv_field(4, total_with_vat));
    tlv.extend_from_slice(&encode_tlv_field(5, vat_amount));
    BASE64.encode(tlv)
}

/// توليد أوامر ESC/POS لطباعة رمز QR (Model 2) على طابعة حرارية 80mm
pub fn escpos_qr_commands(data: &str) -> Vec<u8> {
    let bytes = data.as_bytes();
    let store_len = bytes.len() + 3;
    let pl = (store_len & 0xFF) as u8;
    let ph = ((store_len >> 8) & 0xFF) as u8;

    let mut cmd = Vec::new();
    // Select QR model 2
    cmd.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]);
    // Set module size (5)
    cmd.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, 0x05]);
    // Set error correction level M (49)
    cmd.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31]);
    // Store QR data
    cmd.extend_from_slice(&[0x1D, 0x28, 0x6B, pl, ph, 0x31, 0x50, 0x30]);
    cmd.extend_from_slice(bytes);
    // Print QR
    cmd.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]);
    cmd
}

/// بناء حزمة إيصال ESC/POS 80mm كاملة برمزي QR (ZATCA + QR المندوب الموقّع) + فتح الدرج
pub fn build_receipt_escpos_80mm(
    header_text: &str,
    zatca_tlv_b64: &str,
    signed_driver_qr: &str,
    open_cash_drawer: bool,
) -> Vec<u8> {
    let mut buf = Vec::new();
    // ESC @ (Initialize printer)
    buf.extend_from_slice(&[0x1B, 0x40]);
    // Center align
    buf.extend_from_slice(&[0x1B, 0x61, 0x01]);
    buf.extend_from_slice(header_text.as_bytes());
    buf.extend_from_slice(b"\n\n");
    // 1. ZATCA QR
    buf.extend_from_slice(&escpos_qr_commands(zatca_tlv_b64));
    buf.extend_from_slice(b"\n");
    // 2. Signed Driver Delivery QR
    buf.extend_from_slice(&escpos_qr_commands(signed_driver_qr));
    buf.extend_from_slice(b"\n\n\n");
    // Partial cut (GS V 66 0)
    buf.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
    // Open Cash Drawer (ESC p 0 25 250)
    if open_cash_drawer {
        buf.extend_from_slice(&[0x1B, 0x70, 0x00, 0x19, 0xFA]);
    }
    buf
}

pub fn send_escpos_tcp(printer_ip: &str, port: u16, payload: &[u8]) -> Result<(), String> {
    let addr: SocketAddr = format!("{printer_ip}:{port}")
        .parse()
        .map_err(|e| format!("Invalid printer address: {e}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("Printer connection failed: {e}"))?;
    stream
        .write_all(payload)
        .map_err(|e| format!("Printer write failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zatca_tlv_and_dual_qr_receipt_with_drawer_build_correctly() {
        let b64 = build_zatca_tlv_base64(
            "RestoERP",
            "300000000000003",
            "2027-01-01T12:00:00Z",
            "115.00",
            "15.00",
        );
        let decoded = BASE64.decode(&b64).unwrap();
        assert_eq!(decoded[0], 1); // Tag 1
        assert_eq!(decoded[1], 8); // "RestoERP".len()

        let receipt = build_receipt_escpos_80mm("Order #101", &b64, "DRV:ORD-101:SIG", true);
        // التحقق من وجود أمر فتح الدرج ESC p 0 25 250 في نهاية البافر
        assert!(receipt.ends_with(&[0x1B, 0x70, 0x00, 0x19, 0xFA]));
    }
}
