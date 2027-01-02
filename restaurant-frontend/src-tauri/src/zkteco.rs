use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const ZK_TCP_MAGIC: [u8; 4] = [0x50, 0x50, 0x82, 0x7D];
pub const CMD_CONNECT: u16 = 1000;
pub const CMD_EXIT: u16 = 1001;

/// حساب Checksum لبروتوكول ZKTeco (منفذ 4370)
pub fn zkteco_checksum(packet_without_magic: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut i = 0;
    while i + 1 < packet_without_magic.len() {
        if i == 2 {
            // تخطي حقلي checksum أثناء الحساب
            i += 2;
            continue;
        }
        let word = u16::from_le_bytes([packet_without_magic[i], packet_without_magic[i + 1]]) as u32;
        sum += word;
        i += 2;
    }
    if i < packet_without_magic.len() {
        sum += packet_without_magic[i] as u32;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

/// بناء حزمة ZKTeco TCP قياسية (Header 8 bytes + Magic 4 bytes + Length 4 bytes)
pub fn build_zkteco_tcp_packet(command: u16, session_id: u16, reply_id: u16, payload: &[u8]) -> Vec<u8> {
    let body_len = 8 + payload.len();
    let mut body = Vec::with_capacity(body_len);
    body.extend_from_slice(&command.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes()); // checksum placeholder
    body.extend_from_slice(&session_id.to_le_bytes());
    body.extend_from_slice(&reply_id.to_le_bytes());
    body.extend_from_slice(payload);

    let csum = zkteco_checksum(&body);
    body[2..4].copy_from_slice(&csum.to_le_bytes());

    let mut packet = Vec::with_capacity(8 + body_len);
    packet.extend_from_slice(&ZK_TCP_MAGIC);
    packet.extend_from_slice(&(body_len as u32).to_le_bytes());
    packet.extend_from_slice(&body);
    packet
}

/// فحص الاتصال بجهاز البصمة ZKTeco عبر المنفذ 4370
pub fn ping_zkteco_device(device_ip: &str, port: u16) -> Result<bool, String> {
    let addr: SocketAddr = format!("{device_ip}:{port}")
        .parse()
        .map_err(|e| format!("Invalid ZKTeco address: {e}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("ZKTeco connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));

    let connect_pkt = build_zkteco_tcp_packet(CMD_CONNECT, 0, 0, &[]);
    stream.write_all(&connect_pkt).map_err(|e| e.to_string())?;

    let mut resp = [0u8; 64];
    let n = stream.read(&mut resp).map_err(|e| e.to_string())?;
    Ok(n >= 16 && resp[0..4] == ZK_TCP_MAGIC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zkteco_connect_packet_has_valid_magic_and_checksum() {
        let pkt = build_zkteco_tcp_packet(CMD_CONNECT, 0, 0, &[]);
        assert_eq!(&pkt[0..4], &ZK_TCP_MAGIC);
        assert_eq!(u32::from_le_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]), 8);
        assert_ne!(&pkt[10..12], &[0, 0]);
    }
}
