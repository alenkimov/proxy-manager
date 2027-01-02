use crate::allocator::{AllocationQuery, rank_candidate_proxies};
use crate::crypto::{decode_hash_hex, hash_token_bytes, verify_token_constant_time};
use crate::db::Store;
use crate::endpoint_metrics::{ProxyRtoStats, is_elevated_rto};
use crate::models::{
    DomainHealthState, DomainHealthView, FailoverMode, ProjectView, ProxyCredentials,
    ProxyProtocol, ProxyStatus, normalize_domain_key,
};
use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use subtle::ConstantTimeEq;

/// Lock-free compiled upstream proxy target stored inside `ArcSwap<RoutingSnapshot>`.
#[derive(Debug, Clone)]
pub struct CompiledProxy {
    pub id: String,
    pub label: String,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub credentials: Option<ProxyCredentials>,
    pub status: ProxyStatus,
    pub tags: HashSet<String>,
    pub banned_domains: HashSet<String>,
    pub recovering_domains: HashSet<String>,
}

/// Lock-free compiled slot stored inside `ArcSwap<RoutingSnapshot>`.
#[derive(Debug, Clone)]
pub struct CompiledSlot {
    pub id: String,
    pub project_id: String,
    pub project_slug: String,
    pub token_hash: [u8; 32],
    pub primary_proxy_id: Option<String>,
    pub domain_overrides: HashMap<String, String>,
    pub backup_pool: Vec<String>,
    pub failover_mode: FailoverMode,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
pub struct CompiledProject {
    pub id: String,
    pub slug: String,
    pub exclusive_domains: HashSet<String>,
}

/// Immutable routing table swapped atomically via `ArcSwap<RoutingSnapshot>`.
/// Zero SQLite calls and zero Mutex locks on the Data Plane hot path.
#[derive(Debug, Default)]
pub struct RoutingSnapshot {
    pub version: u64,
    pub proxies: HashMap<String, CompiledProxy>,
    pub slots: HashMap<String, CompiledSlot>,
    pub projects: HashMap<String, CompiledProject>,
    /// Map of `(proxy_id, exclusive_domain) -> set of project_ids` for runtime collision detection.
    pub proxy_exclusive_owners: HashMap<(String, String), HashSet<String>>,
    /// Tag -> ordered list of healthy proxy IDs for stateless `pool.<tag>.<project>` selectors.
    pub tag_pools: HashMap<String, Vec<String>>,
    /// Optional BLAKE3 hash of the dedicated dynamic pool token (`PM_POOL_TOKEN`).
    pub pool_token_hash: Option<[u8; 32]>,
    pool_rr_cursor: AtomicUsize,
}

#[derive(Debug, Clone)]
pub enum RouteResolution {
    /// Ordered candidate proxy chain (primary/override first, then up to 2 pre-flight backups).
    Chain {
        slot_id: Option<String>,
        candidates: Vec<CompiledProxy>,
        collision_warning: bool,
    },
    AuthFailed,
    NoHealthyProxy,
}

impl RoutingSnapshot {
    pub fn from_parts(
        version: u64,
        proxies: HashMap<String, CompiledProxy>,
        slots: HashMap<String, CompiledSlot>,
    ) -> Self {
        Self {
            version,
            proxies,
            slots,
            projects: HashMap::new(),
            proxy_exclusive_owners: HashMap::new(),
            tag_pools: HashMap::new(),
            pool_token_hash: None,
            pool_rr_cursor: AtomicUsize::new(0),
        }
    }

