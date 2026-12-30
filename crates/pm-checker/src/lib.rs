pub mod intel;
pub mod probe;
pub mod rotator;
pub mod shardx;

use crate::intel::OfflineIntelEngine;
use crate::probe::{run_tier0_probe, run_tier3_domain_probe, status_from_probe};
use anyhow::Result;
use chrono::Utc;
use futures::stream::{self, StreamExt};
use pm_core::db::{AlertInput, DomainHealthUpdate, Store};
use pm_core::models::{AlertSeverity, DomainHealthState, ProxyIntelView, ProxyStatus};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckTier {
    Tier0Liveness,
    #[default]
    Tier1Intel,
    Tier2Fraud,
    Tier3Domains,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProxyCheckProgress {
    pub proxy_id: String,
    pub ok: bool,
    pub status: ProxyStatus,
    pub connect_ms: Option<i64>,
    pub ping_ms: Option<i64>,
    pub exit_ip: Option<String>,
    pub country_code: Option<String>,
    pub fraud_score: Option<u8>,
    pub error: Option<String>,
    pub completed: usize,
    pub total: usize,
}

#[derive(Clone)]
pub struct CheckerService {
    pub store: Store,
    pub intel: Arc<OfflineIntelEngine>,
    pub max_concurrency: usize,
}

impl CheckerService {
    pub fn new(store: Store, intel: Arc<OfflineIntelEngine>, max_concurrency: usize) -> Self {
        Self {
            store,
            intel,
            max_concurrency: max_concurrency.clamp(1, 64),
        }
    }

    pub async fn check_single(
        &self,
        proxy_id: &str,
        tier: CheckTier,
        domains: &[String],
    ) -> Result<ProxyCheckProgress> {
        let Some(raw) = self.store.get_raw_proxy(proxy_id).await? else {
            anyhow::bail!("proxy {proxy_id} not found");
        };

        let t0 = run_tier0_probe(&raw).await;
        let new_status = status_from_probe(&t0);

        if t0.is_payment_required {
            self.store
                .set_proxy_status(proxy_id, ProxyStatus::PaymentRequired)
                .await?;
            self.store
                .create_alert_i18n(
                    AlertInput::new(
                        "payment_required",
                        AlertSeverity::Critical,
                        &format!("Check detected HTTP 402 on proxy '{}'", raw.label),
                    )
                    .with_proxy(proxy_id)
                    .with_i18n(
                        "alert.payment_required_check",
                        serde_json::json!({ "label": raw.label }),
                    ),
                )
                .await?;
        } else if raw.status != ProxyStatus::Disabled && raw.status != ProxyStatus::Expired {
            self.store.set_proxy_status(proxy_id, new_status).await?;
        }

        let mut intel = if t0.ok && !matches!(tier, CheckTier::Tier0Liveness) {
            self.intel
                .run_tier1_intel(&raw, t0.connect_ms, t0.dns_ok)
                .await
        } else {
            ProxyIntelView {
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
                connect_ms: t0.connect_ms,
                dns_ok: t0.dns_ok,
                last_error: t0.error.clone(),
                checked_at: Utc::now(),
            }
        };

        if t0.ok && matches!(tier, CheckTier::Tier2Fraud | CheckTier::Tier3Domains) {
            let _ = self.intel.run_tier2_passive_fraud(&mut intel).await;
        }

        self.store.upsert_proxy_intel(proxy_id, &intel).await?;

        if t0.ok && !domains.is_empty() {
            for d in domains {
                let d_res = run_tier3_domain_probe(&raw, d).await;
                let state = if d_res.ok {
                    DomainHealthState::Healthy
                } else if matches!(d_res.status_code, Some(403)) {
                    DomainHealthState::Banned
                } else {
                    DomainHealthState::Degraded
                };
                self.store
                    .upsert_domain_health(DomainHealthUpdate {
                        proxy_id,
                        domain_key: d,
                        state,
                        banned_until: None,
                        fail_streak: if d_res.ok { 0 } else { 1 },
                        ewma_latency_ms: d_res.latency_ms,
                        delta_l4: 0,
                        delta_403: if d_res.status_code == Some(403) { 1 } else { 0 },
                        delta_429: if d_res.status_code == Some(429) { 1 } else { 0 },
                        delta_200: if d_res.ok { 1 } else { 0 },
                        last_error_code: d_res.error.as_deref(),
                    })
                    .await?;
            }
        }

        Ok(ProxyCheckProgress {
            proxy_id: proxy_id.to_string(),
            ok: t0.ok,
            status: new_status,
            connect_ms: t0.connect_ms,
            ping_ms: intel.ping_ms,
            exit_ip: intel.exit_ip,
            country_code: intel.country_code,
            fraud_score: intel.fraud_score,
            error: t0.error.or(intel.last_error),
            completed: 1,
            total: 1,
        })
    }

    pub async fn check_bulk<F>(
        &self,
        proxy_ids: Vec<String>,
        tier: CheckTier,
        domains: Vec<String>,
        on_progress: F,
    ) -> Vec<ProxyCheckProgress>
    where
        F: Fn(ProxyCheckProgress) + Send + Sync + Clone + 'static,
    {
        let total = proxy_ids.len();
        let completed_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let checker = self.clone();

        stream::iter(proxy_ids)
            .map(move |pid| {
                let checker = checker.clone();
                let domains = domains.clone();
                let counter = completed_counter.clone();
                let cb = on_progress.clone();
                async move {
                    let mut res = match checker.check_single(&pid, tier, &domains).await {
                        Ok(r) => r,
                        Err(e) => ProxyCheckProgress {
                            proxy_id: pid,
                            ok: false,
                            status: ProxyStatus::Degraded,
                            connect_ms: None,
                            ping_ms: None,
                            exit_ip: None,
                            country_code: None,
                            fraud_score: None,
                            error: Some(e.to_string()),
                            completed: 0,
                            total,
                        },
                    };
                    let done = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    res.completed = done;
                    res.total = total;
                    cb(res.clone());
                    res
                }
            })
            .buffer_unordered(self.max_concurrency)
            .collect()
            .await
    }
}
