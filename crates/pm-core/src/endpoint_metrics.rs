use crate::db::Store;
use crate::models::{
    EndpointClassMetricsView, normalize_domain_key, normalize_endpoint_class,
};
use anyhow::Result;
use chrono::{DateTime, Utc};
use sqlx::{Row, Sqlite, Transaction};
use std::collections::HashMap;

pub const HEALTH_WINDOW_MINS: i64 = 60;
pub const ENDPOINT_HALF_LIFE_SECS: f64 = 900.0;
pub const BACKUP_RTO_RATE_THRESHOLD: f64 = 0.25;
pub const BACKUP_RTO_MIN_ERRORS: i64 = 2;

const HIST_BINS: usize = 64;
const HIST_MIN_MS: f64 = 1.0;
const HIST_MAX_MS: f64 = 20_000.0;
const HIST_PRUNE_EPS: f64 = 1e-6;
const EWMA_ALPHA: f64 = 0.25;

pub fn bucket_minute(ts: DateTime<Utc>) -> i64 {
    ts.timestamp().div_euclid(60)
}

pub fn window_cutoff_minute(ts: DateTime<Utc>) -> i64 {
    bucket_minute(ts) - (HEALTH_WINDOW_MINS - 1)
}

pub fn is_rto_error_code(code: Option<&str>) -> bool {
    let Some(c) = code else {
        return false;
    };
    let lower = c.to_ascii_lowercase();
    lower.contains("connect_timeout")
        || lower.contains("tcp_connect_failed")
        || lower.contains("syn_timeout")
        || lower.contains("read_timeout")
        || lower == "rto"
        || lower.contains("syn_rto")
}

pub fn decay_factor(elapsed_secs: f64) -> f64 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1.0;
    }
    0.5_f64.powf(elapsed_secs / ENDPOINT_HALF_LIFE_SECS)
}

fn bin_edge(idx: usize) -> f64 {
    let ratio = HIST_MAX_MS / HIST_MIN_MS;
    HIST_MIN_MS * ratio.powf((idx as f64) / (HIST_BINS as f64))
}

fn bin_for_ms(latency_ms: f64) -> usize {
    if latency_ms <= HIST_MIN_MS {
        return 0;
    }
    if latency_ms >= HIST_MAX_MS {
        return HIST_BINS - 1;
    }
    let frac = (latency_ms / HIST_MIN_MS).ln() / (HIST_MAX_MS / HIST_MIN_MS).ln();
    let idx = (frac * (HIST_BINS as f64)).floor() as usize;
    idx.min(HIST_BINS - 1)
}

#[derive(Debug, Clone)]
pub struct LatencyHistogram {
    bins: [f64; HIST_BINS],
}

impl Default for LatencyHistogram {
    fn default() -> Self {
        Self {
            bins: [0.0; HIST_BINS],
        }
    }
}

impl LatencyHistogram {
    pub fn decay(&mut self, factor: f64) {
        if (factor - 1.0).abs() <= f64::EPSILON {
            return;
        }
        for b in &mut self.bins {
            *b *= factor;
            if *b < HIST_PRUNE_EPS {
                *b = 0.0;
            }
        }
    }

    pub fn record(&mut self, latency_ms: f64) {
        if !latency_ms.is_finite() || latency_ms < 0.0 {
            return;
        }
        let idx = bin_for_ms(latency_ms);
        if let Some(slot) = self.bins.get_mut(idx) {
            *slot += 1.0;
        }
    }

    pub fn quantile(&self, q: f64) -> Option<f64> {
        let total: f64 = self.bins.iter().sum();
        if total <= HIST_PRUNE_EPS {
            return None;
        }
        let target = total * q.clamp(0.0, 1.0);
        let mut cum = 0.0_f64;
        for (idx, &count) in self.bins.iter().enumerate() {
            if count <= 0.0 {
                continue;
            }
            if cum + count >= target {
                let lo = bin_edge(idx);
                let hi = bin_edge(idx + 1);
                let within = ((target - cum) / count).clamp(0.0, 1.0);
                return Some(lo + within * (hi - lo));
            }
            cum += count;
        }
        Some(HIST_MAX_MS)
    }

