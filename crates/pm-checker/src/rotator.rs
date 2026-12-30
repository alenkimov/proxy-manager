use crate::intel::OfflineIntelEngine;
use anyhow::{Result, bail};
use chrono::Utc;
use pm_core::db::RawProxyRecord;
use serde::Serialize;
use std::net::IpAddr;
use std::time::Duration;
use tokio::net::lookup_host;
use url::Url;

#[derive(Debug, Clone, Serialize)]
pub struct RotationReport {
    pub proxy_id: String,
    pub webhook_status: u16,
    pub before_ip: Option<String>,
    pub after_ip: Option<String>,
    pub ip_changed: bool,
    pub poll_attempts: usize,
}

/// Validates a mobile rotation webhook URL with strict SSRF protection:
/// blocks loopback (`127.0.0.0/8`, `::1`), cloud metadata (`169.254.0.0/16`),
/// and RFC1918 private networks unless `allow_private` is explicitly enabled (e.g. local 4G dongle).
pub async fn validate_rotation_url_ssrf(raw_url: &str, allow_private: bool) -> Result<Url> {
    let parsed = Url::parse(raw_url.trim())?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => bail!("rotation URL scheme '{other}' is not allowed (only http/https)"),
    }
    let Some(host) = parsed.host_str() else {
        bail!("rotation URL missing host");
    };
    let port = parsed.port_or_known_default().unwrap_or(80);

    let addrs = lookup_host((host, port)).await?;
    let mut resolved_any = false;
    for sock in addrs {
        resolved_any = true;
        let ip = sock.ip();
        if is_forbidden_ssrf_ip(ip, allow_private) {
            bail!("SSRF blocked: rotation URL resolves to forbidden address {ip}");
        }
    }
    if !resolved_any {
        bail!("rotation URL host '{host}' did not resolve");
    }
    Ok(parsed)
}

pub fn is_forbidden_ssrf_ip(ip: IpAddr, allow_private: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() || v4.is_multicast() {
                return true;
            }
            if !allow_private && (v4.is_private() || is_cgnat_v4(v4)) {
                return true;
            }
            false
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() {
                return true;
            }
            // Block IPv4-mapped IPv6 addresses pointing to loopback/link-local/private.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ssrf_ip(IpAddr::V4(v4), allow_private);
            }
            let seg0 = v6.segments()[0];
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            let is_ula = (seg0 & 0xfe00) == 0xfc00;
            is_link_local || (!allow_private && is_ula)
        }
    }
}

fn is_cgnat_v4(v4: std::net::Ipv4Addr) -> bool {
    let o = v4.octets();
    o[0] == 100 && (o[1] & 0b1100_0000) == 64
}

/// Mobile IP rotation flow (hardened ShardBrowser pattern):
/// 1. Enforces cooldown (`rotation_cooldown_sec`)
/// 2. Validates `rotation_url` with SSRF guard
/// 3. Sends direct `.no_proxy()` HTTP GET (8s connect / 20s timeout, NO retries)
/// 4. Polls exit IP up to 8 times every 3 seconds (~24s) until `after_ip != before_ip`
pub async fn rotate_mobile_ip(
    raw: &RawProxyRecord,
    before_ip: Option<String>,
    intel_engine: &OfflineIntelEngine,
    allow_private: bool,
) -> Result<RotationReport> {
    let Some(ref rot_url) = raw.rotation_url else {
        bail!("proxy {} has no rotation_url configured", raw.id);
    };

    if let Some(last) = raw.last_rotated_at {
        let elapsed = (Utc::now() - last).num_seconds();
        if elapsed < raw.rotation_cooldown_sec {
            let wait = raw.rotation_cooldown_sec - elapsed;
            bail!("rotation cooldown active ({wait}s remaining)");
        }
    }

    let validated = validate_rotation_url_ssrf(rot_url, allow_private).await?;
    let direct = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent("proxy-manager-rotator/0.1")
        .build()?;

    let resp = direct.get(validated).send().await?;
    let webhook_status = resp.status().as_u16();
    if !resp.status().is_success() {
        bail!("rotation webhook returned HTTP {webhook_status}");
    }

    let mut after_ip = None;
    let mut ip_changed = false;
    let mut poll_attempts = 0usize;

    for attempt in 1..=8 {
        poll_attempts = attempt;
        tokio::time::sleep(Duration::from_secs(3)).await;
        if let Some(cur_ip) = intel_engine.fetch_exit_ip_only(raw).await {
            after_ip = Some(cur_ip.clone());
            if before_ip.as_deref() != Some(cur_ip.as_str()) {
                ip_changed = true;
                break;
            }
        }
    }

    Ok(RotationReport {
        proxy_id: raw.id.clone(),
        webhook_status,
        before_ip,
        after_ip,
        ip_changed,
        poll_attempts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn ssrf_blocks_loopback_metadata_and_private_ips() {
        assert!(is_forbidden_ssrf_ip(
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            false
        ));
        assert!(is_forbidden_ssrf_ip(
            IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
            true
        ));
        assert!(is_forbidden_ssrf_ip(
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            false
        ));
        assert!(!is_forbidden_ssrf_ip(
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            true
        ));
        assert!(!is_forbidden_ssrf_ip(
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            false
        ));
    }
}
