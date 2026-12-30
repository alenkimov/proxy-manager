use crate::tray_i18n::TrayLocale;
use arc_swap::ArcSwap;
use chrono::{Duration, Utc};
use dashmap::DashSet;
use pm_checker::shardx::{ShardXCachedState, ShardXClient};
use pm_checker::{CheckTier, CheckerService, ProxyCheckProgress};
use pm_core::db::{AlertInput, ProviderSyncReport, Store};
use pm_core::models::{AlertSeverity, DashboardSummary, ProxyStatus, TelemetryEventInput};
use pm_core::snapshot::RoutingSnapshot;
use pm_dataplane::{ActiveTunnelRegistry, DataPlaneEvent, DataPlaneMetrics};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Instant;
use tokio::sync::{RwLock, broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SseMessage {
    CheckProgress(ProxyCheckProgress),
    SnapshotUpdated {
        version: u64,
    },
    AlertCreated {
        kind: String,
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_code: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_params: Option<serde_json::Value>,
    },
    DataChanged {
        resource: String,
    },
}

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub snapshot: Arc<ArcSwap<RoutingSnapshot>>,
    pub snapshot_ver: Arc<AtomicU64>,
    pub metrics: Arc<DataPlaneMetrics>,
    pub registry: Arc<ActiveTunnelRegistry>,
    pub checker: CheckerService,
    pub in_flight_checks: Arc<DashSet<String>>,
    pub telemetry_tx: mpsc::Sender<Vec<TelemetryEventInput>>,
    pub sse_tx: broadcast::Sender<SseMessage>,
    pub allow_private_rotation: bool,
    pub ui_url: String,
    pub proxy_bind_display: String,
    pub locale: Arc<AtomicU8>,
    pub started_at: Instant,
    pub releases_url: Option<String>,
    pub cached_release: Arc<RwLock<Option<(Instant, serde_json::Value)>>>,
    pub shutdown: CancellationToken,
}

impl AppState {
    pub fn current_locale(&self) -> TrayLocale {
        TrayLocale::from_u8(self.locale.load(Ordering::Relaxed))
    }

    pub fn set_locale(&self, locale: TrayLocale) {
        self.locale.store(locale as u8, Ordering::Relaxed);
    }
    pub async fn reload_snapshot(&self) -> anyhow::Result<u64> {
        let ver = self.snapshot_ver.fetch_add(1, Ordering::SeqCst) + 1;
        let compiled = self.store.compile_routing_snapshot(ver).await?;
        self.snapshot.store(Arc::new(compiled));
        // 0 subscribers is normal; SSE send errors are expected when no UI tab is open.
        let _ = self
            .sse_tx
            .send(SseMessage::SnapshotUpdated { version: ver });
        Ok(ver)
    }

    pub fn notify_change(&self, resource: &str) {
        let _ = self.sse_tx.send(SseMessage::DataChanged {
            resource: resource.to_string(),
        });
    }

    /// Deduplicated check launcher: atomically filters out any proxy IDs already being checked
    /// so spamming "Check" never spawns duplicate concurrent probes or burns IP-API quotas.
    /// Returns `(started_ids, skipped_in_flight_count)`.
    pub fn start_check_job(
        &self,
        requested_ids: Vec<String>,
        tier: CheckTier,
        domains: Vec<String>,
    ) -> (Vec<String>, usize) {
        let mut to_run = Vec::with_capacity(requested_ids.len());
        let mut skipped = 0usize;
        for id in requested_ids {
            if self.in_flight_checks.insert(id.clone()) {
                to_run.push(id);
            } else {
                skipped += 1;
            }
        }
        if to_run.is_empty() {
            return (to_run, skipped);
        }

        let started = to_run.clone();
        let st = self.clone();
        tokio::spawn(async move {
            let sse = st.sse_tx.clone();
            let in_flight = st.in_flight_checks.clone();
            let ids_for_cleanup = to_run.clone();

            st.checker
                .check_bulk(to_run, tier, domains, move |prog| {
                    in_flight.remove(&prog.proxy_id);
                    let _ = sse.send(SseMessage::CheckProgress(prog));
                })
                .await;

            // Safety cleanup in case any item errored before callback
            for id in ids_for_cleanup {
                st.in_flight_checks.remove(&id);
            }
            if let Err(e) = st.reload_snapshot().await {
                warn!(error = %e, "failed to reload routing snapshot after bulk check");
            }
            st.notify_change("proxies");
        });

        (started, skipped)
    }

