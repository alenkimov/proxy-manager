use pm_core::db::RawProxyRecord;
use pm_core::models::{ProxyProtocol, ProxyStatus};
use pm_core::parser::format_proxy_url;
use pm_core::snapshot::CompiledProxy;
use pm_dataplane::upstream::dial_single_upstream;
use std::collections::HashSet;
use std::time::{Duration, Instant};

const STEP_TIMEOUT: Duration = Duration::from_secs(6);
const TEST_DEADLINE: Duration = Duration::from_secs(12);
const DEFAULT_PROBE_HOST: &str = "example.com";
const DEFAULT_PROBE_PORT: u16 = 443;

#[derive(Debug, Clone)]
pub struct Tier0ProbeResult {
    pub ok: bool,
    pub connect_ms: Option<i64>,
    pub dns_ok: bool,
    pub is_payment_required: bool,
    pub error: Option<String>,
}

/// Honest end-to-end Tier 0 probe (inspired by ShardBrowser `probe_inner`):
/// Performs real TCP -> Auth -> CONNECT `example.com:443` (ATYP=0x03 domain name -> remote DNS)
/// under a strict double timeout (`STEP_TIMEOUT = 6s`, `TEST_DEADLINE = 12s`).
/// Consumes 0 external API quota and does not touch user target sites.
pub async fn run_tier0_probe(raw: &RawProxyRecord) -> Tier0ProbeResult {
    let compiled = CompiledProxy {
        id: raw.id.clone(),
        label: raw.label.clone(),
        protocol: raw.protocol,
        host: raw.host.clone(),
        port: raw.port,
        credentials: raw.credentials.clone(),
        status: raw.status,
        tags: HashSet::new(),
        banned_domains: HashSet::new(),
        recovering_domains: HashSet::new(),
    };

    let t0 = Instant::now();
    let res = tokio::time::timeout(
        TEST_DEADLINE,
        tokio::time::timeout(
            STEP_TIMEOUT,
            dial_single_upstream(&compiled, DEFAULT_PROBE_HOST, DEFAULT_PROBE_PORT),
        ),
    )
    .await;

    match res {
        Ok(Ok(Ok(_stream))) => Tier0ProbeResult {
            ok: true,
            connect_ms: Some(t0.elapsed().as_millis() as i64),
            dns_ok: true,
            is_payment_required: false,
            error: None,
        },
        Ok(Ok(Err(err))) => Tier0ProbeResult {
            ok: false,
            connect_ms: None,
            dns_ok: false,
            is_payment_required: err.is_payment_required,
            error: Some(err.to_string()),
        },
        Ok(Err(_)) | Err(_) => Tier0ProbeResult {
            ok: false,
            connect_ms: None,
            dns_ok: false,
            is_payment_required: false,
            error: Some("probe_timeout: upstream exceeded 6s/12s deadline".to_string()),
        },
    }
}

#[derive(Debug, Clone)]
pub struct DomainProbeResult {
    pub domain: String,
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: Option<f64>,
    pub error: Option<String>,
}

/// Tier 3 on-demand domain reachability probe (HEAD/GET to a target domain through the proxy).
pub async fn run_tier3_domain_probe(raw: &RawProxyRecord, domain: &str) -> DomainProbeResult {
    let client = match build_reqwest_client_for_proxy(raw, Duration::from_secs(10)) {
        Ok(c) => c,
        Err(e) => {
            return DomainProbeResult {
                domain: domain.to_string(),
                ok: false,
                status_code: None,
                latency_ms: None,
                error: Some(e.to_string()),
            };
        }
    };

    let url = if domain.starts_with("http://") || domain.starts_with("https://") {
        domain.to_string()
    } else {
        format!("https://{}/", domain)
    };

    let t0 = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let ok = status != 403 && status != 429 && status != 402 && status < 500;
            DomainProbeResult {
                domain: domain.to_string(),
                ok,
                status_code: Some(status),
                latency_ms: Some(ms),
                error: if ok {
                    None
                } else {
                    Some(format!("http_{status}"))
                },
            }
        }
        Err(e) => DomainProbeResult {
            domain: domain.to_string(),
            ok: false,
            status_code: None,
            latency_ms: None,
            error: Some(e.to_string()),
        },
    }
}

pub fn build_reqwest_client_for_proxy(
    raw: &RawProxyRecord,
    timeout: Duration,
) -> anyhow::Result<reqwest::Client> {
    // Use socks5h:// inside reqwest so DNS resolves remotely on SOCKS5 proxies.
    let mut url = format_proxy_url(
        raw.protocol,
        &raw.host,
        raw.port,
        raw.credentials.as_ref().map(|c| c.username.as_str()),
        raw.credentials.as_ref().map(|c| c.password.as_str()),
    );
    if raw.protocol == ProxyProtocol::Socks5 {
        url = url.replacen("socks5://", "socks5h://", 1);
    }
    let proxy = reqwest::Proxy::all(&url)?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .connect_timeout(STEP_TIMEOUT)
        .timeout(timeout)
        .user_agent("proxy-manager-checker/0.1")
        .build()?;
    Ok(client)
}

pub fn status_from_probe(probe: &Tier0ProbeResult) -> ProxyStatus {
    if probe.is_payment_required {
        ProxyStatus::PaymentRequired
    } else if probe.ok {
        ProxyStatus::Active
    } else {
        ProxyStatus::Degraded
    }
}
