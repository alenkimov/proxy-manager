use crate::allocator::{AllocationQuery, rank_candidate_proxies};
use crate::db::Store;
use crate::models::{
    AlertSeverity, DomainHealthState, FailoverMode, ProjectView, ProxyStatus, TelemetryEventInput,
    normalize_domain_key,
};
use anyhow::Result;
use chrono::{Duration, Utc};
use std::collections::{HashMap, HashSet};

const EWMA_ALPHA: f64 = 0.25;
const BAN_STREAK_THRESHOLD: i64 = 3;
const DEFAULT_BAN_TTL_MINS: i64 = 15;

impl Store {
    /// Manually bans or unbans a proxy on a specific domain (leaving all other domains unaffected!).
    pub async fn set_domain_ban(
        &self,
        proxy_id: &str,
        domain_key: &str,
        banned: bool,
        ttl_minutes: Option<i64>,
        reason: &str,
    ) -> Result<()> {
        let domain = normalize_domain_key(domain_key);
        if banned {
            let until = ttl_minutes.map(|m| Utc::now() + Duration::minutes(m.max(1)));
            self.upsert_domain_health(
                proxy_id,
                &domain,
                DomainHealthState::Banned,
                until,
                BAN_STREAK_THRESHOLD,
                None,
                0,
                0,
                0,
                0,
                Some(reason),
            )
            .await?;
            let proxy_name = self
                .get_proxy_view(proxy_id)
                .await?
                .map(|p| format!("{}:{}", p.host, p.port))
                .unwrap_or_else(|| proxy_id.to_string());
            if let Some(mins) = ttl_minutes {
                let mins = mins.max(1);
                self.create_alert_i18n(
                    "domain_banned",
                    AlertSeverity::Warning,
                    Some(proxy_id),
                    None,
                    Some(&domain),
                    &format!(
                        "{} paused for {} min on {} ({}) — other sites unaffected",
                        proxy_name, mins, domain, reason
                    ),
                    "alert.domain_banned_manual_ttl",
                    serde_json::json!({
                        "proxy": proxy_name,
                        "minutes": mins,
                        "domain": domain,
                        "reason": reason,
                    }),
                )
                .await?;
            } else {
                self.create_alert_i18n(
                    "domain_banned",
                    AlertSeverity::Warning,
                    Some(proxy_id),
                    None,
                    Some(&domain),
                    &format!(
                        "{} paused on {} ({}) — other sites unaffected",
                        proxy_name, domain, reason
                    ),
                    "alert.domain_banned_manual",
                    serde_json::json!({
                        "proxy": proxy_name,
                        "domain": domain,
                        "reason": reason,
                    }),
                )
                .await?;
            }
            self.record_event(
                "domain_banned",
                Some(proxy_id),
                None,
                Some(&domain),
                reason,
            )
            .await?;
            self.reconcile_slots_after_domain_ban(proxy_id, &domain, reason)
                .await?;
        } else {
            self.upsert_domain_health(
                proxy_id,
                &domain,
                DomainHealthState::Healthy,
                None,
                0,
                None,
                0,
                0,
                0,
                0,
                Some("manual_unban"),
            )
            .await?;
            let _ = self.resolve_proxy_domain_alerts(proxy_id, &domain).await;
            self.record_event(
                "domain_unbanned",
                Some(proxy_id),
                None,
                Some(&domain),
                "Manually unbanned",
            )
            .await?;
        }
        Ok(())
    }

