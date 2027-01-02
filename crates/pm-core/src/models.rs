use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyKind {
    StaticDc,
    StaticIsp,
    Residential,
    Mobile,
}

impl ProxyKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::StaticDc => "static_dc",
            Self::StaticIsp => "static_isp",
            Self::Residential => "residential",
            Self::Mobile => "mobile",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "static_isp" => Self::StaticIsp,
            "residential" => Self::Residential,
            "mobile" => Self::Mobile,
            _ => Self::StaticDc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyProtocol {
    Http,
    Https,
    Socks5,
}

impl ProxyProtocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "https" => Self::Https,
            "socks5" | "socks5h" => Self::Socks5,
            _ => Self::Http,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyStatus {
    Active,
    Degraded,
    Draining,
    Disabled,
    Expired,
    PaymentRequired,
}

impl ProxyStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Degraded => "degraded",
            Self::Draining => "draining",
            Self::Disabled => "disabled",
            Self::Expired => "expired",
            Self::PaymentRequired => "payment_required",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "degraded" => Self::Degraded,
            "draining" => Self::Draining,
            "disabled" => Self::Disabled,
            "expired" => Self::Expired,
            "payment_required" => Self::PaymentRequired,
            _ => Self::Disabled,
        }
    }

    pub fn is_routable(&self) -> bool {
        matches!(self, Self::Active | Self::Degraded)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainHealthState {
    Healthy,
    Degraded,
    Banned,
    HalfOpen,
}

impl DomainHealthState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Banned => "banned",
            Self::HalfOpen => "half_open",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "degraded" => Self::Degraded,
            "banned" => Self::Banned,
            "half_open" => Self::HalfOpen,
            _ => Self::Healthy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsolationMode {
    SharedByDomain,
    ExclusiveProxy,
    SharedReadonly,
}

impl IsolationMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SharedByDomain => "shared_by_domain",
            Self::ExclusiveProxy => "exclusive_proxy",
            Self::SharedReadonly => "shared_readonly",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "exclusive_proxy" => Self::ExclusiveProxy,
            "shared_readonly" => Self::SharedReadonly,
            _ => Self::SharedByDomain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailoverMode {
    PerDomain,
    WholeSlot,
}

impl FailoverMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PerDomain => "per_domain",
            Self::WholeSlot => "whole_slot",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "whole_slot" => Self::WholeSlot,
            _ => Self::PerDomain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

impl AlertSeverity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "info" => Self::Info,
            "critical" => Self::Critical,
            _ => Self::Warning,
        }
    }
}

/// Decrypted upstream proxy credentials (strictly in-memory; never logged or serialized to public views).
#[derive(Clone, Serialize, Deserialize)]
pub struct ProxyCredentials {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for ProxyCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyCredentials")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyIntelView {
    pub exit_ip: Option<String>,
    pub country_code: Option<String>,
    pub country_name: Option<String>,
    pub city: Option<String>,
    pub asn: Option<u32>,
    pub asn_org: Option<String>,
    pub ip_type: Option<String>,
    pub fraud_score: Option<u8>,
    pub blocklist_hits: Vec<String>,
    pub ping_ms: Option<i64>,
    pub connect_ms: Option<i64>,
    pub dns_ok: bool,
    pub last_error: Option<String>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainHealthView {
    pub proxy_id: String,
    pub domain_key: String,
    pub state: DomainHealthState,
    pub banned_until: Option<DateTime<Utc>>,
    pub fail_streak: i64,
    pub ewma_latency_ms: Option<f64>,
    pub l4_errors_1h: i64,
    pub l7_403_1h: i64,
    pub l7_429_1h: i64,
    pub l7_200_1h: i64,
    #[serde(default)]
    pub rto_errors_1h: i64,
    #[serde(default)]
    pub rto_rate_1h: f64,
    #[serde(default)]
    pub rate_429_1h: f64,
    pub last_error_code: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointClassMetricsView {
    pub proxy_id: String,
    pub domain_key: String,
    pub endpoint_class: String,
    pub sample_weight: f64,
    pub ewma_latency_ms: Option<f64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub rto_rate: f64,
    pub rate_429: f64,
    pub rate_403: f64,
    pub updated_at: DateTime<Utc>,
}

/// Provider-managed metadata cached from upstream cloud provider APIs (e.g., ShardX).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyProviderMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_renewal: Option<bool>,
    #[serde(default)]
    pub del_np: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p0f_signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socks_port: Option<u16>,
}

/// Public API / UI representation of a configured provider (NEVER returns plaintext API keys).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub has_credentials: bool,
    pub preferred_protocol: ProxyProtocol,
    pub balance_cache: Option<serde_json::Value>,
    pub sync_enabled: bool,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub proxies_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Per-proxy slot occupancy breakdown: primary account slots consume `max_slots`,
/// while `shared_readonly` and domain-override bindings are auxiliary (`aux`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ProxySlotCounts {
    pub total: i64,
    pub account: i64,
    pub aux: i64,
}

