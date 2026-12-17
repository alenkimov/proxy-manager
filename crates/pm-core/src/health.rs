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
            self.create_alert(
                "domain_banned",
                AlertSeverity::Warning,
                Some(proxy_id),
                None,
                Some(&domain),
                &format!("Proxy {} banned on {} ({})", proxy_id, domain, reason),
            )
            .await?;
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
    pub async fn ingest_telemetry_batch(&self, events: &[TelemetryEventInput]) -> Result<usize> {
        let slots: HashMap<String, _> = self
            .list_slots()
            .await?
            .into_iter()
            .map(|s| (s.id.clone(), s))
            .collect();
        let mut processed = 0usize;

        for ev in events {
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

            let prev = self.get_domain_health(&proxy_id, &domain).await?;
            let prev_ewma = prev.as_ref().and_then(|p| p.ewma_latency_ms);
            let new_ewma = match (prev_ewma, ev.latency_ms) {
                (Some(old), Some(sample)) => Some(old * (1.0 - EWMA_ALPHA) + sample * EWMA_ALPHA),
                (None, Some(sample)) => Some(sample),
                (old, None) => old,
            };

            let prev_streak = prev.as_ref().map(|p| p.fail_streak).unwrap_or(0);
            let (d403, d429, d200, new_streak, new_state, banned_until) = match ev.status_code {
                200..=399 => (0, 0, 1, 0, DomainHealthState::Healthy, None),
                402 => {
                    self.set_proxy_status(&proxy_id, ProxyStatus::PaymentRequired)
                        .await?;
                    self.create_alert(
                        "payment_required",
                        AlertSeverity::Critical,
                        Some(&proxy_id),
                        Some(&ev.slot_id),
                        Some(&domain),
                        &format!("Proxy {} returned HTTP 402 Payment Required", proxy_id),
                    )
                    .await?;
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
                _ => (
                    0,
                    0,
                    0,
                    prev_streak,
                    prev.as_ref()
                        .map(|p| p.state)
                        .unwrap_or(DomainHealthState::Healthy),
                    prev.as_ref().and_then(|p| p.banned_until),
                ),
            };

            let code_str = ev
                .error_code
                .clone()
                .unwrap_or_else(|| format!("http_{}", ev.status_code));
            self.upsert_domain_health(
                &proxy_id,
                &domain,
                new_state,
                banned_until,
                new_streak,
                new_ewma,
                0,
                d403,
                d429,
                d200,
                Some(&code_str),
            )
            .await?;

            if new_state == DomainHealthState::Banned
                && prev.as_ref().map(|p| p.state) != Some(DomainHealthState::Banned)
            {
                self.create_alert(
                    "domain_banned",
                    AlertSeverity::Warning,
                    Some(&proxy_id),
                    Some(&ev.slot_id),
                    Some(&domain),
                    &format!(
                        "Proxy {} auto-banned on {} after streak={} ({})",
                        proxy_id, domain, new_streak, code_str
                    ),
                )
                .await?;
                self.reconcile_slots_after_domain_ban(&proxy_id, &domain, &code_str)
                    .await?;
            }
            processed += 1;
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
            self.create_alert(
                "payment_required",
                AlertSeverity::Critical,
                Some(proxy_id),
                None,
                Some(domain_key),
                &format!("Upstream {} rejected CONNECT with 402 Payment Required", proxy_id),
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
                    self.create_alert(
                        "expired",
                        AlertSeverity::Critical,
                        Some(&p.id),
                        None,
                        None,
                        &format!("Proxy '{}' ({}:{}) has expired", p.label, p.host, p.port),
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
                    self.create_alert(
                        "expiring_soon",
                        sev,
                        Some(&p.id),
                        None,
                        None,
                        &format!(
                            "Proxy '{}' ({}:{}) expires in ~{}h",
                            p.label, p.host, p.port, hours
                        ),
                    )
                    .await?;
                }
            }
        }

        Ok(changed)
    }
}
