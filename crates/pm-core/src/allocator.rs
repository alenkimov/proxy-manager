use crate::db::Store;
use crate::models::{
    DomainHealthState, FailoverMode, IsolationMode, ProjectView, ProxyStatus, ProxyView, SlotView,
    SwapPreviewItem, normalize_domain_key,
};
use anyhow::{Result, bail};
use chrono::Utc;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

pub use crate::rebalance::compute_rebalance_plan;

#[derive(Debug, Clone, Deserialize)]
pub struct EnsureSlotRequest {
    #[serde(default = "default_project_slug")]
    pub project: String,
    pub external_identity_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub required_tags: Vec<String>,
    #[serde(default)]
    pub target_domains: Vec<String>,
    #[serde(default = "default_isolation")]
    pub isolation_mode: IsolationMode,
    #[serde(default = "default_failover")]
    pub failover_mode: FailoverMode,
    pub max_accounts_per_proxy_override: Option<i64>,
    pub preferred_proxy_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

fn default_project_slug() -> String {
    "default".to_string()
}

fn default_isolation() -> IsolationMode {
    IsolationMode::SharedByDomain
}

fn default_failover() -> FailoverMode {
    FailoverMode::PerDomain
}

#[derive(Debug, Clone)]
pub struct AllocationQuery<'a> {
    pub project: &'a ProjectView,
    pub target_domains: &'a [String],
    pub required_tags: &'a [String],
    pub isolation_mode: IsolationMode,
    pub max_accounts_override: Option<i64>,
    pub exclude_proxy_ids: &'a HashSet<String>,
    pub ignore_slot_id: Option<&'a str>,
}

