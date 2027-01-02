use super::{Store, parse_dt, parse_opt_dt, parse_str_vec};
use crate::crypto::{generate_slot_token, hash_token_hex};
use crate::endpoint_metrics::{
    BucketDelta, EndpointMetricDelta, apply_endpoint_metrics_tx, is_rto_error_code,
    record_bucket_and_read_1h_tx, rto_rate, window_cutoff_minute,
};
use crate::models::{
    DomainHealthState, DomainHealthView, FailoverMode, IsolationMode, ProjectView,
    SlotDomainOverrideView, SlotView, make_slot_id, normalize_domain_key,
};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProjectInput {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub declared_domains: Vec<String>,
    #[serde(default)]
    pub exclusive_domains: Vec<String>,
    #[serde(default = "default_one")]
    pub default_max_accounts_per_proxy: i64,
    #[serde(default)]
    pub allow_direct_credentials: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub declared_domains: Option<Vec<String>>,
    pub exclusive_domains: Option<Vec<String>>,
    pub default_max_accounts_per_proxy: Option<i64>,
    pub allow_direct_credentials: Option<bool>,
}

fn normalize_domain_list(raw: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw.len());
    for d in raw {
        let clean = normalize_domain_key(d);
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

fn default_one() -> i64 {
    1
}

pub struct InsertSlotParams<'a> {
    pub project_id: &'a str,
    pub project_slug: &'a str,
    pub external_identity_id: &'a str,
    pub label: &'a str,
    pub required_tags: &'a [String],
    pub target_domains: &'a [String],
    pub isolation_mode: IsolationMode,
    pub failover_mode: FailoverMode,
    pub max_accounts_override: Option<i64>,
    pub primary_proxy_id: Option<&'a str>,
    pub pinned: bool,
}

pub struct DomainHealthUpdate<'a> {
    pub proxy_id: &'a str,
    pub domain_key: &'a str,
    pub state: DomainHealthState,
    pub banned_until: Option<DateTime<Utc>>,
    pub fail_streak: i64,
    pub ewma_latency_ms: Option<f64>,
    pub delta_l4: i64,
    pub delta_403: i64,
    pub delta_429: i64,
    pub delta_200: i64,
    pub last_error_code: Option<&'a str>,
}

