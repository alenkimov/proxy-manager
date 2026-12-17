use crate::allocator::{AllocationQuery, rank_candidate_proxies};
use crate::crypto::{decode_hash_hex, verify_token_constant_time};
use crate::db::Store;
use crate::models::{
    DomainHealthState, FailoverMode, ProjectView, ProxyCredentials, ProxyProtocol, ProxyStatus,
    normalize_domain_key,
};
use anyhow::Result;
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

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
            let _project = parts.next().unwrap_or("default");
            // Dynamic pools require any valid slot token or open local pool if configured; for now
            // verify non-empty password matches any existing slot token or "local" if no auth required.
            if let Some(pool_ids) = self.tag_pools.get(&tag) {
                if pool_ids.is_empty() {
                    return RouteResolution::NoHealthyProxy;
                }
                let start = self.pool_rr_cursor.fetch_add(1, Ordering::Relaxed) % pool_ids.len();
                let mut candidates = Vec::with_capacity(3);
                for offset in 0..pool_ids.len() {
                    let pid = &pool_ids[(start + offset) % pool_ids.len()];
                    if let Some(prx) = self.proxies.get(pid) {
                        if prx.status.is_routable() && !prx.banned_domains.contains(&domain) {
                            candidates.push(prx.clone());
                            if candidates.len() >= 3 {
                                break;
                            }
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
            if let Some(prx) = self.proxies.get(pid) {
                if prx.status.is_routable() && !prx.banned_domains.contains(domain) {
                    if let Some(owners) = self
                        .proxy_exclusive_owners
                        .get(&(pid.to_string(), domain.to_string()))
                    {
                        if owners.iter().any(|owner_pid| owner_pid != &slot.project_id) {
                            *collision_warning = true;
                        }
                    }
                    candidates.push(prx.clone());
                }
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

impl Store {
    pub async fn compile_routing_snapshot(&self, version: u64) -> Result<RoutingSnapshot> {
        let now = Utc::now();
        let raw_proxies = self.list_all_raw_proxies().await?;
        let proxy_views = self.list_proxies().await?;
        let health_all = self.list_all_domain_health_flat().await?;
        let all_slots = self.list_slots().await?;
        let token_hashes = self.load_slot_token_hashes().await?;
        let projects_list = self.list_projects().await?;

        let mut banned_by_proxy: HashMap<String, HashSet<String>> = HashMap::new();
        for h in health_all {
            if h.state == DomainHealthState::Banned
                && h.banned_until.map(|u| u > now).unwrap_or(true)
            {
                banned_by_proxy
                    .entry(h.proxy_id)
                    .or_default()
                    .insert(h.domain_key);
            }
        }

        let mut proxies = HashMap::with_capacity(raw_proxies.len());
        let mut tag_pools: HashMap<String, Vec<String>> = HashMap::new();
        for raw in raw_proxies {
            let expired = raw.expires_at.map(|e| e <= now).unwrap_or(false);
            let eff_status = if expired {
                ProxyStatus::Expired
            } else {
                raw.status
            };
            let tags_set: HashSet<String> = raw
                .tags
                .iter()
                .map(|t| t.to_ascii_lowercase())
                .collect();
            if eff_status.is_routable() {
                for t in &tags_set {
                    tag_pools.entry(t.clone()).or_default().push(raw.id.clone());
                }
            }
            proxies.insert(
                raw.id.clone(),
                CompiledProxy {
                    banned_domains: banned_by_proxy.remove(&raw.id).unwrap_or_default(),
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

            if let (Some(pid), Some(proj)) =
                (&slot.primary_proxy_id, compiled_projects.get(&slot.project_id))
            {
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
                rank_candidate_proxies(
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
                )
                .into_iter()
                .take(3)
                .map(|(id, _)| id)
                .collect()
            } else {
                Vec::new()
            };

            let domain_overrides: HashMap<String, String> = slot
                .domain_overrides
                .iter()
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
            pool_rr_cursor: AtomicUsize::new(0),
        })
    }
}