    /// Processes async L7 telemetry batches sent off the sniper hot path (`403`, `429`, `200`, `latency_ms`).
    /// - Safely skips events where `status_code` is `None` (e.g., transport timeouts without an HTTP status).
    /// - Aggregates all events per `(proxy_id, domain_key)` in memory and flushes them in a SINGLE SQLite
    ///   transaction so 100+ event batches commit in ~1-2 ms instead of 200+ autocommit round-trips.
    pub async fn ingest_telemetry_batch(&self, events: &[TelemetryEventInput]) -> Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }

        let slots: HashMap<String, _> = self
            .list_slots()
            .await?
            .into_iter()
            .map(|s| (s.id.clone(), s))
            .collect();

        // Preload existing domain health rows in 1 SELECT instead of N per-event queries.
        let health_cache: HashMap<(String, String), crate::models::DomainHealthView> = self
            .list_all_domain_health_flat()
            .await?
            .into_iter()
            .map(|h| ((h.proxy_id.clone(), h.domain_key.clone()), h))
            .collect();

        struct AggregatedDomainUpdate {
            state: DomainHealthState,
            banned_until: Option<chrono::DateTime<Utc>>,
            fail_streak: i64,
            ewma_latency_ms: Option<f64>,
            delta_403: i64,
            delta_429: i64,
            delta_200: i64,
            last_error_code: Option<String>,
        }

        let mut dirty: HashMap<(String, String), AggregatedDomainUpdate> = HashMap::new();
        let mut payment_required_hits: Vec<(String, String, String)> = Vec::new();
        let mut newly_banned: Vec<(String, String, String, i64, String)> = Vec::new();
        let mut recovered_domains: Vec<(String, String)> = Vec::new();
        let mut seen_payment_proxies: HashSet<String> = HashSet::new();
        let mut processed = 0usize;

        for ev in events {
            let Some(status_code) = ev.status_code else {
                continue;
            };
            let Some(slot) = slots.get(&ev.slot_id) else {
                continue;
            };
            let domain = normalize_domain_key(&ev.domain);
            if domain.is_empty() {
                continue;
            }
            let proxy_id = slot
                .domain_overrides
                .iter()
                .find(|o| o.domain_key == domain)
                .map(|o| o.proxy_id.clone())
                .or_else(|| slot.primary_proxy_id.clone());
            let Some(proxy_id) = proxy_id else {
                continue;
            };

            let key = (proxy_id.clone(), domain.clone());
            let (prev_state, prev_banned_until, prev_streak, prev_ewma) =
                if let Some(cur) = dirty.get(&key) {
                    (cur.state, cur.banned_until, cur.fail_streak, cur.ewma_latency_ms)
                } else if let Some(h) = health_cache.get(&key) {
                    (h.state, h.banned_until, h.fail_streak, h.ewma_latency_ms)
                } else {
                    (DomainHealthState::Healthy, None, 0, None)
                };

            let new_ewma = match (prev_ewma, ev.latency_ms) {
                (Some(old), Some(sample)) => Some(old * (1.0 - EWMA_ALPHA) + sample * EWMA_ALPHA),
                (None, Some(sample)) => Some(sample),
                (old, None) => old,
            };

            let (d403, d429, d200, new_streak, new_state, banned_until) = match status_code {
                200..=399 => (0, 0, 1, 0, DomainHealthState::Healthy, None),
                402 => {
                    if seen_payment_proxies.insert(proxy_id.clone()) {
                        payment_required_hits.push((
                            proxy_id.clone(),
                            ev.slot_id.clone(),
                            domain.clone(),
                        ));
                    }
                    (0, 0, 0, prev_streak + 1, DomainHealthState::Banned, None)
                }
                403 => {
                    let s = prev_streak + 1;
                    if s >= BAN_STREAK_THRESHOLD {
                        (
                            1,
                            0,
                            0,
                            s,
                            DomainHealthState::Banned,
                            Some(Utc::now() + Duration::minutes(DEFAULT_BAN_TTL_MINS)),
                        )
                    } else {
                        (1, 0, 0, s, DomainHealthState::Degraded, None)
                    }
                }
                429 => {
                    let s = prev_streak + 1;
                    if s >= BAN_STREAK_THRESHOLD + 2 {
                        (
                            0,
                            1,
                            0,
                            s,
                            DomainHealthState::Banned,
                            Some(Utc::now() + Duration::minutes(10)),
                        )
                    } else {
                        (0, 1, 0, s, DomainHealthState::Degraded, None)
                    }
                }
                _ => (0, 0, 0, prev_streak, prev_state, prev_banned_until),
            };

            let code_str = ev
                .error_code
                .clone()
                .unwrap_or_else(|| format!("http_{}", status_code));

            if new_state == DomainHealthState::Banned && prev_state != DomainHealthState::Banned {
                newly_banned.push((
                    proxy_id.clone(),
                    ev.slot_id.clone(),
                    domain.clone(),
                    new_streak,
                    code_str.clone(),
                ));
            } else if new_state == DomainHealthState::Healthy
                && prev_state != DomainHealthState::Healthy
            {
                recovered_domains.push((proxy_id.clone(), domain.clone()));
            }

            let entry = dirty.entry(key).or_insert_with(|| AggregatedDomainUpdate {
                state: new_state,
                banned_until,
                fail_streak: new_streak,
                ewma_latency_ms: new_ewma,
                delta_403: 0,
                delta_429: 0,
                delta_200: 0,
                last_error_code: None,
            });
            entry.state = new_state;
            entry.banned_until = banned_until;
            entry.fail_streak = new_streak;
            entry.ewma_latency_ms = new_ewma;
            entry.delta_403 += d403;
            entry.delta_429 += d429;
            entry.delta_200 += d200;
            entry.last_error_code = Some(code_str);

            processed += 1;
        }

        if dirty.is_empty() && payment_required_hits.is_empty() {
            return Ok(processed);
        }

        // Flush all aggregated updates in ONE single SQLite transaction.
        let now = Utc::now().to_rfc3339();
        let mut tx = self.pool.begin().await?;

        for (proxy_id, _, _) in &payment_required_hits {
            sqlx::query("UPDATE proxies SET status = ?, updated_at = ? WHERE id = ?")
                .bind(ProxyStatus::PaymentRequired.as_str())
                .bind(&now)
                .bind(proxy_id)
                .execute(&mut *tx)
                .await?;
        }

        for ((proxy_id, domain), upd) in &dirty {
            sqlx::query(
                r#"INSERT INTO proxy_domain_health (
                    proxy_id, domain_key, state, banned_until, fail_streak, ewma_latency_ms,
                    l4_errors_1h, l7_403_1h, l7_429_1h, l7_200_1h, last_error_code, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)
                ON CONFLICT(proxy_id, domain_key) DO UPDATE SET
                    state = excluded.state,
                    banned_until = excluded.banned_until,
                    fail_streak = excluded.fail_streak,
                    ewma_latency_ms = COALESCE(excluded.ewma_latency_ms, proxy_domain_health.ewma_latency_ms),
                    l7_403_1h = proxy_domain_health.l7_403_1h + ?,
                    l7_429_1h = proxy_domain_health.l7_429_1h + ?,
                    l7_200_1h = proxy_domain_health.l7_200_1h + ?,
                    last_error_code = COALESCE(excluded.last_error_code, proxy_domain_health.last_error_code),
                    updated_at = excluded.updated_at"#,
            )
            .bind(proxy_id)
            .bind(domain)
            .bind(upd.state.as_str())
            .bind(upd.banned_until.map(|d| d.to_rfc3339()))
            .bind(upd.fail_streak)
            .bind(upd.ewma_latency_ms)
            .bind(upd.delta_403)
            .bind(upd.delta_429)
            .bind(upd.delta_200)
            .bind(upd.last_error_code.as_deref())
            .bind(&now)
            .bind(upd.delta_403)
            .bind(upd.delta_429)
            .bind(upd.delta_200)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        drop(health_cache);

        // Auto-resolve stale domain_banned alerts once a domain recovers with 200 OK.
        for (proxy_id, domain) in recovered_domains {
            let _ = self.resolve_proxy_domain_alerts(&proxy_id, &domain).await;
        }

        // Post-commit alerts and per-domain slot failover (only runs on rare ban / 402 transitions).
        if !payment_required_hits.is_empty() || !newly_banned.is_empty() {
            let proxy_names: HashMap<String, String> = self
                .list_proxies()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id, format!("{}:{}", p.host, p.port)))
                .collect();

            for (proxy_id, slot_id, domain) in payment_required_hits {
                let pname = proxy_names
                    .get(&proxy_id)
                    .map(String::as_str)
                    .unwrap_or(&proxy_id);
                self.create_alert_i18n(
                    "payment_required",
                    AlertSeverity::Critical,
                    Some(&proxy_id),
                    Some(&slot_id),
                    Some(&domain),
                    &format!(
                        "{} returned HTTP 402 (provider balance or quota exhausted)",
                        pname
                    ),
                    "alert.payment_required_telemetry",
                    serde_json::json!({ "proxy": pname }),
                )
                .await?;
            }

            for (proxy_id, slot_id, domain, streak, code_str) in newly_banned {
                let pname = proxy_names
                    .get(&proxy_id)
                    .map(String::as_str)
                    .unwrap_or(&proxy_id);
                let ttl_min = if code_str == "http_429" {
                    10
                } else {
                    DEFAULT_BAN_TTL_MINS
                };
                self.create_alert_i18n(
                    "domain_banned",
                    AlertSeverity::Warning,
                    Some(&proxy_id),
                    Some(&slot_id),
                    Some(&domain),
                    &format!(
                        "{} received {}x {} from {} — paused for {} min on this domain (other sites unaffected)",
                        pname, streak, code_str, domain, ttl_min
                    ),
                    "alert.domain_banned_auto",
                    serde_json::json!({
                        "proxy": pname,
                        "streak": streak,
                        "code": code_str,
                        "domain": domain,
                        "minutes": ttl_min,
                    }),
                )
                .await?;
                self.reconcile_slots_after_domain_ban(&proxy_id, &domain, &code_str)
                    .await?;
            }
        }

        Ok(processed)
    }

    /// Records a Data Plane L4 failure (TCP refused, timeout, HTTP 402/407, SOCKS5 error).
    pub async fn record_l4_failure(
        &self,
        proxy_id: &str,
        domain_key: &str,
        error_code: &str,
        is_payment_required: bool,
    ) -> Result<()> {
        if is_payment_required {
            self.set_proxy_status(proxy_id, ProxyStatus::PaymentRequired)
                .await?;
            self.create_alert_i18n(
                "payment_required",
                AlertSeverity::Critical,
                Some(proxy_id),
                None,
                Some(domain_key),
                &format!("Upstream {} rejected CONNECT with 402 Payment Required", proxy_id),
                "alert.payment_required_connect",
                serde_json::json!({ "proxy": proxy_id }),
            )
            .await?;
            return Ok(());
        }

        let prev = self.get_domain_health(proxy_id, domain_key).await?;
        let streak = prev.as_ref().map(|p| p.fail_streak).unwrap_or(0) + 1;
        let (state, until) = if streak >= BAN_STREAK_THRESHOLD {
            (
                DomainHealthState::Banned,
                Some(Utc::now() + Duration::minutes(5)),
            )
        } else {
            (DomainHealthState::Degraded, None)
        };
        self.upsert_domain_health(
            proxy_id,
            domain_key,
            state,
            until,
            streak,
            None,
            1,
            0,
            0,
            0,
            Some(error_code),
        )
        .await?;
        Ok(())
    }

    /// When a proxy gets banned on `domain_key`, automatically creates a `slot_domain_override`
    /// (for `per_domain` slots) or swaps the whole slot (for `whole_slot` slots),
    /// preserving stickiness on all unaffected domains!
    async fn reconcile_slots_after_domain_ban(
        &self,
        banned_proxy_id: &str,
        domain_key: &str,
        reason: &str,
    ) -> Result<()> {
        let all_slots = self.list_slots().await?;
        let proxies = self.list_proxies().await?;
        let projects_by_id: HashMap<String, ProjectView> = self
            .list_projects()
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();

        for slot in &all_slots {
            if slot.pinned {
                continue;
            }
            let affected = slot.primary_proxy_id.as_deref() == Some(banned_proxy_id)
                && (slot.target_domains.is_empty()
                    || slot.target_domains.iter().any(|d| d == domain_key));
            if !affected {
                continue;
            }
            let Some(project) = projects_by_id.get(&slot.project_id) else {
                continue;
            };
            let mut exclude = HashSet::new();
            exclude.insert(banned_proxy_id.to_string());
            let domain_vec = vec![domain_key.to_string()];
            let ranked = rank_candidate_proxies(
                &AllocationQuery {
                    project,
                    target_domains: match slot.failover_mode {
                        FailoverMode::PerDomain => &domain_vec,
                        FailoverMode::WholeSlot => &slot.target_domains,
                    },
                    required_tags: &slot.required_tags,
                    isolation_mode: slot.isolation_mode,
                    max_accounts_override: slot.max_accounts_per_proxy_override,
                    exclude_proxy_ids: &exclude,
                    ignore_slot_id: Some(&slot.id),
                },
                &proxies,
                &all_slots,
                &projects_by_id,
            );

            if let Some((backup_id, _)) = ranked.first() {
                match slot.failover_mode {
                    FailoverMode::PerDomain => {
                        self.upsert_slot_domain_override(
                            &slot.id,
                            domain_key,
                            backup_id,
                            reason,
                            None,
                        )
                        .await?;
                        self.record_event(
                            "domain_override_applied",
                            Some(backup_id),
                            Some(&slot.id),
                            Some(domain_key),
                            &format!(
                                "Routed {} for slot '{}' to {} (keeping primary {} for other domains)",
                                domain_key, slot.label, backup_id, banned_proxy_id
                            ),
                        )
                        .await?;
                    }
                    FailoverMode::WholeSlot => {
                        self.update_slot_primary_proxy(&slot.id, Some(backup_id))
                            .await?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Periodic maintenance: expires old proxies, transitions expired bans to `half_open`,
    /// and creates `expiring_soon` alerts (72h / 24h).
    pub async fn run_housekeeping(&self) -> Result<bool> {
        let now = Utc::now();
        let mut changed = false;

        // 1. Transition expired domain bans to half_open.
        let health_rows = self.list_all_domain_health_flat().await?;
        for h in health_rows {
            if h.state == DomainHealthState::Banned {
                if let Some(until) = h.banned_until {
                    if until <= now {
                        self.upsert_domain_health(
                            &h.proxy_id,
                            &h.domain_key,
                            DomainHealthState::HalfOpen,
                            None,
                            0,
                            None,
                            0,
                            0,
                            0,
                            0,
                            Some("ban_ttl_expired"),
                        )
                        .await?;
                        let _ = self
                            .resolve_proxy_domain_alerts(&h.proxy_id, &h.domain_key)
                            .await;
                        changed = true;
                    }
                }
            }
        }

        // 2. Check proxy expirations.
        let proxies = self.list_proxies().await?;
        for p in proxies {
            if let Some(exp) = p.expires_at {
                if exp <= now && p.status != ProxyStatus::Expired {
                    self.set_proxy_status(&p.id, ProxyStatus::Expired).await?;
                    let addr = format!("{}:{}", p.host, p.port);
                    self.create_alert_i18n(
                        "expired",
                        AlertSeverity::Critical,
                        Some(&p.id),
                        None,
                        None,
                        &format!("Proxy {} has expired", addr),
                        "alert.proxy_expired",
                        serde_json::json!({ "proxy": addr }),
                    )
                    .await?;
                    changed = true;
                } else if exp > now && (exp - now) <= Duration::hours(72) {
                    // Suppress noisy expiring_soon alerts when provider auto-renewal is active
                    // and this IP is not marked for deletion (del_np).
                    let auto_renewing = p
                        .provider_meta
                        .as_ref()
                        .map(|m| m.auto_renewal == Some(true) && !m.del_np)
                        .unwrap_or(false);
                    if auto_renewing {
                        continue;
                    }
                    let hours = (exp - now).num_hours().max(1);
                    let sev = if hours <= 24 {
                        AlertSeverity::Critical
                    } else {
                        AlertSeverity::Warning
                    };
                    let addr = format!("{}:{}", p.host, p.port);
                    self.create_alert_i18n(
                        "expiring_soon",
                        sev,
                        Some(&p.id),
                        None,
                        None,
                        &format!("Proxy {} expires in ~{}h", addr, hours),
                        "alert.proxy_expiring_soon",
                        serde_json::json!({ "proxy": addr, "hours": hours }),
                    )
                    .await?;
                }
            }
        }

        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allocator::EnsureSlotRequest;
    use crate::crypto::SecretVault;
    use crate::db::CreateProjectInput;
    use crate::models::{IsolationMode, ProxyKind, ProxyProtocol};
    use crate::parser::parse_bulk_proxies;

    #[tokio::test]
    async fn telemetry_batch_skips_null_status_code_and_commits_in_one_tx() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([3u8; 32]))
            .await
            .unwrap();

        let parsed = parse_bulk_proxies(
            "http://10.1.1.1:8080\nhttp://10.1.1.2:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticDc,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();

        store
            .create_project(CreateProjectInput {
                slug: "bench_proj".into(),
                name: "Bench".into(),
                declared_domains: vec!["api.one.example".into(), "api.two.example".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 2,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();

        let slot = store
            .ensure_slot(EnsureSlotRequest {
                project: "bench_proj".into(),
                external_identity_id: "w:1".into(),
                label: "Worker 1".into(),
                required_tags: vec![],
                target_domains: vec![],
                isolation_mode: IsolationMode::SharedByDomain,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();

        // Simulate mixed JSON payload containing `status_code: null` alongside valid HTTP events.
        let mut raw_events = Vec::with_capacity(110);
        raw_events.push(serde_json::json!({
            "slot_id": slot.id,
            "domain": "api.one.example",
            "status_code": null,
            "latency_ms": 5000.0,
            "error_code": "read_timeout"
        }));
        for _ in 0..100 {
            raw_events.push(serde_json::json!({
                "slot_id": slot.id,
                "domain": "api.one.example",
                "status_code": 200,
                "latency_ms": 42.0,
                "error_code": null
            }));
        }
        for _ in 0..3 {
            raw_events.push(serde_json::json!({
                "slot_id": slot.id,
                "domain": "api.two.example",
                "status_code": 403,
                "latency_ms": 80.0,
                "error_code": "cf_403"
            }));
        }

        let events: Vec<TelemetryEventInput> =
            serde_json::from_value(serde_json::Value::Array(raw_events)).unwrap();
        let processed = store.ingest_telemetry_batch(&events).await.unwrap();
        assert_eq!(processed, 103);

        let pid = slot.primary_proxy_id.as_deref().unwrap();
        let h1 = store.get_domain_health(pid, "api.one.example").await.unwrap().unwrap();
        assert_eq!(h1.state, DomainHealthState::Healthy);
        assert_eq!(h1.l7_200_1h, 100);

        let h2 = store.get_domain_health(pid, "api.two.example").await.unwrap().unwrap();
        assert_eq!(h2.state, DomainHealthState::Banned);
        assert_eq!(h2.l7_403_1h, 3);
    }
}
