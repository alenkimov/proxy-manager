use crate::models::{
    DomainHealthState, EndpointClassMetricsView, IsolationMode, ProjectView, ProxyStatus,
    ProxyView, SlotView, normalize_domain_key, normalize_endpoint_class,
};
use anyhow::{Result, bail};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_REBALANCE_SLOTS: usize = 128;
const DEFAULT_UNKNOWN_LATENCY_MS: f64 = 180.0;
const INELIGIBLE_STAY_PENALTY_MS: f64 = 1_000_000.0;
const FORBIDDEN_COST: i128 = 1_000_000_000_000;
const COST_SCALE: f64 = 1000.0;
const LYAPUNOV_EPS: f64 = 1e-6;

fn default_switching_cost_ms() -> f64 {
    25.0
}
fn default_subnet_penalty_ms() -> f64 {
    40.0
}
fn default_expiry_margin_hours() -> i64 {
    72
}
fn default_cooldown_sec() -> i64 {
    600
}
fn default_rto_penalty_ms() -> f64 {
    200.0
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct RebalanceRequest {
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub slot_ids: Vec<String>,
    #[serde(default)]
    pub role_weights: HashMap<String, f64>,
    #[serde(default)]
    pub domain_weights: HashMap<String, f64>,
    #[serde(default = "default_switching_cost_ms")]
    pub switching_cost_ms: f64,
    #[serde(default)]
    pub slot_switching_costs_ms: HashMap<String, f64>,
    #[serde(default = "default_subnet_penalty_ms")]
    pub subnet_dup_penalty_ms: f64,
    #[serde(default = "default_expiry_margin_hours")]
    pub expiry_margin_hours: i64,
    #[serde(default = "default_cooldown_sec")]
    pub cooldown_sec: i64,
    #[serde(default = "default_rto_penalty_ms")]
    pub rto_penalty_ms: f64,
    #[serde(default)]
    pub exclusive_group_domains: Vec<String>,
    #[serde(default = "default_true")]
    pub dry_run: bool,
    #[serde(default)]
    pub cancel_active_tunnels: bool,
}

impl Default for RebalanceRequest {
    fn default() -> Self {
        Self {
            project: None,
            slot_ids: Vec::new(),
            role_weights: HashMap::new(),
            domain_weights: HashMap::new(),
            switching_cost_ms: default_switching_cost_ms(),
            slot_switching_costs_ms: HashMap::new(),
            subnet_dup_penalty_ms: default_subnet_penalty_ms(),
            expiry_margin_hours: default_expiry_margin_hours(),
            cooldown_sec: default_cooldown_sec(),
            rto_penalty_ms: default_rto_penalty_ms(),
            exclusive_group_domains: Vec::new(),
            dry_run: true,
            cancel_active_tunnels: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebalanceSwap {
    pub slot_id: String,
    pub project_slug: String,
    pub external_identity_id: String,
    pub old_proxy_id: Option<String>,
    pub new_proxy_id: String,
    pub new_proxy_label: String,
    pub old_cost_ms: f64,
    pub new_cost_ms: f64,
    pub delta_ms: f64,
    pub switching_cost_ms: f64,
    pub forced_evacuation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebalanceSkippedSlot {
    pub slot_id: String,
    pub project_slug: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebalancePlan {
    pub dry_run: bool,
    pub applied: bool,
    pub applied_count: usize,
    pub movable_slots: usize,
    pub swaps: Vec<RebalanceSwap>,
    pub skipped: Vec<RebalanceSkippedSlot>,
    pub phi_before_ms: f64,
    pub phi_after_ms: f64,
    pub total_switching_cost_ms: f64,
    pub lyapunov_gain_ms: f64,
}

fn slash24(ip: &str) -> Option<String> {
    let parsed: std::net::Ipv4Addr = ip.parse().ok()?;
    let o = parsed.octets();
    Some(format!("{}.{}.{}.0/24", o[0], o[1], o[2]))
}

fn slot_domains(slot: &SlotView, project: &ProjectView) -> HashSet<String> {
    if slot.target_domains.is_empty() {
        project
            .declared_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect()
    } else {
        slot.target_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect()
    }
}

fn slot_effective_limit(
    slot: &SlotView,
    project: &ProjectView,
    domain: &str,
    excl_group: &HashSet<String>,
) -> i64 {
    if excl_group.contains(domain) {
        return 1;
    }
    slot.max_accounts_per_proxy_override
        .unwrap_or(project.default_max_accounts_per_proxy)
        .max(1)
}

fn slots_conflict(
    a: &SlotView,
    proj_a: &ProjectView,
    doms_a: &HashSet<String>,
    b: &SlotView,
    proj_b: &ProjectView,
    doms_b: &HashSet<String>,
    excl_group: &HashSet<String>,
) -> bool {
    if a.isolation_mode == IsolationMode::SharedReadonly
        || b.isolation_mode == IsolationMode::SharedReadonly
    {
        return false;
    }
    if a.isolation_mode == IsolationMode::ExclusiveProxy
        || b.isolation_mode == IsolationMode::ExclusiveProxy
    {
        return true;
    }
    let excl_a: HashSet<String> = proj_a
        .exclusive_domains
        .iter()
        .map(|d| normalize_domain_key(d))
        .collect();
    let excl_b: HashSet<String> = proj_b
        .exclusive_domains
        .iter()
        .map(|d| normalize_domain_key(d))
        .collect();
    for d in doms_a {
        if !doms_b.contains(d) {
            continue;
        }
        if a.project_id != b.project_id && (excl_a.contains(d) || excl_b.contains(d)) {
            return true;
        }
        if excl_group.contains(d) {
            return true;
        }
        if slot_effective_limit(a, proj_a, d, excl_group) == 1
            || slot_effective_limit(b, proj_b, d, excl_group) == 1
        {
            return true;
        }
    }
    false
}

fn is_proxy_base_eligible(
    now: DateTime<Utc>,
    expiry_margin_hours: i64,
    slot: &SlotView,
    doms: &HashSet<String>,
    p: &ProxyView,
) -> bool {
    if p.status != ProxyStatus::Active {
        return false;
    }
    if p.provider_meta.as_ref().map(|m| m.del_np).unwrap_or(false) {
        return false;
    }
    let margin = Duration::hours(expiry_margin_hours.max(0));
    if let Some(exp) = p.expires_at
        && exp <= now + margin
    {
        return false;
    }
    let req_tags: HashSet<String> = slot
        .required_tags
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let p_tags: HashSet<String> = p.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
    if !req_tags.is_subset(&p_tags) {
        return false;
    }
    for dh in &p.domain_health {
        if doms.contains(&dh.domain_key)
            && dh.state == DomainHealthState::Banned
            && dh.banned_until.map(|u| u > now).unwrap_or(true)
        {
            return false;
        }
    }
    true
}

fn fits_fixed_occupants(
    slot: &SlotView,
    proj: &ProjectView,
    doms: &HashSet<String>,
    p: &ProxyView,
    fixed_on_proxy: &[&SlotView],
    projects_by_id: &HashMap<String, ProjectView>,
    excl_group: &HashSet<String>,
) -> bool {
    let acct_count = fixed_on_proxy
        .iter()
        .filter(|s| s.id != slot.id && s.isolation_mode != IsolationMode::SharedReadonly)
        .count() as i64;
    if slot.isolation_mode == IsolationMode::ExclusiveProxy
        && fixed_on_proxy.iter().any(|s| s.id != slot.id)
    {
        return false;
    }
    if fixed_on_proxy
        .iter()
        .any(|s| s.id != slot.id && s.isolation_mode == IsolationMode::ExclusiveProxy)
    {
        return false;
    }
    if acct_count >= p.max_slots {
        return false;
    }
    let req_excl: HashSet<String> = proj
        .exclusive_domains
        .iter()
        .map(|d| normalize_domain_key(d))
        .collect();
    let mut per_domain_cnt: HashMap<&str, i64> = HashMap::new();
    for occ in fixed_on_proxy {
        if occ.id == slot.id || occ.isolation_mode == IsolationMode::SharedReadonly {
            continue;
        }
        let Some(occ_proj) = projects_by_id.get(&occ.project_id) else {
            continue;
        };
        let occ_doms = slot_domains(occ, occ_proj);
        let occ_excl: HashSet<String> = occ_proj
            .exclusive_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .collect();
        for d in doms {
            if !occ_doms.contains(d) {
                continue;
            }
            if occ.project_id != slot.project_id && (req_excl.contains(d) || occ_excl.contains(d)) {
                return false;
            }
            let cnt = per_domain_cnt.entry(d.as_str()).or_insert(0);
            *cnt += 1;
            if *cnt >= slot_effective_limit(slot, proj, d, excl_group) {
                return false;
            }
        }
    }
    true
}

type EpIndex<'a> = HashMap<(&'a str, &'a str), Vec<&'a EndpointClassMetricsView>>;

fn build_endpoint_index(metrics: &[EndpointClassMetricsView]) -> EpIndex<'_> {
    let mut idx: EpIndex<'_> = HashMap::new();
    for m in metrics {
        if m.sample_weight > 1e-6 && (m.p50_ms.is_some() || m.ewma_latency_ms.is_some()) {
            idx.entry((m.proxy_id.as_str(), m.domain_key.as_str()))
                .or_default()
                .push(m);
        }
    }
    idx
}

fn slot_proxy_base_cost(
    doms: &HashSet<String>,
    p: &ProxyView,
    ep_idx: &EpIndex<'_>,
    role_weights: &HashMap<String, f64>,
    domain_weights: &HashMap<String, f64>,
    rto_by_proxy: &HashMap<String, (i64, f64)>,
    rto_penalty_ms: f64,
) -> f64 {
    let mut weighted_sum = 0.0_f64;
    let mut weight_total = 0.0_f64;
    let mut dom_list: Vec<&str> = doms.iter().map(String::as_str).collect();
    dom_list.sort_unstable();

    let norm_roles: HashMap<String, f64> = role_weights
        .iter()
        .map(|(k, &v)| (normalize_endpoint_class(Some(k)), v.max(0.0)))
        .collect();
    let norm_doms: HashMap<String, f64> = domain_weights
        .iter()
        .map(|(k, &v)| (normalize_domain_key(k), v.max(0.0)))
        .collect();

    for d in &dom_list {
        let dw = norm_doms.get(*d).copied().unwrap_or(1.0);
        if dw <= 0.0 {
            continue;
        }
        let dom_lat = if let Some(list) = ep_idx.get(&(p.id.as_str(), *d)) {
            let mut r_sum = 0.0;
            let mut r_wt = 0.0;
            for m in list {
                let Some(ms) = m.p50_ms.or(m.ewma_latency_ms) else {
                    continue;
                };
                if !norm_roles.is_empty() {
                    let rw = norm_roles.get(&m.endpoint_class).copied().unwrap_or(0.0);
                    if rw > 0.0 {
                        r_sum += ms * rw;
                        r_wt += rw;
                    }
                } else {
                    r_sum += ms;
                    r_wt += 1.0;
                }
            }
            if r_wt > 0.0 {
                Some(r_sum / r_wt)
            } else {
                None
            }
        } else {
            None
        }
        .or_else(|| {
            p.domain_health
                .iter()
                .find(|dh| dh.domain_key == *d)
                .and_then(|dh| dh.ewma_latency_ms)
        });
        if let Some(ms) = dom_lat {
            weighted_sum += ms * dw;
            weight_total += dw;
        }
    }

    let base_lat = if weight_total > 0.0 {
        weighted_sum / weight_total
    } else {
        p.intel
            .as_ref()
            .and_then(|i| i.connect_ms.or(i.ping_ms))
            .map(|v| v as f64)
            .unwrap_or(DEFAULT_UNKNOWN_LATENCY_MS)
    };

    let mut worst_rto = rto_by_proxy.get(&p.id).map(|v| v.1).unwrap_or(0.0);
    for dh in &p.domain_health {
        if doms.contains(&dh.domain_key) && dh.rto_rate_1h > worst_rto {
            worst_rto = dh.rto_rate_1h;
        }
    }
    base_lat + worst_rto.clamp(0.0, 1.0) * rto_penalty_ms.max(0.0)
}

fn to_fixed(ms: f64) -> i128 {
    if !ms.is_finite() {
        return FORBIDDEN_COST;
    }
    let scaled = (ms * COST_SCALE).round();
    scaled.clamp(-1e11, FORBIDDEN_COST as f64) as i128
}

/// Exact rectangular Kuhn-Munkres (Hungarian) minimum-cost assignment for `n <= m`.
/// Uses `i128` arithmetic to guarantee overflow-free exactness and zero floating-point cycles.
fn solve_hungarian(cost: &[Vec<i128>]) -> Result<Vec<usize>> {
    let n = cost.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let m = cost.first().map(Vec::len).unwrap_or(0);
    if m < n {
        bail!("hungarian solver requires columns ({m}) >= rows ({n})");
    }
    const INF: i128 = i128::MAX / 4;
    let mut u = vec![0i128; n + 1];
    let mut v = vec![0i128; m + 1];
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];

    for i in 1..=n {
        if let Some(p0) = p.get_mut(0) {
            *p0 = i;
        }
        let mut j0 = 0usize;
        let mut minv = vec![INF; m + 1];
        let mut used = vec![false; m + 1];

        loop {
            if let Some(u_flag) = used.get_mut(j0) {
                *u_flag = true;
            }
            let i0 = p.get(j0).copied().unwrap_or(0);
            let mut delta = INF;
            let mut j1 = 0usize;
            for j in 1..=m {
                if used.get(j).copied().unwrap_or(true) {
                    continue;
                }
                let c_ij = cost
                    .get(i0.saturating_sub(1))
                    .and_then(|r| r.get(j.saturating_sub(1)))
                    .copied()
                    .unwrap_or(FORBIDDEN_COST);
                let cur = c_ij - u.get(i0).copied().unwrap_or(0) - v.get(j).copied().unwrap_or(0);
                if let Some(mv) = minv.get_mut(j)
                    && cur < *mv
                {
                    *mv = cur;
                    if let Some(w) = way.get_mut(j) {
                        *w = j0;
                    }
                }
                if let Some(&mv) = minv.get(j)
                    && mv < delta
                {
                    delta = mv;
                    j1 = j;
                }
            }
            if delta == INF {
                bail!("hungarian solver encountered disconnected cost graph");
            }
            for j in 0..=m {
                if used.get(j).copied().unwrap_or(false) {
                    let row = p.get(j).copied().unwrap_or(0);
                    if let Some(ur) = u.get_mut(row) {
                        *ur += delta;
                    }
                    if let Some(vj) = v.get_mut(j) {
                        *vj -= delta;
                    }
                } else if let Some(mv) = minv.get_mut(j) {
                    *mv -= delta;
                }
            }
            j0 = j1;
            if p.get(j0).copied().unwrap_or(0) == 0 {
                break;
            }
        }

        loop {
            let j1 = way.get(j0).copied().unwrap_or(0);
            let prev_p = p.get(j1).copied().unwrap_or(0);
            if let Some(pj) = p.get_mut(j0) {
                *pj = prev_p;
            }
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }

    let mut ans = vec![0usize; n];
    for (j, &row) in p.iter().enumerate().skip(1) {
        if row > 0 && row <= n && let Some(slot_col) = ans.get_mut(row - 1) {
            *slot_col = j - 1;
        }
    }
    Ok(ans)
}

fn count_dup_subnets_exclusive(
    assignments: &HashMap<&str, &str>,
    fixed_exclusive: &[(&str, &str)],
    slots_by_id: &HashMap<&str, &SlotView>,
    proxy_by_id: &HashMap<&str, &ProxyView>,
) -> usize {
    let mut counts: HashMap<(&str, String), usize> = HashMap::new();
    for &(proj_id, pid) in fixed_exclusive {
        if let Some(p) = proxy_by_id.get(pid)
            && let Some(sub) = p.intel.as_ref().and_then(|i| i.exit_ip.as_deref()).and_then(slash24)
        {
            *counts.entry((proj_id, sub)).or_default() += 1;
        }
    }
    for (&sid, &pid) in assignments {
        if let Some(s) = slots_by_id.get(sid)
            && s.isolation_mode == IsolationMode::ExclusiveProxy
            && let Some(p) = proxy_by_id.get(pid)
            && let Some(sub) = p.intel.as_ref().and_then(|i| i.exit_ip.as_deref()).and_then(slash24)
        {
            *counts.entry((s.project_id.as_str(), sub)).or_default() += 1;
        }
    }
    counts.values().map(|c| c.saturating_sub(1)).sum()
}

fn eval_exact_phi(
    assignments: &HashMap<&str, &str>,
    group_slots: &[&SlotView],
    cost_lookup: &HashMap<(&str, &str), f64>,
    fixed_exclusive: &[(&str, &str)],
    slots_by_id: &HashMap<&str, &SlotView>,
    proxy_by_id: &HashMap<&str, &ProxyView>,
    gamma_subnet: f64,
) -> f64 {
    let mut total = 0.0_f64;
    for s in group_slots {
        if let Some(&pid) = assignments.get(s.id.as_str()) {
            total += cost_lookup
                .get(&(s.id.as_str(), pid))
                .copied()
                .unwrap_or(INELIGIBLE_STAY_PENALTY_MS);
        } else {
            total += INELIGIBLE_STAY_PENALTY_MS;
        }
    }
    let dups = count_dup_subnets_exclusive(assignments, fixed_exclusive, slots_by_id, proxy_by_id);
    total + (dups as f64) * gamma_subnet.max(0.0)
}

#[derive(Default)]
struct PartitionState<'a> {
    occupancy: HashMap<&'a str, Vec<&'a SlotView>>,
    fixed_exclusive: Vec<(&'a str, &'a str)>,
}

fn partition_movable_and_skipped<'a>(
    now: DateTime<Utc>,
    req: &RebalanceRequest,
    slots: &'a [SlotView],
    last_swap_at: &HashMap<String, DateTime<Utc>>,
) -> (Vec<&'a SlotView>, Vec<&'a SlotView>, Vec<RebalanceSkippedSlot>) {
    let scope_ids: HashSet<&str> = req.slot_ids.iter().map(String::as_str).collect();
    let proj_filter = req.project.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let mut movable = Vec::new();
    let mut fixed = Vec::new();
    let mut skipped = Vec::new();

    let mut ordered: Vec<&'a SlotView> = slots.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));

    for s in ordered {
        let in_project = proj_filter
            .as_deref()
            .map(|p| s.project_slug.to_ascii_lowercase() == p)
            .unwrap_or(true);
        let in_ids = scope_ids.is_empty() || scope_ids.contains(s.id.as_str());
        if !in_project || !in_ids {
            fixed.push(s);
            continue;
        }
        if s.isolation_mode == IsolationMode::SharedReadonly {
            fixed.push(s);
            skipped.push(RebalanceSkippedSlot {
                slot_id: s.id.clone(),
                project_slug: s.project_slug.clone(),
                reason: "shared_readonly".into(),
            });
            continue;
        }
        if s.pinned {
            fixed.push(s);
            skipped.push(RebalanceSkippedSlot {
                slot_id: s.id.clone(),
                project_slug: s.project_slug.clone(),
                reason: "pinned".into(),
            });
            continue;
        }
        if req.cooldown_sec > 0
            && let Some(last_at) = last_swap_at.get(&s.id)
            && (now - *last_at).num_seconds() < req.cooldown_sec
        {
            fixed.push(s);
            skipped.push(RebalanceSkippedSlot {
                slot_id: s.id.clone(),
                project_slug: s.project_slug.clone(),
                reason: "cooldown".into(),
            });
            continue;
        }
        movable.push(s);
    }
    (movable, fixed, skipped)
}

fn build_subnet_surrogate<'a>(
    group_slots: &[&'a SlotView],
    proxies: &[&'a ProxyView],
    fixed_exclusive: &[(&'a str, &'a str)],
    proxy_by_id: &HashMap<&'a str, &'a ProxyView>,
    base_costs: &HashMap<(&'a str, &'a str), f64>,
    gamma_subnet: f64,
) -> HashMap<(&'a str, &'a str), f64> {
    let mut pen: HashMap<(&'a str, &'a str), f64> = HashMap::new();
    if gamma_subnet <= 0.0
        || !group_slots
            .iter()
            .any(|s| s.isolation_mode == IsolationMode::ExclusiveProxy)
    {
        return pen;
    }
    let mut fixed_subs_by_proj: HashMap<&'a str, HashSet<String>> = HashMap::new();
    for &(proj_id, pid) in fixed_exclusive {
        if let Some(p) = proxy_by_id.get(pid)
            && let Some(sub) = p.intel.as_ref().and_then(|i| i.exit_ip.as_deref()).and_then(slash24)
        {
            fixed_subs_by_proj.entry(proj_id).or_default().insert(sub);
        }
    }
    let mut distinct_projects: HashSet<&'a str> = HashSet::new();
    for s in group_slots {
        if s.isolation_mode == IsolationMode::ExclusiveProxy {
            distinct_projects.insert(s.project_id.as_str());
        }
    }
    for proj_id in distinct_projects {
        let mut by_sub: HashMap<String, Vec<(f64, &'a str)>> = HashMap::new();
        for p in proxies {
            let Some(sub) = p
                .intel
                .as_ref()
                .and_then(|i| i.exit_ip.as_deref())
                .and_then(slash24)
            else {
                continue;
            };
            let mut sum = 0.0;
            let mut cnt = 0usize;
            for s in group_slots {
                if s.project_id == proj_id
                    && s.isolation_mode == IsolationMode::ExclusiveProxy
                    && let Some(&c) = base_costs.get(&(s.id.as_str(), p.id.as_str()))
                {
                    sum += c;
                    cnt += 1;
                }
            }
            let avg = if cnt > 0 {
                sum / cnt as f64
            } else {
                DEFAULT_UNKNOWN_LATENCY_MS
            };
            by_sub.entry(sub).or_default().push((avg, p.id.as_str()));
        }
        let fixed_subs = fixed_subs_by_proj.get(proj_id);
        for (sub, mut list) in by_sub {
            list.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
            let base_dup = usize::from(fixed_subs.is_some_and(|fs| fs.contains(&sub)));
            for (idx, (_, pid)) in list.into_iter().enumerate() {
                if base_dup + idx > 0 {
                    pen.insert((proj_id, pid), gamma_subnet);
                }
            }
        }
    }
    pen
}

struct CliqueCtx<'a, 'b> {
    now: DateTime<Utc>,
    req: &'b RebalanceRequest,
    projects_by_id: &'b HashMap<String, ProjectView>,
    base_costs: &'b HashMap<(&'a str, &'a str), f64>,
    excl_group: &'b HashSet<String>,
    slots_by_id: &'b HashMap<&'a str, &'a SlotView>,
    proxy_by_id: &'b HashMap<&'a str, &'a ProxyView>,
}

struct CliqueMatrix<'a> {
    matrix: Vec<Vec<i128>>,
    cur_map: HashMap<&'a str, &'a str>,
    cost_with_inelig: HashMap<(&'a str, &'a str), f64>,
}

fn build_clique_cost_matrix<'a>(
    ctx: &CliqueCtx<'a, '_>,
    clique: &[&'a SlotView],
    cand_proxies: &[&'a ProxyView],
    state: &PartitionState<'a>,
    sub_pen: &HashMap<(&'a str, &'a str), f64>,
) -> CliqueMatrix<'a> {
    let n = clique.len();
    let p_len = cand_proxies.len();
    let m = p_len + n;
    let mut matrix = vec![vec![FORBIDDEN_COST; m]; n];
    let mut cur_map: HashMap<&'a str, &'a str> = HashMap::new();
    let mut cost_with_inelig: HashMap<(&'a str, &'a str), f64> = ctx.base_costs.clone();

    for (i, s) in clique.iter().enumerate() {
        let Some(proj) = ctx.projects_by_id.get(&s.project_id) else {
            continue;
        };
        let doms = slot_domains(s, proj);
        let c_sw = ctx
            .req
            .slot_switching_costs_ms
            .get(&s.id)
            .copied()
            .unwrap_or(ctx.req.switching_cost_ms)
            .max(0.0);
        if let Some(cur_pid) = s.primary_proxy_id.as_deref() {
            cur_map.insert(s.id.as_str(), cur_pid);
            let cur_ok = ctx.proxy_by_id.get(cur_pid).is_some_and(|p| {
                let fixed = state.occupancy.get(cur_pid).map(Vec::as_slice).unwrap_or(&[]);
                is_proxy_base_eligible(ctx.now, ctx.req.expiry_margin_hours, s, &doms, p)
                    && fits_fixed_occupants(s, proj, &doms, p, fixed, ctx.projects_by_id, ctx.excl_group)
            });
            if !cur_ok {
                cost_with_inelig.insert((s.id.as_str(), cur_pid), INELIGIBLE_STAY_PENALTY_MS);
            }
        }
        let Some(row) = matrix.get_mut(i) else {
            continue;
        };
        for (j, p) in cand_proxies.iter().enumerate() {
            let fixed = state.occupancy.get(p.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
            if !is_proxy_base_eligible(ctx.now, ctx.req.expiry_margin_hours, s, &doms, p)
                || !fits_fixed_occupants(s, proj, &doms, p, fixed, ctx.projects_by_id, ctx.excl_group)
            {
                continue;
            }
            let base = ctx
                .base_costs
                .get(&(s.id.as_str(), p.id.as_str()))
                .copied()
                .unwrap_or(DEFAULT_UNKNOWN_LATENCY_MS);
            let sp = sub_pen
                .get(&(s.project_id.as_str(), p.id.as_str()))
                .copied()
                .unwrap_or(0.0);
            let sw = if s.primary_proxy_id.as_deref() == Some(p.id.as_str()) {
                0.0
            } else {
                c_sw
            };
            if let Some(cell) = row.get_mut(j) {
                *cell = to_fixed(base + sp + sw);
            }
        }
        // Dummy column allows staying put on current/ineligible proxy if pool is oversubscribed.
        if let Some(dummy) = row.get_mut(p_len + i) {
            *dummy = to_fixed(INELIGIBLE_STAY_PENALTY_MS);
        }
    }
    CliqueMatrix {
        matrix,
        cur_map,
        cost_with_inelig,
    }
}

fn solve_conflict_clique<'a>(
    ctx: &CliqueCtx<'a, '_>,
    clique: &[&'a SlotView],
    proxies: &'a [ProxyView],
    state: &mut PartitionState<'a>,
) -> Result<(HashMap<&'a str, &'a str>, f64, f64, f64)> {
    let cand_proxies: Vec<&'a ProxyView> = proxies
        .iter()
        .filter(|p| {
            clique.iter().any(|s| {
                ctx.projects_by_id.get(&s.project_id).is_some_and(|proj| {
                    let doms = slot_domains(s, proj);
                    let fixed = state.occupancy.get(p.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
                    is_proxy_base_eligible(ctx.now, ctx.req.expiry_margin_hours, s, &doms, p)
                        && fits_fixed_occupants(s, proj, &doms, p, fixed, ctx.projects_by_id, ctx.excl_group)
                })
            })
        })
        .collect();

    let gamma = ctx.req.subnet_dup_penalty_ms.max(0.0);
    let sub_pen = build_subnet_surrogate(
        clique,
        &cand_proxies,
        &state.fixed_exclusive,
        ctx.proxy_by_id,
        ctx.base_costs,
        gamma,
    );
    let built = build_clique_cost_matrix(ctx, clique, &cand_proxies, state, &sub_pen);
    let p_len = cand_proxies.len();
    let col_choice = solve_hungarian(&built.matrix)?;
    let mut cand_map: HashMap<&'a str, &'a str> = HashMap::new();
    for (i, s) in clique.iter().enumerate() {
        let col = col_choice.get(i).copied().unwrap_or(p_len + i);
        if col < p_len
            && let Some(p) = cand_proxies.get(col)
        {
            cand_map.insert(s.id.as_str(), p.id.as_str());
        } else if let Some(cur_pid) = s.primary_proxy_id.as_deref() {
            cand_map.insert(s.id.as_str(), cur_pid);
        }
    }

    let phi_before = eval_exact_phi(
        &built.cur_map,
        clique,
        &built.cost_with_inelig,
        &state.fixed_exclusive,
        ctx.slots_by_id,
        ctx.proxy_by_id,
        gamma,
    );
    let phi_after = eval_exact_phi(
        &cand_map,
        clique,
        &built.cost_with_inelig,
        &state.fixed_exclusive,
        ctx.slots_by_id,
        ctx.proxy_by_id,
        gamma,
    );
    let total_sw: f64 = clique
        .iter()
        .filter(|s| cand_map.get(s.id.as_str()).copied() != s.primary_proxy_id.as_deref())
        .map(|s| {
            ctx.req
                .slot_switching_costs_ms
                .get(&s.id)
                .copied()
                .unwrap_or(ctx.req.switching_cost_ms)
                .max(0.0)
        })
        .sum();

    // Strict Lyapunov acceptance gate: never accept a move set that fails to strictly decrease potential + switching cost.
    let (accepted_map, final_phi, final_sw) = if phi_after + total_sw < phi_before - LYAPUNOV_EPS {
        (cand_map, phi_after, total_sw)
    } else {
        (built.cur_map, phi_before, 0.0)
    };
    for s in clique {
        if let Some(&pid) = accepted_map.get(s.id.as_str()) {
            state.occupancy.entry(pid).or_default().push(s);
            if s.isolation_mode == IsolationMode::ExclusiveProxy {
                state.fixed_exclusive.push((s.project_id.as_str(), pid));
            }
        }
    }
    Ok((accepted_map, phi_before, final_phi, final_sw))
}

fn partition_into_cliques<'a>(
    movable: Vec<&'a SlotView>,
    projects_by_id: &HashMap<String, ProjectView>,
    excl_group: &HashSet<String>,
) -> Vec<Vec<&'a SlotView>> {
    let mut exclusive_slots = Vec::new();
    let mut shared_slots = Vec::new();
    for s in movable {
        if s.isolation_mode == IsolationMode::ExclusiveProxy {
            exclusive_slots.push(s);
        } else {
            shared_slots.push(s);
        }
    }

    let mut cliques: Vec<Vec<&'a SlotView>> = Vec::new();
    if !exclusive_slots.is_empty() {
        cliques.push(exclusive_slots);
    }
    for s in shared_slots {
        let Some(proj_s) = projects_by_id.get(&s.project_id) else {
            continue;
        };
        let doms_s = slot_domains(s, proj_s);
        let mut placed = false;
        for clq in &mut cliques {
            if clq.iter().any(|m| m.isolation_mode == IsolationMode::ExclusiveProxy) {
                continue;
            }
            let all_conflict = clq.iter().all(|other| {
                projects_by_id.get(&other.project_id).is_some_and(|proj_o| {
                    let doms_o = slot_domains(other, proj_o);
                    slots_conflict(s, proj_s, &doms_s, other, proj_o, &doms_o, excl_group)
                })
            });
            if all_conflict {
                clq.push(s);
                placed = true;
                break;
            }
        }
        if !placed {
            cliques.push(vec![s]);
        }
    }
    cliques
}

fn init_partition_state<'a>(
    now: DateTime<Utc>,
    fixed: &[&'a SlotView],
    movable: &[&'a SlotView],
) -> PartitionState<'a> {
    let mut state = PartitionState::default();
    for fs in fixed {
        let mut refs: HashSet<&str> = HashSet::new();
        if let Some(ref pid) = fs.primary_proxy_id {
            refs.insert(pid.as_str());
        }
        for ov in &fs.domain_overrides {
            if ov.expires_at.map(|e| e > now).unwrap_or(true) {
                refs.insert(ov.proxy_id.as_str());
            }
        }
        for pid in refs {
            state.occupancy.entry(pid).or_default().push(fs);
            if fs.isolation_mode == IsolationMode::ExclusiveProxy {
                state.fixed_exclusive.push((fs.project_id.as_str(), pid));
            }
        }
    }
    for ms in movable {
        for ov in &ms.domain_overrides {
            if ov.expires_at.map(|e| e > now).unwrap_or(true) {
                state.occupancy.entry(ov.proxy_id.as_str()).or_default().push(ms);
            }
        }
    }
    state
}

fn collect_rebalance_swaps(
    now: DateTime<Utc>,
    req: &RebalanceRequest,
    final_assign: &HashMap<&str, &str>,
    base_costs: &HashMap<(&str, &str), f64>,
    slots_by_id: &HashMap<&str, &SlotView>,
    proxy_by_id: &HashMap<&str, &ProxyView>,
    projects_by_id: &HashMap<String, ProjectView>,
) -> Vec<RebalanceSwap> {
    let mut swaps = Vec::new();
    let mut assign_keys: Vec<&str> = final_assign.keys().copied().collect();
    assign_keys.sort_unstable();
    for sid in assign_keys {
        let Some(slot) = slots_by_id.get(sid) else {
            continue;
        };
        let Some(&new_pid) = final_assign.get(sid) else {
            continue;
        };
        if slot.primary_proxy_id.as_deref() == Some(new_pid) {
            continue;
        }
        let proj = projects_by_id.get(&slot.project_id);
        let forced_evac = match (slot.primary_proxy_id.as_deref(), proj) {
            (Some(old_pid), Some(pr)) => {
                let doms = slot_domains(slot, pr);
                !proxy_by_id
                    .get(old_pid)
                    .is_some_and(|p| is_proxy_base_eligible(now, req.expiry_margin_hours, slot, &doms, p))
            }
            (None, _) => true,
            _ => false,
        };
        let old_cost_ms = slot
            .primary_proxy_id
            .as_deref()
            .and_then(|old| base_costs.get(&(sid, old)).copied())
            .unwrap_or(INELIGIBLE_STAY_PENALTY_MS);
        let new_cost_ms = base_costs
            .get(&(sid, new_pid))
            .copied()
            .unwrap_or(DEFAULT_UNKNOWN_LATENCY_MS);
        let sw = req
            .slot_switching_costs_ms
            .get(sid)
            .copied()
            .unwrap_or(req.switching_cost_ms)
            .max(0.0);
        swaps.push(RebalanceSwap {
            slot_id: slot.id.clone(),
            project_slug: slot.project_slug.clone(),
            external_identity_id: slot.external_identity_id.clone(),
            old_proxy_id: slot.primary_proxy_id.clone(),
            new_proxy_id: new_pid.to_string(),
            new_proxy_label: proxy_by_id
                .get(new_pid)
                .map(|p| p.label.clone())
                .unwrap_or_default(),
            old_cost_ms,
            new_cost_ms,
            delta_ms: new_cost_ms - old_cost_ms,
            switching_cost_ms: sw,
            forced_evacuation: forced_evac,
        });
    }
    swaps
}

/// Pure, deterministic bipartite minimum-cost rebalance planner using exact `O(N^3)` Hungarian assignment.
/// Enforces `ExclusiveProxy` (`1:1`), `exclusive_domains`, per-domain `1:1` group constraints,
/// `pinned`/`cooldown` locks, `del_np`, `status == active`, `expires_at` margin, `/24` diversity,
/// and strict Lyapunov decrease (`phi_after + total_switching_cost < phi_before`) to prevent oscillation.
#[allow(clippy::too_many_arguments)]
pub fn compute_rebalance_plan(
    now: DateTime<Utc>,
    req: &RebalanceRequest,
    proxies: &[ProxyView],
    slots: &[SlotView],
    projects_by_id: &HashMap<String, ProjectView>,
    endpoint_metrics: &[EndpointClassMetricsView],
    last_swap_at: &HashMap<String, DateTime<Utc>>,
    rto_by_proxy: &HashMap<String, (i64, f64)>,
) -> Result<RebalancePlan> {
    let (movable, fixed, mut skipped) = partition_movable_and_skipped(now, req, slots, last_swap_at);
    if movable.len() > MAX_REBALANCE_SLOTS {
        bail!(
            "rebalance batch has {} movable slots (max {})",
            movable.len(),
            MAX_REBALANCE_SLOTS
        );
    }
    let movable_count = movable.len();
    if movable_count == 0 {
        return Ok(RebalancePlan {
            dry_run: true,
            applied: false,
            applied_count: 0,
            movable_slots: 0,
            swaps: Vec::new(),
            skipped,
            phi_before_ms: 0.0,
            phi_after_ms: 0.0,
            total_switching_cost_ms: 0.0,
            lyapunov_gain_ms: 0.0,
        });
    }

    let mut ordered_proxies: Vec<ProxyView> = proxies.to_vec();
    ordered_proxies.sort_by(|a, b| a.id.cmp(&b.id));
    let proxy_by_id: HashMap<&str, &ProxyView> = ordered_proxies.iter().map(|p| (p.id.as_str(), p)).collect();
    let slots_by_id: HashMap<&str, &SlotView> = slots.iter().map(|s| (s.id.as_str(), s)).collect();
    let excl_group: HashSet<String> = req
        .exclusive_group_domains
        .iter()
        .map(|d| normalize_domain_key(d))
        .filter(|d| !d.is_empty())
        .collect();

    let mut state = init_partition_state(now, &fixed, &movable);
    let ep_idx = build_endpoint_index(endpoint_metrics);
    let mut base_costs: HashMap<(&str, &str), f64> = HashMap::new();
    for s in &movable {
        let Some(proj) = projects_by_id.get(&s.project_id) else {
            skipped.push(RebalanceSkippedSlot {
                slot_id: s.id.clone(),
                project_slug: s.project_slug.clone(),
                reason: "project_not_found".into(),
            });
            continue;
        };
        let doms = slot_domains(s, proj);
        for p in &ordered_proxies {
            let c = slot_proxy_base_cost(
                &doms,
                p,
                &ep_idx,
                &req.role_weights,
                &req.domain_weights,
                rto_by_proxy,
                req.rto_penalty_ms,
            );
            base_costs.insert((s.id.as_str(), p.id.as_str()), c);
        }
    }

    let cliques = partition_into_cliques(movable, projects_by_id, &excl_group);
    let clique_ctx = CliqueCtx {
        now,
        req,
        projects_by_id,
        base_costs: &base_costs,
        excl_group: &excl_group,
        slots_by_id: &slots_by_id,
        proxy_by_id: &proxy_by_id,
    };
    let mut final_assign: HashMap<&str, &str> = HashMap::new();
    let (mut phi_before, mut phi_after, mut total_sw) = (0.0_f64, 0.0_f64, 0.0_f64);
    for clique in cliques {
        let (assign, b, a, sw) =
            solve_conflict_clique(&clique_ctx, &clique, &ordered_proxies, &mut state)?;
        phi_before += b;
        phi_after += a;
        total_sw += sw;
        final_assign.extend(assign);
    }

    let swaps = collect_rebalance_swaps(
        now,
        req,
        &final_assign,
        &base_costs,
        &slots_by_id,
        &proxy_by_id,
        projects_by_id,
    );
    Ok(RebalancePlan {
        dry_run: true,
        applied: false,
        applied_count: 0,
        movable_slots: movable_count,
        swaps,
        skipped,
        phi_before_ms: phi_before,
        phi_after_ms: phi_after,
        total_switching_cost_ms: total_sw,
        lyapunov_gain_ms: (phi_before - (phi_after + total_sw)).max(0.0),
    })
}

impl crate::db::Store {
    pub async fn plan_rebalance(&self, req: &RebalanceRequest) -> Result<RebalancePlan> {
        let now = Utc::now();
        let proxies = self.list_proxies().await?;
        let slots = self.list_slots().await?;
        let projects_by_id: HashMap<String, ProjectView> = self
            .list_projects()
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let endpoint_metrics = self.list_endpoint_metrics(None, None, None, now).await?;
        let last_swap_at = self.load_last_swap_times().await?;
        let rto_stats = self.load_proxy_rto_stats_1h(now).await?;
        compute_rebalance_plan(
            now,
            req,
            &proxies,
            &slots,
            &projects_by_id,
            &endpoint_metrics,
            &last_swap_at,
            &rto_stats.by_proxy,
        )
    }

    pub async fn apply_rebalance(&self, req: &RebalanceRequest) -> Result<RebalancePlan> {
        let mut plan = self.plan_rebalance(req).await?;
        if req.dry_run || plan.swaps.is_empty() {
            plan.dry_run = req.dry_run;
            return Ok(plan);
        }
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self.pool.begin().await?;
        let mut applied_count = 0usize;
        for sw in &plan.swaps {
            sqlx::query("UPDATE slots SET primary_proxy_id = ?, updated_at = ? WHERE id = ?")
                .bind(&sw.new_proxy_id)
                .bind(&now_str)
                .bind(&sw.slot_id)
                .execute(&mut *tx)
                .await?;
            let ev_id = format!("ev_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
            let detail = format!(
                "Rebalanced from {:?} -> {} (delta {:.1}ms, switch {:.1}ms)",
                sw.old_proxy_id, sw.new_proxy_id, sw.delta_ms, sw.switching_cost_ms
            );
            sqlx::query(
                "INSERT INTO events (id, event_type, proxy_id, slot_id, domain_key, detail, created_at) VALUES (?, 'rebalance_swap', ?, ?, NULL, ?, ?)",
            )
            .bind(&ev_id)
            .bind(&sw.new_proxy_id)
            .bind(&sw.slot_id)
            .bind(&detail)
            .bind(&now_str)
            .execute(&mut *tx)
            .await?;
            applied_count += 1;
        }
        tx.commit().await?;
        plan.dry_run = false;
        plan.applied = true;
        plan.applied_count = applied_count;
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FailoverMode, ProxyIntelView, ProxyKind, ProxyProtocol, ProxyProviderMeta};

    fn mk_proxy(id: &str, ip: &str, ping_ms: i64, status: ProxyStatus, del_np: bool) -> ProxyView {
        ProxyView {
            id: id.into(),
            label: id.into(),
            kind: ProxyKind::StaticIsp,
            protocol: ProxyProtocol::Http,
            host: ip.into(),
            port: 8080,
            has_auth: false,
            has_rotation_url: false,
            rotation_cooldown_sec: 60,
            last_rotated_at: None,
            max_slots: 4,
            active_slots_count: 0,
            account_slots_count: 0,
            aux_slots_count: 0,
            expires_at: None,
            provider_id: None,
            provider_meta: Some(ProxyProviderMeta {
                del_np,
                ..Default::default()
            }),
            status,
            notes: String::new(),
            bytes_in: 0,
            bytes_out: 0,
            tags: Vec::new(),
            intel: Some(ProxyIntelView {
                exit_ip: Some(ip.into()),
                country_code: Some("DE".into()),
                country_name: None,
                city: None,
                asn: None,
                asn_org: None,
                ip_type: None,
                fraud_score: Some(0),
                blocklist_hits: Vec::new(),
                ping_ms: Some(ping_ms),
                connect_ms: Some(ping_ms),
                dns_ok: true,
                last_error: None,
                checked_at: Utc::now(),
            }),
            domain_health: Vec::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn mk_project(id: &str, slug: &str, domains: &[&str], excl: &[&str], max_per: i64) -> ProjectView {
        ProjectView {
            id: id.into(),
            slug: slug.into(),
            name: slug.into(),
            declared_domains: domains.iter().map(|s| s.to_string()).collect(),
            exclusive_domains: excl.iter().map(|s| s.to_string()).collect(),
            default_max_accounts_per_proxy: max_per,
            allow_direct_credentials: false,
            active_slots_count: 0,
            created_at: Utc::now(),
        }
    }

    fn mk_slot(
        id: &str,
        proj: &ProjectView,
        primary: Option<&str>,
        mode: IsolationMode,
        pinned: bool,
    ) -> SlotView {
        SlotView {
            id: id.into(),
            project_id: proj.id.clone(),
            project_slug: proj.slug.clone(),
            external_identity_id: id.into(),
            label: id.into(),
            required_tags: Vec::new(),
            target_domains: proj.declared_domains.clone(),
            isolation_mode: mode,
            failover_mode: FailoverMode::PerDomain,
            max_accounts_per_proxy_override: None,
            primary_proxy_id: primary.map(str::to_string),
            primary_proxy_label: primary.map(str::to_string),
            primary_exit_ip: None,
            pinned,
            domain_overrides: Vec::new(),
            http_proxy_url: String::new(),
            socks5_proxy_url: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn mk_ep(pid: &str, domain: &str, cls: &str, p50_ms: f64, now: DateTime<Utc>) -> EndpointClassMetricsView {
        EndpointClassMetricsView {
            proxy_id: pid.into(),
            domain_key: domain.into(),
            endpoint_class: cls.into(),
            sample_weight: 20.0,
            ewma_latency_ms: Some(p50_ms),
            p50_ms: Some(p50_ms),
            p95_ms: Some(p50_ms * 1.2),
            rto_rate: 0.0,
            rate_429: 0.0,
            rate_403: 0.0,
            updated_at: now,
        }
    }

    #[test]
    fn hungarian_finds_joint_swap_respects_hysteresis_and_never_oscillates() {
        let now = Utc::now();
        let proj_a = mk_project("pa", "alpha", &["api.example.com"], &[], 1);
        let proj_b = mk_project("pb", "beta", &["api.example.com"], &[], 1);
        let projects = HashMap::from([
            (proj_a.id.clone(), proj_a.clone()),
            (proj_b.id.clone(), proj_b.clone()),
        ]);
        let proxies = vec![
            mk_proxy("p1", "10.0.1.1", 50, ProxyStatus::Active, false),
            mk_proxy("p2", "10.0.2.1", 50, ProxyStatus::Active, false),
        ];
        // p1 is fast for alpha's workload (10ms) and slow for beta (120ms); p2 is inverted.
        let mut s1 = mk_slot("s1", &proj_a, Some("p2"), IsolationMode::SharedByDomain, false);
        let mut s2 = mk_slot("s2", &proj_b, Some("p1"), IsolationMode::SharedByDomain, false);
        s1.target_domains = vec!["a.example".into()];
        s2.target_domains = vec!["b.example".into()];
        let ep = vec![
            mk_ep("p1", "a.example", "buy", 10.0, now),
            mk_ep("p2", "a.example", "buy", 120.0, now),
            mk_ep("p1", "b.example", "read", 120.0, now),
            mk_ep("p2", "b.example", "read", 10.0, now),
        ];
        let req = RebalanceRequest {
            switching_cost_ms: 20.0,
            cooldown_sec: 0,
            exclusive_group_domains: vec!["api.example.com".into()],
            ..Default::default()
        };

        let plan = compute_rebalance_plan(
            now,
            &req,
            &proxies,
            &[s1.clone(), s2.clone()],
            &projects,
            &ep,
            &HashMap::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(plan.swaps.len(), 2);
        assert!(plan.phi_after_ms + plan.total_switching_cost_ms < plan.phi_before_ms);
        assert!((plan.lyapunov_gain_ms - 180.0).abs() < 1e-6);

        // Apply plan in-memory and re-run with cooldown=0 -> MUST produce 0 swaps!
        for sw in &plan.swaps {
            if sw.slot_id == "s1" {
                s1.primary_proxy_id = Some(sw.new_proxy_id.clone());
            } else {
                s2.primary_proxy_id = Some(sw.new_proxy_id.clone());
            }
        }
        assert_eq!(s1.primary_proxy_id.as_deref(), Some("p1"));
        assert_eq!(s2.primary_proxy_id.as_deref(), Some("p2"));

        let plan2 = compute_rebalance_plan(
            now,
            &req,
            &proxies,
            &[s1, s2],
            &projects,
            &ep,
            &HashMap::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(plan2.swaps.is_empty());
        assert_eq!(plan2.lyapunov_gain_ms, 0.0);

        // Hysteresis deadband: improvement (15ms) < switching_cost_ms (20ms) -> 0 swaps.
        let s_stay = mk_slot("s_stay", &proj_a, Some("p2"), IsolationMode::SharedByDomain, false);
        let ep_small = vec![
            mk_ep("p1", "api.example.com", "default", 35.0, now),
            mk_ep("p2", "api.example.com", "default", 50.0, now),
        ];
        let deadband = compute_rebalance_plan(
            now,
            &req,
            &proxies,
            &[s_stay],
            &projects,
            &ep_small,
            &HashMap::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(deadband.swaps.is_empty());
    }

    #[test]
    fn rebalance_enforces_subnet_diversity_pinned_cooldown_del_np_and_expiry_margin() {
        let now = Utc::now();
        let proj = mk_project("p", "trader", &["api.market.example"], &["api.market.example"], 1);
        let projects = HashMap::from([(proj.id.clone(), proj.clone())]);

        let mut expiring = mk_proxy("p_exp", "10.0.4.1", 5, ProxyStatus::Active, false);
        expiring.expires_at = Some(now + Duration::hours(12));
        let proxies = vec![
            mk_proxy("p1_sub_a", "10.0.1.1", 20, ProxyStatus::Active, false),
            mk_proxy("p2_sub_a", "10.0.1.2", 22, ProxyStatus::Active, false),
            mk_proxy("p3_sub_b", "10.0.2.1", 35, ProxyStatus::Active, false),
            mk_proxy("p_delnp", "10.0.3.1", 1, ProxyStatus::Active, true),
            expiring,
        ];

        // s_pinned sits on p1_sub_a (10.0.1.0/24). s_cool is on cooldown.
        // s_move sits on p_delnp and must evacuate to p3_sub_b (distinct /24), avoiding p2_sub_a (same /24, +40ms penalty), p_delnp, and p_exp.
        let s_pinned = mk_slot("s_pin", &proj, Some("p1_sub_a"), IsolationMode::ExclusiveProxy, true);
        let s_cool = mk_slot("s_cool", &proj, Some("p_delnp"), IsolationMode::ExclusiveProxy, false);
        let s_move = mk_slot("s_move", &proj, Some("p_delnp"), IsolationMode::ExclusiveProxy, false);
        let last_swap = HashMap::from([("s_cool".to_string(), now - Duration::seconds(30))]);
        let req = RebalanceRequest {
            switching_cost_ms: 10.0,
            subnet_dup_penalty_ms: 40.0,
            expiry_margin_hours: 72,
            cooldown_sec: 600,
            ..Default::default()
        };

        let plan = compute_rebalance_plan(
            now,
            &req,
            &proxies,
            &[s_pinned, s_cool, s_move],
            &projects,
            &[],
            &last_swap,
            &HashMap::new(),
        )
        .unwrap();

        assert_eq!(plan.skipped.len(), 2);
        assert!(plan.skipped.iter().any(|s| s.slot_id == "s_pin" && s.reason == "pinned"));
        assert!(plan.skipped.iter().any(|s| s.slot_id == "s_cool" && s.reason == "cooldown"));
        assert_eq!(plan.swaps.len(), 1);
        assert_eq!(plan.swaps[0].slot_id, "s_move");
        assert_eq!(plan.swaps[0].new_proxy_id, "p3_sub_b");
        assert!(plan.swaps[0].forced_evacuation);
    }

    #[test]
    fn property_randomized_lyapunov_decrease_constraints_and_idempotency() {
        let now = Utc::now();
        let proj_a = mk_project("pa", "alpha", &["api.example.com"], &["api.example.com"], 1);
        let proj_b = mk_project("pb", "beta", &["api.example.com", "alt.example.com"], &[], 1);
        let projects = HashMap::from([
            (proj_a.id.clone(), proj_a.clone()),
            (proj_b.id.clone(), proj_b.clone()),
        ]);

        let mut seed = 0x5EED_CAFE_1234_5678_u64;
        let mut next_u64 = || -> u64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed >> 16
        };

        for _trial in 0..100 {
            let n_proxies = 4 + (next_u64() % 9) as usize;
            let n_slots = 2 + (next_u64() % 5) as usize;
            let mut proxies = Vec::with_capacity(n_proxies);
            for j in 0..n_proxies {
                let subnet = 1 + (next_u64() % 3);
                let lat = 10 + (next_u64() % 180) as i64;
                let del_np = next_u64() % 10 == 0;
                let status = if next_u64() % 12 == 0 {
                    ProxyStatus::Degraded
                } else {
                    ProxyStatus::Active
                };
                proxies.push(mk_proxy(
                    &format!("p{j:02}"),
                    &format!("10.0.{subnet}.{}", 1 + j),
                    lat,
                    status,
                    del_np,
                ));
            }
            let active_ids: Vec<String> = proxies
                .iter()
                .filter(|p| p.status == ProxyStatus::Active && p.provider_meta.as_ref().is_none_or(|m| !m.del_np))
                .map(|p| p.id.clone())
                .collect();
            if active_ids.len() < n_slots {
                continue;
            }

            let mut slots = Vec::with_capacity(n_slots);
            for (i, initial_pid) in active_ids.iter().enumerate().take(n_slots) {
                let proj = if i % 2 == 0 { &proj_a } else { &proj_b };
                let mode = if next_u64() % 2 == 0 {
                    IsolationMode::ExclusiveProxy
                } else {
                    IsolationMode::SharedByDomain
                };
                let pinned = next_u64() % 5 == 0;
                slots.push(mk_slot(
                    &format!("s{i:02}"),
                    proj,
                    Some(initial_pid),
                    mode,
                    pinned,
                ));
            }

            let req = RebalanceRequest {
                switching_cost_ms: 15.0 + (next_u64() % 25) as f64,
                subnet_dup_penalty_ms: (next_u64() % 50) as f64,
                cooldown_sec: 0,
                exclusive_group_domains: vec!["api.example.com".into()],
                ..Default::default()
            };

            let plan = compute_rebalance_plan(
                now,
                &req,
                &proxies,
                &slots,
                &projects,
                &[],
                &HashMap::new(),
                &HashMap::new(),
            )
            .unwrap();

            assert!(
                plan.phi_after_ms + plan.total_switching_cost_ms <= plan.phi_before_ms + 1e-6,
                "Lyapunov violated: before={} after={} sw={}",
                plan.phi_before_ms,
                plan.phi_after_ms,
                plan.total_switching_cost_ms
            );

            // Apply swaps and verify invariants + idempotency.
            for sw in &plan.swaps {
                let s = slots.iter_mut().find(|s| s.id == sw.slot_id).unwrap();
                assert!(!s.pinned);
                let target = proxies.iter().find(|p| p.id == sw.new_proxy_id).unwrap();
                assert_eq!(target.status, ProxyStatus::Active);
                assert!(!target.provider_meta.as_ref().unwrap().del_np);
                s.primary_proxy_id = Some(sw.new_proxy_id.clone());
            }

            let mut used: HashSet<&str> = HashSet::new();
            for s in &slots {
                if let Some(pid) = s.primary_proxy_id.as_deref() {
                    assert!(used.insert(pid), "1:1 constraint violated on {pid}");
                }
            }

            let second = compute_rebalance_plan(
                now,
                &req,
                &proxies,
                &slots,
                &projects,
                &[],
                &HashMap::new(),
                &HashMap::new(),
            )
            .unwrap();
            assert!(
                second.swaps.is_empty(),
                "oscillation detected on re-plan: {:?}",
                second.swaps
            );
        }
    }
}
