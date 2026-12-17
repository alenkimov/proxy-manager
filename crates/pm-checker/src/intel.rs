use crate::probe::build_reqwest_client_for_proxy;
use anyhow::Result;
use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use pm_core::db::RawProxyRecord;
use pm_core::models::ProxyIntelView;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{info, warn};

const IPSUM_URL: &str = "https://raw.githubusercontent.com/stamparm/ipsum/master/ipsum.txt";
const X4B_DATACENTER_IPV4_URL: &str =
    "https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/datacenter/ipv4.txt";
const X4B_VPN_IPV4_URL: &str =
    "https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/vpn/ipv4.txt";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedsStatus {
    pub mmdb_city_loaded: bool,
    pub mmdb_asn_loaded: bool,
    pub ipsum_entries: usize,
    pub vpn_cidrs: usize,
    pub datacenter_cidrs: usize,
    pub last_updated: Option<DateTime<Utc>>,
}

#[derive(Default)]
struct OfflineLists {
    ipsum_scores: HashMap<Ipv4Addr, u8>,
    vpn_cidrs: Vec<(u32, u32)>,
    datacenter_cidrs: Vec<(u32, u32)>,
    last_updated: Option<DateTime<Utc>>,
}

pub struct OfflineIntelEngine {
    feeds_dir: PathBuf,
    city_mmdb: RwLock<Option<Arc<maxminddb::Reader<maxminddb::Mmap>>>>,
    asn_mmdb: RwLock<Option<Arc<maxminddb::Reader<maxminddb::Mmap>>>>,
    lists: RwLock<OfflineLists>,
    direct_http: reqwest::Client,
}

impl OfflineIntelEngine {
    pub fn load(data_dir: &Path) -> Self {
        let feeds_dir = data_dir.join("feeds");
        let _ = std::fs::create_dir_all(&feeds_dir);
        let direct_http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent("proxy-manager/0.1")
            .build()
            .expect("failed to build direct reqwest client");

        let engine = Self {
            feeds_dir,
            city_mmdb: RwLock::new(None),
            asn_mmdb: RwLock::new(None),
            lists: RwLock::new(OfflineLists::default()),
            direct_http,
        };
        engine.reload_from_disk();
        engine
    }

    pub fn reload_from_disk(&self) {
        let city_path = self.feeds_dir.join("GeoLite2-City.mmdb");
        if city_path.exists() {
            match maxminddb::Reader::open_mmap(&city_path) {
                Ok(reader) => {
                    *self.city_mmdb.write() = Some(Arc::new(reader));
                    info!(path = %city_path.display(), "Loaded mmap GeoLite2-City.mmdb");
                }
                Err(e) => warn!(error = %e, "Failed to mmap GeoLite2-City.mmdb"),
            }
        }

        let asn_path = self.feeds_dir.join("GeoLite2-ASN.mmdb");
        if asn_path.exists() {
            match maxminddb::Reader::open_mmap(&asn_path) {
                Ok(reader) => {
                    *self.asn_mmdb.write() = Some(Arc::new(reader));
                    info!(path = %asn_path.display(), "Loaded mmap GeoLite2-ASN.mmdb");
                }
                Err(e) => warn!(error = %e, "Failed to mmap GeoLite2-ASN.mmdb"),
            }
        }

        let mut lists = OfflineLists::default();
        if let Ok(text) = std::fs::read_to_string(self.feeds_dir.join("ipsum.txt")) {
            lists.ipsum_scores = parse_ipsum(&text);
            lists.last_updated = Some(Utc::now());
        }
        if let Ok(text) = std::fs::read_to_string(self.feeds_dir.join("x4b_vpn.txt")) {
            lists.vpn_cidrs = parse_cidrs(&text);
            lists.last_updated = Some(Utc::now());
        }
        if let Ok(text) = std::fs::read_to_string(self.feeds_dir.join("x4b_dc.txt")) {
            lists.datacenter_cidrs = parse_cidrs(&text);
            lists.last_updated = Some(Utc::now());
        }
        *self.lists.write() = lists;
    }