    pub async fn compute_summary(&self) -> anyhow::Result<DashboardSummary> {
        let proxies = self.store.list_proxies().await?;
        let slots = self.store.list_slots().await?;
        let projects = self.store.list_projects().await?;
        let alerts = self.store.list_alerts(true).await?;
        let now = Utc::now();

        let mut active = 0i64;
        let mut degraded = 0i64;
        let mut dead_or_pay = 0i64;
        let mut expiring_72h = 0i64;
        let mut per_tag_active: HashMap<String, i64> = HashMap::new();

        for p in &proxies {
            match p.status {
                ProxyStatus::Active => {
                    active += 1;
                    for t in &p.tags {
                        *per_tag_active.entry(t.clone()).or_default() += 1;
                    }
                }
                ProxyStatus::Degraded => degraded += 1,
                ProxyStatus::PaymentRequired | ProxyStatus::Expired => dead_or_pay += 1,
                _ => {}
            }
            if let Some(exp) = p.expires_at
                && exp > now
                && (exp - now) <= Duration::hours(72)
            {
                expiring_72h += 1;
            }
        }

        Ok(DashboardSummary {
            total_proxies: proxies.len() as i64,
            active_proxies: active,
            degraded_proxies: degraded,
            dead_or_payment_proxies: dead_or_pay,
            expiring_72h_proxies: expiring_72h,
            total_slots: slots.len() as i64,
            total_projects: projects.len() as i64,
            unacknowledged_alerts: alerts.len() as i64,
            active_tunnels: self.registry.active_count(),
            bytes_in_total: self.metrics.bytes_in_total.load(Ordering::Relaxed),
            bytes_out_total: self.metrics.bytes_out_total.load(Ordering::Relaxed),
            tunnels_total: self.metrics.tunnels_total.load(Ordering::Relaxed),
            preflight_failovers_total: self
                .metrics
                .preflight_failovers_total
                .load(Ordering::Relaxed),
            per_tag_active,
        })
    }

    pub async fn refresh_feeds_and_recompute(
        &self,
    ) -> anyhow::Result<pm_checker::intel::FeedsStatus> {
        let status = self.checker.intel.refresh_offline_feeds().await?;
        // Instantly recompute offline purity & ip_type for all proxies that already have an exit_ip!
        if let Ok(proxies) = self.store.list_proxies().await {
            for p in proxies {
                if let Some(mut intel) = p.intel
                    && intel.exit_ip.is_some()
                {
                    self.checker.intel.enrich_existing_intel(&mut intel);
                    if let Err(e) = self.store.upsert_proxy_intel(&p.id, &intel).await {
                        warn!(proxy_id = %p.id, error = %e, "failed to persist enriched proxy intel");
                    }
                }
            }
        }
        if let Err(e) = self.reload_snapshot().await {
            warn!(error = %e, "failed to reload routing snapshot after feed refresh");
        }
        self.notify_change("proxies");
        self.notify_change("feeds");
        Ok(status)
    }

    pub async fn sync_shardx_provider(
        &self,
        provider_id: &str,
        auto_check_new: bool,
    ) -> anyhow::Result<(ShardXCachedState, ProviderSyncReport)> {
        let provider = self
            .store
            .get_provider(provider_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("provider '{}' not found", provider_id))?;
        if provider.kind != "shardx" {
            anyhow::bail!("provider '{}' is not a ShardX provider", provider.name);
        }
        let secret = self
            .store
            .get_provider_secret(provider_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("ShardX API key is not configured"))?;

        let client = ShardXClient::new(secret.api_key, secret.preferred_protocol)?;
        let batch = client.fetch_full_sync(&provider.name).await?;

        let report = self
            .store
            .sync_provider_proxies(provider_id, &batch.items, 4, &batch.failed_order_ids)
            .await?;

        let cache_json = serde_json::to_value(&batch.state)?;
        self.store
            .update_provider_sync_cache(provider_id, &cache_json)
            .await?;

        let cached = batch.state;

        // Alert ONLY if wallet balance cannot cover auto-renewals actually due within the next 72 hours!
        // Respects recent Ack (24h snooze) and auto-resolves once balance is sufficient or nothing is due soon.
        if cached.due_72h_auto_renewal_cents > 0
            && cached.wallet_balance_cents < cached.due_72h_auto_renewal_cents
        {
            let bal_usd = (cached.wallet_balance_cents as f64) / 100.0;
            let need_usd = (cached.due_72h_auto_renewal_cents as f64) / 100.0;
            let bal_str = format!("{bal_usd:.2}");
            let need_str = format!("{need_usd:.2}");
            let msg = format!(
                "ShardX ({}): balance ${} is below upcoming 72h renewals (${})",
                cached.email, bal_str, need_str
            );
            let params = serde_json::json!({
                "email": cached.email,
                "balance": bal_str,
                "required": need_str,
            });
            if let Ok((_, true)) = self
                .store
                .create_alert_dedup(
                    AlertInput::new("low_balance", AlertSeverity::Warning, &msg)
                        .with_domain("shardx")
                        .with_i18n("alert.low_balance_shardx", params.clone()),
                )
                .await
            {
                let _ = self.sse_tx.send(SseMessage::AlertCreated {
                    kind: "low_balance".to_string(),
                    message: msg,
                    message_code: Some("alert.low_balance_shardx".to_string()),
                    message_params: Some(params),
                });
            }
        } else if let Err(e) = self
            .store
            .resolve_alerts_by_kind("low_balance", Some("shardx"))
            .await
        {
            warn!(error = %e, "failed to auto-resolve ShardX low_balance alerts");
        }

        if let Err(e) = self.reload_snapshot().await {
            warn!(error = %e, "failed to reload routing snapshot after ShardX sync");
        }
        self.notify_change("providers");
        self.notify_change("proxies");

        if auto_check_new && !report.new_proxy_ids.is_empty() {
            let _ =
                self.start_check_job(report.new_proxy_ids.clone(), CheckTier::Tier1Intel, vec![]);
        }

        Ok((cached, report))
    }

