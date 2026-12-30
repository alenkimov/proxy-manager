use crate::parser::ParsedProxyLine;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderBalance {
    pub currency: String,
    pub amount: f64,
    pub remaining_traffic_gb: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub supports_import: bool,
    pub supports_balance: bool,
    pub supports_renew: bool,
    pub supports_ip_rotation: bool,
}

/// Extensible trait for future API proxy providers (auto-import, balance check, renewal, IP rotation)
/// without modifying core database tables or Data Plane.
pub trait ProxyProviderAdapter: Send + Sync {
    fn kind_id(&self) -> &'static str;
    fn capabilities(&self) -> ProviderCapabilities;

    fn fetch_proxies(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = anyhow::Result<Vec<ParsedProxyLine>>> + Send + '_>,
    >;

    fn fetch_balance(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = anyhow::Result<Option<ProviderBalance>>> + Send + '_>,
    >;
}
