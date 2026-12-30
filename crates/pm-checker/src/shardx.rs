use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use pm_core::db::ProviderProxySyncItem;
use pm_core::models::{ProxyKind, ProxyProtocol, ProxyProviderMeta};
use pm_core::parser::{ParsedProxyLine, compute_endpoint_fingerprint};
use pm_core::provider::{ProviderBalance, ProviderCapabilities, ProxyProviderAdapter};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{debug, warn};

pub const SHARDX_API_BASE: &str = "https://user-api.shardx.com";

pub const VALID_P0F_SIGNATURES: &[&str] = &["win11", "win10", "macos", "ios", "android", "linux"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXMe {
    pub email: String,
    pub active_orders: i64,
    /// Balance in USD cents (e.g. 1250 = $12.50).
    pub wallet_balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXOrderSummary {
    pub order_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub cycle_id: i64,
    pub cycle_name: String,
    pub expires_at: Option<String>,
    pub auto_renewal: Option<bool>,
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXOrderDetail {
    pub order_id: i64,
    pub product_name: String,
    pub cycle_name: String,
    #[serde(default)]
    pub quantity: i64,
    #[serde(default)]
    pub price_paid: i64,
    #[serde(default)]
    pub addons_price_paid: i64,
    #[serde(default)]
    pub p0f_slots_available: i64,
    #[serde(default)]
    pub p0f_slots_used: i64,
    #[serde(default)]
    pub renewal_quantity: i64,
    #[serde(default)]
    pub renewal_price: i64,
    #[serde(default)]
    pub status: String,
    pub created_at: Option<String>,
    pub expires_at: Option<String>,
    pub auto_renewal: Option<bool>,
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXActiveProxy {
    pub ip: String,
    pub username: String,
    pub password: String,
    pub http_port: u16,
    pub socks_port: u16,
    pub until: String,
    pub status: String,
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXResidentialTraffic {
    /// "standart" | "premium" | "unlimited"
    pub proxy_type: String,
    pub total_bytes: i64,
    pub remain_bytes: i64,
    pub spent_bytes: i64,
}

/// Sanitized snapshot stored in `providers.balance_cache` (NEVER contains API keys or proxy passwords).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardXCachedState {
    pub email: String,
    pub wallet_balance_cents: i64,
    pub active_orders_count: i64,
    pub orders: Vec<ShardXOrderDetail>,
    pub residential: Vec<ShardXResidentialTraffic>,
    pub upcoming_auto_renewal_cents: i64,
    #[serde(default)]
    pub due_72h_auto_renewal_cents: i64,
    pub synced_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct OrdersListResp {
    #[serde(default)]
    orders: Vec<ShardXOrderSummary>,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OrderDetailResp {
    order: ShardXOrderDetail,
}

#[derive(Debug, Deserialize)]
struct ActiveProxiesResp {
    #[serde(default)]
    data: Vec<ShardXActiveProxy>,
    order_tag: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ResidentialProfileResp {
    #[serde(default)]
    data: i64,
    #[serde(default)]
    data_remain: i64,
    #[serde(default)]
    data_spent: i64,
}

#[derive(Debug, Deserialize)]
struct ApiMessageResp {
    #[serde(default)]
    message: String,
}

#[derive(Clone)]
pub struct ShardXClient {
    http: Client,
    api_key: String,
    base_url: String,
    preferred_protocol: ProxyProtocol,
}

impl std::fmt::Debug for ShardXClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShardXClient")
            .field("base_url", &self.base_url)
            .field("preferred_protocol", &self.preferred_protocol)
            .field("api_key", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug)]
pub struct ShardXSyncBatch {
    pub state: ShardXCachedState,
    pub items: Vec<ProviderProxySyncItem>,
    pub failed_order_ids: std::collections::HashSet<i64>,
}

impl ShardXClient {
    pub fn new(api_key: String, preferred_protocol: ProxyProtocol) -> Result<Self> {
        Self::with_base_url(api_key, preferred_protocol, SHARDX_API_BASE.to_string())
    }

    pub fn with_base_url(
        api_key: String,
        preferred_protocol: ProxyProtocol,
        base_url: String,
    ) -> Result<Self> {
        let trimmed = api_key.trim().to_string();
        if trimmed.is_empty() {
            bail!("ShardX API key cannot be empty");
        }
        let http = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .user_agent(concat!("proxy-manager/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("failed to build ShardX HTTP client")?;
        Ok(Self {
            http,
            api_key: trimmed,
            base_url: base_url.trim_end_matches('/').to_string(),
            preferred_protocol,
        })
    }

    async fn parse_error(status: reqwest::StatusCode, body: &str) -> anyhow::Error {
        if let Ok(parsed) = serde_json::from_str::<ApiMessageResp>(body)
            && !parsed.message.is_empty()
        {
            return anyhow::anyhow!("ShardX API HTTP {}: {}", status.as_u16(), parsed.message);
        }
        let snippet: String = body.chars().take(180).collect();
        anyhow::anyhow!("ShardX API HTTP {}: {}", status.as_u16(), snippet)
    }

    async fn send_checked(&self, req: reqwest::RequestBuilder, ctx: &str) -> Result<String> {
        let resp = req
            .bearer_auth(&self.api_key)
            .send()
            .await
            .with_context(|| ctx.to_string())?;
        let status = resp.status();
        let body = resp
            .text()
            .await
            .with_context(|| format!("failed to read {ctx} response body"))?;
        if !status.is_success() {
            return Err(Self::parse_error(status, &body).await);
        }
        Ok(body)
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str, ctx: &str) -> Result<T> {
        let body = self.send_checked(self.http.get(url), ctx).await?;
        serde_json::from_str::<T>(&body).with_context(|| format!("failed to parse {ctx}"))
    }

    async fn post_message(
        &self,
        url: &str,
        payload: Option<&serde_json::Value>,
        idem_key: Option<String>,
        ctx: &str,
        fallback: &str,
    ) -> Result<String> {
        let mut req = self.http.post(url);
        if let Some(body) = payload {
            req = req.json(body);
        }
        if let Some(key) = idem_key {
            req = req.header("Idempotency-Key", key);
        }
        let body = self.send_checked(req, ctx).await?;
        Ok(serde_json::from_str::<ApiMessageResp>(&body)
            .map(|p| p.message)
            .unwrap_or_else(|_| fallback.to_string()))
    }

    pub async fn get_me(&self) -> Result<ShardXMe> {
        let url = format!("{}/user/api/me", self.base_url);
        self.get_json(&url, "ShardX /user/api/me").await
    }

    pub async fn list_orders(&self, status_filter: &str) -> Result<Vec<ShardXOrderSummary>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        for _page in 0..20 {
            let url = format!(
                "{}/user/api/orders?status={}&offset={}&limit=100",
                self.base_url, status_filter, offset
            );
            let ctx = format!("ShardX /user/api/orders?status={status_filter}");
            let parsed: OrdersListResp = self.get_json(&url, &ctx).await?;
            let batch_len = parsed.orders.len();
            all.extend(parsed.orders);
            if parsed.next.is_none() || batch_len < 100 {
                break;
            }
            offset += batch_len;
        }
        Ok(all)
    }

    pub async fn get_order(&self, order_id: i64) -> Result<ShardXOrderDetail> {
        let url = format!("{}/user/api/orders/{}", self.base_url, order_id);
        let parsed: OrderDetailResp = self
            .get_json(&url, &format!("ShardX GET /user/api/orders/{order_id}"))
            .await?;
        Ok(parsed.order)
    }

    pub async fn get_active_proxies(
        &self,
        order_id: i64,
    ) -> Result<(Option<String>, Vec<ShardXActiveProxy>)> {
        let url = format!(
            "{}/user/api/proxies/active?order_id={}",
            self.base_url, order_id
        );
        let ctx = format!("ShardX GET /user/api/proxies/active?order_id={order_id}");
        let parsed: ActiveProxiesResp = self.get_json(&url, &ctx).await?;
        Ok((parsed.order_tag, parsed.data))
    }

    pub async fn get_residential_profile(
        &self,
        proxy_type: &str,
    ) -> Option<ShardXResidentialTraffic> {
        let url = format!(
            "{}/user/api/proxies/profile?proxy_type={}",
            self.base_url, proxy_type
        );
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let parsed = resp.json::<ResidentialProfileResp>().await.ok()?;
        if parsed.data == 0 && parsed.data_remain == 0 && parsed.data_spent == 0 {
            return None;
        }
        Some(ShardXResidentialTraffic {
            proxy_type: proxy_type.to_string(),
            total_bytes: parsed.data,
            remain_bytes: parsed.data_remain,
            spent_bytes: parsed.data_spent,
        })
    }

    pub async fn set_del_np(&self, order_id: i64, ip: &str, value: bool) -> Result<String> {
        let url = format!("{}/user/api/orders/{}/del-np/set", self.base_url, order_id);
        let payload = serde_json::json!({ "items": [{ "ip": ip, "value": value }] });
        self.post_message(
            &url,
            Some(&payload),
            None,
            "ShardX del-np request failed",
            "Updated",
        )
        .await
    }

    pub async fn set_p0f_signature(
        &self,
        order_id: i64,
        ip: &str,
        signature: &str,
    ) -> Result<String> {
        let clean = signature.trim().to_ascii_lowercase();
        if !VALID_P0F_SIGNATURES.contains(&clean.as_str()) {
            bail!(
                "invalid p0f signature '{}' (expected one of: {})",
                signature,
                VALID_P0F_SIGNATURES.join(", ")
            );
        }
        let url = format!(
            "{}/user/api/orders/{}/signature/set",
            self.base_url, order_id
        );
        let payload = serde_json::json!({ "items": [{ "ip": ip, "signature": clean }] });
        self.post_message(
            &url,
            Some(&payload),
            None,
            "ShardX signature/set request failed",
            "Signature updated",
        )
        .await
    }

    pub async fn set_auto_renewal(&self, order_id: i64, auto_renewal: bool) -> Result<String> {
        let url = format!(
            "{}/user/api/orders/edit-auto-renewal/{}?auto_renewal={}",
            self.base_url, order_id, auto_renewal
        );
        self.post_message(
            &url,
            None,
            None,
            "ShardX edit-auto-renewal request failed",
            "Auto-renewal updated",
        )
        .await
    }

    pub async fn renew_order(&self, order_id: i64) -> Result<String> {
        let url = format!("{}/user/api/orders/{}/renew", self.base_url, order_id);
        let idem_key = format!("pm-renew-{}-{}", order_id, ulid::Ulid::new());
        self.post_message(
            &url,
            None,
            Some(idem_key),
            "ShardX order renew request failed",
            "Order renewed",
        )
        .await
    }

    /// Full sync against ShardX API: fetches account balance, residential traffic tiers,
    /// active + on-hold orders, and active DC/ISP proxies with real `until` expiration dates.
    pub async fn fetch_full_sync(&self, provider_name: &str) -> Result<ShardXSyncBatch> {
        let me = self.get_me().await?;

        let active_orders = self
            .list_orders("active")
            .await
            .context("failed to list active ShardX orders")?;
        let on_hold_orders = match self.list_orders("on-hold").await {
            Ok(orders) => orders,
            Err(e) => {
                warn!(error = %e, "failed to list on-hold ShardX orders; continuing with active orders");
                Vec::new()
            }
        };

        let mut detailed_orders = Vec::new();
        let mut sync_items = Vec::new();
        let mut failed_order_ids = std::collections::HashSet::new();
        let mut upcoming_auto_renewal_cents = 0i64;
        let mut due_72h_auto_renewal_cents = 0i64;
        let horizon_72h = Utc::now() + chrono::Duration::hours(72);

        for ord in active_orders.iter().chain(on_hold_orders.iter()) {
            let is_on_hold = on_hold_orders.iter().any(|h| h.order_id == ord.order_id);
            let detail = match self.get_order(ord.order_id).await {
                Ok(mut d) => {
                    if d.status.is_empty() {
                        d.status = if is_on_hold { "on-hold" } else { "active" }.into();
                    }
                    d
                }
                Err(e) => {
                    debug!(order_id = ord.order_id, error = %e, "failed to get ShardX order detail, using summary");
                    ShardXOrderDetail {
                        order_id: ord.order_id,
                        product_name: ord.product_name.clone(),
                        cycle_name: ord.cycle_name.clone(),
                        quantity: 0,
                        price_paid: 0,
                        addons_price_paid: 0,
                        p0f_slots_available: 0,
                        p0f_slots_used: 0,
                        renewal_quantity: 0,
                        renewal_price: 0,
                        status: if is_on_hold { "on-hold" } else { "active" }.into(),
                        created_at: None,
                        expires_at: ord.expires_at.clone(),
                        auto_renewal: ord.auto_renewal,
                        tag: ord.tag.clone(),
                    }
                }
            };

            if detail.auto_renewal == Some(true) && detail.status == "active" {
                let renew_cost = detail.renewal_price.max(detail.price_paid);
                upcoming_auto_renewal_cents += renew_cost;
                if let Some(exp) = detail.expires_at.as_deref().and_then(parse_shardx_dt)
                    && exp <= horizon_72h
                {
                    due_72h_auto_renewal_cents += renew_cost;
                }
            }

            // Pull active proxies for active DC/ISP orders (residential orders return 403/400 -> skip cleanly).
            let lower_prod = detail.product_name.to_ascii_lowercase();
            let is_dc_isp = lower_prod.contains("datacenter")
                || lower_prod.contains("isp")
                || !lower_prod.contains("residential");

            if detail.status == "active" && is_dc_isp {
                match self.get_active_proxies(detail.order_id).await {
                    Ok((order_tag, proxies)) => {
                        let proxy_kind = if lower_prod.contains("isp") {
                            ProxyKind::StaticIsp
                        } else {
                            ProxyKind::StaticDc
                        };
                        let resolved_tag = clean_shardx_tag(order_tag.as_deref())
                            .or_else(|| clean_shardx_tag(detail.tag.as_deref()));
                        for p in proxies {
                            let (port, alt_port) = match self.preferred_protocol {
                                ProxyProtocol::Socks5 => (p.socks_port, Some(p.http_port)),
                                _ => (p.http_port, Some(p.socks_port)),
                            };
                            let expires_at = parse_shardx_dt(&p.until)
                                .or_else(|| detail.expires_at.as_deref().and_then(parse_shardx_dt));
                            let mut tags = vec!["shardx".to_string()];
                            if let Some(ref t) = resolved_tag
                                && !tags.contains(t)
                            {
                                tags.push(t.clone());
                            }
                            sync_items.push(ProviderProxySyncItem {
                                protocol: self.preferred_protocol,
                                kind: proxy_kind,
                                host: p.ip.clone(),
                                port,
                                alt_port,
                                username: Some(p.username),
                                password: Some(p.password),
                                expires_at,
                                order_id: Some(detail.order_id),
                                label: format!("{}:{}", p.ip, port),
                                tags,
                                meta: ProxyProviderMeta {
                                    provider_kind: Some("shardx".to_string()),
                                    provider_name: Some(provider_name.to_string()),
                                    order_id: Some(detail.order_id),
                                    product_name: Some(detail.product_name.clone()),
                                    order_tag: resolved_tag.clone(),
                                    auto_renewal: detail.auto_renewal,
                                    del_np: false,
                                    p0f_signature: p.signature,
                                    http_port: Some(p.http_port),
                                    socks_port: Some(p.socks_port),
                                },
                            });
                        }
                    }
                    Err(e) => {
                        failed_order_ids.insert(detail.order_id);
                        warn!(
                            order_id = detail.order_id,
                            product = %detail.product_name,
                            error = %e,
                            "Skipping active proxy fetch for ShardX order; existing proxies preserved"
                        );
                    }
                }
            }

            detailed_orders.push(detail);
        }

        // Check residential traffic profiles (best-effort across standart / premium / unlimited).
        let mut residential = Vec::new();
        for ptype in ["standart", "premium", "unlimited"] {
            if let Some(prof) = self.get_residential_profile(ptype).await {
                residential.push(prof);
            }
        }

        let cached = ShardXCachedState {
            email: me.email,
            wallet_balance_cents: me.wallet_balance,
            active_orders_count: me.active_orders,
            orders: detailed_orders,
            residential,
            upcoming_auto_renewal_cents,
            due_72h_auto_renewal_cents,
            synced_at: Utc::now(),
        };

        Ok(ShardXSyncBatch {
            state: cached,
            items: sync_items,
            failed_order_ids,
        })
    }
}

impl ProxyProviderAdapter for ShardXClient {
    fn kind_id(&self) -> &'static str {
        "shardx"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_import: true,
            supports_balance: true,
            supports_renew: true,
            supports_ip_rotation: false,
        }
    }

    fn fetch_proxies(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Vec<ParsedProxyLine>>> + Send + '_>,
    > {
        Box::pin(async move {
            let batch = self.fetch_full_sync("ShardX").await?;
            Ok(batch
                .items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let fp = compute_endpoint_fingerprint(
                        item.protocol,
                        &item.host,
                        item.port,
                        item.username.as_deref(),
                        item.password.as_deref(),
                    );
                    ParsedProxyLine {
                        line_number: i + 1,
                        raw_redacted: format!(
                            "{}://{}:{}",
                            item.protocol.as_str(),
                            item.host,
                            item.port
                        ),
                        protocol: item.protocol,
                        kind: item.kind,
                        host: item.host,
                        port: item.port,
                        username: item.username,
                        password: item.password,
                        rotation_url: None,
                        label: item.label,
                        tags: item.tags,
                        fingerprint: fp,
                    }
                })
                .collect())
        })
    }

    fn fetch_balance(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<ProviderBalance>>> + Send + '_>,
    > {
        Box::pin(async move {
            let me = self.get_me().await?;
            let mut rem_bytes = 0i64;
            let mut has_res = false;
            for ptype in ["standart", "premium", "unlimited"] {
                if let Some(p) = self.get_residential_profile(ptype).await {
                    rem_bytes += p.remain_bytes;
                    has_res = true;
                }
            }
            Ok(Some(ProviderBalance {
                currency: "USD".to_string(),
                amount: (me.wallet_balance as f64) / 100.0,
                remaining_traffic_gb: if has_res {
                    Some((rem_bytes as f64) / 1_073_741_824.0)
                } else {
                    None
                },
            }))
        })
    }
}

pub fn clean_shardx_tag(raw: Option<&str>) -> Option<String> {
    let clean = raw?.trim().to_ascii_lowercase();
    if clean.is_empty() || clean == "none" || clean == "null" {
        None
    } else {
        Some(clean)
    }
}

pub fn parse_shardx_dt(raw: &str) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc));
    }
    // ShardX commonly returns naive UTC timestamps with fractional seconds like `2026-12-24T09:28:00.535530`.
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(naive.and_utc());
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return date.and_hms_opt(23, 59, 59).map(|d| d.and_utc());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shardx_models_and_dates() {
        let raw_active = r#"{
            "success": true,
            "order_tag": "eu-fast",
            "data": [{
                "ip": "185.40.83.72",
                "username": "u1",
                "password": "p1",
                "http_port": 42175,
                "socks_port": 42176,
                "until": "2026-05-15T12:00:00Z",
                "status": "active",
                "signature": "win11"
            }]
        }"#;
        let parsed: ActiveProxiesResp = serde_json::from_str(raw_active).unwrap();
        assert_eq!(parsed.order_tag.as_deref(), Some("eu-fast"));
        assert_eq!(parsed.data.len(), 1);
        assert_eq!(parsed.data[0].signature.as_deref(), Some("win11"));
        assert!(parse_shardx_dt(&parsed.data[0].until).is_some());
        assert!(parse_shardx_dt("2026-05-15 12:00:00").is_some());
        assert!(parse_shardx_dt("2026-12-24T09:28:00.535530").is_some());
        assert!(parse_shardx_dt("2026-12-24 09:28:00.535530").is_some());
    }

    async fn spawn_mock_shardx(active_orders_status: u16, active_proxies_status: u16) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                let (status, body) = if path.starts_with("/user/api/me") {
                    (200, r#"{"email":"t@example.com","active_orders":1,"wallet_balance":1000}"#)
                } else if path.starts_with("/user/api/orders?status=active") {
                    if active_orders_status == 200 {
                        (200, r#"{"orders":[{"order_id":42,"product_id":1,"product_name":"ISP Proxy","cycle_id":1,"cycle_name":"30d"}]}"#)
                    } else {
                        (active_orders_status, r#"{"message":"upstream down"}"#)
                    }
                } else if path.starts_with("/user/api/orders?status=on-hold") {
                    (200, r#"{"orders":[]}"#)
                } else if path.starts_with("/user/api/orders/42") {
                    (200, r#"{"order":{"order_id":42,"product_name":"ISP Proxy","cycle_name":"30d","status":"active"}}"#)
                } else if path.starts_with("/user/api/proxies/active") {
                    if active_proxies_status == 200 {
                        (200, r#"{"data":[]}"#)
                    } else {
                        (active_proxies_status, r#"{"message":"rate limited"}"#)
                    }
                } else {
                    (404, r#"{}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn fetch_full_sync_fails_when_active_orders_list_fails() {
        let base = spawn_mock_shardx(500, 200).await;
        let client = ShardXClient::with_base_url("test-key".into(), ProxyProtocol::Http, base).unwrap();
        assert!(client.fetch_full_sync("ShardX").await.is_err());
    }

    #[tokio::test]
    async fn fetch_full_sync_tracks_failed_order_ids_when_active_proxies_fail() {
        let base = spawn_mock_shardx(200, 502).await;
        let client = ShardXClient::with_base_url("test-key".into(), ProxyProtocol::Http, base).unwrap();
        let batch = client.fetch_full_sync("ShardX").await.unwrap();
        assert!(batch.failed_order_ids.contains(&42));
    }
}