    async fn handle_dp_event(&self, ev: DataPlaneEvent) {
        match ev {
            DataPlaneEvent::UpstreamSuccess {
                proxy_id,
                domain_key,
            } => match self.store.record_l4_success(&proxy_id, &domain_key).await {
                Ok(true) => {
                    if let Err(e) = self.reload_snapshot().await {
                        warn!(error = %e, "failed to reload routing snapshot after L4 recovery");
                    }
                    self.notify_change("proxies");
                }
                Ok(false) => {}
                Err(e) => warn!(error = %e, "failed to record L4 recovery"),
            },
            DataPlaneEvent::UpstreamFailure {
                proxy_id,
                domain_key,
                error_code,
                is_payment_required,
            } => {
                if let Err(e) = self
                    .store
                    .record_l4_failure(&proxy_id, &domain_key, &error_code, is_payment_required)
                    .await
                {
                    warn!(error = %e, "failed to persist L4 failure");
                } else {
                    if let Err(e) = self.reload_snapshot().await {
                        warn!(error = %e, "failed to reload routing snapshot after L4 failure");
                    }
                    self.notify_change("proxies");
                }
            }
            DataPlaneEvent::PreflightFailover {
                slot_id,
                domain_key,
                selected_proxy_id,
                attempt_index,
            } => {
                info!(
                    slot_id = ?slot_id,
                    domain = %domain_key,
                    proxy_id = %selected_proxy_id,
                    attempt = attempt_index,
                    "Data Plane executed transparent pre-flight failover"
                );
                if let Some(ref sid) = slot_id {
                    let expires_at = Some(pm_core::health::default_preflight_override_expires_at());
                    if let Err(e) = self
                        .store
                        .upsert_slot_domain_override(
                            sid,
                            &domain_key,
                            &selected_proxy_id,
                            "preflight_failover",
                            expires_at,
                        )
                        .await
                    {
                        warn!(slot_id = %sid, domain = %domain_key, error = %e, "failed to persist preflight failover override");
                    }
                    if let Err(e) = self.reload_snapshot().await {
                        warn!(error = %e, "failed to reload routing snapshot after preflight failover");
                    }
                }
            }
            DataPlaneEvent::DomainCollision {
                slot_id,
                proxy_id,
                domain_key,
            } => {
                let msg = format!(
                    "Runtime domain collision detected: slot {:?} accessed exclusive domain '{}' on shared proxy {}",
                    slot_id, domain_key, proxy_id
                );
                let params = serde_json::json!({
                    "slot_id": slot_id.clone().unwrap_or_default(),
                    "domain": domain_key,
                    "proxy": proxy_id,
                });
                if let Ok((_, true)) = self
                    .store
                    .create_alert_dedup(
                        AlertInput::new("domain_collision", AlertSeverity::Warning, &msg)
                            .with_proxy(&proxy_id)
                            .with_domain(&domain_key)
                            .with_i18n("alert.domain_collision", params.clone())
                            .with_slot_opt(slot_id.as_deref()),
                    )
                    .await
                {
                    let _ = self.sse_tx.send(SseMessage::AlertCreated {
                        kind: "domain_collision".to_string(),
                        message: msg,
                        message_code: Some("alert.domain_collision".to_string()),
                        message_params: Some(params),
                    });
                }
            }
            DataPlaneEvent::TrafficClosed {
                proxy_id,
                bytes_in,
                bytes_out,
            } => {
                if let Err(e) = self
                    .store
                    .add_proxy_traffic(&proxy_id, bytes_in, bytes_out)
                    .await
                {
                    warn!(proxy_id = %proxy_id, error = %e, "failed to persist proxy traffic counters");
                }
            }
            DataPlaneEvent::TunnelError {
                proxy_id,
                domain_key,
                error_code,
            } => {
                tracing::debug!(
                    proxy_id = %proxy_id,
                    domain = %domain_key,
                    error_code = %error_code,
                    "Data Plane reported mid-tunnel I/O error"
                );
            }
        }
    }