impl Store {
    pub(super) async fn ensure_default_project(&self) -> Result<()> {
        let existing: Option<(String,)> =
            sqlx::query_as("SELECT id FROM projects WHERE slug = 'default'")
                .fetch_optional(&self.pool)
                .await?;
        if existing.is_none() {
            let now = Utc::now().to_rfc3339();
            sqlx::query(
                r#"INSERT INTO projects (id, slug, name, declared_domains_json, exclusive_domains_json, default_max_accounts_per_proxy, allow_direct_credentials, created_at, updated_at)
                   VALUES (?, 'default', 'Default Project', '[]', '[]', 1, 0, ?, ?)"#,
            )
            .bind(format!("prj_{}", ulid::Ulid::new().to_string().to_ascii_lowercase()))
            .bind(&now)
            .bind(&now)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    pub async fn create_project(&self, input: CreateProjectInput) -> Result<ProjectView> {
        let slug = input.slug.trim().to_ascii_lowercase();
        if slug.is_empty()
            || !slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            bail!("project slug must be non-empty alphanumeric with '-' or '_'");
        }
        let id = format!("prj_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
        let now = Utc::now();
        let declared = normalize_domain_list(&input.declared_domains);
        let exclusive = normalize_domain_list(&input.exclusive_domains);

        sqlx::query(
            r#"INSERT INTO projects (
                id, slug, name, declared_domains_json, exclusive_domains_json,
                default_max_accounts_per_proxy, allow_direct_credentials, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&id)
        .bind(&slug)
        .bind(input.name.trim())
        .bind(serde_json::to_string(&declared)?)
        .bind(serde_json::to_string(&exclusive)?)
        .bind(input.default_max_accounts_per_proxy.max(1))
        .bind(if input.allow_direct_credentials {
            1i64
        } else {
            0i64
        })
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;

        Ok(ProjectView {
            id,
            slug,
            name: input.name.trim().to_string(),
            declared_domains: declared,
            exclusive_domains: exclusive,
            default_max_accounts_per_proxy: input.default_max_accounts_per_proxy.max(1),
            allow_direct_credentials: input.allow_direct_credentials,
            active_slots_count: 0,
            created_at: now,
        })
    }

    /// Idempotent project creation: if `slug` already exists and `exclusive_domains` is non-empty,
    /// updates `exclusive_domains` on the existing row; otherwise preserves existing DB values.
    /// Returns `(project, updated_or_created)`.
    pub async fn upsert_project_idempotent(
        &self,
        input: CreateProjectInput,
    ) -> Result<(ProjectView, bool)> {
        let slug = input.slug.trim().to_ascii_lowercase();
        let exclusive = normalize_domain_list(&input.exclusive_domains);
        if let Some(existing) = self.get_project_by_slug(&slug).await? {
            if !exclusive.is_empty() && exclusive != existing.exclusive_domains {
                let updated = self
                    .patch_project(
                        &slug,
                        ProjectPatch {
                            exclusive_domains: Some(exclusive),
                            ..Default::default()
                        },
                    )
                    .await?
                    .ok_or_else(|| anyhow::anyhow!("project '{slug}' disappeared during sync"))?;
                return Ok((updated, true));
            }
            return Ok((existing, false));
        }

        match self.create_project(input).await {
            Ok(p) => Ok((p, true)),
            Err(err) if err.to_string().contains("UNIQUE constraint failed") => {
                let existing = self
                    .get_project_by_slug(&slug)
                    .await?
                    .ok_or_else(|| anyhow::anyhow!("project '{slug}' disappeared after conflict"))?;
                if !exclusive.is_empty() && exclusive != existing.exclusive_domains {
                    let updated = self
                        .patch_project(
                            &slug,
                            ProjectPatch {
                                exclusive_domains: Some(exclusive),
                                ..Default::default()
                            },
                        )
                        .await?
                        .ok_or_else(|| anyhow::anyhow!("project '{slug}' disappeared during sync"))?;
                    return Ok((updated, true));
                }
                Ok((existing, false))
            }
            Err(err) => Err(err),
        }
    }

    pub async fn patch_project(
        &self,
        slug: &str,
        patch: ProjectPatch,
    ) -> Result<Option<ProjectView>> {
        let norm_slug = slug.trim().to_ascii_lowercase();
        let Some(existing) = self.get_project_by_slug(&norm_slug).await? else {
            return Ok(None);
        };
        let next_name = patch
            .name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or(existing.name);
        let next_declared = patch
            .declared_domains
            .map(|d| normalize_domain_list(&d))
            .unwrap_or(existing.declared_domains);
        let next_exclusive = patch
            .exclusive_domains
            .map(|d| normalize_domain_list(&d))
            .unwrap_or(existing.exclusive_domains);
        let next_max_accounts = patch
            .default_max_accounts_per_proxy
            .map(|v| v.max(1))
            .unwrap_or(existing.default_max_accounts_per_proxy);
        let next_allow_direct = patch
            .allow_direct_credentials
            .unwrap_or(existing.allow_direct_credentials);
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"UPDATE projects
               SET name = ?,
                   declared_domains_json = ?,
                   exclusive_domains_json = ?,
                   default_max_accounts_per_proxy = ?,
                   allow_direct_credentials = ?,
                   updated_at = ?
               WHERE slug = ?"#,
        )
        .bind(&next_name)
        .bind(serde_json::to_string(&next_declared)?)
        .bind(serde_json::to_string(&next_exclusive)?)
        .bind(next_max_accounts)
        .bind(if next_allow_direct { 1i64 } else { 0i64 })
        .bind(&now)
        .bind(&norm_slug)
        .execute(&self.pool)
        .await?;

        self.get_project_by_slug(&norm_slug).await
    }

    pub async fn list_projects(&self) -> Result<Vec<ProjectView>> {
        let rows = sqlx::query(
            r#"SELECT p.id, p.slug, p.name, p.declared_domains_json, p.exclusive_domains_json,
                      p.default_max_accounts_per_proxy, p.allow_direct_credentials, p.created_at,
                      (SELECT COUNT(*) FROM slots s WHERE s.project_id = p.id) AS slot_cnt
               FROM projects p ORDER BY p.created_at ASC"#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(row_to_project_view).collect())
    }

    pub async fn get_project_by_slug(&self, slug: &str) -> Result<Option<ProjectView>> {
        let row = sqlx::query(
            r#"SELECT p.id, p.slug, p.name, p.declared_domains_json, p.exclusive_domains_json,
                      p.default_max_accounts_per_proxy, p.allow_direct_credentials, p.created_at,
                      (SELECT COUNT(*) FROM slots s WHERE s.project_id = p.id) AS slot_cnt
               FROM projects p WHERE p.slug = ?"#,
        )
        .bind(slug.trim().to_ascii_lowercase())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(row_to_project_view))
    }

    pub async fn list_slots(&self) -> Result<Vec<SlotView>> {
        let rows = sqlx::query(
            r#"SELECT s.id, s.project_id, p.slug AS project_slug, s.external_identity_id, s.label,
                      s.required_tags_json, s.target_domains_json, s.isolation_mode, s.failover_mode,
                      s.max_accounts_per_proxy_override, s.token_enc, s.primary_proxy_id, s.pinned,
                      s.created_at, s.updated_at,
                      pr.label AS proxy_label, pi.exit_ip AS exit_ip
               FROM slots s
               JOIN projects p ON p.id = s.project_id
               LEFT JOIN proxies pr ON pr.id = s.primary_proxy_id
               LEFT JOIN proxy_intel pi ON pi.proxy_id = s.primary_proxy_id
               ORDER BY s.created_at DESC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut overrides = self.load_all_slot_overrides().await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.get("id");
            let ov = overrides.remove(&id).unwrap_or_default();
            out.push(self.row_to_slot_view(row, ov)?);
        }
        Ok(out)
    }

    pub async fn get_slot(&self, slot_id: &str) -> Result<Option<SlotView>> {
        let row = sqlx::query(
            r#"SELECT s.id, s.project_id, p.slug AS project_slug, s.external_identity_id, s.label,
                      s.required_tags_json, s.target_domains_json, s.isolation_mode, s.failover_mode,
                      s.max_accounts_per_proxy_override, s.token_enc, s.primary_proxy_id, s.pinned,
                      s.created_at, s.updated_at,
                      pr.label AS proxy_label, pi.exit_ip AS exit_ip
               FROM slots s
               JOIN projects p ON p.id = s.project_id
               LEFT JOIN proxies pr ON pr.id = s.primary_proxy_id
               LEFT JOIN proxy_intel pi ON pi.proxy_id = s.primary_proxy_id
               WHERE s.id = ?"#,
        )
        .bind(slot_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let ov_rows = sqlx::query(
            "SELECT domain_key, proxy_id, reason, created_at, expires_at FROM slot_domain_overrides WHERE slot_id = ?",
        )
        .bind(slot_id)
        .fetch_all(&self.pool)
        .await?;
        let overrides = ov_rows.into_iter().map(row_to_override_view).collect();
        Ok(Some(self.row_to_slot_view(row, overrides)?))
    }

    fn row_to_slot_view(
        &self,
        row: sqlx::sqlite::SqliteRow,
        domain_overrides: Vec<SlotDomainOverrideView>,
    ) -> Result<SlotView> {
        let id: String = row.get("id");
        let token_enc: String = row.get("token_enc");
        let token = self
            .vault
            .decrypt(&token_enc)
            .with_context(|| format!("failed to decrypt token for slot {id}"))?;
        let http_proxy_url = format!("http://{}:{}@{}", id, token, self.proxy_listen_display);
        let socks5_proxy_url = format!("socks5://{}:{}@{}", id, token, self.proxy_listen_display);

        Ok(SlotView {
            project_id: row.get("project_id"),
            project_slug: row.get("project_slug"),
            external_identity_id: row.get("external_identity_id"),
            label: row.get("label"),
            required_tags: parse_str_vec(row.get("required_tags_json")),
            target_domains: parse_str_vec(row.get("target_domains_json")),
            isolation_mode: IsolationMode::from_db(row.get::<String, _>("isolation_mode").as_str()),
            failover_mode: FailoverMode::from_db(row.get::<String, _>("failover_mode").as_str()),
            max_accounts_per_proxy_override: row.get("max_accounts_per_proxy_override"),
            primary_proxy_id: row.get("primary_proxy_id"),
            primary_proxy_label: row.get("proxy_label"),
            primary_exit_ip: row.get("exit_ip"),
            pinned: row.get::<i64, _>("pinned") != 0,
            domain_overrides,
            http_proxy_url,
            socks5_proxy_url,
            created_at: parse_dt(row.get("created_at")),
            updated_at: parse_dt(row.get("updated_at")),
            id,
        })
    }

    pub async fn delete_slot(&self, slot_id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM slots WHERE id = ?")
            .bind(slot_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn insert_slot(&self, p: InsertSlotParams<'_>) -> Result<String> {
        let id = make_slot_id(p.project_slug);
        let token = generate_slot_token();
        let token_hash = hash_token_hex(&token);
        let token_enc = self.vault.encrypt(&token)?;
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"INSERT INTO slots (
                id, project_id, external_identity_id, label, required_tags_json, target_domains_json,
                isolation_mode, failover_mode, max_accounts_per_proxy_override,
                token_hash, token_enc, primary_proxy_id, pinned, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&id)
        .bind(p.project_id)
        .bind(p.external_identity_id)
        .bind(p.label)
        .bind(serde_json::to_string(p.required_tags)?)
        .bind(serde_json::to_string(p.target_domains)?)
        .bind(p.isolation_mode.as_str())
        .bind(p.failover_mode.as_str())
        .bind(p.max_accounts_override)
        .bind(token_hash)
        .bind(token_enc)
        .bind(p.primary_proxy_id)
        .bind(if p.pinned { 1i64 } else { 0i64 })
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(id)
    }

    pub async fn update_slot_primary_proxy(
        &self,
        slot_id: &str,
        new_proxy_id: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE slots SET primary_proxy_id = ?, updated_at = ? WHERE id = ?")
            .bind(new_proxy_id)
            .bind(Utc::now().to_rfc3339())
            .bind(slot_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn upsert_slot_domain_override(
        &self,
        slot_id: &str,
        domain_key: &str,
        proxy_id: &str,
        reason: &str,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        let domain = normalize_domain_key(domain_key);
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO slot_domain_overrides (slot_id, domain_key, proxy_id, reason, created_at, expires_at)
               VALUES (?, ?, ?, ?, ?, ?)
               ON CONFLICT(slot_id, domain_key) DO UPDATE SET
                 proxy_id = excluded.proxy_id,
                 reason = excluded.reason,
                 created_at = excluded.created_at,
                 expires_at = excluded.expires_at"#,
        )
        .bind(slot_id)
        .bind(domain)
        .bind(proxy_id)
        .bind(reason)
        .bind(now)
        .bind(expires_at.map(|d| d.to_rfc3339()))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn clear_slot_domain_override(&self, slot_id: &str, domain_key: &str) -> Result<()> {
        sqlx::query("DELETE FROM slot_domain_overrides WHERE slot_id = ? AND domain_key = ?")
            .bind(slot_id)
            .bind(normalize_domain_key(domain_key))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn upsert_domain_health(&self, u: DomainHealthUpdate<'_>) -> Result<()> {
        self.upsert_domain_health_at(u, 0, Utc::now()).await
    }

    pub async fn upsert_domain_health_at(
        &self,
        u: DomainHealthUpdate<'_>,
        delta_l4_ok: i64,
        now_dt: DateTime<Utc>,
    ) -> Result<()> {
        let domain = normalize_domain_key(u.domain_key);
        let now = now_dt.to_rfc3339();
        let is_rto = u.delta_l4 > 0 && is_rto_error_code(u.last_error_code);
        let bucket_delta = BucketDelta {
            l4_errors: u.delta_l4,
            l4_ok: delta_l4_ok,
            rto_errors: if is_rto { u.delta_l4 } else { 0 },
            l7_403: u.delta_403,
            l7_429: u.delta_429,
            l7_200: u.delta_200,
        };

        let mut tx = self.pool.begin().await?;
        let (l4_1h, c403_1h, c429_1h, c200_1h) =
            record_bucket_and_read_1h_tx(&mut tx, u.proxy_id, &domain, now_dt, &bucket_delta)
                .await?;

        sqlx::query(
            r#"INSERT INTO proxy_domain_health (
                proxy_id, domain_key, state, banned_until, fail_streak, ewma_latency_ms,
                l4_errors_1h, l7_403_1h, l7_429_1h, l7_200_1h, last_error_code, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(proxy_id, domain_key) DO UPDATE SET
                state = excluded.state,
                banned_until = excluded.banned_until,
                fail_streak = excluded.fail_streak,
                ewma_latency_ms = COALESCE(excluded.ewma_latency_ms, proxy_domain_health.ewma_latency_ms),
                l4_errors_1h = excluded.l4_errors_1h,
                l7_403_1h = excluded.l7_403_1h,
                l7_429_1h = excluded.l7_429_1h,
                l7_200_1h = excluded.l7_200_1h,
                last_error_code = COALESCE(excluded.last_error_code, proxy_domain_health.last_error_code),
                updated_at = excluded.updated_at"#,
        )
        .bind(u.proxy_id)
        .bind(&domain)
        .bind(u.state.as_str())
        .bind(u.banned_until.map(|d| d.to_rfc3339()))
        .bind(u.fail_streak)
        .bind(u.ewma_latency_ms)
        .bind(l4_1h)
        .bind(c403_1h)
        .bind(c429_1h)
        .bind(c200_1h)
        .bind(u.last_error_code)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        if u.delta_l4 > 0 {
            let mut ep_delta = EndpointMetricDelta::default();
            for _ in 0..u.delta_l4 {
                ep_delta.record_l4(is_rto);
            }
            let mut deltas = HashMap::new();
            deltas.insert(
                (u.proxy_id.to_string(), domain, "default".to_string()),
                ep_delta,
            );
            apply_endpoint_metrics_tx(&mut tx, now_dt, &deltas).await?;
        }

        tx.commit().await?;
        Ok(())
    }

    pub async fn get_domain_health(
        &self,
        proxy_id: &str,
        domain_key: &str,
    ) -> Result<Option<DomainHealthView>> {
        self.get_domain_health_at(proxy_id, domain_key, Utc::now())
            .await
    }

    pub async fn get_domain_health_at(
        &self,
        proxy_id: &str,
        domain_key: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<DomainHealthView>> {
        let domain = normalize_domain_key(domain_key);
        let cutoff = window_cutoff_minute(now);
        let row = sqlx::query(
            r#"SELECT h.proxy_id, h.domain_key, h.state, h.banned_until, h.fail_streak, h.ewma_latency_ms,
                      COALESCE(b.l4_errors, 0) AS l4_errors_1h,
                      COALESCE(b.l4_ok, 0) AS l4_ok_1h,
                      COALESCE(b.rto_errors, 0) AS rto_errors_1h,
                      COALESCE(b.l7_403, 0) AS l7_403_1h,
                      COALESCE(b.l7_429, 0) AS l7_429_1h,
                      COALESCE(b.l7_200, 0) AS l7_200_1h,
                      h.last_error_code, h.updated_at
               FROM proxy_domain_health h
               LEFT JOIN (
                   SELECT proxy_id, domain_key,
                          SUM(l4_errors) AS l4_errors,
                          SUM(l4_ok) AS l4_ok,
                          SUM(rto_errors) AS rto_errors,
                          SUM(l7_403) AS l7_403,
                          SUM(l7_429) AS l7_429,
                          SUM(l7_200) AS l7_200
                   FROM proxy_health_buckets
                   WHERE bucket_minute >= ?
                   GROUP BY proxy_id, domain_key
               ) b ON b.proxy_id = h.proxy_id AND b.domain_key = h.domain_key
               WHERE h.proxy_id = ? AND h.domain_key = ?"#,
        )
        .bind(cutoff)
        .bind(proxy_id)
        .bind(domain)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(row_to_domain_health))
    }

    pub(super) async fn list_domain_health_for_proxy(
        &self,
        proxy_id: &str,
    ) -> Result<Vec<DomainHealthView>> {
        let cutoff = window_cutoff_minute(Utc::now());
        let rows = sqlx::query(
            r#"SELECT h.proxy_id, h.domain_key, h.state, h.banned_until, h.fail_streak, h.ewma_latency_ms,
                      COALESCE(b.l4_errors, 0) AS l4_errors_1h,
                      COALESCE(b.l4_ok, 0) AS l4_ok_1h,
                      COALESCE(b.rto_errors, 0) AS rto_errors_1h,
                      COALESCE(b.l7_403, 0) AS l7_403_1h,
                      COALESCE(b.l7_429, 0) AS l7_429_1h,
                      COALESCE(b.l7_200, 0) AS l7_200_1h,
                      h.last_error_code, h.updated_at
               FROM proxy_domain_health h
               LEFT JOIN (
                   SELECT proxy_id, domain_key,
                          SUM(l4_errors) AS l4_errors,
                          SUM(l4_ok) AS l4_ok,
                          SUM(rto_errors) AS rto_errors,
                          SUM(l7_403) AS l7_403,
                          SUM(l7_429) AS l7_429,
                          SUM(l7_200) AS l7_200
                   FROM proxy_health_buckets
                   WHERE bucket_minute >= ?
                   GROUP BY proxy_id, domain_key
               ) b ON b.proxy_id = h.proxy_id AND b.domain_key = h.domain_key
               WHERE h.proxy_id = ? ORDER BY h.updated_at DESC"#,
        )
        .bind(cutoff)
        .bind(proxy_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(row_to_domain_health).collect())
    }

    pub async fn list_all_domain_health_flat(&self) -> Result<Vec<DomainHealthView>> {
        let cutoff = window_cutoff_minute(Utc::now());
        let rows = sqlx::query(
            r#"SELECT h.proxy_id, h.domain_key, h.state, h.banned_until, h.fail_streak, h.ewma_latency_ms,
                      COALESCE(b.l4_errors, 0) AS l4_errors_1h,
                      COALESCE(b.l4_ok, 0) AS l4_ok_1h,
                      COALESCE(b.rto_errors, 0) AS rto_errors_1h,
                      COALESCE(b.l7_403, 0) AS l7_403_1h,
                      COALESCE(b.l7_429, 0) AS l7_429_1h,
                      COALESCE(b.l7_200, 0) AS l7_200_1h,
                      h.last_error_code, h.updated_at
               FROM proxy_domain_health h
               LEFT JOIN (
                   SELECT proxy_id, domain_key,
                          SUM(l4_errors) AS l4_errors,
                          SUM(l4_ok) AS l4_ok,
                          SUM(rto_errors) AS rto_errors,
                          SUM(l7_403) AS l7_403,
                          SUM(l7_429) AS l7_429,
                          SUM(l7_200) AS l7_200
                   FROM proxy_health_buckets
                   WHERE bucket_minute >= ?
                   GROUP BY proxy_id, domain_key
               ) b ON b.proxy_id = h.proxy_id AND b.domain_key = h.domain_key
               ORDER BY h.updated_at DESC"#,
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(row_to_domain_health).collect())
    }

    async fn load_all_slot_overrides(
        &self,
    ) -> Result<HashMap<String, Vec<SlotDomainOverrideView>>> {
        let rows = sqlx::query(
            "SELECT slot_id, domain_key, proxy_id, reason, created_at, expires_at FROM slot_domain_overrides",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut map: HashMap<String, Vec<SlotDomainOverrideView>> = HashMap::new();
        for r in rows {
            map.entry(r.get("slot_id"))
                .or_default()
                .push(row_to_override_view(r));
        }
        Ok(map)
    }

    pub async fn load_slot_token_hashes(&self) -> Result<HashMap<String, String>> {
        let rows = sqlx::query("SELECT id, token_hash FROM slots")
            .fetch_all(&self.pool)
            .await?;
        let mut map = HashMap::with_capacity(rows.len());
        for r in rows {
            map.insert(r.get("id"), r.get("token_hash"));
        }
        Ok(map)
    }
}

fn row_to_project_view(row: sqlx::sqlite::SqliteRow) -> ProjectView {
    ProjectView {
        id: row.get("id"),
        slug: row.get("slug"),
        name: row.get("name"),
        declared_domains: parse_str_vec(row.get("declared_domains_json")),
        exclusive_domains: parse_str_vec(row.get("exclusive_domains_json")),
        default_max_accounts_per_proxy: row.get("default_max_accounts_per_proxy"),
        allow_direct_credentials: row.get::<i64, _>("allow_direct_credentials") != 0,
        active_slots_count: row.get("slot_cnt"),
        created_at: parse_dt(row.get("created_at")),
    }
}

fn row_to_override_view(r: sqlx::sqlite::SqliteRow) -> SlotDomainOverrideView {
    SlotDomainOverrideView {
        domain_key: r.get("domain_key"),
        proxy_id: r.get("proxy_id"),
        reason: r.get("reason"),
        created_at: parse_dt(r.get("created_at")),
        expires_at: parse_opt_dt(r.get("expires_at")),
    }
}

fn row_to_domain_health(r: sqlx::sqlite::SqliteRow) -> DomainHealthView {
    let l4_errors_1h: i64 = r.get("l4_errors_1h");
    let l4_ok_1h: i64 = r.get("l4_ok_1h");
    let rto_errors_1h: i64 = r.get("rto_errors_1h");
    let l7_403_1h: i64 = r.get("l7_403_1h");
    let l7_429_1h: i64 = r.get("l7_429_1h");
    let l7_200_1h: i64 = r.get("l7_200_1h");
    let l7_total = l7_200_1h + l7_403_1h + l7_429_1h;
    let rate_429_1h = if l7_total > 0 {
        (l7_429_1h as f64 / l7_total as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    DomainHealthView {
        proxy_id: r.get("proxy_id"),
        domain_key: r.get("domain_key"),
        state: DomainHealthState::from_db(r.get::<String, _>("state").as_str()),
        banned_until: parse_opt_dt(r.get("banned_until")),
        fail_streak: r.get("fail_streak"),
        ewma_latency_ms: r.get("ewma_latency_ms"),
        l4_errors_1h,
        l7_403_1h,
        l7_429_1h,
        l7_200_1h,
        rto_errors_1h,
        rto_rate_1h: rto_rate(rto_errors_1h, l4_ok_1h, l7_200_1h, l7_403_1h, l7_429_1h),
        rate_429_1h,
        last_error_code: r.get("last_error_code"),
        updated_at: parse_dt(r.get("updated_at")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::SecretVault;

    #[tokio::test]
    async fn upsert_project_syncs_non_empty_exclusive_domains_and_patch_clears() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([29u8; 32]))
            .await
            .unwrap();

        let (p1, changed1) = store
            .upsert_project_idempotent(CreateProjectInput {
                slug: "My_App".into(),
                name: "My App".into(),
                declared_domains: vec!["API.EXAMPLE.COM".into()],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 2,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();
        assert!(changed1);
        assert_eq!(p1.slug, "my_app");
        assert!(p1.exclusive_domains.is_empty());

        // Non-empty exclusive_domains updates existing row.
        let (p2, changed2) = store
            .upsert_project_idempotent(CreateProjectInput {
                slug: "my_app".into(),
                name: "Ignored Name".into(),
                declared_domains: vec![],
                exclusive_domains: vec!["https://Shop.Example.COM/path".into()],
                default_max_accounts_per_proxy: 1,
                allow_direct_credentials: true,
            })
            .await
            .unwrap();
        assert!(changed2);
        assert_eq!(p2.exclusive_domains, vec!["shop.example.com"]);
        assert_eq!(p2.name, "My App");
        assert_eq!(p2.default_max_accounts_per_proxy, 2);
        assert!(!p2.allow_direct_credentials);

        // Omitted/empty exclusive_domains preserves existing DB value.
        let (p3, changed3) = store
            .upsert_project_idempotent(CreateProjectInput {
                slug: "my_app".into(),
                name: "My App".into(),
                declared_domains: vec![],
                exclusive_domains: vec![],
                default_max_accounts_per_proxy: 1,
                allow_direct_credentials: false,
            })
            .await
            .unwrap();
        assert!(!changed3);
        assert_eq!(p3.exclusive_domains, vec!["shop.example.com"]);

        // Explicit PATCH with [] clears exclusive_domains.
        let p4 = store
            .patch_project(
                "my_app",
                ProjectPatch {
                    exclusive_domains: Some(vec![]),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert!(p4.exclusive_domains.is_empty());
        assert!(
            store
                .patch_project("nonexistent", ProjectPatch::default())
                .await
                .unwrap()
                .is_none()
        );
    }
}
