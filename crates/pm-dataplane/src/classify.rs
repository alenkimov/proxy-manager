use pm_core::models::normalize_domain_key;
use std::net::Ipv4Addr;

/// Known Telegram MTProto DC IPv4 CIDRs (Telegram official DC allocations).
const TELEGRAM_DC_CIDRS: &[(Ipv4Addr, u8)] = &[
    (Ipv4Addr::new(149, 154, 160, 0), 20),
    (Ipv4Addr::new(91, 108, 4, 0), 22),
    (Ipv4Addr::new(91, 108, 8, 0), 22),
    (Ipv4Addr::new(91, 108, 12, 0), 22),
    (Ipv4Addr::new(91, 108, 16, 0), 22),
    (Ipv4Addr::new(91, 108, 20, 0), 22),
    (Ipv4Addr::new(91, 108, 56, 0), 22),
    (Ipv4Addr::new(95, 161, 64, 0), 20),
    (Ipv4Addr::new(185, 76, 151, 0), 24),
];

pub fn is_telegram_dc_ip(ip: Ipv4Addr) -> bool {
    let ip_u32 = u32::from(ip);
    for &(net, prefix) in TELEGRAM_DC_CIDRS {
        let mask = if prefix == 0 {
            0
        } else {
            !0u32 << (32 - prefix)
        };
        if (ip_u32 & mask) == (u32::from(net) & mask) {
            return true;
        }
    }
    false
}

/// Classifies target host/IP into a logical `domain_key` without any TLS MITM.
pub fn classify_target(host: &str, sni_hint: Option<&str>) -> String {
    if let Ok(ipv4) = host.parse::<Ipv4Addr>() {
        if is_telegram_dc_ip(ipv4) {
            return "telegram-mtproto".to_string();
        }
        if let Some(sni) = sni_hint {
            let norm = normalize_domain_key(sni);
            if !norm.is_empty() {
                return norm;
            }
        }
        return host.to_string();
    }
    normalize_domain_key(host)
}

