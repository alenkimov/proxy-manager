use crate::allocator::{AllocationQuery, rank_candidate_proxies};
use crate::db::Store;
use crate::models::{
    AlertSeverity, DomainHealthState, FailoverMode, ProjectView, ProxyStatus, TelemetryEventInput,
    normalize_domain_key,
};
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const EWMA_ALPHA: f64 = 0.25;
const BAN_STREAK_THRESHOLD: i64 = 3;
const DEFAULT_BAN_TTL_MINS: i64 = 15;
const RATE_LIMIT_BAN_TTL_MINS: i64 = 10;
pub const PREFLIGHT_OVERRIDE_TTL_MINS: i64 = 5;
pub const RECOVERY_SUCCESS_THRESHOLD: i64 = 3;

pub fn default_preflight_override_expires_at() -> DateTime<Utc> {
    Utc::now() + Duration::minutes(PREFLIGHT_OVERRIDE_TTL_MINS)
}

#[derive(Clone, Default)]
pub(crate) struct RecoveryTracker(Arc<Mutex<HashMap<(String, String), i64>>>);

impl RecoveryTracker {
    fn record_success(&self, key: &(String, String)) -> i64 {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard.entry(key.clone()).or_insert(0);
        *entry += 1;
        *entry
    }

    fn reset(&self, key: &(String, String)) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(key);
    }
}

struct DomainTransition {
    delta_403: i64,
    delta_429: i64,
    delta_200: i64,
    new_streak: i64,
    new_state: DomainHealthState,
    banned_until: Option<DateTime<Utc>>,
    is_payment_required: bool,
}

impl DomainTransition {
    fn ok(new_state: DomainHealthState, new_streak: i64, banned_until: Option<DateTime<Utc>>) -> Self {
        Self {
            delta_403: 0,
            delta_429: 0,
            delta_200: 1,
            new_streak,
            new_state,
            banned_until,
            is_payment_required: false,
        }
    }

    fn err(delta_403: i64, delta_429: i64, new_streak: i64, new_state: DomainHealthState, banned_until: Option<DateTime<Utc>>) -> Self {
        Self {
            delta_403,
            delta_429,
            delta_200: 0,
            new_streak,
            new_state,
            banned_until,
            is_payment_required: false,
        }
    }
}

fn advance_half_open(key: &(String, String), tracker: &RecoveryTracker) -> DomainTransition {
    let ok_streak = tracker.record_success(key);
    let next = if ok_streak >= RECOVERY_SUCCESS_THRESHOLD {
        tracker.reset(key);
        DomainHealthState::Healthy
    } else {
        DomainHealthState::HalfOpen
    };
    DomainTransition::ok(next, 0, None)
}

