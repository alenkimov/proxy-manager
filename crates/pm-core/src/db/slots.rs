use super::{Store, parse_dt, parse_opt_dt, parse_str_vec};
use crate::crypto::{generate_slot_token, hash_token_hex};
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
        let declared: Vec<String> = input
            .declared_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect();
        let exclusive: Vec<String> = input
            .exclusive_domains
            .iter()
            .map(|d| normalize_domain_key(d))
            .filter(|d| !d.is_empty())
            .collect();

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
        .bind(slug)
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
        let domain = normalize_domain_key(u.domain_key);
        let now = Utc::now().to_rfc3339();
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
                l4_errors_1h = proxy_domain_health.l4_errors_1h + ?,
                l7_403_1h = proxy_domain_health.l7_403_1h + ?,
                l7_429_1h = proxy_domain_health.l7_429_1h + ?,
                l7_200_1h = proxy_domain_health.l7_200_1h + ?,
                last_error_code = COALESCE(excluded.last_error_code, proxy_domain_health.last_error_code),
                updated_at = excluded.updated_at"#,
        )
        .bind(u.proxy_id)
        .bind(&domain)
        .bind(u.state.as_str())
        .bind(u.banned_until.map(|d| d.to_rfc3339()))
        .bind(u.fail_streak)
        .bind(u.ewma_latency_ms)
        .bind(u.delta_l4)
        .bind(u.delta_403)
        .bind(u.delta_429)
        .bind(u.delta_200)
        .bind(u.last_error_code)
        .bind(&now)
        .bind(u.delta_l4)
        .bind(u.delta_403)
        .bind(u.delta_429)
        .bind(u.delta_200)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_domain_health(
        &self,
        proxy_id: &str,
        domain_key: &str,
    ) -> Result<Option<DomainHealthView>> {
        let domain = normalize_domain_key(domain_key);
        let row = sqlx::query(
            r#"SELECT proxy_id, domain_key, state, banned_until, fail_streak, ewma_latency_ms,
                      l4_errors_1h, l7_403_1h, l7_429_1h, l7_200_1h, last_error_code, updated_at
               FROM proxy_domain_health WHERE proxy_id = ? AND domain_key = ?"#,
        )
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
        let rows = sqlx::query(
            r#"SELECT proxy_id, domain_key, state, banned_until, fail_streak, ewma_latency_ms,
                      l4_errors_1h, l7_403_1h, l7_429_1h, l7_200_1h, last_error_code, updated_at
               FROM proxy_domain_health WHERE proxy_id = ? ORDER BY updated_at DESC"#,
        )
        .bind(proxy_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(row_to_domain_health).collect())
    }

    pub async fn list_all_domain_health_flat(&self) -> Result<Vec<DomainHealthView>> {
        let rows = sqlx::query(
            r#"SELECT proxy_id, domain_key, state, banned_until, fail_streak, ewma_latency_ms,
                      l4_errors_1h, l7_403_1h, l7_429_1h, l7_200_1h, last_error_code, updated_at
               FROM proxy_domain_health ORDER BY updated_at DESC"#,
        )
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
    DomainHealthView {
        proxy_id: r.get("proxy_id"),
        domain_key: r.get("domain_key"),
        state: DomainHealthState::from_db(r.get::<String, _>("state").as_str()),
        banned_until: parse_opt_dt(r.get("banned_until")),
        fail_streak: r.get("fail_streak"),
        ewma_latency_ms: r.get("ewma_latency_ms"),
        l4_errors_1h: r.get("l4_errors_1h"),
        l7_403_1h: r.get("l7_403_1h"),
        l7_429_1h: r.get("l7_429_1h"),
        l7_200_1h: r.get("l7_200_1h"),
        last_error_code: r.get("last_error_code"),
        updated_at: parse_dt(r.get("updated_at")),
    }
}