    pub fn spawn_background_tasks(
        &self,
        mut dp_rx: mpsc::Receiver<DataPlaneEvent>,
        mut telemetry_rx: mpsc::Receiver<Vec<TelemetryEventInput>>,
    ) {
        // 0. Auto-bootstrap free offline purity feeds (ipsum + X4BNet) on first launch if empty.
        let state_feeds = self.clone();
        tokio::spawn(async move {
            let st = state_feeds.checker.intel.status();
            if st.ipsum_entries == 0 && st.vpn_cidrs == 0 && st.datacenter_cidrs == 0 {
                info!(
                    "Offline IP purity feeds empty — fetching stamparm/ipsum + X4BNet in background..."
                );
                if let Err(e) = state_feeds.refresh_feeds_and_recompute().await {
                    warn!(error = %e, "Background offline feed fetch failed (will retry on user click)");
                }
            }
        });
        // 1. Data Plane async event consumer (runs strictly off the Data Plane hot path).
        let state_ev = self.clone();
        tokio::spawn(async move {
            while let Some(ev) = dp_rx.recv().await {
                state_ev.handle_dp_event(ev).await;
            }
        });

        // 2. Periodic housekeeping (60s): expire proxies, transition expired domain bans to half_open, raise expiry alerts.
        let state_hk = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                tokio::select! {
                    _ = state_hk.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        match state_hk.store.run_housekeeping().await {
                            Ok(true) => {
                                if let Err(e) = state_hk.reload_snapshot().await {
                                    warn!(error = %e, "failed to reload routing snapshot after housekeeping");
                                }
                                state_hk.notify_change("proxies");
                            }
                            Ok(false) => {}
                            Err(e) => warn!(error = %e, "housekeeping error"),
                        }
                    }
                }
            }
        });

        // 3. Periodic provider auto-sync (every 60 minutes) for providers with `sync_enabled = true`.
        let state_prov = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
            // Wait a short warm-up before the first tick runs so startup stays instant.
            interval.tick().await;
            loop {
                tokio::select! {
                    _ = state_prov.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        if let Ok(providers) = state_prov.store.list_providers().await {
                            for p in providers {
                                if p.sync_enabled && p.kind == "shardx" && p.has_credentials {
                                    info!(provider_id = %p.id, "Running scheduled ShardX provider sync");
                                    if let Err(e) = state_prov.sync_shardx_provider(&p.id, true).await {
                                        warn!(provider_id = %p.id, error = %e, "Scheduled ShardX sync failed");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });

        // 4. Async L7 telemetry batch consumer: coalesces queued batches and flushes in 1 SQLite tx
        // so `POST /api/v1/telemetry/events` responds in < 1 ms without ever hitting ReadTimeout.
        let state_tel = self.clone();
        tokio::spawn(async move {
            while let Some(mut batch) = telemetry_rx.recv().await {
                while batch.len() < 2000 {
                    match telemetry_rx.try_recv() {
                        Ok(more) => batch.extend(more),
                        Err(_) => break,
                    }
                }
                match state_tel.store.ingest_telemetry_batch(&batch).await {
                    Ok(processed) => {
                        if processed > 0 {
                            if let Err(e) = state_tel.reload_snapshot().await {
                                warn!(error = %e, "failed to reload routing snapshot after telemetry flush");
                            }
                            state_tel.notify_change("proxies");
                        }
                    }
                    Err(e) => {
                        warn!(error = %e, batch_len = batch.len(), "background telemetry flush failed")
                    }
                }
            }
        });
    }
}