fn transition_domain_health(
    now: DateTime<Utc>,
    key: &(String, String),
    prev_state: DomainHealthState,
    prev_banned_until: Option<DateTime<Utc>>,
    prev_streak: i64,
    status_code: u16,
    tracker: &RecoveryTracker,
) -> DomainTransition {
    match status_code {
        200..=399 => match prev_state {
            DomainHealthState::Healthy => {
                tracker.reset(key);
                DomainTransition::ok(DomainHealthState::Healthy, 0, None)
            }
            DomainHealthState::Degraded => {
                let s = (prev_streak - 1).max(0);
                let next = if s == 0 {
                    tracker.reset(key);
                    DomainHealthState::Healthy
                } else {
                    DomainHealthState::Degraded
                };
                DomainTransition::ok(next, s, None)
            }
            DomainHealthState::HalfOpen => advance_half_open(key, tracker),
            DomainHealthState::Banned => {
                if prev_banned_until.map(|u| u > now).unwrap_or(true) {
                    DomainTransition::ok(DomainHealthState::Banned, prev_streak, prev_banned_until)
                } else {
                    advance_half_open(key, tracker)
                }
            }
        },
        402 => {
            tracker.reset(key);
            let mut tr = DomainTransition::err(0, 0, prev_streak + 1, DomainHealthState::Banned, None);
            tr.is_payment_required = true;
            tr
        }
        403 => {
            tracker.reset(key);
            let s = prev_streak + 1;
            if prev_state == DomainHealthState::HalfOpen || s >= BAN_STREAK_THRESHOLD {
                DomainTransition::err(1, 0, s, DomainHealthState::Banned, Some(now + Duration::minutes(DEFAULT_BAN_TTL_MINS)))
            } else {
                DomainTransition::err(1, 0, s, DomainHealthState::Degraded, None)
            }
        }
        429 => {
            tracker.reset(key);
            let s = prev_streak + 1;
            if prev_state == DomainHealthState::HalfOpen || s >= BAN_STREAK_THRESHOLD + 2 {
                DomainTransition::err(0, 1, s, DomainHealthState::Banned, Some(now + Duration::minutes(RATE_LIMIT_BAN_TTL_MINS)))
            } else {
                DomainTransition::err(0, 1, s, DomainHealthState::Degraded, None)
            }
        }
        _ => DomainTransition::err(0, 0, prev_streak, prev_state, prev_banned_until),
    }
}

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
            self.reconcile_slots_after_domain_ban(proxy_id, &domain, reason, until)
                .await?;
        } else {
            self.recovery_streaks
                .reset(&(proxy_id.to_string(), domain.clone()));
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
        let mut newly_banned: Vec<(String, String, String, i64, String, Option<DateTime<Utc>>)> =
            Vec::new();
        let mut recovered_domains: Vec<(String, String)> = Vec::new();
        let mut seen_payment_proxies: HashSet<String> = HashSet::new();
        let mut processed = 0usize;
        let now_dt = Utc::now();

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

            let tr = transition_domain_health(
                now_dt,
                &key,
                prev_state,
                prev_banned_until,
                prev_streak,
                status_code,
                &self.recovery_streaks,
            );
            if tr.is_payment_required && seen_payment_proxies.insert(proxy_id.clone()) {
                payment_required_hits.push((
                    proxy_id.clone(),
                    ev.slot_id.clone(),
                    domain.clone(),
                ));
            }
            let code_str = ev
                .error_code
                .clone()
                .unwrap_or_else(|| format!("http_{}", status_code));

            if tr.new_state == DomainHealthState::Banned && prev_state != DomainHealthState::Banned
            {
                newly_banned.push((
                    proxy_id.clone(),
                    ev.slot_id.clone(),
                    domain.clone(),
                    tr.new_streak,
                    code_str.clone(),
                    tr.banned_until,
                ));
            } else if tr.new_state == DomainHealthState::Healthy
                && prev_state != DomainHealthState::Healthy
            {
                recovered_domains.push((proxy_id.clone(), domain.clone()));
            }

            let entry = dirty.entry(key).or_insert_with(|| AggregatedDomainUpdate {
                state: tr.new_state,
                banned_until: tr.banned_until,
                fail_streak: tr.new_streak,
                ewma_latency_ms: new_ewma,
                delta_403: 0,
                delta_429: 0,
                delta_200: 0,
                last_error_code: None,
            });
            entry.state = tr.new_state;
            entry.banned_until = tr.banned_until;
            entry.fail_streak = tr.new_streak;
            entry.ewma_latency_ms = new_ewma;
            entry.delta_403 += tr.delta_403;
            entry.delta_429 += tr.delta_429;
            entry.delta_200 += tr.delta_200;
            if !(matches!(status_code, 200..=399) && tr.new_state == DomainHealthState::Banned) {
                entry.last_error_code = Some(code_str);
            }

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

            for (proxy_id, slot_id, domain, streak, code_str, ban_until) in newly_banned {
                let pname = proxy_names
                    .get(&proxy_id)
                    .map(String::as_str)
                    .unwrap_or(&proxy_id);
                let ttl_min = if code_str == "http_429" {
                    RATE_LIMIT_BAN_TTL_MINS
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
                self.reconcile_slots_after_domain_ban(&proxy_id, &domain, &code_str, ban_until)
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
        override_expires_at: Option<DateTime<Utc>>,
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
                            override_expires_at,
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
                        self.recovery_streaks
                            .reset(&(h.proxy_id.clone(), h.domain_key.clone()));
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

        // 2. Prune expired auto-created slot domain overrides so traffic returns to primary.
        for slot in self.list_slots().await? {
            for ov in slot.domain_overrides {
                if ov.expires_at.map(|exp| exp <= now).unwrap_or(false) {
                    self.clear_slot_domain_override(&slot.id, &ov.domain_key)
                        .await?;
                    changed = true;
                }
            }
        }

        // 3. Check proxy expirations.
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

    #[tokio::test]
    async fn single_200_does_not_reset_active_ban_or_half_open_and_overrides_expire() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([9u8; 32]))
            .await
            .unwrap();
        let parsed = parse_bulk_proxies(
            "http://10.2.2.1:8080\nhttp://10.2.2.2:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticDc,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();
        store
            .create_project(CreateProjectInput {
                slug: "hyst".into(),
                name: "Hysteresis".into(),
                declared_domains: vec!["shop.example".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 2,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();
        let slot = store
            .ensure_slot(EnsureSlotRequest {
                project: "hyst".into(),
                external_identity_id: "w:hyst".into(),
                label: "H".into(),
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

        let pid = slot.primary_proxy_id.clone().unwrap();
        let ok_ev = TelemetryEventInput {
            slot_id: slot.id.clone(),
            domain: "shop.example".into(),
            status_code: Some(200),
            latency_ms: Some(25.0),
            error_code: None,
        };

        store
            .set_domain_ban(&pid, "shop.example", true, Some(15), "waf_403")
            .await
            .unwrap();
        // Clear auto override so telemetry attributes to `pid`.
        store
            .clear_slot_domain_override(&slot.id, "shop.example")
            .await
            .unwrap();

        // Active ban ignores a stray 200 and preserves last_error_code.
        store.ingest_telemetry_batch(&[ok_ev.clone()]).await.unwrap();
        let h_active = store.get_domain_health(&pid, "shop.example").await.unwrap().unwrap();
        assert_eq!(h_active.state, DomainHealthState::Banned);
        assert_eq!(h_active.last_error_code.as_deref(), Some("waf_403"));

        // Move into HalfOpen directly; requires RECOVERY_SUCCESS_THRESHOLD consecutive 200s.
        store
            .upsert_domain_health(
                &pid,
                "shop.example",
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
            .await
            .unwrap();
        store.ingest_telemetry_batch(&[ok_ev.clone()]).await.unwrap();
        let h1 = store.get_domain_health(&pid, "shop.example").await.unwrap().unwrap();
        assert_eq!(h1.state, DomainHealthState::HalfOpen);

        store.ingest_telemetry_batch(&[ok_ev.clone()]).await.unwrap();
        let h2 = store.get_domain_health(&pid, "shop.example").await.unwrap().unwrap();
        assert_eq!(h2.state, DomainHealthState::HalfOpen);

        store.ingest_telemetry_batch(&[ok_ev]).await.unwrap();
        let h3 = store.get_domain_health(&pid, "shop.example").await.unwrap().unwrap();
        assert_eq!(h3.state, DomainHealthState::Healthy);

        // Expired preflight_failover override is filtered from snapshot and pruned in housekeeping.
        let backup = store
            .list_proxies()
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.id != pid)
            .unwrap();
        store
            .upsert_slot_domain_override(
                &slot.id,
                "shop.example",
                &backup.id,
                "preflight_failover",
                Some(Utc::now() - Duration::seconds(5)),
            )
            .await
            .unwrap();
        let snap = store.compile_routing_snapshot(1).await.unwrap();
        assert!(
            !snap.slots[&slot.id]
                .domain_overrides
                .contains_key("shop.example")
        );
        assert!(store.run_housekeeping().await.unwrap());
        let slot_after = store.get_slot(&slot.id).await.unwrap().unwrap();
        assert!(slot_after.domain_overrides.is_empty());
    }
}