    /// Downloads fresh offline IP-purity lists (`stamparm/ipsum`, `X4BNet/lists_vpn`) into `<data_dir>/feeds/`.
    pub async fn refresh_offline_feeds(&self) -> Result<FeedsStatus> {
        let _ = std::fs::create_dir_all(&self.feeds_dir);

        if let Ok(resp) = self.direct_http.get(IPSUM_URL).send().await {
            if resp.status().is_success() {
                if let Ok(body) = resp.text().await {
                    let _ = std::fs::write(self.feeds_dir.join("ipsum.txt"), &body);
                }
            }
        }
        if let Ok(resp) = self.direct_http.get(X4B_VPN_IPV4_URL).send().await {
            if resp.status().is_success() {
                if let Ok(body) = resp.text().await {
                    let _ = std::fs::write(self.feeds_dir.join("x4b_vpn.txt"), &body);
                }
            }
        }
        if let Ok(resp) = self.direct_http.get(X4B_DATACENTER_IPV4_URL).send().await {
            if resp.status().is_success() {
                if let Ok(body) = resp.text().await {
                    let _ = std::fs::write(self.feeds_dir.join("x4b_dc.txt"), &body);
                }
            }
        }

        self.reload_from_disk();
        Ok(self.status())
    }

    pub fn status(&self) -> FeedsStatus {
        let l = self.lists.read();
        FeedsStatus {
            mmdb_city_loaded: self.city_mmdb.read().is_some(),
            mmdb_asn_loaded: self.asn_mmdb.read().is_some(),
            ipsum_entries: l.ipsum_scores.len(),
            vpn_cidrs: l.vpn_cidrs.len(),
            datacenter_cidrs: l.datacenter_cidrs.len(),
            last_updated: l.last_updated,
        }
    }