/// Read-only parser for TLS ClientHello SNI extension (RFC 6066) from peeked TCP bytes.
/// Does NOT decrypt or modify anything — returns `Some(hostname)` if a valid SNI is found.
pub fn extract_tls_sni(buf: &[u8]) -> Option<String> {
    // TLS record header: type=0x16 (Handshake), version=0x03 0x01..0x04, length (2 bytes)
    if buf.len() < 43 || buf[0] != 0x16 || buf[1] != 0x03 {
        return None;
    }
    let record_len = u16::from_be_bytes([buf[3], buf[4]]) as usize;
    let end = (5 + record_len).min(buf.len());
    let hs = &buf[5..end];

    // Handshake header: msg_type=0x01 (ClientHello), 3-byte length
    if hs.len() < 38 || hs[0] != 0x01 {
        return None;
    }
    let mut pos = 4; // skip handshake header
    pos += 2; // client_version
    pos += 32; // random
    if pos >= hs.len() {
        return None;
    }

    // Session ID
    let sid_len = hs[pos] as usize;
    pos += 1 + sid_len;
    if pos + 2 > hs.len() {
        return None;
    }

    // Cipher suites
    let cs_len = u16::from_be_bytes([hs[pos], hs[pos + 1]]) as usize;
    pos += 2 + cs_len;
    if pos + 1 > hs.len() {
        return None;
    }

    // Compression methods
    let comp_len = hs[pos] as usize;
    pos += 1 + comp_len;
    if pos + 2 > hs.len() {
        return None;
    }

    // Extensions
    let ext_total_len = u16::from_be_bytes([hs[pos], hs[pos + 1]]) as usize;
    pos += 2;
    let ext_end = (pos + ext_total_len).min(hs.len());

    while pos + 4 <= ext_end {
        let ext_type = u16::from_be_bytes([hs[pos], hs[pos + 1]]);
        let ext_len = u16::from_be_bytes([hs[pos + 2], hs[pos + 3]]) as usize;
        pos += 4;
        if pos + ext_len > ext_end {
            break;
        }
        if ext_type == 0x0000 && ext_len >= 5 {
            // server_name_list
            let mut sp = pos + 2; // skip list_len
            let sp_end = pos + ext_len;
            while sp + 3 <= sp_end {
                let name_type = hs[sp];
                let name_len = u16::from_be_bytes([hs[sp + 1], hs[sp + 2]]) as usize;
                sp += 3;
                if name_type == 0x00
                    && sp + name_len <= sp_end
                    && let Ok(host) = std::str::from_utf8(&hs[sp..sp + name_len])
                {
                    return Some(host.to_ascii_lowercase());
                }
                sp += name_len;
            }
        }
        pos += ext_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_telegram_dc_ips_and_domains() {
        assert_eq!(classify_target("149.154.167.51", None), "telegram-mtproto");
        assert_eq!(classify_target("91.108.56.130", None), "telegram-mtproto");
        assert_eq!(classify_target("API.EXAMPLE.COM", None), "api.example.com");
        assert_eq!(
            classify_target("104.21.10.20", Some("shop.example.org")),
            "shop.example.org"
        );
    }

    #[test]
    fn extracts_sni_from_minimal_client_hello() {
        let host = b"api.example.com";
        let mut ext = Vec::new();
        // SNI extension type 0x0000
        ext.extend_from_slice(&0u16.to_be_bytes());
        let sni_list_len = (1 + 2 + host.len()) as u16;
        let ext_len = 2 + sni_list_len;
        ext.extend_from_slice(&ext_len.to_be_bytes());
        ext.extend_from_slice(&sni_list_len.to_be_bytes());
        ext.push(0x00); // host_name
        ext.extend_from_slice(&(host.len() as u16).to_be_bytes());
        ext.extend_from_slice(host);

        let mut hs = Vec::new();
        hs.push(0x01); // ClientHello
        hs.extend_from_slice(&[0, 0, 0]); // placeholder len
        hs.extend_from_slice(&[0x03, 0x03]); // TLS 1.2
        hs.extend_from_slice(&[0u8; 32]); // random
        hs.push(0); // session_id len
        hs.extend_from_slice(&2u16.to_be_bytes()); // cipher suites len
        hs.extend_from_slice(&[0x13, 0x01]);
        hs.push(1); // compression len
        hs.push(0); // null compression
        hs.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        hs.extend_from_slice(&ext);

        let body_len = (hs.len() - 4) as u32;
        hs[1] = ((body_len >> 16) & 0xFF) as u8;
        hs[2] = ((body_len >> 8) & 0xFF) as u8;
        hs[3] = (body_len & 0xFF) as u8;

        let mut record = Vec::new();
        record.extend_from_slice(&[0x16, 0x03, 0x01]);
        record.extend_from_slice(&(hs.len() as u16).to_be_bytes());
        record.extend_from_slice(&hs);

        assert_eq!(extract_tls_sni(&record).as_deref(), Some("api.example.com"));
    }

    #[test]
    fn extracts_sni_from_pq_sized_client_hello_over_1500_bytes() {
        let host = b"pq.example.com";
        let mut ext = Vec::new();
        // Simulate large PQ key_share / padding extension placed before SNI.
        let pad_len: u16 = 1600;
        ext.extend_from_slice(&0x0015u16.to_be_bytes());
        ext.extend_from_slice(&pad_len.to_be_bytes());
        ext.extend(std::iter::repeat_n(0u8, pad_len as usize));

        ext.extend_from_slice(&0u16.to_be_bytes());
        let sni_list_len = (1 + 2 + host.len()) as u16;
        ext.extend_from_slice(&(2 + sni_list_len).to_be_bytes());
        ext.extend_from_slice(&sni_list_len.to_be_bytes());
        ext.push(0x00);
        ext.extend_from_slice(&(host.len() as u16).to_be_bytes());
        ext.extend_from_slice(host);

        let mut hs = Vec::new();
        hs.push(0x01);
        hs.extend_from_slice(&[0, 0, 0]);
        hs.extend_from_slice(&[0x03, 0x03]);
        hs.extend_from_slice(&[0u8; 32]);
        hs.push(0);
        hs.extend_from_slice(&2u16.to_be_bytes());
        hs.extend_from_slice(&[0x13, 0x01]);
        hs.push(1);
        hs.push(0);
        hs.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        hs.extend_from_slice(&ext);

        let body_len = (hs.len() - 4) as u32;
        hs[1] = ((body_len >> 16) & 0xFF) as u8;
        hs[2] = ((body_len >> 8) & 0xFF) as u8;
        hs[3] = (body_len & 0xFF) as u8;

        let mut record = Vec::new();
        record.extend_from_slice(&[0x16, 0x03, 0x01]);
        record.extend_from_slice(&(hs.len() as u16).to_be_bytes());
        record.extend_from_slice(&hs);

        assert!(record.len() > 1600 && record.len() < 4096);
        assert_eq!(extract_tls_sni(&record).as_deref(), Some("pq.example.com"));
    }
}