    pub fn to_sparse_json(&self) -> String {
        let sparse: Vec<(usize, f64)> = self
            .bins
            .iter()
            .enumerate()
            .filter(|(_, v)| **v >= HIST_PRUNE_EPS)
            .map(|(i, v)| (i, (*v * 1_000_000.0).round() / 1_000_000.0))
            .collect();
        serde_json::to_string(&sparse).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn from_sparse_json(raw: &str) -> Self {
        let mut out = Self::default();
        if raw.is_empty() || raw == "[]" {
            return out;
        }
        let Ok(pairs) = serde_json::from_str::<Vec<(usize, f64)>>(raw) else {
            return out;
        };
        for (idx, val) in pairs {
            if idx < HIST_BINS
                && val.is_finite()
                && val >= HIST_PRUNE_EPS
                && let Some(slot) = out.bins.get_mut(idx)
            {
                *slot = val;
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct BucketDelta {
    pub l4_errors: i64,
    pub l4_ok: i64,
    pub rto_errors: i64,
    pub l7_403: i64,
    pub l7_429: i64,
    pub l7_200: i64,
}

#[derive(Debug, Clone, Default)]
pub struct EndpointMetricDelta {
    pub count_total: f64,
    pub count_200: f64,
    pub count_403: f64,
    pub count_429: f64,
    pub count_rto: f64,
    pub count_l4_err: f64,
    pub latency_samples: Vec<f64>,
}

impl EndpointMetricDelta {
    pub fn record_l7(&mut self, status_code: u16, latency_ms: Option<f64>, error_code: Option<&str>) {
        self.count_total += 1.0;
        match status_code {
            200..=399 => self.count_200 += 1.0,
            403 => self.count_403 += 1.0,
            429 => self.count_429 += 1.0,
            _ => {}
        }
        if is_rto_error_code(error_code) {
            self.count_rto += 1.0;
        }
        if let Some(ms) = latency_ms
            && ms.is_finite()
            && ms >= 0.0
        {
            self.latency_samples.push(ms);
        }
    }

    pub fn record_l4(&mut self, is_rto: bool) {
        self.count_total += 1.0;
        self.count_l4_err += 1.0;
        if is_rto {
            self.count_rto += 1.0;
        }
    }
}

#[derive(Debug, Clone)]
pub struct EndpointMetricRow {
    pub proxy_id: String,
    pub domain_key: String,
    pub endpoint_class: String,
    pub weight_total: f64,
    pub weight_200: f64,
    pub weight_403: f64,
    pub weight_429: f64,
    pub weight_rto: f64,
    pub weight_l4_err: f64,
    pub ewma_latency_ms: Option<f64>,
    pub hist: LatencyHistogram,
    pub updated_at: DateTime<Utc>,
}

impl EndpointMetricRow {
    fn decayed(&self, now: DateTime<Utc>) -> Self {
        let elapsed = (now - self.updated_at).num_milliseconds() as f64 / 1000.0;
        let factor = decay_factor(elapsed);
        let mut hist = self.hist.clone();
        hist.decay(factor);
        let clamp_eps = |v: f64| {
            let scaled = v * factor;
            if scaled < HIST_PRUNE_EPS { 0.0 } else { scaled }
        };
        Self {
            proxy_id: self.proxy_id.clone(),
            domain_key: self.domain_key.clone(),
            endpoint_class: self.endpoint_class.clone(),
            weight_total: clamp_eps(self.weight_total),
            weight_200: clamp_eps(self.weight_200),
            weight_403: clamp_eps(self.weight_403),
            weight_429: clamp_eps(self.weight_429),
            weight_rto: clamp_eps(self.weight_rto),
            weight_l4_err: clamp_eps(self.weight_l4_err),
            ewma_latency_ms: self.ewma_latency_ms,
            hist,
            updated_at: self.updated_at,
        }
    }

    pub fn into_view(self, now: DateTime<Utc>) -> EndpointClassMetricsView {
        let d = self.decayed(now);
        let denom = d.weight_total;
        let rate = |num: f64| {
            if denom > HIST_PRUNE_EPS {
                (num / denom).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        EndpointClassMetricsView {
            proxy_id: d.proxy_id,
            domain_key: d.domain_key,
            endpoint_class: d.endpoint_class,
            sample_weight: denom,
            ewma_latency_ms: d.ewma_latency_ms,
            p50_ms: d.hist.quantile(0.50),
            p95_ms: d.hist.quantile(0.95),
            rto_rate: rate(d.weight_rto),
            rate_429: rate(d.weight_429),
            rate_403: rate(d.weight_403),
            updated_at: d.updated_at,
        }
    }
}

pub fn merge_endpoint_metric(
    prev: Option<EndpointMetricRow>,
    proxy_id: &str,
    domain_key: &str,
    endpoint_class: &str,
    now: DateTime<Utc>,
    delta: &EndpointMetricDelta,
) -> EndpointMetricRow {
    let mut row = prev.map(|p| p.decayed(now)).unwrap_or(EndpointMetricRow {
        proxy_id: proxy_id.to_string(),
        domain_key: domain_key.to_string(),
        endpoint_class: endpoint_class.to_string(),
        weight_total: 0.0,
        weight_200: 0.0,
        weight_403: 0.0,
        weight_429: 0.0,
        weight_rto: 0.0,
        weight_l4_err: 0.0,
        ewma_latency_ms: None,
        hist: LatencyHistogram::default(),
        updated_at: now,
    });
    row.weight_total += delta.count_total;
    row.weight_200 += delta.count_200;
    row.weight_403 += delta.count_403;
    row.weight_429 += delta.count_429;
    row.weight_rto += delta.count_rto;
    row.weight_l4_err += delta.count_l4_err;
    for &ms in &delta.latency_samples {
        row.hist.record(ms);
        row.ewma_latency_ms = Some(match row.ewma_latency_ms {
            Some(old) => old * (1.0 - EWMA_ALPHA) + ms * EWMA_ALPHA,
            None => ms,
        });
    }
    row.updated_at = now;
    row
}

#[derive(Debug, Default, Clone)]
pub struct ProxyRtoStats {
    pub by_proxy: HashMap<String, (i64, f64)>,
    pub by_proxy_domain: HashMap<(String, String), (i64, f64)>,
}

pub fn rto_rate(rto_errors: i64, l4_ok: i64, l7_200: i64, l7_403: i64, l7_429: i64) -> f64 {
    let denom = rto_errors + l4_ok + l7_200 + l7_403 + l7_429;
    if denom <= 0 {
        0.0
    } else {
        (rto_errors as f64 / denom as f64).clamp(0.0, 1.0)
    }
}

pub fn is_elevated_rto(rto_errors: i64, rate: f64) -> bool {
    rto_errors >= BACKUP_RTO_MIN_ERRORS && rate >= BACKUP_RTO_RATE_THRESHOLD
}

pub(crate) async fn record_bucket_and_read_1h_tx(
    tx: &mut Transaction<'_, Sqlite>,
    proxy_id: &str,
    domain_key: &str,
    now: DateTime<Utc>,
    delta: &BucketDelta,
) -> Result<(i64, i64, i64, i64)> {
    let cur_min = bucket_minute(now);
    let cutoff = window_cutoff_minute(now);
    if delta.l4_errors != 0
        || delta.l4_ok != 0
        || delta.rto_errors != 0
        || delta.l7_403 != 0
        || delta.l7_429 != 0
        || delta.l7_200 != 0
    {
        sqlx::query(
            r#"INSERT INTO proxy_health_buckets (
                proxy_id, domain_key, bucket_minute,
                l4_errors, l4_ok, rto_errors, l7_403, l7_429, l7_200
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(proxy_id, domain_key, bucket_minute) DO UPDATE SET
                l4_errors = proxy_health_buckets.l4_errors + excluded.l4_errors,
                l4_ok = proxy_health_buckets.l4_ok + excluded.l4_ok,
                rto_errors = proxy_health_buckets.rto_errors + excluded.rto_errors,
                l7_403 = proxy_health_buckets.l7_403 + excluded.l7_403,
                l7_429 = proxy_health_buckets.l7_429 + excluded.l7_429,
                l7_200 = proxy_health_buckets.l7_200 + excluded.l7_200"#,
        )
        .bind(proxy_id)
        .bind(domain_key)
        .bind(cur_min)
        .bind(delta.l4_errors)
        .bind(delta.l4_ok)
        .bind(delta.rto_errors)
        .bind(delta.l7_403)
        .bind(delta.l7_429)
        .bind(delta.l7_200)
        .execute(&mut **tx)
        .await?;
    }

    let sums: (i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT COALESCE(SUM(l4_errors), 0),
                  COALESCE(SUM(l7_403), 0),
                  COALESCE(SUM(l7_429), 0),
                  COALESCE(SUM(l7_200), 0)
           FROM proxy_health_buckets
           WHERE proxy_id = ? AND domain_key = ? AND bucket_minute >= ?"#,
    )
    .bind(proxy_id)
    .bind(domain_key)
    .bind(cutoff)
    .fetch_one(&mut **tx)
    .await?;
    Ok(sums)
}

pub(crate) async fn apply_endpoint_metrics_tx(
    tx: &mut Transaction<'_, Sqlite>,
    now: DateTime<Utc>,
    deltas: &HashMap<(String, String, String), EndpointMetricDelta>,
) -> Result<()> {
    for ((proxy_id, domain, endpoint_class), delta) in deltas {
        if delta.count_total <= 0.0 {
            continue;
        }
        let existing_row = sqlx::query(
            r#"SELECT proxy_id, domain_key, endpoint_class,
                      weight_total, weight_200, weight_403, weight_429, weight_rto, weight_l4_err,
                      ewma_latency_ms, hist_bins_json, updated_at
               FROM proxy_endpoint_metrics
               WHERE proxy_id = ? AND domain_key = ? AND endpoint_class = ?"#,
        )
        .bind(proxy_id)
        .bind(domain)
        .bind(endpoint_class)
        .fetch_optional(&mut **tx)
        .await?;

        let prev = existing_row.map(row_to_endpoint_metric);
        let merged = merge_endpoint_metric(prev, proxy_id, domain, endpoint_class, now, delta);
        sqlx::query(
            r#"INSERT INTO proxy_endpoint_metrics (
                proxy_id, domain_key, endpoint_class,
                weight_total, weight_200, weight_403, weight_429, weight_rto, weight_l4_err,
                ewma_latency_ms, hist_bins_json, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(proxy_id, domain_key, endpoint_class) DO UPDATE SET
                weight_total = excluded.weight_total,
                weight_200 = excluded.weight_200,
                weight_403 = excluded.weight_403,
                weight_429 = excluded.weight_429,
                weight_rto = excluded.weight_rto,
                weight_l4_err = excluded.weight_l4_err,
                ewma_latency_ms = excluded.ewma_latency_ms,
                hist_bins_json = excluded.hist_bins_json,
                updated_at = excluded.updated_at"#,
        )
        .bind(&merged.proxy_id)
        .bind(&merged.domain_key)
        .bind(&merged.endpoint_class)
        .bind(merged.weight_total)
        .bind(merged.weight_200)
        .bind(merged.weight_403)
        .bind(merged.weight_429)
        .bind(merged.weight_rto)
        .bind(merged.weight_l4_err)
        .bind(merged.ewma_latency_ms)
        .bind(merged.hist.to_sparse_json())
        .bind(merged.updated_at.to_rfc3339())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn row_to_endpoint_metric(r: sqlx::sqlite::SqliteRow) -> EndpointMetricRow {
    let raw_hist: String = r.get("hist_bins_json");
    EndpointMetricRow {
        proxy_id: r.get("proxy_id"),
        domain_key: r.get("domain_key"),
        endpoint_class: r.get("endpoint_class"),
        weight_total: r.get("weight_total"),
        weight_200: r.get("weight_200"),
        weight_403: r.get("weight_403"),
        weight_429: r.get("weight_429"),
        weight_rto: r.get("weight_rto"),
        weight_l4_err: r.get("weight_l4_err"),
        ewma_latency_ms: r.get("ewma_latency_ms"),
        hist: LatencyHistogram::from_sparse_json(&raw_hist),
        updated_at: crate::db::parse_dt(r.get("updated_at")),
    }
}

impl Store {
    pub async fn list_endpoint_metrics(
        &self,
        proxy_id: Option<&str>,
        domain: Option<&str>,
        endpoint_class: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Vec<EndpointClassMetricsView>> {
        let domain_norm = domain
            .map(normalize_domain_key)
            .filter(|d| !d.is_empty());
        let class_norm = endpoint_class
            .map(|c| normalize_endpoint_class(Some(c)))
            .filter(|_| endpoint_class.map(|s| !s.trim().is_empty()).unwrap_or(false));

        let rows = sqlx::query(
            r#"SELECT proxy_id, domain_key, endpoint_class,
                      weight_total, weight_200, weight_403, weight_429, weight_rto, weight_l4_err,
                      ewma_latency_ms, hist_bins_json, updated_at
               FROM proxy_endpoint_metrics
               WHERE (? IS NULL OR proxy_id = ?)
                 AND (? IS NULL OR domain_key = ?)
                 AND (? IS NULL OR endpoint_class = ?)
               ORDER BY proxy_id ASC, domain_key ASC, endpoint_class ASC"#,
        )
        .bind(proxy_id)
        .bind(proxy_id)
        .bind(domain_norm.as_deref())
        .bind(domain_norm.as_deref())
        .bind(class_norm.as_deref())
        .bind(class_norm.as_deref())
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| row_to_endpoint_metric(r).into_view(now))
            .collect())
    }

    pub async fn load_proxy_rto_stats_1h(&self, now: DateTime<Utc>) -> Result<ProxyRtoStats> {
        let cutoff = window_cutoff_minute(now);
        let rows = sqlx::query(
            r#"SELECT proxy_id, domain_key,
                      SUM(rto_errors) AS rto_errors,
                      SUM(l4_ok) AS l4_ok,
                      SUM(l7_200) AS l7_200,
                      SUM(l7_403) AS l7_403,
                      SUM(l7_429) AS l7_429
               FROM proxy_health_buckets
               WHERE bucket_minute >= ?
               GROUP BY proxy_id, domain_key"#,
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await?;

        let mut stats = ProxyRtoStats::default();
        let mut totals: HashMap<String, (i64, i64, i64, i64, i64)> = HashMap::new();
        for r in rows {
            let proxy_id: String = r.get("proxy_id");
            let domain_key: String = r.get("domain_key");
            let rto: i64 = r.get("rto_errors");
            let l4_ok: i64 = r.get("l4_ok");
            let l7_200: i64 = r.get("l7_200");
            let l7_403: i64 = r.get("l7_403");
            let l7_429: i64 = r.get("l7_429");
            let rate = rto_rate(rto, l4_ok, l7_200, l7_403, l7_429);
            stats
                .by_proxy_domain
                .insert((proxy_id.clone(), domain_key), (rto, rate));
            let acc = totals.entry(proxy_id).or_insert((0, 0, 0, 0, 0));
            acc.0 += rto;
            acc.1 += l4_ok;
            acc.2 += l7_200;
            acc.3 += l7_403;
            acc.4 += l7_429;
        }
        for (pid, (rto, l4_ok, l7_200, l7_403, l7_429)) in totals {
            stats
                .by_proxy
                .insert(pid, (rto, rto_rate(rto, l4_ok, l7_200, l7_403, l7_429)));
        }
        Ok(stats)
    }

    pub async fn prune_health_buckets_and_sync(&self, now: DateTime<Utc>) -> Result<u64> {
        let cutoff = window_cutoff_minute(now);
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM proxy_health_buckets WHERE bucket_minute < ?")
            .bind(cutoff)
            .execute(&mut *tx)
            .await?
            .rows_affected();

        sqlx::query(
            r#"UPDATE proxy_domain_health
               SET l4_errors_1h = COALESCE((SELECT SUM(l4_errors) FROM proxy_health_buckets b WHERE b.proxy_id = proxy_domain_health.proxy_id AND b.domain_key = proxy_domain_health.domain_key AND b.bucket_minute >= ?), 0),
                   l7_403_1h = COALESCE((SELECT SUM(l7_403) FROM proxy_health_buckets b WHERE b.proxy_id = proxy_domain_health.proxy_id AND b.domain_key = proxy_domain_health.domain_key AND b.bucket_minute >= ?), 0),
                   l7_429_1h = COALESCE((SELECT SUM(l7_429) FROM proxy_health_buckets b WHERE b.proxy_id = proxy_domain_health.proxy_id AND b.domain_key = proxy_domain_health.domain_key AND b.bucket_minute >= ?), 0),
                   l7_200_1h = COALESCE((SELECT SUM(l7_200) FROM proxy_health_buckets b WHERE b.proxy_id = proxy_domain_health.proxy_id AND b.domain_key = proxy_domain_health.domain_key AND b.bucket_minute >= ?), 0)"#,
        )
        .bind(cutoff)
        .bind(cutoff)
        .bind(cutoff)
        .bind(cutoff)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(deleted)
    }

    pub async fn load_last_swap_times(&self) -> Result<HashMap<String, DateTime<Utc>>> {
        let rows = sqlx::query(
            r#"SELECT slot_id, MAX(created_at) AS last_at
               FROM events
               WHERE slot_id IS NOT NULL
                 AND event_type IN ('slot_swapped', 'slot_evacuated', 'rebalance_swap')
               GROUP BY slot_id"#,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut map = HashMap::with_capacity(rows.len());
        for r in rows {
            let sid: String = r.get("slot_id");
            let raw_dt: String = r.get("last_at");
            map.insert(sid, crate::db::parse_dt(raw_dt));
        }
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allocator::EnsureSlotRequest;
    use crate::crypto::SecretVault;
    use crate::db::CreateProjectInput;
    use crate::models::{FailoverMode, IsolationMode, ProxyKind, ProxyProtocol, TelemetryEventInput};
    use crate::parser::parse_bulk_proxies;
    use chrono::Duration;

    #[test]
    fn histogram_quantiles_roundtrip_and_graceful_fallback() {
        let mut hist = LatencyHistogram::default();
        for _ in 0..90 {
            hist.record(40.0);
        }
        for _ in 0..10 {
            hist.record(400.0);
        }
        let p50 = hist.quantile(0.50).unwrap();
        let p95 = hist.quantile(0.95).unwrap();
        assert!((35.0..50.0).contains(&p50), "p50={p50}");
        assert!((350.0..500.0).contains(&p95), "p95={p95}");
        assert!(p50 <= p95);

        let raw = hist.to_sparse_json();
        let loaded = LatencyHistogram::from_sparse_json(&raw);
        assert!((loaded.quantile(0.50).unwrap() - p50).abs() < 1e-3);
        assert_eq!(LatencyHistogram::from_sparse_json("{corrupt").quantile(0.5), None);
    }

    #[tokio::test]
    async fn sliding_1h_window_expires_and_endpoint_metrics_decay() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([31u8; 32]))
            .await
            .unwrap();
        let parsed = parse_bulk_proxies(
            "http://10.8.8.1:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticDc,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();
        store
            .create_project(CreateProjectInput {
                slug: "win".into(),
                name: "Window".into(),
                declared_domains: vec!["api.win.example".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 2,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();
        let slot = store
            .ensure_slot(EnsureSlotRequest {
                project: "win".into(),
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
        let pid = slot.primary_proxy_id.clone().unwrap();

        let t0 = Utc::now() - Duration::minutes(65);
        let t_recent = t0 + Duration::minutes(35);

        let old_events: Vec<TelemetryEventInput> = (0..4)
            .map(|_| TelemetryEventInput {
                slot_id: slot.id.clone(),
                domain: "api.win.example".into(),
                endpoint_class: None,
                status_code: Some(200),
                latency_ms: Some(30.0),
                error_code: None,
            })
            .collect();
        store.ingest_telemetry_batch_at(&old_events, t0).await.unwrap();

        let mut recent_events: Vec<TelemetryEventInput> = (0..4)
            .map(|_| TelemetryEventInput {
                slot_id: slot.id.clone(),
                domain: "api.win.example".into(),
                endpoint_class: Some("Order.Create".into()),
                status_code: Some(200),
                latency_ms: Some(20.0),
                error_code: None,
            })
            .collect();
        recent_events.push(TelemetryEventInput {
            slot_id: slot.id.clone(),
            domain: "api.win.example".into(),
            endpoint_class: Some("Order.Create".into()),
            status_code: Some(429),
            latency_ms: Some(200.0),
            error_code: Some("http_429".into()),
        });
        store
            .ingest_telemetry_batch_at(&recent_events, t_recent)
            .await
            .unwrap();

        let now = t0 + Duration::minutes(65);
        let h = store
            .get_domain_health_at(&pid, "api.win.example", now)
            .await
            .unwrap()
            .unwrap();
        // Old 4x 200 at t0 expired (> 60m); only recent 4x 200 + 1x 429 remain.
        assert_eq!(h.l7_200_1h, 4);
        assert_eq!(h.l7_429_1h, 1);
        assert!((h.rate_429_1h - 0.2).abs() < 1e-6);

        // After pruning at t0 + 120m, all buckets drop to zero.
        let later = t0 + Duration::minutes(120);
        let deleted = store.prune_health_buckets_and_sync(later).await.unwrap();
        assert!(deleted >= 2);
        let h_empty = store
            .get_domain_health_at(&pid, "api.win.example", later)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(h_empty.l7_200_1h, 0);
        assert_eq!(h_empty.l7_429_1h, 0);

        // Check endpoint_class metrics & half-life decay (30m elapsed = 2 half-lives = 0.25x weight).
        let eps_order = store
            .list_endpoint_metrics(Some(&pid), Some("api.win.example"), Some("order.create"), now)
            .await
            .unwrap();
        assert_eq!(eps_order.len(), 1);
        assert!((eps_order[0].sample_weight - 5.0 * 0.25).abs() < 1e-2);
        assert!((eps_order[0].rate_429 - 0.2).abs() < 1e-4);
        assert!(eps_order[0].p50_ms.unwrap() < eps_order[0].p95_ms.unwrap());

        let eps_default = store
            .list_endpoint_metrics(Some(&pid), Some("api.win.example"), Some("default"), now)
            .await
            .unwrap();
        assert_eq!(eps_default.len(), 1);
        assert_eq!(eps_default[0].endpoint_class, "default");
    }
}
