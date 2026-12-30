pub mod classify;
pub mod http_connect;
pub mod socks5;
pub mod upstream;

use arc_swap::ArcSwap;
use dashmap::DashMap;
use pm_core::snapshot::RoutingSnapshot;
use socket2::{SockRef, TcpKeepalive};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::copy_bidirectional_with_sizes;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

const RELAY_BUF_SIZE: usize = 16 * 1024;
const TCP_KEEPALIVE_IDLE: Duration = Duration::from_secs(30);
const TCP_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SwapPolicy {
    #[default]
    DrainNewOnly,
    ForceCancel,
}

#[derive(Debug, Default)]
pub struct DataPlaneMetrics {
    pub active_tunnels: AtomicUsize,
    pub tunnels_total: AtomicU64,
    pub bytes_in_total: AtomicU64,
    pub bytes_out_total: AtomicU64,
    pub preflight_failovers_total: AtomicU64,
    pub auth_failures_total: AtomicU64,
    pub tunnel_errors_total: AtomicU64,
    pub dropped_events_total: AtomicU64,
}

#[derive(Debug, Clone)]
pub enum DataPlaneEvent {
    UpstreamSuccess {
        proxy_id: String,
        domain_key: String,
    },
    UpstreamFailure {
        proxy_id: String,
        domain_key: String,
        error_code: String,
        is_payment_required: bool,
    },
    PreflightFailover {
        slot_id: Option<String>,
        domain_key: String,
        selected_proxy_id: String,
        attempt_index: usize,
    },
    DomainCollision {
        slot_id: Option<String>,
        proxy_id: String,
        domain_key: String,
    },
    TrafficClosed {
        proxy_id: String,
        bytes_in: u64,
        bytes_out: u64,
    },
    TunnelError {
        proxy_id: String,
        domain_key: String,
        error_code: String,
    },
}

pub(crate) fn configure_tcp_keepalive(stream: &TcpStream) {
    let keepalive = TcpKeepalive::new()
        .with_time(TCP_KEEPALIVE_IDLE)
        .with_interval(TCP_KEEPALIVE_INTERVAL);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let keepalive = keepalive.with_retries(3);
    if let Err(err) = SockRef::from(stream).set_tcp_keepalive(&keepalive) {
        debug!(error = %err, "failed to configure TCP keepalive");
    }
}

pub(crate) fn emit_dp_event(
    tx: &mpsc::Sender<DataPlaneEvent>,
    metrics: &DataPlaneMetrics,
    ev: DataPlaneEvent,
) {
    if tx.try_send(ev).is_err() {
        metrics.dropped_events_total.fetch_add(1, Ordering::Relaxed);
    }
}

struct TunnelEntry {
    slot_id: Option<String>,
    proxy_id: String,
    domain_key: String,
    cancel: CancellationToken,
}

#[derive(Default)]
pub struct ActiveTunnelRegistry {
    next_id: AtomicU64,
    entries: DashMap<u64, TunnelEntry>,
}

impl ActiveTunnelRegistry {
    pub fn register(
        &self,
        slot_id: Option<String>,
        proxy_id: String,
        domain_key: String,
    ) -> (u64, CancellationToken) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let cancel = CancellationToken::new();
        self.entries.insert(
            id,
            TunnelEntry {
                slot_id,
                proxy_id,
                domain_key,
                cancel: cancel.clone(),
            },
        );
        (id, cancel)
    }

    pub fn unregister(&self, id: u64) {
        self.entries.remove(&id);
    }

    pub fn active_count(&self) -> usize {
        self.entries.len()
    }

    pub fn active_count_for_proxy(&self, proxy_id: &str) -> usize {
        self.entries
            .iter()
            .filter(|e| e.value().proxy_id == proxy_id)
            .count()
    }

    pub fn apply_for_slot(
        &self,
        slot_id: &str,
        only_proxy_id: Option<&str>,
        policy: SwapPolicy,
    ) -> usize {
        if policy == SwapPolicy::DrainNewOnly {
            return 0;
        }
        let mut count = 0usize;
        for entry in self.entries.iter() {
            let v = entry.value();
            if v.slot_id.as_deref() == Some(slot_id)
                && only_proxy_id.map(|p| v.proxy_id == p).unwrap_or(true)
            {
                v.cancel.cancel();
                count += 1;
            }
        }
        count
    }

    pub fn cancel_for_slot(&self, slot_id: &str, only_proxy_id: Option<&str>) -> usize {
        self.apply_for_slot(slot_id, only_proxy_id, SwapPolicy::ForceCancel)
    }

    pub fn apply_for_proxy(&self, proxy_id: &str, policy: SwapPolicy) -> usize {
        if policy == SwapPolicy::DrainNewOnly {
            return 0;
        }
        let mut count = 0usize;
        for entry in self.entries.iter() {
            if entry.value().proxy_id == proxy_id {
                entry.value().cancel.cancel();
                count += 1;
            }
        }
        count
    }

    pub fn cancel_for_proxy(&self, proxy_id: &str) -> usize {
        self.apply_for_proxy(proxy_id, SwapPolicy::ForceCancel)
    }

    pub fn apply_for_proxy_domain(
        &self,
        proxy_id: &str,
        domain_key: &str,
        policy: SwapPolicy,
    ) -> usize {
        if policy == SwapPolicy::DrainNewOnly {
            return 0;
        }
        let mut count = 0usize;
        for entry in self.entries.iter() {
            let v = entry.value();
            if v.proxy_id == proxy_id && v.domain_key == domain_key {
                v.cancel.cancel();
                count += 1;
            }
        }
        count
    }

    pub fn cancel_for_proxy_domain(&self, proxy_id: &str, domain_key: &str) -> usize {
        self.apply_for_proxy_domain(proxy_id, domain_key, SwapPolicy::ForceCancel)
    }

    pub fn cancel_all(&self) {
        for entry in self.entries.iter() {
            entry.value().cancel.cancel();
        }
    }
}

