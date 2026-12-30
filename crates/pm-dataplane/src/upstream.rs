use crate::{DataPlaneEvent, DataPlaneMetrics, configure_tcp_keepalive, emit_dp_event};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use pm_core::models::ProxyProtocol;
use pm_core::snapshot::CompiledProxy;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

const PER_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_CONNECT_HEADER_BYTES: usize = 8192;

pub enum UpstreamStream {
    Tcp(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl AsyncRead for UpstreamStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tcp(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for UpstreamStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Tcp(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tcp(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tcp(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

fn upstream_tls_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Use rustls crate-feature provider (ring) so HTTPS upstreams work without global init.
            let cfg = ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .expect("ring supports TLS 1.2/1.3 default protocol versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
            Arc::new(cfg)
        })
        .clone()
}

#[derive(Debug)]
pub struct UpstreamError {
    pub code: String,
    pub is_payment_required: bool,
    pub message: String,
}

impl std::fmt::Display for UpstreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Dials the first working upstream proxy in `candidates` BEFORE the client receives 200 OK / SOCKS5 0x00.
/// Because zero application bytes have reached the target yet, pre-flight failover is 100% safe for snipers.
pub async fn dial_with_preflight_failover(
    candidates: &[CompiledProxy],
    target_host: &str,
    target_port: u16,
    domain_key: &str,
    slot_id: Option<&str>,
    metrics: &DataPlaneMetrics,
    events_tx: &mpsc::Sender<DataPlaneEvent>,
) -> Result<(UpstreamStream, CompiledProxy), UpstreamError> {
    let mut last_err = UpstreamError {
        code: "no_candidates".to_string(),
        is_payment_required: false,
        message: "no candidate proxies".to_string(),
    };

    for (idx, proxy) in candidates.iter().enumerate() {
        match tokio::time::timeout(
            PER_ATTEMPT_TIMEOUT,
            dial_single_upstream(proxy, target_host, target_port),
        )
        .await
        {
            Ok(Ok(stream)) => {
                if !proxy.recovering_domains.is_empty()
                    && proxy.recovering_domains.contains(domain_key)
                {
                    emit_dp_event(
                        events_tx,
                        metrics,
                        DataPlaneEvent::UpstreamSuccess {
                            proxy_id: proxy.id.clone(),
                            domain_key: domain_key.to_string(),
                        },
                    );
                }
                if idx > 0 {
                    metrics
                        .preflight_failovers_total
                        .fetch_add(1, Ordering::Relaxed);
                    emit_dp_event(
                        events_tx,
                        metrics,
                        DataPlaneEvent::PreflightFailover {
                            slot_id: slot_id.map(str::to_string),
                            domain_key: domain_key.to_string(),
                            selected_proxy_id: proxy.id.clone(),
                            attempt_index: idx,
                        },
                    );
                }
                return Ok((stream, proxy.clone()));
            }
            Ok(Err(err)) => {
                emit_dp_event(
                    events_tx,
                    metrics,
                    DataPlaneEvent::UpstreamFailure {
                        proxy_id: proxy.id.clone(),
                        domain_key: domain_key.to_string(),
                        error_code: err.code.clone(),
                        is_payment_required: err.is_payment_required,
                    },
                );
                last_err = err;
            }
            Err(_) => {
                let err = UpstreamError {
                    code: "connect_timeout".to_string(),
                    is_payment_required: false,
                    message: format!("upstream {}:{} timed out", proxy.host, proxy.port),
                };
                emit_dp_event(
                    events_tx,
                    metrics,
                    DataPlaneEvent::UpstreamFailure {
                        proxy_id: proxy.id.clone(),
                        domain_key: domain_key.to_string(),
                        error_code: err.code.clone(),
                        is_payment_required: false,
                    },
                );
                last_err = err;
            }
        }
    }

    Err(last_err)
}

pub async fn dial_single_upstream(
    proxy: &CompiledProxy,
    target_host: &str,
    target_port: u16,
) -> Result<UpstreamStream, UpstreamError> {
    let mut tcp = TcpStream::connect((proxy.host.as_str(), proxy.port))
        .await
        .map_err(|e| UpstreamError {
            code: "tcp_connect_failed".to_string(),
            is_payment_required: false,
            message: e.to_string(),
        })?;
    let _ = tcp.set_nodelay(true);
    configure_tcp_keepalive(&tcp);

    match proxy.protocol {
        ProxyProtocol::Http => {
            handshake_http_connect(&mut tcp, proxy, target_host, target_port).await?;
            Ok(UpstreamStream::Tcp(tcp))
        }
        ProxyProtocol::Https => {
            // Complete TLS before sending HTTP CONNECT so Proxy-Authorization never traverses cleartext TCP.
            let server_name =
                ServerName::try_from(proxy.host.clone()).map_err(|e| UpstreamError {
                    code: "tls_invalid_server_name".to_string(),
                    is_payment_required: false,
                    message: e.to_string(),
                })?;
            let connector = TlsConnector::from(upstream_tls_config());
            let mut tls = connector
                .connect(server_name, tcp)
                .await
                .map_err(|e| UpstreamError {
                    code: "tls_handshake_failed".to_string(),
                    is_payment_required: false,
                    message: e.to_string(),
                })?;
            handshake_http_connect(&mut tls, proxy, target_host, target_port).await?;
            Ok(UpstreamStream::Tls(Box::new(tls)))
        }
        ProxyProtocol::Socks5 => {
            handshake_socks5(&mut tcp, proxy, target_host, target_port).await?;
            Ok(UpstreamStream::Tcp(tcp))
        }
    }
}

async fn handshake_http_connect<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    proxy: &CompiledProxy,
    target_host: &str,
    target_port: u16,
) -> Result<(), UpstreamError> {
    let host_port = if target_host.contains(':') && !target_host.starts_with('[') {
        format!("[{}]:{}", target_host, target_port)
    } else {
        format!("{}:{}", target_host, target_port)
    };

    let mut req = format!(
        "CONNECT {hp} HTTP/1.1\r\nHost: {hp}\r\nProxy-Connection: Keep-Alive\r\n",
        hp = host_port
    );
    if let Some(ref creds) = proxy.credentials {
        let token = B64.encode(format!("{}:{}", creds.username, creds.password));
        req.push_str(&format!("Proxy-Authorization: Basic {}\r\n", token));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| UpstreamError {
            code: "http_write_failed".to_string(),
            is_payment_required: false,
            message: e.to_string(),
        })?;

    let mut resp = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while resp.len() < MAX_CONNECT_HEADER_BYTES {
        let n = stream.read(&mut byte).await.map_err(|e| UpstreamError {
            code: "http_read_failed".to_string(),
            is_payment_required: false,
            message: e.to_string(),
        })?;
        if n == 0 {
            return Err(UpstreamError {
                code: "http_eof".to_string(),
                is_payment_required: false,
                message: "upstream closed before CONNECT response".to_string(),
            });
        }
        resp.push(byte[0]);
        if resp.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !resp.ends_with(b"\r\n\r\n") {
        return Err(UpstreamError {
            code: "http_header_too_large".to_string(),
            is_payment_required: false,
            message: "upstream CONNECT response headers exceeded 8192 bytes".to_string(),
        });
    }

    let header_str = String::from_utf8_lossy(&resp);
    let status_line = header_str.lines().next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);

    match status_code {
        200 => Ok(()),
        402 => Err(UpstreamError {
            code: "http_402".to_string(),
            is_payment_required: true,
            message: "HTTP 402 Payment Required".to_string(),
        }),
        407 => Err(UpstreamError {
            code: "http_407".to_string(),
            is_payment_required: false,
            message: "HTTP 407 Proxy Authentication Required".to_string(),
        }),
        code => Err(UpstreamError {
            code: format!("http_{}", code),
            is_payment_required: false,
            message: format!("upstream CONNECT rejected: {}", status_line),
        }),
    }
}

async fn handshake_socks5(
    stream: &mut TcpStream,
    proxy: &CompiledProxy,
    target_host: &str,
    target_port: u16,
) -> Result<(), UpstreamError> {
    // 1. Greeting
    if proxy.credentials.is_some() {
        stream.write_all(&[0x05, 0x02, 0x00, 0x02]).await
    } else {
        stream.write_all(&[0x05, 0x01, 0x00]).await
    }
    .map_err(|e| UpstreamError {
        code: "socks5_greet_write".to_string(),
        is_payment_required: false,
        message: e.to_string(),
    })?;

    let mut method_reply = [0u8; 2];
    stream
        .read_exact(&mut method_reply)
        .await
        .map_err(|e| UpstreamError {
            code: "socks5_greet_read".to_string(),
            is_payment_required: false,
            message: e.to_string(),
        })?;
    if method_reply[0] != 0x05 {
        return Err(UpstreamError {
            code: "socks5_bad_version".to_string(),
            is_payment_required: false,
            message: format!("unexpected SOCKS version {}", method_reply[0]),
        });
    }

    // 2. Optional RFC 1929 username/password auth
    match method_reply[1] {
        0x00 => {}
        0x02 => {
            let Some(ref creds) = proxy.credentials else {
                return Err(UpstreamError {
                    code: "socks5_auth_required".to_string(),
                    is_payment_required: false,
                    message: "upstream requires SOCKS5 auth".to_string(),
                });
            };
            let u = creds.username.as_bytes();
            let p = creds.password.as_bytes();
            if u.len() > 255 || p.len() > 255 {
                return Err(UpstreamError {
                    code: "socks5_creds_too_long".to_string(),
                    is_payment_required: false,
                    message: "SOCKS5 username/password > 255 bytes".to_string(),
                });
            }
            let mut auth_req = Vec::with_capacity(3 + u.len() + p.len());
            auth_req.push(0x01);
            auth_req.push(u.len() as u8);
            auth_req.extend_from_slice(u);
            auth_req.push(p.len() as u8);
            auth_req.extend_from_slice(p);
            stream
                .write_all(&auth_req)
                .await
                .map_err(|e| UpstreamError {
                    code: "socks5_auth_write".to_string(),
                    is_payment_required: false,
                    message: e.to_string(),
                })?;

            let mut auth_rep = [0u8; 2];
            stream
                .read_exact(&mut auth_rep)
                .await
                .map_err(|e| UpstreamError {
                    code: "socks5_auth_read".to_string(),
                    is_payment_required: false,
                    message: e.to_string(),
                })?;
            if auth_rep[1] != 0x00 {
                return Err(UpstreamError {
                    code: "socks5_auth_failed".to_string(),
                    is_payment_required: false,
                    message: "SOCKS5 username/password rejected".to_string(),
                });
            }
        }
        0xFF => {
            return Err(UpstreamError {
                code: "socks5_no_acceptable_method".to_string(),
                is_payment_required: false,
                message: "SOCKS5 server rejected all auth methods".to_string(),
            });
        }
        other => {
            return Err(UpstreamError {
                code: format!("socks5_unsupported_method_{:02x}", other),
                is_payment_required: false,
                message: "unsupported SOCKS5 auth method".to_string(),
            });
        }
    }

    // 3. CONNECT command (always ATYP=0x03 for domains -> remote DNS resolution like socks5h)
    let mut req = Vec::with_capacity(6 + target_host.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00]);
    if let Ok(ip) = target_host.parse::<IpAddr>() {
        match ip {
            IpAddr::V4(v4) => {
                req.push(0x01);
                req.extend_from_slice(&v4.octets());
            }
            IpAddr::V6(v6) => {
                req.push(0x04);
                req.extend_from_slice(&v6.octets());
            }
        }
    } else {
        let host_bytes = target_host.as_bytes();
        if host_bytes.len() > 255 {
            return Err(UpstreamError {
                code: "socks5_host_too_long".to_string(),
                is_payment_required: false,
                message: "target domain > 255 bytes".to_string(),
            });
        }
        req.push(0x03);
        req.push(host_bytes.len() as u8);
        req.extend_from_slice(host_bytes);
    }
    req.extend_from_slice(&target_port.to_be_bytes());
    stream.write_all(&req).await.map_err(|e| UpstreamError {
        code: "socks5_connect_write".to_string(),
        is_payment_required: false,
        message: e.to_string(),
    })?;

    // 4. Read full CONNECT reply including BND.ADDR + BND.PORT
    let mut hdr = [0u8; 4];
    stream
        .read_exact(&mut hdr)
        .await
        .map_err(|e| UpstreamError {
            code: "socks5_connect_read".to_string(),
            is_payment_required: false,
            message: e.to_string(),
        })?;
    if hdr[0] != 0x05 {
        return Err(UpstreamError {
            code: "socks5_bad_reply".to_string(),
            is_payment_required: false,
            message: "invalid SOCKS5 CONNECT reply".to_string(),
        });
    }
    if hdr[1] != 0x00 {
        let desc = match hdr[1] {
            0x01 => "general failure (dead upstream or exhausted quota)",
            0x02 => "connection not allowed by ruleset",
            0x03 => "network unreachable",
            0x04 => "host unreachable",
            0x05 => "connection refused by target",
            0x06 => "TTL expired",
            0x07 => "command not supported",
            0x08 => "address type not supported",
            _ => "unknown SOCKS5 error",
        };
        return Err(UpstreamError {
            code: format!("socks5_rep_{:02x}", hdr[1]),
            is_payment_required: false,
            message: desc.to_string(),
        });
    }

    match hdr[3] {
        0x01 => {
            let mut skip = [0u8; 4 + 2];
            stream.read_exact(&mut skip).await.map_err(|e| UpstreamError {
                code: "socks5_bnd_read".to_string(),
                is_payment_required: false,
                message: e.to_string(),
            })?;
            let _ = Ipv4Addr::from([skip[0], skip[1], skip[2], skip[3]]);
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).await.map_err(|e| UpstreamError {
                code: "socks5_bnd_read".to_string(),
                is_payment_required: false,
                message: e.to_string(),
            })?;
            let mut skip = vec![0u8; len[0] as usize + 2];
            stream.read_exact(&mut skip).await.map_err(|e| UpstreamError {
                code: "socks5_bnd_read".to_string(),
                is_payment_required: false,
                message: e.to_string(),
            })?;
        }
        0x04 => {
            let mut skip = [0u8; 16 + 2];
            stream.read_exact(&mut skip).await.map_err(|e| UpstreamError {
                code: "socks5_bnd_read".to_string(),
                is_payment_required: false,
                message: e.to_string(),
            })?;
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&skip[..16]);
            let _ = Ipv6Addr::from(arr);
        }
        _ => {
            return Err(UpstreamError {
                code: "socks5_bad_atyp".to_string(),
                is_payment_required: false,
                message: "invalid BND.ATYP in SOCKS5 reply".to_string(),
            });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pm_core::models::{ProxyCredentials, ProxyStatus};
    use std::collections::HashSet;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn https_upstream_negotiates_tls_before_sending_auth_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_task = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let n = tokio::time::timeout(Duration::from_secs(2), sock.read(&mut buf))
                .await
                .unwrap()
                .unwrap();
            let received = buf[..n].to_vec();
            let _ = sock.shutdown().await;
            received
        });

