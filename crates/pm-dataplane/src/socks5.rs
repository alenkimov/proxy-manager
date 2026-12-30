use crate::classify::{classify_target, extract_tls_sni, is_telegram_dc_ip};
use crate::upstream::dial_with_preflight_failover;
use crate::{DataPlaneContext, DataPlaneEvent, emit_dp_event, relay_tunnel};
use pm_core::snapshot::RouteResolution;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const TLS_SNI_PEEK_CAP: usize = 4096;
const TLS_SNI_PEEK_TIMEOUT: Duration = Duration::from_millis(20);

pub async fn handle_socks5_client(mut client: TcpStream, ctx: DataPlaneContext) {
    // 1. Greeting: VER(1) | NMETHODS(1) | METHODS(1..255)
    let mut hdr = [0u8; 2];
    if client.read_exact(&mut hdr).await.is_err() || hdr[0] != 0x05 {
        return;
    }
    let nmethods = hdr[1] as usize;
    if nmethods == 0 {
        return;
    }
    let mut methods = vec![0u8; nmethods];
    if client.read_exact(&mut methods).await.is_err() {
        return;
    }
    if !methods.contains(&0x02) {
        ctx.metrics.auth_failures_total.fetch_add(1, Ordering::Relaxed);
        let _ = client.write_all(&[0x05, 0xFF]).await;
        return;
    }
    if client.write_all(&[0x05, 0x02]).await.is_err() {
        return;
    }

    // 2. RFC 1929 Username/Password Subnegotiation
    let mut auth_hdr = [0u8; 2];
    if client.read_exact(&mut auth_hdr).await.is_err() || auth_hdr[0] != 0x01 {
        return;
    }
    let ulen = auth_hdr[1] as usize;
    let mut ubuf = vec![0u8; ulen];
    if client.read_exact(&mut ubuf).await.is_err() {
        return;
    }
    let mut plen_buf = [0u8; 1];
    if client.read_exact(&mut plen_buf).await.is_err() {
        return;
    }
    let plen = plen_buf[0] as usize;
    let mut pbuf = vec![0u8; plen];
    if client.read_exact(&mut pbuf).await.is_err() {
        return;
    }
    let (Ok(username), Ok(password)) = (String::from_utf8(ubuf), String::from_utf8(pbuf)) else {
        let _ = client.write_all(&[0x01, 0x01]).await;
        return;
    };

    // Quick constant-time auth verification before acknowledging auth success.
    {
        let snap = ctx.snapshot.load();
        if matches!(
            snap.resolve(&username, &password, "_auth_probe"),
            RouteResolution::AuthFailed
        ) {
            ctx.metrics.auth_failures_total.fetch_add(1, Ordering::Relaxed);
            let _ = client.write_all(&[0x01, 0x01]).await;
            return;
        }
    }
    if client.write_all(&[0x01, 0x00]).await.is_err() {
        return;
    }

    // 3. CONNECT request: VER(1) | CMD(1) | RSV(1) | ATYP(1) | DST.ADDR | DST.PORT(2)
    let mut req_hdr = [0u8; 4];
    if client.read_exact(&mut req_hdr).await.is_err() || req_hdr[0] != 0x05 {
        return;
    }
    if req_hdr[1] != 0x01 {
        let _ = send_socks5_reply(&mut client, 0x07).await; // Command not supported
        return;
    }

    let (target_host, is_raw_ipv4) = match req_hdr[3] {
        0x01 => {
            let mut ip = [0u8; 4];
            if client.read_exact(&mut ip).await.is_err() {
                return;
            }
            (Ipv4Addr::from(ip).to_string(), true)
        }
        0x03 => {
            let mut len = [0u8; 1];
            if client.read_exact(&mut len).await.is_err() {
                return;
            }
            let mut domain = vec![0u8; len[0] as usize];
            if client.read_exact(&mut domain).await.is_err() {
                return;
            }
            let Ok(s) = String::from_utf8(domain) else {
                let _ = send_socks5_reply(&mut client, 0x01).await;
                return;
            };
            (s, false)
        }
        0x04 => {
            let mut ip = [0u8; 16];
            if client.read_exact(&mut ip).await.is_err() {
                return;
            }
            (Ipv6Addr::from(ip).to_string(), false)
        }
        _ => {
            let _ = send_socks5_reply(&mut client, 0x08).await;
            return;
        }
    };

    let mut port_buf = [0u8; 2];
    if client.read_exact(&mut port_buf).await.is_err() {
        return;
    }
    let target_port = u16::from_be_bytes(port_buf);

    // Determine domain_key cleanly (if IPv4 and not a Telegram DC, optionally inspect SNI after reply;
    // for domain names ATYP=0x03 and Telegram DC IPs, domain_key is known immediately pre-connect!).
    let mut domain_key = classify_target(&target_host, None);

    // For non-Telegram raw IPv4 on port 443, we still resolve before reply, OR if the client sends
    // ClientHello immediately after we accept, we can classify accurately; here we route with IP
    // and also support read-only SNI peek on port 443 if needed without blocking non-TLS protocols.
    let snapshot = ctx.snapshot.load();
    let (slot_id, candidates, collision_warning) =
        match snapshot.resolve(&username, &password, &domain_key) {
            RouteResolution::Chain {
                slot_id,
                candidates,
                collision_warning,
            } => (slot_id, candidates, collision_warning),
            RouteResolution::AuthFailed => {
                ctx.metrics.auth_failures_total.fetch_add(1, Ordering::Relaxed);
                let _ = send_socks5_reply(&mut client, 0x02).await;
                return;
            }
            RouteResolution::NoHealthyProxy => {
                let _ = send_socks5_reply(&mut client, 0x01).await;
                return;
            }
        };

    if collision_warning {
        emit_dp_event(
            &ctx.events_tx,
            &ctx.metrics,
            DataPlaneEvent::DomainCollision {
                slot_id: slot_id.clone(),
                proxy_id: candidates.first().map(|c| c.id.clone()).unwrap_or_default(),
                domain_key: domain_key.clone(),
            },
        );
    }

    let (mut upstream, chosen_proxy) = match dial_with_preflight_failover(
        &candidates,
        &target_host,
        target_port,
        &domain_key,
        slot_id.as_deref(),
        &ctx.metrics,
        &ctx.events_tx,
    )
    .await
    {
        Ok(pair) => pair,
        Err(_) => {
            let _ = send_socks5_reply(&mut client, 0x05).await;
            return;
        }
    };

    if send_socks5_reply(&mut client, 0x00).await.is_err() {
        return;
    }

    // Optional non-blocking read-only SNI peek when an IP-only client connects to :443 (non-Telegram).
    let mut initial_peeked: Option<Vec<u8>> = None;
    if is_raw_ipv4 && target_port == 443 {
        if let Ok(ip) = target_host.parse::<Ipv4Addr>() {
            if !is_telegram_dc_ip(ip) {
                if let Some((peeked, sni)) = peek_tls_sni(&mut client).await {
                    if let Some(host) = sni {
                        domain_key = classify_target(&target_host, Some(&host));
                    }
                    initial_peeked = Some(peeked);
                }
            }
        }
    }

    if let Some(ref bytes) = initial_peeked {
        if upstream.write_all(bytes).await.is_err() {
            return;
        }
    }

    relay_tunnel(
        client,
        upstream,
        ctx,
        slot_id,
        chosen_proxy.id,
        domain_key,
    )
    .await;
}