    /// Authenticates `username:password` and resolves the ordered upstream proxy chain for `domain_key`.
    /// Supports both sticky slots (`s_<slug>_<ulid>`) and dynamic pool selectors (`pool.<tag>.<project>`).
    pub fn resolve(&self, username: &str, password: &str, domain_key: &str) -> RouteResolution {
        let domain = normalize_domain_key(domain_key);

        // Case 1: Sticky slot lookup (O(1) HashMap + constant-time blake3 verify).
        if let Some(slot) = self.slots.get(username) {
            if !verify_token_constant_time(password, &slot.token_hash) {
                return RouteResolution::AuthFailed;
            }
            return self.resolve_slot(slot, &domain);
        }

        // Case 2: Dynamic pool selector `pool.<tag>.<project>` (RFC 7617-safe dot notation).
        if let Some(rest) = username.strip_prefix("pool.") {
            let mut parts = rest.splitn(2, '.');
            let tag = parts.next().unwrap_or("").to_ascii_lowercase();
            let project = parts.next().unwrap_or("default");
            if !self.verify_pool_auth(project, password) {
                return RouteResolution::AuthFailed;
            }
            if let Some(pool_ids) = self.tag_pools.get(&tag) {
                if pool_ids.is_empty() {
                    return RouteResolution::NoHealthyProxy;
                }
                let start = self.pool_rr_cursor.fetch_add(1, Ordering::Relaxed) % pool_ids.len();
                let mut candidates = Vec::with_capacity(3);
                for offset in 0..pool_ids.len() {
                    let pid = &pool_ids[(start + offset) % pool_ids.len()];
                    if let Some(prx) = self.proxies.get(pid)
                        && prx.status.is_routable()
                        && !prx.banned_domains.contains(&domain)
                    {
                        candidates.push(prx.clone());
                        if candidates.len() >= 3 {
                            break;
                        }
                    }
                }
                if candidates.is_empty() {
                    return RouteResolution::NoHealthyProxy;
                }
                return RouteResolution::Chain {
                    slot_id: None,
                    candidates,
                    collision_warning: false,
                };
            }
        }

        RouteResolution::AuthFailed
    }

    fn verify_pool_auth(&self, project: &str, password: &str) -> bool {
        if password.is_empty() {
            return false;
        }
        let actual = hash_token_bytes(password);
        if let Some(ref expected) = self.pool_token_hash {
            return actual.ct_eq(expected).into();
        }
        let project_scoped = self.projects.values().any(|p| p.slug == project)
            || self.slots.values().any(|s| s.project_slug == project);
        let mut matched = false;
        for slot in self.slots.values() {
            if project_scoped && slot.project_slug != project {
                continue;
            }
            let eq: bool = actual.ct_eq(&slot.token_hash).into();
            matched |= eq;
        }
        matched
    }