    /// Tier 1: resolves exit IP via proxy (1 light request) + enriches locally with mmap MMDB and offline blocklists.
    pub async fn run_tier1_intel(
        &self,
        raw: &RawProxyRecord,
        connect_ms: Option<i64>,
        dns_ok: bool,
    ) -> ProxyIntelView {
        let mut intel = ProxyIntelView {
            exit_ip: None,
            country_code: None,
            country_name: None,
            city: None,
            asn: None,
            asn_org: None,
            ip_type: None,
            fraud_score: None,
            blocklist_hits: Vec::new(),
            ping_ms: None,
            connect_ms,
            dns_ok,
            last_error: None,
            checked_at: Utc::now(),
        };

        let client = match build_reqwest_client_for_proxy(raw, Duration::from_secs(12)) {
            Ok(c) => c,
            Err(e) => {
                intel.last_error = Some(e.to_string());
                return intel;
            }
        };

        // Try ipwho.is first (returns IP + Geo + ASN in 1 call), fall back to api.ipify.org if rate-limited.
        let t0 = Instant::now();
        let mut fetched_geo = false;

        if let Ok(resp) = client.get("https://ipwho.is/").send().await {
            if resp.status().is_success() {
                if let Ok(data) = resp.json::<IpWhoResponse>().await {
                    if data.success.unwrap_or(false) {
                        intel.ping_ms = Some(t0.elapsed().as_millis() as i64);
                        intel.exit_ip = data.ip;
                        intel.country_code = data.country_code;
                        intel.country_name = data.country;
                        intel.city = data.city;
                        if let Some(conn) = data.connection {
                            intel.asn = conn.asn;
                            intel.asn_org = conn.org.or(conn.isp);
                        }
                        fetched_geo = true;
                    }
                }
            }
        }

        if !fetched_geo {
            let t1 = Instant::now();
            if let Ok(resp) = client
                .get("https://api.ipify.org?format=json")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(data) = resp.json::<IpifyResponse>().await {
                        intel.ping_ms = Some(t1.elapsed().as_millis() as i64);
                        intel.exit_ip = Some(data.ip);
                    }
                }
            }
        }

        // Expose offline enrichment cleanly so stored proxies can be recomputed instantly after feed updates.
        if let Some(ref ip_str) = intel.exit_ip.clone() {
            self.enrich_offline(&mut intel, ip_str);
        }

        intel
    }

    pub fn enrich_existing_intel(&self, intel: &mut ProxyIntelView) {
        if let Some(ref ip_str) = intel.exit_ip.clone() {
            // Reset offline-derived fields before recomputing against fresh feeds
            intel.ip_type = None;
            intel.fraud_score = None;
            intel.blocklist_hits.clear();
            self.enrich_offline(intel, ip_str);
        }
    }

    /// Lightweight exit IP lookup used during mobile IP rotation polling.
    pub async fn fetch_exit_ip_only(&self, raw: &RawProxyRecord) -> Option<String> {
        let client = build_reqwest_client_for_proxy(raw, Duration::from_secs(10)).ok()?;
        if let Ok(resp) = client
            .get("https://api.ipify.org?format=json")
            .send()
            .await
        {
            if let Ok(data) = resp.json::<IpifyResponse>().await {
                return Some(data.ip);
            }
        }
        if let Ok(resp) = client.get("https://ipwho.is/").send().await {
            if let Ok(data) = resp.json::<IpWhoResponse>().await {
                return data.ip;
            }
        }
        None
    }

    /// Tier 2 (Passive on-demand): queries `ipapi.is` DIRECTLY from Control Plane (never via proxy!)
    /// to obtain rich fraud/proxy/datacenter/abuser flags without burning the proxy IP.
    pub async fn run_tier2_passive_fraud(&self, intel: &mut ProxyIntelView) -> Result<()> {
        let Some(ref ip) = intel.exit_ip else {
            return Ok(());
        };
        let url = format!("https://api.ipapi.is/?q={}", ip);
        let resp = self.direct_http.get(&url).send().await?;
        if !resp.status().is_success() {
            return Ok(());
        }
        let body: serde_json::Value = resp.json().await?;
        let mut score = intel.fraud_score.unwrap_or(0) as i32;
        let mut hits: HashSet<String> = intel.blocklist_hits.iter().cloned().collect();

        if body.get("is_abuser").and_then(|v| v.as_bool()) == Some(true) {
            score += 35;
            hits.insert("ipapi:abuser".to_string());
        }
        if body.get("is_vpn").and_then(|v| v.as_bool()) == Some(true) {
            score += 25;
            hits.insert("ipapi:vpn".to_string());
        }
        if body.get("is_proxy").and_then(|v| v.as_bool()) == Some(true) {
            score += 25;
            hits.insert("ipapi:proxy".to_string());
        }
        if body.get("is_tor").and_then(|v| v.as_bool()) == Some(true) {
            score += 50;
            hits.insert("ipapi:tor".to_string());
        }
        if body.get("is_datacenter").and_then(|v| v.as_bool()) == Some(true) {
            intel.ip_type = Some("hosting".to_string());
            score += 15;
            hits.insert("ipapi:datacenter".to_string());
        } else if body.get("is_mobile").and_then(|v| v.as_bool()) == Some(true) {
            intel.ip_type = Some("mobile".to_string());
        } else {
            intel.ip_type = Some("isp".to_string());
        }

        if let Some(asn_obj) = body.get("asn") {
            if intel.asn.is_none() {
                intel.asn = asn_obj
                    .get("asn")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
            }
            if intel.asn_org.is_none() {
                intel.asn_org = asn_obj
                    .get("org")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
            }
        }

        intel.fraud_score = Some(score.clamp(0, 100) as u8);
        intel.blocklist_hits = hits.into_iter().collect();
        intel.blocklist_hits.sort();
        intel.checked_at = Utc::now();
        Ok(())
    }

    fn enrich_offline(&self, intel: &mut ProxyIntelView, ip_str: &str) {
        let Ok(ip) = ip_str.parse::<IpAddr>() else {
            return;
        };

        // 1. Offline mmap GeoLite2-City lookup (< 1 µs)
        if let Some(reader) = self.city_mmdb.read().clone() {
            if let Ok(city) = reader.lookup::<maxminddb::geoip2::City>(ip) {
                if intel.country_code.is_none() {
                    intel.country_code = city
                        .country
                        .as_ref()
                        .and_then(|c| c.iso_code)
                        .map(str::to_string);
                }
                if intel.country_name.is_none() {
                    intel.country_name = city
                        .country
                        .as_ref()
                        .and_then(|c| c.names.as_ref())
                        .and_then(|n| n.get("en"))
                        .map(|s| (*s).to_string());
                }
                if intel.city.is_none() {
                    intel.city = city
                        .city
                        .as_ref()
                        .and_then(|c| c.names.as_ref())
                        .and_then(|n| n.get("en"))
                        .map(|s| (*s).to_string());
                }
            }
        }

        // 2. Offline mmap GeoLite2-ASN lookup (< 1 µs)
        if let Some(reader) = self.asn_mmdb.read().clone() {
            if let Ok(asn) = reader.lookup::<maxminddb::geoip2::Asn>(ip) {
                if intel.asn.is_none() {
                    intel.asn = asn.autonomous_system_number;
                }
                if intel.asn_org.is_none() {
                    intel.asn_org = asn.autonomous_system_organization.map(str::to_string);
                }
            }
        }

        // 3. Offline purity check against ipsum + X4BNet VPN/Datacenter CIDRs
        let mut score: u8 = 0;
        let mut hits = Vec::new();
        if let IpAddr::V4(v4) = ip {
            let v4_u32 = u32::from(v4);
            let l = self.lists.read();
            if let Some(&level) = l.ipsum_scores.get(&v4) {
                score = score.saturating_add((level.saturating_mul(15)).min(60));
                hits.push(format!("ipsum:lvl{level}"));
            }
            if cidr_contains(&l.vpn_cidrs, v4_u32) {
                score = score.saturating_add(30);
                hits.push("x4b:vpn".to_string());
            }
            if cidr_contains(&l.datacenter_cidrs, v4_u32) {
                score = score.saturating_add(15);
                hits.push("x4b:datacenter".to_string());
                if intel.ip_type.is_none() {
                    intel.ip_type = Some("hosting".to_string());
                }
            }
        }

        if intel.ip_type.is_none() {
            if let Some(ref org) = intel.asn_org {
                let lower = org.to_ascii_lowercase();
                if lower.contains("hetzner")
                    || lower.contains("ovh")
                    || lower.contains("digitalocean")
                    || lower.contains("amazon")
                    || lower.contains("google cloud")
                    || lower.contains("vultr")
                    || lower.contains("linode")
                    || lower.contains("datacamp")
                    || lower.contains("hosting")
                    || lower.contains("cloud")
                    || lower.contains("server")
                    || lower.contains("colo")
                    || lower.contains("vps")
                    || lower.contains("dedicated")
                    || lower.contains("m247")
                    || lower.contains("choopa")
                    || lower.contains("securelink")
                    || lower.contains("digital network")
                    || lower.contains("pfcloud")
                    || lower.contains("datacenter")
                {
                    intel.ip_type = Some("hosting".to_string());
                    score = score.saturating_add(15);
                } else if lower.contains("mobile")
                    || lower.contains("cellular")
                    || lower.contains("t-mobile")
                    || lower.contains("vodafone")
                    || lower.contains("lte")
                {
                    intel.ip_type = Some("mobile".to_string());
                } else {
                    intel.ip_type = Some("isp".to_string());
                }
            }
        }

        intel.fraud_score = Some(score.min(100));
        intel.blocklist_hits = hits;
    }
}