#[derive(Clone)]
pub struct DataPlaneContext {
    pub snapshot: Arc<ArcSwap<RoutingSnapshot>>,
    pub metrics: Arc<DataPlaneMetrics>,
    pub registry: Arc<ActiveTunnelRegistry>,
    pub events_tx: mpsc::Sender<DataPlaneEvent>,
}

pub async fn relay_tunnel(
    mut client: TcpStream,
    mut upstream: upstream::UpstreamStream,
    ctx: DataPlaneContext,
    slot_id: Option<String>,
    proxy_id: String,
    domain_key: String,
) {
    let (tunnel_id, cancel) = ctx
        .registry
        .register(slot_id, proxy_id.clone(), domain_key.clone());
    ctx.metrics.active_tunnels.fetch_add(1, Ordering::Relaxed);
    ctx.metrics.tunnels_total.fetch_add(1, Ordering::Relaxed);

    let result = tokio::select! {
        res = copy_bidirectional_with_sizes(&mut client, &mut upstream, RELAY_BUF_SIZE, RELAY_BUF_SIZE) => Some(res),
        _ = cancel.cancelled() => {
            debug!(tunnel_id, proxy_id = %proxy_id, "tunnel cancelled due to hot-swap or ban");
            None
        }
    };

    ctx.registry.unregister(tunnel_id);
    ctx.metrics.active_tunnels.fetch_sub(1, Ordering::Relaxed);

    match result {
        Some(Ok((out_bytes, in_bytes))) => {
            ctx.metrics
                .bytes_out_total
                .fetch_add(out_bytes, Ordering::Relaxed);
            ctx.metrics
                .bytes_in_total
                .fetch_add(in_bytes, Ordering::Relaxed);
            if out_bytes > 0 || in_bytes > 0 {
                emit_dp_event(
                    &ctx.events_tx,
                    &ctx.metrics,
                    DataPlaneEvent::TrafficClosed {
                        proxy_id,
                        bytes_in: in_bytes,
                        bytes_out: out_bytes,
                    },
                );
            }
        }
        Some(Err(err)) => {
            let error_code = format!("{:?}", err.kind());
            ctx.metrics
                .tunnel_errors_total
                .fetch_add(1, Ordering::Relaxed);
            warn!(
                tunnel_id,
                proxy_id = %proxy_id,
                domain = %domain_key,
                error_code = %error_code,
                error = %err,
                "tunnel relay ended with I/O error"
            );
            emit_dp_event(
                &ctx.events_tx,
                &ctx.metrics,
                DataPlaneEvent::TunnelError {
                    proxy_id,
                    domain_key,
                    error_code,
                },
            );
        }
        None => {}
    }
}