/// Public API / UI representation of a proxy — NEVER includes raw password or rotation URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyView {
    pub id: String,
    pub label: String,
    pub kind: ProxyKind,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub has_auth: bool,
    pub has_rotation_url: bool,
    pub rotation_cooldown_sec: i64,
    pub last_rotated_at: Option<DateTime<Utc>>,
    pub max_slots: i64,
    pub active_slots_count: i64,
    #[serde(default)]
    pub account_slots_count: i64,
    #[serde(default)]
    pub aux_slots_count: i64,
    pub expires_at: Option<DateTime<Utc>>,
    pub provider_id: Option<String>,
    pub provider_meta: Option<ProxyProviderMeta>,
    pub status: ProxyStatus,
    pub notes: String,
    pub bytes_in: i64,
    pub bytes_out: i64,
    pub tags: Vec<String>,
    pub intel: Option<ProxyIntelView>,
    pub domain_health: Vec<DomainHealthView>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevealedProxySecret {
    pub proxy_id: String,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub rotation_url: Option<String>,
    pub formatted_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectView {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub declared_domains: Vec<String>,
    pub exclusive_domains: Vec<String>,
    pub default_max_accounts_per_proxy: i64,
    pub allow_direct_credentials: bool,
    pub active_slots_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotDomainOverrideView {
    pub domain_key: String,
    pub proxy_id: String,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotView {
    pub id: String,
    pub project_id: String,
    pub project_slug: String,
    pub external_identity_id: String,
    pub label: String,
    pub required_tags: Vec<String>,
    pub target_domains: Vec<String>,
    pub isolation_mode: IsolationMode,
    pub failover_mode: FailoverMode,
    pub max_accounts_per_proxy_override: Option<i64>,
    pub primary_proxy_id: Option<String>,
    pub primary_proxy_label: Option<String>,
    pub primary_exit_ip: Option<String>,
    pub pinned: bool,
    pub domain_overrides: Vec<SlotDomainOverrideView>,
    pub http_proxy_url: String,
    pub socks5_proxy_url: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertView {
    pub id: String,
    pub kind: String,
    pub severity: AlertSeverity,
    pub proxy_id: Option<String>,
    pub slot_id: Option<String>,
    pub domain_key: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Value>,
    pub acknowledged: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventLogEntry {
    pub id: String,
    pub event_type: String,
    pub proxy_id: Option<String>,
    pub slot_id: Option<String>,
    pub domain_key: Option<String>,
    pub detail: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryEventInput {
    pub slot_id: String,
    pub domain: String,
    #[serde(default)]
    pub endpoint_class: Option<String>,
    #[serde(default)]
    pub status_code: Option<u16>,
    pub latency_ms: Option<f64>,
    pub error_code: Option<String>,
}

/// Normalizes an optional caller-supplied endpoint class label into a bounded lowercase token.
pub fn normalize_endpoint_class(raw: Option<&str>) -> String {
    let Some(s) = raw else {
        return "default".to_string();
    };
    let clean: String = s
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '.' | '_' | '-' | ':'))
        .take(64)
        .collect();
    if clean.is_empty() {
        "default".to_string()
    } else {
        clean
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwapPreviewItem {
    pub slot_id: String,
    pub project_slug: String,
    pub external_identity_id: String,
    pub label: String,
    pub old_proxy_id: String,
    pub new_proxy_id: Option<String>,
    pub new_proxy_label: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub total_proxies: i64,
    pub active_proxies: i64,
    pub degraded_proxies: i64,
    pub dead_or_payment_proxies: i64,
    pub expiring_72h_proxies: i64,
    pub total_slots: i64,
    pub total_projects: i64,
    pub unacknowledged_alerts: i64,
    pub active_tunnels: usize,
    pub bytes_in_total: u64,
    pub bytes_out_total: u64,
    pub tunnels_total: u64,
    pub preflight_failovers_total: u64,
    pub per_tag_active: HashMap<String, i64>,
}

/// Validates RFC 7617 §2 compatible Basic Auth username (strictly NO `:` or whitespace).
pub fn is_valid_slot_username(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'))
}

/// Normalizes a raw host or URL into a canonical lowercase `domain_key`.
pub fn normalize_domain_key(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or(without_scheme);
    if let Some(stripped) = host_port.strip_prefix('[')
        && let Some((ip, _)) = stripped.split_once(']')
    {
        return ip.to_string();
    }
    host_port
        .split(':')
        .next()
        .unwrap_or(host_port)
        .trim_end_matches('.')
        .to_string()
}

/// Generates a clean RFC 7617-safe slot ID from project slug + ULID.
pub fn make_slot_id(project_slug: &str) -> String {
    let clean_slug: String = project_slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(16)
        .collect();
    let slug = if clean_slug.is_empty() {
        "proj"
    } else {
        clean_slug.as_str()
    };
    format!(
        "s_{}_{}",
        slug,
        ulid::Ulid::new().to_string().to_ascii_lowercase()
    )
}