#[derive(Deserialize)]
struct IpWhoResponse {
    success: Option<bool>,
    ip: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    city: Option<String>,
    connection: Option<IpWhoConnection>,
}

#[derive(Deserialize)]
struct IpWhoConnection {
    asn: Option<u32>,
    org: Option<String>,
    isp: Option<String>,
}

#[derive(Deserialize)]
struct IpifyResponse {
    ip: String,
}

fn parse_ipsum(text: &str) -> HashMap<Ipv4Addr, u8> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut parts = t.split_whitespace();
        if let (Some(ip_s), Some(lvl_s)) = (parts.next(), parts.next()) {
            if let (Ok(ip), Ok(lvl)) = (ip_s.parse::<Ipv4Addr>(), lvl_s.parse::<u8>()) {
                if lvl >= 2 {
                    map.insert(ip, lvl);
                }
            }
        }
    }
    map
}

fn parse_cidrs(text: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((ip_s, pfx_s)) = t.split_once('/') {
            if let (Ok(ip), Ok(pfx)) = (ip_s.parse::<Ipv4Addr>(), pfx_s.parse::<u8>()) {
                if pfx <= 32 {
                    let mask = if pfx == 0 { 0 } else { !0u32 << (32 - pfx) };
                    out.push((u32::from(ip) & mask, mask));
                }
            }
        } else if let Ok(ip) = t.parse::<Ipv4Addr>() {
            out.push((u32::from(ip), !0u32));
        }
    }
    out
}

fn cidr_contains(cidrs: &[(u32, u32)], ip: u32) -> bool {
    cidrs.iter().any(|&(net, mask)| (ip & mask) == net)
}
