use crate::classify::classify_target;
use crate::upstream::dial_with_preflight_failover;
use crate::{DataPlaneContext, DataPlaneEvent, emit_dp_event, relay_tunnel};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use pm_core::snapshot::RouteResolution;
use std::sync::atomic::Ordering;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const MAX_HEADER_BYTES: usize = 16 * 1024;

pub async fn handle_http_client(mut client: TcpStream, ctx: DataPlaneContext) {
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if buf.len() >= MAX_HEADER_BYTES {
            let _ = client
                .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\n\r\n")
                .await;
            return;
        }
        match client.read(&mut chunk).await {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_header_end(&buf) {
                    break pos;
                }
            }
            Err(_) => return,
        }
    };

    let header_bytes = &buf[..header_end];
    let leftover = &buf[header_end + 4..];
    let header_str = String::from_utf8_lossy(header_bytes);
    let mut lines = header_str.lines();
    let Some(request_line) = lines.next() else {
        return;
    };
    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next() else {
        return;
    };
    let Some(target) = parts.next() else {
        return;
    };

    let auth_creds = parse_proxy_auth_header(lines);

    let Some((username, password)) = auth_creds else {
        ctx.metrics
            .auth_failures_total
            .fetch_add(1, Ordering::Relaxed);
        let _ = client
            .write_all(
                b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"proxy-manager\"\r\nContent-Length: 0\r\n\r\n",
            )
            .await;
        return;
    };

    let is_connect = method.eq_ignore_ascii_case("CONNECT");
    let (target_host, target_port) = if is_connect {
        match parse_connect_authority(target) {
            Some(hp) => hp,
            None => {
                let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
                return;
            }
        }
    } else {
        match parse_absolute_http_target(target) {
            Some(hp) => hp,
            None => {
                let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
                return;
            }
        }
    };

    let domain_key = classify_target(&target_host, None);
    let snapshot = ctx.snapshot.load();
    let (slot_id, candidates, collision_warning) = match snapshot.resolve(
        &username,
        &password,
        &domain_key,
    ) {
        RouteResolution::Chain {
            slot_id,
            candidates,
            collision_warning,
        } => (slot_id, candidates, collision_warning),
        RouteResolution::AuthFailed => {
            ctx.metrics
                .auth_failures_total
                .fetch_add(1, Ordering::Relaxed);
            let _ = client
                    .write_all(
                        b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"proxy-manager\"\r\nContent-Length: 0\r\n\r\n",
                    )
                    .await;
            return;
        }
        RouteResolution::NoHealthyProxy => {
            let _ = client
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
                .await;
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
            let _ = client
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await;
            return;
        }
    };

    if is_connect {
        if client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .is_err()
        {
            return;
        }
        if !leftover.is_empty() && upstream.write_all(leftover).await.is_err() {
            return;
        }
    } else {
        // Plain HTTP forward: strip Proxy-Authorization and forward original request to target over tunnel.
        let rewritten = rewrite_plain_http_request(&header_str, leftover);
        if upstream.write_all(&rewritten).await.is_err() {
            return;
        }
    }

    relay_tunnel(client, upstream, ctx, slot_id, chosen_proxy.id, domain_key).await;
}

fn parse_proxy_auth_header<'a>(lines: impl Iterator<Item = &'a str>) -> Option<(String, String)> {
    let mut auth_creds: Option<(String, String)> = None;
    for line in lines {
        let Some((name, val)) = line.split_once(':') else {
            continue;
        };
        if !name.eq_ignore_ascii_case("proxy-authorization") {
            continue;
        }
        let val = val.trim();
        let Some(b64) = val
            .strip_prefix("Basic ")
            .or_else(|| val.strip_prefix("basic "))
        else {
            continue;
        };
        if let Some((u, p)) = B64
            .decode(b64.trim())
            .ok()
            .and_then(|d| String::from_utf8(d).ok())
            .and_then(|s| {
                s.split_once(':')
                    .map(|(u, p)| (u.to_string(), p.to_string()))
            })
        {
            auth_creds = Some((u, p));
        }
    }
    auth_creds
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_connect_authority(authority: &str) -> Option<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (ip, port_str) = rest.split_once("]:")?;
        let port = port_str.parse::<u16>().ok()?;
        return Some((ip.to_string(), port));
    }
    let (host, port_str) = authority.rsplit_once(':')?;
    let port = port_str.parse::<u16>().ok()?;
    if host.is_empty() || port == 0 {
        return None;
    }
    Some((host.to_string(), port))
}

fn parse_absolute_http_target(uri: &str) -> Option<(String, u16)> {
    let rest = uri.strip_prefix("http://")?;
    let authority = rest.split('/').next()?;
    if let Some((h, p)) = parse_connect_authority(authority) {
        Some((h, p))
    } else if !authority.is_empty() {
        Some((authority.to_string(), 80))
    } else {
        None
    }
}

fn rewrite_plain_http_request(header_str: &str, leftover: &[u8]) -> Vec<u8> {
    let mut lines = header_str.lines();
    let mut out = String::with_capacity(header_str.len() + 4);
    if let Some(first) = lines.next() {
        let mut parts = first.split_whitespace();
        let method = parts.next().unwrap_or("GET");
        let uri = parts.next().unwrap_or("/");
        let version = parts.next().unwrap_or("HTTP/1.1");
        let path = uri
            .strip_prefix("http://")
            .and_then(|s| s.find('/').map(|i| &s[i..]))
            .unwrap_or("/");
        out.push_str(&format!("{} {} {}\r\n", method, path, version));
    }
    for line in lines {
        if let Some((name, _)) = line.split_once(':')
            && (name.eq_ignore_ascii_case("proxy-authorization")
                || name.eq_ignore_ascii_case("proxy-connection"))
        {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(leftover);
    bytes
}