    fn resolve_slot(&self, slot: &CompiledSlot, domain: &str) -> RouteResolution {
        let mut candidates = Vec::with_capacity(3);
        let mut seen = HashSet::new();
        let mut collision_warning = false;

        let try_push = |pid: &str,
                        candidates: &mut Vec<CompiledProxy>,
                        seen: &mut HashSet<String>,
                        collision_warning: &mut bool| {
            if !seen.insert(pid.to_string()) {
                return;
            }
            if let Some(prx) = self.proxies.get(pid)
                && prx.status.is_routable()
                && !prx.banned_domains.contains(domain)
            {
                if let Some(owners) = self
                    .proxy_exclusive_owners
                    .get(&(pid.to_string(), domain.to_string()))
                    && owners.iter().any(|owner_pid| owner_pid != &slot.project_id)
                {
                    *collision_warning = true;
                }
                candidates.push(prx.clone());
            }
        };

        // 1. Per-domain override takes highest priority.
        if let Some(ov_pid) = slot.domain_overrides.get(domain) {
            try_push(ov_pid, &mut candidates, &mut seen, &mut collision_warning);
        }

        // 2. Slot primary proxy.
        if let Some(ref primary_pid) = slot.primary_proxy_id {
            try_push(
                primary_pid,
                &mut candidates,
                &mut seen,
                &mut collision_warning,
            );
        }

        // 3. Pre-computed backup proxies for transparent pre-flight failover (unless pinned).
        if !slot.pinned {
            for backup_pid in &slot.backup_pool {
                if candidates.len() >= 3 {
                    break;
                }
                try_push(
                    backup_pid,
                    &mut candidates,
                    &mut seen,
                    &mut collision_warning,
                );
            }
        }

        if candidates.is_empty() {
            RouteResolution::NoHealthyProxy
        } else {
            RouteResolution::Chain {
                slot_id: Some(slot.id.clone()),
                candidates,
                collision_warning,
            }
        }
    }
}

fn read_pool_token_hash() -> Option<[u8; 32]> {
    std::env::var("PM_POOL_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| hash_token_bytes(&s))
}

fn partition_domain_health(
    health_all: Vec<DomainHealthView>,
    now: DateTime<Utc>,
) -> (
    HashMap<String, HashSet<String>>,
    HashMap<String, HashSet<String>>,
) {
    let mut banned: HashMap<String, HashSet<String>> = HashMap::new();
    let mut recovering: HashMap<String, HashSet<String>> = HashMap::new();
    for h in health_all {
        if h.state == DomainHealthState::Banned && h.banned_until.map(|u| u > now).unwrap_or(true) {
            banned.entry(h.proxy_id).or_default().insert(h.domain_key);
        } else if crate::health::is_l4_recoverable_health(&h) {
            recovering
                .entry(h.proxy_id)
                .or_default()
                .insert(h.domain_key);
        }
    }
    (banned, recovering)
}

fn select_backup_pool(
    ranked: Vec<(String, f64)>,
    target_domains: &[String],
    project_declared: &[String],
    rto_stats: &ProxyRtoStats,
    max_backups: usize,
) -> Vec<String> {
    let eff_domains: Vec<String> = if target_domains.is_empty() {
        project_declared
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect()
    } else {
        target_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect()
    };

    let mut clean = Vec::new();
    let mut elevated: Vec<(f64, String)> = Vec::new();
    for (pid, _score) in ranked {
        let (mut worst_errs, mut worst_rate) = rto_stats
            .by_proxy
            .get(&pid)
            .copied()
            .unwrap_or((0, 0.0));
        let mut flagged = is_elevated_rto(worst_errs, worst_rate);
        for d in &eff_domains {
            if let Some(&(errs, rate)) = rto_stats.by_proxy_domain.get(&(pid.clone(), d.clone())) {
                if rate > worst_rate || (rate == worst_rate && errs > worst_errs) {
                    worst_errs = errs;
                    worst_rate = rate;
                }
                if is_elevated_rto(errs, rate) {
                    flagged = true;
                }
            }
        }
        if flagged {
            elevated.push((worst_rate, pid));
        } else {
            clean.push(pid);
        }
    }

    if !clean.is_empty() {
        return clean.into_iter().take(max_backups).collect();
    }
    elevated.sort_by(|a, b| a.0.total_cmp(&b.0));
    elevated
        .into_iter()
        .take(max_backups)
        .map(|(_, pid)| pid)
        .collect()
}

impl Store {
    pub async fn compile_routing_snapshot(&self, version: u64) -> Result<RoutingSnapshot> {
        let now = Utc::now();
        let raw_proxies = self.list_all_raw_proxies().await?;
        let proxy_views = self.list_proxies().await?;
        let health_all = self.list_all_domain_health_flat().await?;
        let rto_stats = self.load_proxy_rto_stats_1h(now).await?;
        let all_slots = self.list_slots().await?;
        let token_hashes = self.load_slot_token_hashes().await?;
        let projects_list = self.list_projects().await?;

        let (mut banned_by_proxy, mut recovering_by_proxy) =
            partition_domain_health(health_all, now);

        let mut proxies = HashMap::with_capacity(raw_proxies.len());
        let mut tag_pools: HashMap<String, Vec<String>> = HashMap::new();
        for raw in raw_proxies {
            let expired = raw.expires_at.map(|e| e <= now).unwrap_or(false);
            let eff_status = if expired {
                ProxyStatus::Expired
            } else {
                raw.status
            };
            let tags_set: HashSet<String> =
                raw.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
            if eff_status.is_routable() {
                for t in &tags_set {
                    tag_pools.entry(t.clone()).or_default().push(raw.id.clone());
                }
            }
            proxies.insert(
                raw.id.clone(),
                CompiledProxy {
                    banned_domains: banned_by_proxy.remove(&raw.id).unwrap_or_default(),
                    recovering_domains: recovering_by_proxy.remove(&raw.id).unwrap_or_default(),
                    id: raw.id,
                    label: raw.label,
                    protocol: raw.protocol,
                    host: raw.host,
                    port: raw.port,
                    credentials: raw.credentials,
                    status: eff_status,
                    tags: tags_set,
                },
            );
        }

        let projects_by_id: HashMap<String, ProjectView> = projects_list
            .iter()
            .map(|p| (p.id.clone(), p.clone()))
            .collect();
        let mut compiled_projects = HashMap::with_capacity(projects_list.len());
        for p in projects_list {
            compiled_projects.insert(
                p.id.clone(),
                CompiledProject {
                    id: p.id,
                    slug: p.slug,
                    exclusive_domains: p
                        .exclusive_domains
                        .into_iter()
                        .map(|d| normalize_domain_key(&d))
                        .collect(),
                },
            );
        }

        let mut proxy_exclusive_owners: HashMap<(String, String), HashSet<String>> = HashMap::new();
        let mut compiled_slots = HashMap::with_capacity(all_slots.len());

        for slot in &all_slots {
            let Some(hash_hex) = token_hashes.get(&slot.id) else {
                continue;
            };
            let Some(token_hash) = decode_hash_hex(hash_hex) else {
                continue;
            };

            if let (Some(pid), Some(proj)) = (
                &slot.primary_proxy_id,
                compiled_projects.get(&slot.project_id),
            ) {
                for excl in &proj.exclusive_domains {
                    proxy_exclusive_owners
                        .entry((pid.clone(), excl.clone()))
                        .or_default()
                        .insert(slot.project_id.clone());
                }
            }

            let mut exclude = HashSet::new();
            if let Some(ref p) = slot.primary_proxy_id {
                exclude.insert(p.clone());
            }
            let backup_pool = if let Some(project) = projects_by_id.get(&slot.project_id) {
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
                    &proxy_views,
                    &all_slots,
                    &projects_by_id,
                );
                select_backup_pool(
                    ranked,
                    &slot.target_domains,
                    &project.declared_domains,
                    &rto_stats,
                    3,
                )
            } else {
                Vec::new()
            };

            let domain_overrides: HashMap<String, String> = slot
                .domain_overrides
                .iter()
                .filter(|o| o.expires_at.map(|e| e > now).unwrap_or(true))
                .map(|o| (o.domain_key.clone(), o.proxy_id.clone()))
                .collect();

            compiled_slots.insert(
                slot.id.clone(),
                CompiledSlot {
                    id: slot.id.clone(),
                    project_id: slot.project_id.clone(),
                    project_slug: slot.project_slug.clone(),
                    token_hash,
                    primary_proxy_id: slot.primary_proxy_id.clone(),
                    domain_overrides,
                    backup_pool,
                    failover_mode: slot.failover_mode,
                    pinned: slot.pinned,
                },
            );
        }

        Ok(RoutingSnapshot {
            version,
            proxies,
            slots: compiled_slots,
            projects: compiled_projects,
            proxy_exclusive_owners,
            tag_pools,
            pool_token_hash: read_pool_token_hash(),
            pool_rr_cursor: AtomicUsize::new(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_proxy(id: &str, tag: &str) -> CompiledProxy {
        CompiledProxy {
            id: id.into(),
            label: id.into(),
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".into(),
            port: 8080,
            credentials: None,
            status: ProxyStatus::Active,
            tags: HashSet::from([tag.to_string()]),
            banned_domains: HashSet::new(),
            recovering_domains: HashSet::new(),
        }
    }

    fn sample_slot(id: &str, project_slug: &str, token: &str, proxy_id: &str) -> CompiledSlot {
        CompiledSlot {
            id: id.into(),
            project_id: format!("prj_{project_slug}"),
            project_slug: project_slug.into(),
            token_hash: hash_token_bytes(token),
            primary_proxy_id: Some(proxy_id.into()),
            domain_overrides: HashMap::new(),
            backup_pool: Vec::new(),
            failover_mode: FailoverMode::PerDomain,
            pinned: false,
        }
    }

    #[test]
    fn dynamic_pool_requires_valid_pool_or_project_slot_token() {
        let mut snap = RoutingSnapshot::from_parts(
            1,
            HashMap::from([("p1".into(), sample_proxy("p1", "eu"))]),
            HashMap::from([
                ("s_a".into(), sample_slot("s_a", "proj_a", "tok_a", "p1")),
                ("s_b".into(), sample_slot("s_b", "proj_b", "tok_b", "p1")),
            ]),
        );
        snap.tag_pools.insert("eu".into(), vec!["p1".into()]);

        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "", "example.com"),
            RouteResolution::AuthFailed
        ));
        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "wrong", "example.com"),
            RouteResolution::AuthFailed
        ));
        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "tok_b", "example.com"),
            RouteResolution::AuthFailed
        ));
        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "tok_a", "example.com"),
            RouteResolution::Chain { slot_id: None, .. }
        ));
        assert!(matches!(
            snap.resolve("pool.eu.default", "tok_b", "example.com"),
            RouteResolution::Chain { slot_id: None, .. }
        ));

        snap.pool_token_hash = Some(hash_token_bytes("pool_secret"));
        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "tok_a", "example.com"),
            RouteResolution::AuthFailed
        ));
        assert!(matches!(
            snap.resolve("pool.eu.proj_a", "pool_secret", "example.com"),
            RouteResolution::Chain { slot_id: None, .. }
        ));
    }

    #[test]
    fn dynamic_pool_fails_closed_when_no_tokens_configured() {
        let mut snap = RoutingSnapshot::from_parts(
            1,
            HashMap::from([("p1".into(), sample_proxy("p1", "eu"))]),
            HashMap::new(),
        );
        snap.tag_pools.insert("eu".into(), vec!["p1".into()]);

        assert!(matches!(
            snap.resolve("pool.eu.default", "", "example.com"),
            RouteResolution::AuthFailed
        ));
        assert!(matches!(
            snap.resolve("pool.eu.default", "local", "example.com"),
            RouteResolution::AuthFailed
        ));
    }

    #[test]
    fn syn_rto_backup_guard_excludes_high_rto_and_falls_back_gracefully() {
        let ranked = vec![
            ("p_rto".into(), 10.0),
            ("p_single_blip".into(), 20.0),
            ("p_clean".into(), 30.0),
        ];
        let mut rto = ProxyRtoStats::default();
        // p_rto: 3 timeouts / 4 total = 0.75 (excluded when clean backups exist).
        rto.by_proxy.insert("p_rto".into(), (3, 0.75));
        // p_single_blip: 1 timeout / 1 total = 1.0 (< min 2 errors -> still clean).
        rto.by_proxy.insert("p_single_blip".into(), (1, 1.0));

        let pool = select_backup_pool(
            ranked,
            &["api.example.com".into()],
            &[],
            &rto,
            3,
        );
        assert_eq!(pool, vec!["p_single_blip", "p_clean"]);

        // When ALL candidates have elevated RTO, fall back sorted by lowest RTO rate.
        let mut all_bad = ProxyRtoStats::default();
        all_bad.by_proxy.insert("p_high".into(), (5, 0.90));
        all_bad.by_proxy.insert("p_mid".into(), (2, 0.40));
        let fallback = select_backup_pool(
            vec![("p_high".into(), 10.0), ("p_mid".into(), 20.0)],
            &["api.example.com".into()],
            &[],
            &all_bad,
            3,
        );
        assert_eq!(fallback, vec!["p_mid", "p_high"]);
    }

    #[tokio::test]
    async fn compile_snapshot_excludes_connect_timeout_backup_from_pool() {
        use crate::allocator::EnsureSlotRequest;
        use crate::crypto::SecretVault;
        use crate::db::CreateProjectInput;
        use crate::models::{IsolationMode, ProxyKind};
        use crate::parser::parse_bulk_proxies;

        let store = Store::connect_in_memory(SecretVault::from_bytes([41u8; 32]))
            .await
            .unwrap();
        let parsed = parse_bulk_proxies(
            "http://10.9.1.1:8080\nhttp://10.9.2.1:8080\nhttp://10.9.3.1:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticDc,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();
        store
            .create_project(CreateProjectInput {
                slug: "rto".into(),
                name: "RTO".into(),
                declared_domains: vec!["api.rto.example".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 2,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();
        let slot = store
            .ensure_slot(EnsureSlotRequest {
                project: "rto".into(),
                external_identity_id: "w:1".into(),
                label: "W1".into(),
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
        let primary = slot.primary_proxy_id.clone().unwrap();
        let others: Vec<String> = store
            .list_proxies()
            .await
            .unwrap()
            .into_iter()
            .filter(|p| p.id != primary)
            .map(|p| p.id)
            .collect();
        let bad_backup = &others[0];
        let good_backup = &others[1];

        store
            .record_l4_failure(bad_backup, "api.rto.example", "connect_timeout", false)
            .await
            .unwrap();
        store
            .record_l4_failure(bad_backup, "api.rto.example", "connect_timeout", false)
            .await
            .unwrap();

        let snap = store.compile_routing_snapshot(1).await.unwrap();
        let pool = &snap.slots[&slot.id].backup_pool;
        assert!(pool.contains(good_backup));
        assert!(!pool.contains(bad_backup));
    }
}