        let proxy = CompiledProxy {
            id: "p_https".into(),
            label: "https-test".into(),
            protocol: ProxyProtocol::Https,
            host: addr.ip().to_string(),
            port: addr.port(),
            credentials: Some(ProxyCredentials {
                username: "alice".into(),
                password: "super_secret_password".into(),
            }),
            status: ProxyStatus::Active,
            tags: HashSet::new(),
            banned_domains: HashSet::new(),
            recovering_domains: HashSet::new(),
        };

        let err = match dial_single_upstream(&proxy, "example.com", 443).await {
            Ok(_) => panic!("plain TCP peer must fail TLS handshake"),
            Err(e) => e,
        };
        assert_eq!(err.code, "tls_handshake_failed");

        let received = server_task.await.unwrap();
        assert!(received.len() >= 3);
        assert_eq!(received[0], 0x16, "expected TLS handshake record");
        assert_eq!(received[1], 0x03, "expected TLS major version 0x03");
        let text = String::from_utf8_lossy(&received);
        assert!(!text.contains("CONNECT"));
        assert!(!text.contains("Proxy-Authorization"));
        assert!(!text.contains("super_secret_password"));
    }

    #[tokio::test]
    async fn http_connect_rejects_oversized_response_headers() {
        let (mut client, mut server) = tokio::io::duplex(16 * 1024);
        let server_task = tokio::spawn(async move {
            let mut req_buf = [0u8; 512];
            let _ = server.read(&mut req_buf).await.unwrap();
            let oversized = vec![b'A'; MAX_CONNECT_HEADER_BYTES + 128];
            let _ = server.write_all(&oversized).await;
        });

        let proxy = CompiledProxy {
            id: "p_http".into(),
            label: "http-test".into(),
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".into(),
            port: 8080,
            credentials: None,
            status: ProxyStatus::Active,
            tags: HashSet::new(),
            banned_domains: HashSet::new(),
            recovering_domains: HashSet::new(),
        };

        let err = handshake_http_connect(&mut client, &proxy, "example.com", 443)
            .await
            .unwrap_err();
        assert_eq!(err.code, "http_header_too_large");
        let _ = server_task.await;
    }
}