/// Core multi-project proxy allocation engine:
/// - Enforces per-domain `1..N` account limits
/// - Allows safe cross-project reuse when target domains are disjoint
/// - Blocks cross-project collisions on exclusive domains
/// - Ranks candidates by: minimal domain overlap -> lowest EWMA latency -> cleanliness -> TTL -> /24 & ASN diversity
pub fn rank_candidate_proxies(
    query: &AllocationQuery<'_>,
    proxies: &[ProxyView],
    all_slots: &[SlotView],
    projects_by_id: &HashMap<String, ProjectView>,
) -> Vec<(String, f64)> {
    let now = Utc::now();
    let req_tags: HashSet<String> = query
        .required_tags
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    let target_domains: HashSet<String> = if query.target_domains.is_empty() {
        query
            .project
            .declared_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .collect()
    } else {
        query
            .target_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect()
    };

    let req_exclusive: HashSet<String> = query
        .project
        .exclusive_domains
        .iter()
        .map(|d| normalize_domain_key(d))
        .collect();

    let effective_domain_limit = query
        .max_accounts_override
        .unwrap_or(query.project.default_max_accounts_per_proxy)
        .max(1);

    // Precompute which /24 subnets and ASNs are already used by the requesting project for diversity scoring.
    let mut project_subnets: HashMap<String, usize> = HashMap::new();
    let mut project_asns: HashMap<u32, usize> = HashMap::new();
    let proxy_by_id: HashMap<&str, &ProxyView> =
        proxies.iter().map(|p| (p.id.as_str(), p)).collect();

    for slot in all_slots {
        if slot.project_id == query.project.id
            && query.ignore_slot_id != Some(slot.id.as_str())
            && let Some(pid) = &slot.primary_proxy_id
            && let Some(prx) = proxy_by_id.get(pid.as_str())
            && let Some(intel) = &prx.intel
        {
            if let Some(sub) = intel.exit_ip.as_deref().and_then(slash24) {
                *project_subnets.entry(sub).or_default() += 1;
            }
            if let Some(asn) = intel.asn {
                *project_asns.entry(asn).or_default() += 1;
            }
        }
    }

    // Build occupancy map: proxy_id -> list of active slots referencing it (either primary or override).
    let mut occupancy: HashMap<&str, Vec<&SlotView>> = HashMap::new();
    for slot in all_slots {
        if query.ignore_slot_id == Some(slot.id.as_str()) {
            continue;
        }
        let mut refs: HashSet<&str> = HashSet::new();
        if let Some(pid) = &slot.primary_proxy_id {
            refs.insert(pid.as_str());
        }
        for ov in &slot.domain_overrides {
            refs.insert(ov.proxy_id.as_str());
        }
        for pid in refs {
            occupancy.entry(pid).or_default().push(slot);
        }
    }

    let mut scored: Vec<(String, f64)> = Vec::new();

    'proxy_loop: for p in proxies {
        if query.exclude_proxy_ids.contains(&p.id) {
            continue;
        }
        if p.status != ProxyStatus::Active {
            continue;
        }
        if let Some(exp) = p.expires_at
            && exp <= now
        {
            continue;
        }

        // Check required tags subset.
        let p_tags: HashSet<String> = p.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
        if !req_tags.is_subset(&p_tags) {
            continue;
        }

        // Check none of the target domains is banned on this proxy.
        for dh in &p.domain_health {
            if target_domains.contains(&dh.domain_key)
                && dh.state == DomainHealthState::Banned
                && dh.banned_until.map(|u| u > now).unwrap_or(true)
            {
                continue 'proxy_loop;
            }
        }

        let occupants = occupancy.get(p.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
        let account_occupants_count = occupants
            .iter()
            .filter(|s| s.isolation_mode != IsolationMode::SharedReadonly)
            .count();

        // SharedReadonly slots piggyback on non-exclusive shared proxies without consuming
        // account quota, while ExclusiveProxy remains strictly isolated from every other slot.
        if query.isolation_mode != IsolationMode::SharedReadonly
            && (account_occupants_count as i64) >= p.max_slots
        {
            continue;
        }

        if query.isolation_mode == IsolationMode::ExclusiveProxy && !occupants.is_empty() {
            continue;
        }
        if occupants
            .iter()
            .any(|s| s.isolation_mode == IsolationMode::ExclusiveProxy)
        {
            continue;
        }

        // Enforce cross-project anti-collision & per-domain 1..N limits.
        let mut overlapping_slots_count: usize = 0;
        let mut per_domain_counts: HashMap<&str, i64> = HashMap::new();

        for occ in occupants {
            if occ.isolation_mode == IsolationMode::SharedReadonly {
                continue;
            }
            let occ_proj = projects_by_id.get(&occ.project_id);
            let occ_domains: HashSet<String> = if occ.target_domains.is_empty() {
                occ_proj
                    .map(|pr| {
                        pr.declared_domains
                            .iter()
                            .map(|d| normalize_domain_key(d))
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                occ.target_domains
                    .iter()
                    .map(|d| normalize_domain_key(d))
                    .collect()
            };

            let occ_exclusive: HashSet<String> = occ_proj
                .map(|pr| {
                    pr.exclusive_domains
                        .iter()
                        .map(|d| normalize_domain_key(d))
                        .collect()
                })
                .unwrap_or_default();

            let mut any_overlap = false;
            for d in &target_domains {
                if occ_domains.contains(d) {
                    any_overlap = true;
                    // Cross-project exclusive domain collision check (always respected, even by SharedReadonly).
                    if occ.project_id != query.project.id
                        && (req_exclusive.contains(d) || occ_exclusive.contains(d))
                    {
                        continue 'proxy_loop;
                    }
                    if query.isolation_mode != IsolationMode::SharedReadonly {
                        let cnt = per_domain_counts.entry(d.as_str()).or_insert(0);
                        *cnt += 1;
                        if *cnt >= effective_domain_limit {
                            continue 'proxy_loop;
                        }
                    }
                }
            }
            if any_overlap {
                overlapping_slots_count += 1;
            }
        }

        // Lower score is better.
        let mut score = 0.0_f64;

        // Priority 1: Prefer zero domain overlap for account slots; for SharedReadonly spread evenly across least-loaded shared proxies.
        if query.isolation_mode == IsolationMode::SharedReadonly {
            score += (occupants.len() as f64) * 300.0;
        } else {
            score += (overlapping_slots_count as f64) * 10_000.0;
            score += (account_occupants_count as f64) * 150.0;
        }

        // Priority 2: Latency on target domains (or fallback to Tier 0/1 ping).
        let mut domain_latencies = Vec::new();
        for dh in &p.domain_health {
            if target_domains.contains(&dh.domain_key) {
                if let Some(lat) = dh.ewma_latency_ms {
                    domain_latencies.push(lat);
                }
                if dh.state == DomainHealthState::Degraded {
                    score += 500.0;
                }
            }
        }
        let latency_ms = if !domain_latencies.is_empty() {
            domain_latencies.iter().sum::<f64>() / (domain_latencies.len() as f64)
        } else {
            p.intel
                .as_ref()
                .and_then(|i| i.connect_ms.or(i.ping_ms))
                .map(|v| v as f64)
                .unwrap_or(180.0)
        };
        score += latency_ms * 2.0;

        // Priority 3: IP purity (fraud score + blocklist hits).
        if let Some(intel) = &p.intel {
            if let Some(fs) = intel.fraud_score {
                score += f64::from(fs) * 8.0;
            }
            score += (intel.blocklist_hits.len() as f64) * 400.0;
            // Priority 4: /24 subnet and ASN diversity for same project.
            if let Some(sub) = intel.exit_ip.as_deref().and_then(slash24)
                && let Some(&cnt) = project_subnets.get(&sub)
            {
                score += (cnt as f64) * 600.0;
            }
            if let Some(asn) = intel.asn
                && let Some(&cnt) = project_asns.get(&asn)
            {
                score += (cnt as f64) * 120.0;
            }
        } else {
            // Unchecked proxy gets mild penalty compared to verified proxies.
            score += 250.0;
        }

        // Priority 5: Expiry headroom (penalize proxies marked del-np or expiring within 72h without auto-renewal).
        let is_del_np = p.provider_meta.as_ref().map(|m| m.del_np).unwrap_or(false);
        let auto_renewing = p
            .provider_meta
            .as_ref()
            .map(|m| m.auto_renewal == Some(true) && !m.del_np)
            .unwrap_or(false);
        if is_del_np {
            score += 2000.0;
        } else if !auto_renewing && let Some(exp) = p.expires_at {
            let hours_left = (exp - now).num_hours();
            if hours_left < 72 {
                score += ((72 - hours_left.max(0)) as f64) * 20.0;
            }
        }

        scored.push((p.id.clone(), score));
    }

    scored.sort_by(|a, b| a.1.total_cmp(&b.1));
    scored
}

fn slash24(ip: &str) -> Option<String> {
    let parsed: std::net::Ipv4Addr = ip.parse().ok()?;
    let o = parsed.octets();
    Some(format!("{}.{}.{}.0/24", o[0], o[1], o[2]))
}

impl Store {
    /// Idempotently creates or returns an existing sticky slot for `(project, external_identity_id)`.
    pub async fn ensure_slot(&self, req: EnsureSlotRequest) -> Result<SlotView> {
        let project = self
            .get_project_by_slug(&req.project)
            .await?
            .ok_or_else(|| anyhow::anyhow!("project '{}' not found", req.project))?;

        let all_slots = self.list_slots().await?;
        if let Some(existing) = all_slots.iter().find(|s| {
            s.project_id == project.id && s.external_identity_id == req.external_identity_id
        }) {
            return Ok(existing.clone());
        }

        let clean_tags: Vec<String> = req
            .required_tags
            .iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let clean_domains: Vec<String> = if req.target_domains.is_empty() {
            project.declared_domains.clone()
        } else {
            req.target_domains
                .iter()
                .map(|d| normalize_domain_key(d))
                .filter(|d| !d.is_empty())
                .collect()
        };

        let proxies = self.list_proxies().await?;
        let projects_by_id: HashMap<String, ProjectView> = self
            .list_projects()
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();

        let exclude = HashSet::new();
        let chosen_proxy_id = if let Some(ref pref) = req.preferred_proxy_id {
            if proxies
                .iter()
                .any(|p| &p.id == pref && p.status.is_routable())
            {
                Some(pref.clone())
            } else {
                bail!("preferred proxy '{}' not found or not active", pref);
            }
        } else {
            let candidates = rank_candidate_proxies(
                &AllocationQuery {
                    project: &project,
                    target_domains: &clean_domains,
                    required_tags: &clean_tags,
                    isolation_mode: req.isolation_mode,
                    max_accounts_override: req.max_accounts_per_proxy_override,
                    exclude_proxy_ids: &exclude,
                    ignore_slot_id: None,
                },
                &proxies,
                &all_slots,
                &projects_by_id,
            );
            candidates.first().map(|(id, _)| id.clone())
        };

        let label = if req.label.trim().is_empty() {
            req.external_identity_id.clone()
        } else {
            req.label.trim().to_string()
        };

        let slot_id = self
            .insert_slot(crate::db::InsertSlotParams {
                project_id: &project.id,
                project_slug: &project.slug,
                external_identity_id: &req.external_identity_id,
                label: &label,
                required_tags: &clean_tags,
                target_domains: &clean_domains,
                isolation_mode: req.isolation_mode,
                failover_mode: req.failover_mode,
                max_accounts_override: req.max_accounts_per_proxy_override,
                primary_proxy_id: chosen_proxy_id.as_deref(),
                pinned: req.pinned,
            })
            .await?;

        self.record_event(
            "slot_created",
            chosen_proxy_id.as_deref(),
            Some(&slot_id),
            None,
            &format!(
                "Assigned slot '{}' ({}) -> {:?}",
                label, req.external_identity_id, chosen_proxy_id
            ),
        )
        .await?;

        self.get_slot(&slot_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("created slot disappeared"))
    }

    /// Hot-swaps a slot onto a specific `target_proxy_id` or automatically picks the best replacement.
    /// Returns `(updated_slot, old_proxy_id)`.
    pub async fn swap_slot(
        &self,
        slot_id: &str,
        target_proxy_id: Option<&str>,
        reason: &str,
    ) -> Result<(SlotView, Option<String>)> {
        let all_slots = self.list_slots().await?;
        let slot = all_slots
            .iter()
            .find(|s| s.id == slot_id)
            .ok_or_else(|| anyhow::anyhow!("slot '{}' not found", slot_id))?
            .clone();

        let proxies = self.list_proxies().await?;
        let projects_by_id: HashMap<String, ProjectView> = self
            .list_projects()
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let project = projects_by_id
            .get(&slot.project_id)
            .ok_or_else(|| anyhow::anyhow!("project not found for slot"))?;

        let mut exclude = HashSet::new();
        if let Some(ref old) = slot.primary_proxy_id {
            exclude.insert(old.clone());
        }

        let new_proxy_id = if let Some(pid) = target_proxy_id {
            if !proxies.iter().any(|p| p.id == pid) {
                bail!("target proxy '{}' not found", pid);
            }
            pid.to_string()
        } else {
            let ranked = rank_candidate_proxies(
                &AllocationQuery {
                    project,
                    target_domains: &slot.target_domains,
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
            ranked.first().map(|(id, _)| id.clone()).ok_or_else(|| {
                anyhow::anyhow!(
                    "no eligible replacement proxy available for slot {}",
                    slot_id
                )
            })?
        };

        let old_proxy_id = slot.primary_proxy_id.clone();
        self.update_slot_primary_proxy(slot_id, Some(&new_proxy_id))
            .await?;

        self.record_event(
            "slot_swapped",
            Some(&new_proxy_id),
            Some(slot_id),
            None,
            &format!(
                "Hot-swapped slot '{}' from {:?} -> {} ({})",
                slot.label, old_proxy_id, new_proxy_id, reason
            ),
        )
        .await?;

        let updated = self
            .get_slot(slot_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("slot disappeared"))?;
        Ok((updated, old_proxy_id))
    }

    /// Previews or executes a 1-click evacuation of all slots currently bound to `proxy_id`.
    pub async fn swap_all_slots_on_proxy(
        &self,
        proxy_id: &str,
        dry_run: bool,
    ) -> Result<Vec<SwapPreviewItem>> {
        let mut all_slots = self.list_slots().await?;
        let proxies = self.list_proxies().await?;
        let proxy_labels: HashMap<String, String> = proxies
            .iter()
            .map(|p| (p.id.clone(), p.label.clone()))
            .collect();
        let projects_by_id: HashMap<String, ProjectView> = self
            .list_projects()
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();

        let affected_indices: Vec<usize> = all_slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.primary_proxy_id.as_deref() == Some(proxy_id))
            .map(|(i, _)| i)
            .collect();

        let mut exclude = HashSet::new();
        exclude.insert(proxy_id.to_string());

        let mut plan = Vec::with_capacity(affected_indices.len());
        for idx in affected_indices {
            let slot = all_slots[idx].clone();
            let project = match projects_by_id.get(&slot.project_id) {
                Some(p) => p,
                None => continue,
            };
            let ranked = rank_candidate_proxies(
                &AllocationQuery {
                    project,
                    target_domains: &slot.target_domains,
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
            if let Some((new_pid, _)) = ranked.first() {
                all_slots[idx].primary_proxy_id = Some(new_pid.clone());
                if !dry_run {
                    self.update_slot_primary_proxy(&slot.id, Some(new_pid))
                        .await?;
                    self.record_event(
                        "slot_evacuated",
                        Some(new_pid),
                        Some(&slot.id),
                        None,
                        &format!("1-click evacuated from {} -> {}", proxy_id, new_pid),
                    )
                    .await?;
                }
                plan.push(SwapPreviewItem {
                    slot_id: slot.id,
                    project_slug: slot.project_slug,
                    external_identity_id: slot.external_identity_id,
                    label: slot.label,
                    old_proxy_id: proxy_id.to_string(),
                    new_proxy_id: Some(new_pid.clone()),
                    new_proxy_label: proxy_labels.get(new_pid).cloned(),
                    error: None,
                });
            } else {
                plan.push(SwapPreviewItem {
                    slot_id: slot.id,
                    project_slug: slot.project_slug,
                    external_identity_id: slot.external_identity_id,
                    label: slot.label,
                    old_proxy_id: proxy_id.to_string(),
                    new_proxy_id: None,
                    new_proxy_label: None,
                    error: Some("No eligible backup proxy matches tags/limits".to_string()),
                });
            }
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::SecretVault;
    use crate::db::CreateProjectInput;
    use crate::models::{ProxyKind, ProxyProtocol};
    use crate::parser::parse_bulk_proxies;

    #[tokio::test]
    async fn cross_project_disjoint_reuse_and_exclusive_collision_protection() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([1u8; 32]))
            .await
            .unwrap();

        let parsed = parse_bulk_proxies(
            "http://1.1.1.1:8080 #fast-eu\nhttp://2.2.2.2:8080 #fast-eu",
            ProxyProtocol::Http,
            ProxyKind::StaticIsp,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();

        store
            .create_project(CreateProjectInput {
                slug: "bot_a".into(),
                name: "Bot A".into(),
                declared_domains: vec!["api.alpha.example".into(), "shop.beta.example".into()],
                exclusive_domains: vec!["shop.beta.example".into()],
                default_max_accounts_per_proxy: 1,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();

        store
            .create_project(CreateProjectInput {
                slug: "bot_b".into(),
                name: "Bot B".into(),
                declared_domains: vec!["api.gamma.example".into()],
                exclusive_domains: vec!["api.gamma.example".into()],
                default_max_accounts_per_proxy: 1,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();

        // Slot 1 (Bot A) takes proxy #1.
        let s1 = store
            .ensure_slot(EnsureSlotRequest {
                project: "bot_a".into(),
                external_identity_id: "acct:100".into(),
                label: "Acct #100".into(),
                required_tags: vec!["fast-eu".into()],
                target_domains: vec![],
                isolation_mode: IsolationMode::SharedByDomain,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();
        assert!(s1.primary_proxy_id.is_some());

        // Slot 2 (Bot A) MUST NOT share proxy #1 because default_max_accounts_per_proxy == 1 on api.alpha.example!
        let s2 = store
            .ensure_slot(EnsureSlotRequest {
                project: "bot_a".into(),
                external_identity_id: "acct:200".into(),
                label: "Acct #200".into(),
                required_tags: vec!["fast-eu".into()],
                target_domains: vec![],
                isolation_mode: IsolationMode::SharedByDomain,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();
        assert_ne!(s1.primary_proxy_id, s2.primary_proxy_id);

        // Slot 3 (Bot B) CAN reuse one of those 2 proxies because domains are disjoint!
        let s3 = store
            .ensure_slot(EnsureSlotRequest {
                project: "bot_b".into(),
                external_identity_id: "svc:44".into(),
                label: "Service #44".into(),
                required_tags: vec!["fast-eu".into()],
                target_domains: vec![],
                isolation_mode: IsolationMode::SharedByDomain,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();
        assert!(
            s3.primary_proxy_id == s1.primary_proxy_id
                || s3.primary_proxy_id == s2.primary_proxy_id
        );
    }

    #[tokio::test]
    async fn shared_readonly_coexists_on_full_shared_proxy_but_never_touches_exclusive() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([2u8; 32]))
            .await
            .unwrap();

        let parsed = parse_bulk_proxies(
            "http://10.0.1.1:8080\nhttp://10.0.1.2:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticIsp,
            &[],
        );
        // max_slots = 1 so the shared proxy is immediately at 1/1 capacity.
        store.import_proxies(&parsed.parsed, 1, None).await.unwrap();

        store
            .create_project(CreateProjectInput {
                slug: "trader".into(),
                name: "Trader".into(),
                declared_domains: vec!["api.market.example".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 1,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();

        let excl = store
            .ensure_slot(EnsureSlotRequest {
                project: "trader".into(),
                external_identity_id: "acct:vip".into(),
                label: "VIP Trader".into(),
                required_tags: vec![],
                target_domains: vec![],
                isolation_mode: IsolationMode::ExclusiveProxy,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: Some(1),
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();

        let shared = store
            .ensure_slot(EnsureSlotRequest {
                project: "trader".into(),
                external_identity_id: "acct:std".into(),
                label: "Std Account".into(),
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
        assert_ne!(excl.primary_proxy_id, shared.primary_proxy_id);

        // Normal account slot gets None (both proxies at capacity / exclusive).
        let extra_acct = store
            .ensure_slot(EnsureSlotRequest {
                project: "trader".into(),
                external_identity_id: "acct:extra".into(),
                label: "Extra".into(),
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
        assert!(extra_acct.primary_proxy_id.is_none());

        // Read-only scanner MUST NOT land on ExclusiveProxy, and MUST succeed on the full SharedByDomain proxy.
        let scanner = store
            .ensure_slot(EnsureSlotRequest {
                project: "trader".into(),
                external_identity_id: "tool:scanner".into(),
                label: "Read-only Scanner".into(),
                required_tags: vec![],
                target_domains: vec![],
                isolation_mode: IsolationMode::SharedReadonly,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();
        assert_eq!(scanner.primary_proxy_id, shared.primary_proxy_id);
        assert_ne!(scanner.primary_proxy_id, excl.primary_proxy_id);

        // Verify ProxyView splits account quota (1) from auxiliary shared_readonly + override bindings.
        let shared_pid = shared.primary_proxy_id.clone().unwrap();
        store
            .upsert_slot_domain_override(&excl.id, "api.one.example", &shared_pid, "manual", None)
            .await
            .unwrap();
        // Same-proxy override on an existing account slot must not double-count.
        store
            .upsert_slot_domain_override(&shared.id, "api.one.example", &shared_pid, "manual", None)
            .await
            .unwrap();
        let proxies = store.list_proxies().await.unwrap();
        let shared_view = proxies.iter().find(|p| p.id == shared_pid).unwrap();
        assert_eq!(shared_view.account_slots_count, 1);
        assert_eq!(shared_view.aux_slots_count, 2);
        assert_eq!(shared_view.active_slots_count, 3);
    }
}