/// Runs the single-port mixed SOCKS5 / HTTP CONNECT listener until `shutdown` is cancelled.
pub async fn run_listener(
    listener: TcpListener,
    ctx: DataPlaneContext,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let addr: SocketAddr = listener.local_addr()?;
    info!(bind = %addr, "Data Plane mixed listener (HTTP CONNECT + SOCKS5) started");

    loop {
        tokio::select! {
            _ = shutdown.cancelled() => {
                info!("Data Plane listener stopping; draining active tunnels");
                ctx.registry.cancel_all();
                break;
            }
            accept = listener.accept() => {
                match accept {
                    Ok((stream, _peer)) => {
                        let _ = stream.set_nodelay(true);
                        configure_tcp_keepalive(&stream);
                        let conn_ctx = ctx.clone();
                        tokio::spawn(async move {
                            dispatch_connection(stream, conn_ctx).await;
                        });
                    }
                    Err(err) => {
                        warn!(error = %err, "Data Plane accept error");
                    }
                }
            }
        }
    }
    Ok(())
}

async fn dispatch_connection(stream: TcpStream, ctx: DataPlaneContext) {
    let mut first = [0u8; 1];
    if let Ok(Ok(1)) =
        tokio::time::timeout(std::time::Duration::from_secs(5), stream.peek(&mut first)).await
    {
        if first[0] == 0x05 {
            socks5::handle_socks5_client(stream, ctx).await;
        } else {
            http_connect::handle_http_client(stream, ctx).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    use pm_core::crypto::{SecretVault, hash_token_bytes};
    use pm_core::models::{FailoverMode, ProxyProtocol, ProxyStatus};
    use pm_core::snapshot::{CompiledProxy, CompiledSlot};
    use std::collections::{HashMap, HashSet};
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Starts a tiny mock TCP echo server that echoes back every chunk prefixed with `tag`.
    async fn start_echo_server(tag: &'static [u8]) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let _ = s.set_nodelay(true);
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    loop {
                        match s.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                let mut out = Vec::with_capacity(tag.len() + n);
                                out.extend_from_slice(tag);
                                out.extend_from_slice(&buf[..n]);
                                if s.write_all(&out).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        addr
    }

    /// Starts a mock HTTP CONNECT upstream proxy (either working or returning a fixed error status like 402).
    async fn start_mock_http_proxy(
        forced_status: Option<&'static str>,
        fixed_target: SocketAddr,
    ) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let _ = client.set_nodelay(true);
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = client.read(&mut buf).await;
                    if let Some(err_resp) = forced_status {
                        let _ = client.write_all(err_resp.as_bytes()).await;
                        return;
                    }
                    if let Ok(mut target) = TcpStream::connect(fixed_target).await {
                        let _ = target.set_nodelay(true);
                        let _ = client
                            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                            .await;
                        let _ =
                            copy_bidirectional_with_sizes(&mut client, &mut target, 16384, 16384)
                                .await;
                    }
                });
            }
        });
        addr
    }

    fn build_test_snapshot(
        slot_id: &str,
        token: &str,
        primary: CompiledProxy,
        backup: Option<CompiledProxy>,
    ) -> RoutingSnapshot {
        let mut proxies = HashMap::new();
        let primary_id = primary.id.clone();
        proxies.insert(primary.id.clone(), primary);
        let mut backup_pool = Vec::new();
        if let Some(b) = backup {
            backup_pool.push(b.id.clone());
            proxies.insert(b.id.clone(), b);
        }
        let mut slots = HashMap::new();
        slots.insert(
            slot_id.to_string(),
            CompiledSlot {
                id: slot_id.to_string(),
                project_id: "p1".to_string(),
                project_slug: "bot_a".to_string(),
                token_hash: hash_token_bytes(token),
                primary_proxy_id: Some(primary_id),
                domain_overrides: HashMap::new(),
                backup_pool,
                failover_mode: FailoverMode::PerDomain,
                pinned: false,
            },
        );
        RoutingSnapshot::from_parts(1, proxies, slots)
    }

    async fn connect_via_http_dp(
        dp_addr: SocketAddr,
        user: &str,
        pass: &str,
        target: &str,
    ) -> TcpStream {
        let mut s = TcpStream::connect(dp_addr).await.unwrap();
        let _ = s.set_nodelay(true);
        let auth = B64.encode(format!("{}:{}", user, pass));
        let req = format!(
            "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Authorization: Basic {auth}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 256];
        let n = s.read(&mut resp).await.unwrap();
        let text = String::from_utf8_lossy(&resp[..n]);
        assert!(
            text.starts_with("HTTP/1.1 200"),
            "unexpected response: {text}"
        );
        s
    }

    #[tokio::test]
    async fn preflight_failover_on_402_and_instant_hotswap_and_latency_slo() {
        let _vault = SecretVault::from_bytes([3u8; 32]);
        let echo_a = start_echo_server(b"A:").await;
        let echo_b = start_echo_server(b"B:").await;

        let bad_402_proxy =
            start_mock_http_proxy(Some("HTTP/1.1 402 Payment Required\r\n\r\n"), echo_a).await;
        let good_proxy_a = start_mock_http_proxy(None, echo_a).await;
        let good_proxy_b = start_mock_http_proxy(None, echo_b).await;

        let make_prx = |id: &str, addr: SocketAddr| CompiledProxy {
            id: id.to_string(),
            label: id.to_string(),
            protocol: ProxyProtocol::Http,
            host: addr.ip().to_string(),
            port: addr.port(),
            credentials: None,
            status: ProxyStatus::Active,
            tags: HashSet::new(),
            banned_domains: HashSet::new(),
            recovering_domains: HashSet::new(),
        };

        // 1. Pre-flight failover test: primary returns 402, backup (good_proxy_a) succeeds transparently!
        let snap = build_test_snapshot(
            "s_bota_test",
            "tok_secret",
            make_prx("p_402", bad_402_proxy),
            Some(make_prx("p_good_a", good_proxy_a)),
        );
        let arc_snap = Arc::new(ArcSwap::from_pointee(snap));
        let metrics = Arc::new(DataPlaneMetrics::default());
        let registry = Arc::new(ActiveTunnelRegistry::default());
        let (tx, mut rx) = mpsc::channel(64);
        let ctx = DataPlaneContext {
            snapshot: arc_snap.clone(),
            metrics: metrics.clone(),
            registry: registry.clone(),
            events_tx: tx,
        };

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dp_addr = listener.local_addr().unwrap();
        let shutdown = CancellationToken::new();
        let dp_task = tokio::spawn(run_listener(listener, ctx, shutdown.clone()));

        let mut s =
            connect_via_http_dp(dp_addr, "s_bota_test", "tok_secret", "api.example.com:443").await;
        s.write_all(b"ping").await.unwrap();
        let mut rbuf = [0u8; 32];
        let n = s.read(&mut rbuf).await.unwrap();
        assert_eq!(&rbuf[..n], b"A:ping");
        assert_eq!(metrics.preflight_failovers_total.load(Ordering::Relaxed), 1);

        // Verify 402 event was reported asynchronously to Control Plane.
        let ev = rx.recv().await.unwrap();
        assert!(matches!(
            ev,
            DataPlaneEvent::UpstreamFailure {
                is_payment_required: true,
                ..
            }
        ));

        // 2. Hot-swap test without restarting client: swap snapshot to good_proxy_b and cancel old tunnel.
        let snap2 = build_test_snapshot(
            "s_bota_test",
            "tok_secret",
            make_prx("p_good_b", good_proxy_b),
            None,
        );
        arc_snap.store(Arc::new(snap2));
        let cancelled = registry.cancel_for_slot("s_bota_test", Some("p_good_a"));
        assert_eq!(cancelled, 1);

        // New request on the SAME slot URL immediately routes to B without restart!
        let mut s2 =
            connect_via_http_dp(dp_addr, "s_bota_test", "tok_secret", "api.example.com:443").await;
        s2.write_all(b"buy").await.unwrap();
        let n2 = s2.read(&mut rbuf).await.unwrap();
        assert_eq!(&rbuf[..n2], b"B:buy");

        // 3. Warm tunnel sub-millisecond latency benchmark (500 round-trips).
        let mut samples_us = Vec::with_capacity(500);
        let payload = [b'X'; 128];
        let mut recv_buf = [0u8; 256];
        for _ in 0..500 {
            let t0 = Instant::now();
            s2.write_all(&payload).await.unwrap();
            let mut got = 0;
            while got < payload.len() + 2 {
                got += s2.read(&mut recv_buf[got..]).await.unwrap();
            }
            samples_us.push(t0.elapsed().as_micros());
        }
        samples_us.sort_unstable();
        let p50 = samples_us[samples_us.len() / 2];
        let p99 = samples_us[(samples_us.len() * 99) / 100];
        println!(
            "[BENCH] Rust Data Plane warm tunnel (through mock HTTP proxy): p50={p50}µs, p99={p99}µs"
        );
        assert!(p50 < 2000, "warm tunnel p50 unexpectedly high: {p50}µs");

        // 4. Cold HTTP CONNECT handshake benchmark (200 iterations).
        let mut cold_http_us = Vec::with_capacity(200);
        for _ in 0..200 {
            let t0 = Instant::now();
            let _c =
                connect_via_http_dp(dp_addr, "s_bota_test", "tok_secret", "api.example.com:443")
                    .await;
            cold_http_us.push(t0.elapsed().as_micros());
        }
        cold_http_us.sort_unstable();
        let cold_p50 = cold_http_us[cold_http_us.len() / 2];
        let cold_p99 = cold_http_us[(cold_http_us.len() * 99) / 100];
        println!(
            "[BENCH] Cold HTTP CONNECT via Data Plane -> mock upstream: p50={cold_p50}µs, p99={cold_p99}µs"
        );

        // 5. SOCKS5 client -> Data Plane -> HTTP upstream cross-protocol translation test!
        let mut s5 = TcpStream::connect(dp_addr).await.unwrap();
        let _ = s5.set_nodelay(true);
        s5.write_all(&[0x05, 0x01, 0x02]).await.unwrap();
        let mut rep = [0u8; 2];
        s5.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep, [0x05, 0x02]);

        let u = b"s_bota_test";
        let p = b"tok_secret";
        let mut auth_msg = vec![0x01, u.len() as u8];
        auth_msg.extend_from_slice(u);
        auth_msg.push(p.len() as u8);
        auth_msg.extend_from_slice(p);
        s5.write_all(&auth_msg).await.unwrap();
        s5.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep, [0x01, 0x00]);

        // Connect to Telegram DC IPv4 (149.154.167.51:443) via SOCKS5 -> translated to HTTP upstream B!
        s5.write_all(&[0x05, 0x01, 0x00, 0x01, 149, 154, 167, 51, 0x01, 0xBB])
            .await
            .unwrap();
        let mut c_rep = [0u8; 10];
        s5.read_exact(&mut c_rep).await.unwrap();
        assert_eq!(c_rep[1], 0x00);

        s5.write_all(b"mtproto").await.unwrap();
        let n5 = s5.read(&mut rbuf).await.unwrap();
        assert_eq!(&rbuf[..n5], b"B:mtproto");

        shutdown.cancel();
        let _ = dp_task.await;
    }

    #[test]
    fn swap_policy_drain_new_only_keeps_active_tunnels_alive() {
        let registry = ActiveTunnelRegistry::default();
        let (_id, cancel) = registry.register(Some("s1".into()), "p1".into(), "example.com".into());

        assert_eq!(
            registry.apply_for_slot("s1", Some("p1"), SwapPolicy::DrainNewOnly),
            0
        );
        assert_eq!(registry.apply_for_proxy("p1", SwapPolicy::DrainNewOnly), 0);
        assert_eq!(
            registry.apply_for_proxy_domain("p1", "example.com", SwapPolicy::DrainNewOnly),
            0
        );
        assert!(!cancel.is_cancelled());

        assert_eq!(
            registry.apply_for_slot("s1", Some("p1"), SwapPolicy::ForceCancel),
            1
        );
        assert!(cancel.is_cancelled());
    }

    #[tokio::test]
    async fn relay_tunnel_reports_io_error_instead_of_swallowing() {
        let client_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client_listener.local_addr().unwrap();
        let upstream_addr = upstream_listener.local_addr().unwrap();

        let (client_in, upstream_in, mut peer_client, peer_upstream) = tokio::join!(
            async { TcpStream::connect(client_addr).await.unwrap() },
            async { TcpStream::connect(upstream_addr).await.unwrap() },
            async { client_listener.accept().await.unwrap().0 },
            async { upstream_listener.accept().await.unwrap().0 },
        );

        let _ = SockRef::from(&peer_upstream).set_linger(Some(Duration::ZERO));
        drop(peer_upstream);
        let _ = peer_client.write_all(b"hello").await;

        let metrics = Arc::new(DataPlaneMetrics::default());
        let (tx, mut rx) = mpsc::channel(8);
        let ctx = DataPlaneContext {
            snapshot: Arc::new(ArcSwap::from_pointee(RoutingSnapshot::default())),
            metrics: metrics.clone(),
            registry: Arc::new(ActiveTunnelRegistry::default()),
            events_tx: tx,
        };

        relay_tunnel(
            client_in,
            upstream::UpstreamStream::Tcp(upstream_in),
            ctx,
            Some("s1".into()),
            "p1".into(),
            "api.example.com".into(),
        )
        .await;

        assert_eq!(metrics.tunnel_errors_total.load(Ordering::Relaxed), 1);
        let ev = rx.recv().await.unwrap();
        assert!(matches!(
            ev,
            DataPlaneEvent::TunnelError {
                proxy_id,
                domain_key,
                ..
            } if proxy_id == "p1" && domain_key == "api.example.com"
        ));
        drop(peer_client);
    }
}