async fn peek_tls_sni(client: &mut TcpStream) -> Option<(Vec<u8>, Option<String>)> {
    let deadline = tokio::time::Instant::now() + TLS_SNI_PEEK_TIMEOUT;
    let mut buf = vec![0u8; TLS_SNI_PEEK_CAP];
    let mut filled = 0usize;

    loop {
        if filled >= TLS_SNI_PEEK_CAP {
            break;
        }
        match tokio::time::timeout_at(deadline, client.read(&mut buf[filled..])).await {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => {
                filled += n;
                // Stop immediately for non-TLS payloads or once the TLS ClientHello record is complete.
                if filled < 5 || buf[0] != 0x16 || buf[1] != 0x03 {
                    break;
                }
                let expected = 5 + u16::from_be_bytes([buf[3], buf[4]]) as usize;
                if filled >= expected.min(TLS_SNI_PEEK_CAP) {
                    break;
                }
            }
            Ok(Err(_)) => break,
        }
    }

    if filled == 0 {
        return None;
    }
    buf.truncate(filled);
    let sni = extract_tls_sni(&buf);
    Some((buf, sni))
}

async fn send_socks5_reply(client: &mut TcpStream, rep: u8) -> std::io::Result<()> {
    client
        .write_all(&[0x05, rep, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
        .await
}
