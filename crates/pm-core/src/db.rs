use crate::crypto::{SecretVault, generate_slot_token, hash_token_hex};
use crate::models::{
    AlertSeverity, AlertView, DomainHealthState, DomainHealthView, EventLogEntry, FailoverMode,
    IsolationMode, ProjectView, ProviderView, ProxyCredentials, ProxyIntelView, ProxyKind,
    ProxyProtocol, ProxyProviderMeta, ProxySlotCounts, ProxyStatus, ProxyView, RevealedProxySecret,
    SlotDomainOverrideView, SlotView, make_slot_id, normalize_domain_key,
};
use crate::parser::{ParsedProxyLine, compute_endpoint_fingerprint, format_proxy_url};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::str::FromStr;

#[derive(Clone)]
pub struct Store {
    pub pool: SqlitePool,
    pub vault: SecretVault,
    pub proxy_listen_display: String,
    pub(crate) recovery_streaks: crate::health::RecoveryTracker,
}

#[derive(Debug, Clone)]
pub struct RawProxyRecord {
    pub id: String,
    pub label: String,
    pub kind: ProxyKind,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub credentials: Option<ProxyCredentials>,
    pub rotation_url: Option<String>,
    pub rotation_cooldown_sec: i64,
    pub last_rotated_at: Option<DateTime<Utc>>,
    pub max_slots: i64,
    pub expires_at: Option<DateTime<Utc>>,
    pub status: ProxyStatus,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyPatch {
    pub label: Option<String>,
    pub kind: Option<ProxyKind>,
    pub max_slots: Option<i64>,
    pub expires_at: Option<Option<DateTime<Utc>>>,
    pub status: Option<ProxyStatus>,
    pub notes: Option<String>,
    pub tags: Option<Vec<String>>,
    pub rotation_url: Option<Option<String>>,
    pub rotation_cooldown_sec: Option<i64>,
}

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

#[derive(Debug, Clone, Serialize)]
pub struct BulkImportReport {
    pub imported: usize,
    pub updated: usize,
    pub skipped_duplicates: usize,
    pub proxy_ids: Vec<String>,
}

/// Decrypted provider configuration (strictly in-memory; never logged or serialized to public views).
#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderConfigSecret {
    pub api_key: String,
    #[serde(default = "default_http_proto")]
    pub preferred_protocol: ProxyProtocol,
}

fn default_http_proto() -> ProxyProtocol {
    ProxyProtocol::Http
}

impl std::fmt::Debug for ProviderConfigSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderConfigSecret")
            .field("api_key", &"[REDACTED]")
            .field("preferred_protocol", &self.preferred_protocol)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ProviderProxySyncItem {
    pub protocol: ProxyProtocol,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub alt_port: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub order_id: Option<i64>,
    pub label: String,
    pub tags: Vec<String>,
    pub meta: ProxyProviderMeta,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderSyncReport {
    pub imported: usize,
    pub updated: usize,
    pub expired: usize,
    pub total_active: usize,
    pub new_proxy_ids: Vec<String>,
}

impl Store {
    pub async fn connect(
        db_path: &Path,
        vault: SecretVault,
        proxy_listen_display: String,
    ) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create dir {}", parent.display()))?;
        }
        let url = format!("sqlite://{}", db_path.to_string_lossy().replace('\\', "/"));
        let opts = SqliteConnectOptions::from_str(&url)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(std::time::Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await
            .context("failed to open SQLite database")?;

        run_migrations(&pool).await?;

        Self::from_pool(pool, vault, proxy_listen_display).await
    }

    pub async fn connect_in_memory(vault: SecretVault) -> Result<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;
        run_migrations(&pool).await?;
        Self::from_pool(pool, vault, "127.0.0.1:1080".to_string()).await
    }

    async fn from_pool(pool: SqlitePool, vault: SecretVault, proxy_listen_display: String) -> Result<Self> {
        let store = Self { pool, vault, proxy_listen_display, recovery_streaks: Default::default() };
        store.ensure_default_project().await?;
        Ok(store)
    }

    pub async fn health_ping(&self) -> Result<()> {
        let _: (i64,) = sqlx::query_as("SELECT 1").fetch_one(&self.pool).await?;
        Ok(())
    }

    async fn ensure_default_project(&self) -> Result<()> {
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

    pub async fn import_proxies(
        &self,
        items: &[ParsedProxyLine],
        max_slots: i64,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<BulkImportReport> {
        let mut imported = 0usize;
        let mut updated = 0usize;
        let mut skipped_duplicates = 0usize;
        let mut proxy_ids = Vec::with_capacity(items.len());
        let now = Utc::now().to_rfc3339();
        let expires_str = expires_at.map(|d| d.to_rfc3339());

        for item in items {
            let existing: Option<(String,)> = sqlx::query_as(
                "SELECT id FROM proxies WHERE endpoint_fingerprint = ?",
            )
            .bind(&item.fingerprint)
            .fetch_optional(&self.pool)
            .await?;

            if let Some((existing_id,)) = existing {
                // Upsert tags & rotation_url if newly provided without creating orphans.
                let mut touched = false;
                if let Some(ref rot) = item.rotation_url {
                    let rot_enc = self.vault.encrypt(rot)?;
                    sqlx::query(
                        "UPDATE proxies SET rotation_url_enc = ?, has_rotation_url = 1, kind = 'mobile', updated_at = ? WHERE id = ?",
                    )
                    .bind(rot_enc)
                    .bind(&now)
                    .bind(&existing_id)
                    .execute(&self.pool)
                    .await?;
                    touched = true;
                }
                for tag in &item.tags {
                    let res = sqlx::query(
                        "INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)",
                    )
                    .bind(&existing_id)
                    .bind(tag)
                    .execute(&self.pool)
                    .await?;
                    if res.rows_affected() > 0 {
                        touched = true;
                    }
                }
                if touched {
                    updated += 1;
                } else {
                    skipped_duplicates += 1;
                }
                proxy_ids.push(existing_id);
                continue;
            }

            let id = format!("prx_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
            let (creds_enc, has_auth) = match (&item.username, &item.password) {
                (Some(u), p) if !u.is_empty() => {
                    let payload = serde_json::to_string(&ProxyCredentials {
                        username: u.clone(),
                        password: p.clone().unwrap_or_default(),
                    })?;
                    (Some(self.vault.encrypt(&payload)?), 1i64)
                }
                _ => (None, 0i64),
            };
            let (rot_enc, has_rot) = match &item.rotation_url {
                Some(url) if !url.is_empty() => (Some(self.vault.encrypt(url)?), 1i64),
                _ => (None, 0i64),
            };

            sqlx::query(
                r#"INSERT INTO proxies (
                    id, label, kind, protocol, host, port, creds_enc, has_auth,
                    endpoint_fingerprint, rotation_url_enc, has_rotation_url,
                    max_slots, expires_at, status, created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)"#,
            )
            .bind(&id)
            .bind(&item.label)
            .bind(item.kind.as_str())
            .bind(item.protocol.as_str())
            .bind(&item.host)
            .bind(i64::from(item.port))
            .bind(creds_enc)
            .bind(has_auth)
            .bind(&item.fingerprint)
            .bind(rot_enc)
            .bind(has_rot)
            .bind(max_slots.max(1))
            .bind(&expires_str)
            .bind(&now)
            .bind(&now)
            .execute(&self.pool)
            .await?;

            for tag in &item.tags {
                sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                    .bind(&id)
                    .bind(tag)
                    .execute(&self.pool)
                    .await?;
            }

            imported += 1;
            proxy_ids.push(id);
        }

        if imported > 0 {
            self.record_event(
                "proxies_imported",
                None,
                None,
                None,
                &format!("Imported {imported} proxies ({updated} updated, {skipped_duplicates} duplicates)"),
            )
            .await?;
        }

        Ok(BulkImportReport {
            imported,
            updated,
            skipped_duplicates,
            proxy_ids,
        })
    }

    pub async fn list_proxies(&self) -> Result<Vec<ProxyView>> {
        let rows = sqlx::query(
            r#"SELECT id, label, kind, protocol, host, port, has_auth, has_rotation_url,
                      rotation_cooldown_sec, last_rotated_at, max_slots, expires_at,
                      provider_id, provider_meta_json,
                      status, notes, bytes_in, bytes_out, created_at, updated_at
               FROM proxies ORDER BY created_at DESC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        let tags_map = self.load_all_tags().await?;
        let intel_map = self.load_all_intel().await?;
        let health_map = self.load_all_domain_health().await?;
        let slot_counts = self.load_proxy_slot_counts().await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.get("id");
            let provider_id: Option<String> = row.get("provider_id");
            let meta_raw: String = row.get("provider_meta_json");
            let provider_meta = parse_provider_meta(&meta_raw, provider_id.is_some());
            let sc = slot_counts.get(&id).copied().unwrap_or_default();
            out.push(ProxyView {
                label: row.get("label"),
                kind: ProxyKind::from_db(row.get::<String, _>("kind").as_str()),
                protocol: ProxyProtocol::from_db(row.get::<String, _>("protocol").as_str()),
                host: row.get("host"),
                port: row.get::<i64, _>("port") as u16,
                has_auth: row.get::<i64, _>("has_auth") != 0,
                has_rotation_url: row.get::<i64, _>("has_rotation_url") != 0,
                rotation_cooldown_sec: row.get("rotation_cooldown_sec"),
                last_rotated_at: parse_opt_dt(row.get("last_rotated_at")),
                max_slots: row.get("max_slots"),
                active_slots_count: sc.total, account_slots_count: sc.account, aux_slots_count: sc.aux,
                expires_at: parse_opt_dt(row.get("expires_at")),
                provider_id,
                provider_meta,
                status: ProxyStatus::from_db(row.get::<String, _>("status").as_str()),
                notes: row.get("notes"),
                bytes_in: row.get("bytes_in"),
                bytes_out: row.get("bytes_out"),
                tags: tags_map.get(&id).cloned().unwrap_or_default(),
                intel: intel_map.get(&id).cloned(),
                domain_health: health_map.get(&id).cloned().unwrap_or_default(),
                created_at: parse_dt(row.get("created_at")),
                updated_at: parse_dt(row.get("updated_at")),
                id,
            });
        }
        Ok(out)
    }

    pub async fn get_proxy_view(&self, proxy_id: &str) -> Result<Option<ProxyView>> {
        let proxies = self.list_proxies().await?;
        Ok(proxies.into_iter().find(|p| p.id == proxy_id))
    }

    pub async fn get_raw_proxy(&self, proxy_id: &str) -> Result<Option<RawProxyRecord>> {
        let row = sqlx::query(
            r#"SELECT id, label, kind, protocol, host, port, creds_enc, rotation_url_enc,
                      rotation_cooldown_sec, last_rotated_at, max_slots, expires_at, status
               FROM proxies WHERE id = ?"#,
        )
        .bind(proxy_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let creds_enc: Option<String> = row.get("creds_enc");
        let credentials = match creds_enc {
            Some(enc) => Some(serde_json::from_str::<ProxyCredentials>(&self.vault.decrypt(&enc)?)?),
            None => None,
        };
        let rot_enc: Option<String> = row.get("rotation_url_enc");
        let rotation_url = match rot_enc {
            Some(enc) => Some(self.vault.decrypt(&enc)?),
            None => None,
        };
        let tags: Vec<String> =
            sqlx::query_scalar("SELECT tag FROM proxy_tags WHERE proxy_id = ? ORDER BY tag")
                .bind(proxy_id)
                .fetch_all(&self.pool)
                .await?;

        Ok(Some(RawProxyRecord {
            id: row.get("id"),
            label: row.get("label"),
            kind: ProxyKind::from_db(row.get::<String, _>("kind").as_str()),
            protocol: ProxyProtocol::from_db(row.get::<String, _>("protocol").as_str()),
            host: row.get("host"),
            port: row.get::<i64, _>("port") as u16,
            credentials,
            rotation_url,
            rotation_cooldown_sec: row.get("rotation_cooldown_sec"),
            last_rotated_at: parse_opt_dt(row.get("last_rotated_at")),
            max_slots: row.get("max_slots"),
            expires_at: parse_opt_dt(row.get("expires_at")),
            status: ProxyStatus::from_db(row.get::<String, _>("status").as_str()),
            tags,
        }))
    }

    pub async fn list_all_raw_proxies(&self) -> Result<Vec<RawProxyRecord>> {
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM proxies")
            .fetch_all(&self.pool)
            .await?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(raw) = self.get_raw_proxy(&id).await? {
                out.push(raw);
            }
        }
        Ok(out)
    }

    pub async fn reveal_proxy_secret(&self, proxy_id: &str) -> Result<Option<RevealedProxySecret>> {
        let Some(raw) = self.get_raw_proxy(proxy_id).await? else {
            return Ok(None);
        };
        self.record_event(
            "secret_revealed",
            Some(proxy_id),
            None,
            None,
            "Operator explicitly revealed proxy credentials in UI/API",
        )
        .await?;
        let username = raw.credentials.as_ref().map(|c| c.username.clone());
        let password = raw.credentials.as_ref().map(|c| c.password.clone());
        let formatted_url = format_proxy_url(
            raw.protocol,
            &raw.host,
            raw.port,
            username.as_deref(),
            password.as_deref(),
        );
        Ok(Some(RevealedProxySecret {
            proxy_id: raw.id,
            protocol: raw.protocol,
            host: raw.host,
            port: raw.port,
            username,
            password,
            rotation_url: raw.rotation_url,
            formatted_url,
        }))
    }

    pub async fn patch_proxy(&self, proxy_id: &str, patch: ProxyPatch) -> Result<bool> {
        let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM proxies WHERE id = ?")
            .bind(proxy_id)
            .fetch_optional(&self.pool)
            .await?;
        if exists.is_none() {
            return Ok(false);
        }
        let now = Utc::now().to_rfc3339();
        if let Some(label) = patch.label {
            sqlx::query("UPDATE proxies SET label = ?, updated_at = ? WHERE id = ?")
                .bind(label)
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(kind) = patch.kind {
            sqlx::query("UPDATE proxies SET kind = ?, updated_at = ? WHERE id = ?")
                .bind(kind.as_str())
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(max_slots) = patch.max_slots {
            sqlx::query("UPDATE proxies SET max_slots = ?, updated_at = ? WHERE id = ?")
                .bind(max_slots.max(1))
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(expires_at) = patch.expires_at {
            sqlx::query("UPDATE proxies SET expires_at = ?, updated_at = ? WHERE id = ?")
                .bind(expires_at.map(|d| d.to_rfc3339()))
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(status) = patch.status {
            sqlx::query("UPDATE proxies SET status = ?, updated_at = ? WHERE id = ?")
                .bind(status.as_str())
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(notes) = patch.notes {
            sqlx::query("UPDATE proxies SET notes = ?, updated_at = ? WHERE id = ?")
                .bind(notes)
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(cooldown) = patch.rotation_cooldown_sec {
            sqlx::query("UPDATE proxies SET rotation_cooldown_sec = ?, updated_at = ? WHERE id = ?")
                .bind(cooldown.max(5))
                .bind(&now)
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(rot_opt) = patch.rotation_url {
            match rot_opt {
                Some(url) if !url.trim().is_empty() => {
                    let enc = self.vault.encrypt(url.trim())?;
                    sqlx::query(
                        "UPDATE proxies SET rotation_url_enc = ?, has_rotation_url = 1, updated_at = ? WHERE id = ?",
                    )
                    .bind(enc)
                    .bind(&now)
                    .bind(proxy_id)
                    .execute(&self.pool)
                    .await?;
                }
                _ => {
                    sqlx::query(
                        "UPDATE proxies SET rotation_url_enc = NULL, has_rotation_url = 0, updated_at = ? WHERE id = ?",
                    )
                    .bind(&now)
                    .bind(proxy_id)
                    .execute(&self.pool)
                    .await?;
                }
            }
        }
        if let Some(tags) = patch.tags {
            sqlx::query("DELETE FROM proxy_tags WHERE proxy_id = ?")
                .bind(proxy_id)
                .execute(&self.pool)
                .await?;
            for tag in tags {
                let clean = tag.trim().to_ascii_lowercase();
                if !clean.is_empty() {
                    sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                        .bind(proxy_id)
                        .bind(clean)
                        .execute(&self.pool)
                        .await?;
                }
            }
        }
        Ok(true)
    }

    pub async fn delete_proxy(&self, proxy_id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM proxies WHERE id = ?")
            .bind(proxy_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn set_proxy_status(&self, proxy_id: &str, status: ProxyStatus) -> Result<()> {
        sqlx::query("UPDATE proxies SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(Utc::now().to_rfc3339())
            .bind(proxy_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn mark_proxy_rotated(&self, proxy_id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query("UPDATE proxies SET last_rotated_at = ?, updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(&now)
            .bind(proxy_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn add_proxy_traffic(&self, proxy_id: &str, bytes_in: u64, bytes_out: u64) -> Result<()> {
        sqlx::query("UPDATE proxies SET bytes_in = bytes_in + ?, bytes_out = bytes_out + ? WHERE id = ?")
            .bind(bytes_in as i64)
            .bind(bytes_out as i64)
            .bind(proxy_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn upsert_proxy_intel(&self, proxy_id: &str, intel: &ProxyIntelView) -> Result<()> {
        let hits_json = serde_json::to_string(&intel.blocklist_hits)?;
        sqlx::query(
            r#"INSERT INTO proxy_intel (
                proxy_id, exit_ip, country_code, country_name, city, asn, asn_org,
                ip_type, fraud_score, blocklist_hits_json, ping_ms, connect_ms,
                dns_ok, last_error, checked_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(proxy_id) DO UPDATE SET
                exit_ip = COALESCE(excluded.exit_ip, proxy_intel.exit_ip),
                country_code = COALESCE(excluded.country_code, proxy_intel.country_code),
                country_name = COALESCE(excluded.country_name, proxy_intel.country_name),
                city = COALESCE(excluded.city, proxy_intel.city),
                asn = COALESCE(excluded.asn, proxy_intel.asn),
                asn_org = COALESCE(excluded.asn_org, proxy_intel.asn_org),
                ip_type = COALESCE(excluded.ip_type, proxy_intel.ip_type),
                fraud_score = COALESCE(excluded.fraud_score, proxy_intel.fraud_score),
                blocklist_hits_json = CASE WHEN excluded.fraud_score IS NOT NULL THEN excluded.blocklist_hits_json ELSE proxy_intel.blocklist_hits_json END,
                ping_ms = COALESCE(excluded.ping_ms, proxy_intel.ping_ms),
                connect_ms = COALESCE(excluded.connect_ms, proxy_intel.connect_ms),
                dns_ok = excluded.dns_ok,
                last_error = excluded.last_error,
                checked_at = excluded.checked_at"#,
        )
        .bind(proxy_id)
        .bind(&intel.exit_ip)
        .bind(&intel.country_code)
        .bind(&intel.country_name)
        .bind(&intel.city)
        .bind(intel.asn.map(i64::from))
        .bind(&intel.asn_org)
        .bind(&intel.ip_type)
        .bind(intel.fraud_score.map(i64::from))
        .bind(hits_json)
        .bind(intel.ping_ms)
        .bind(intel.connect_ms)
        .bind(if intel.dns_ok { 1i64 } else { 0i64 })
        .bind(&intel.last_error)
        .bind(intel.checked_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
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
        .bind(if input.allow_direct_credentials { 1i64 } else { 0i64 })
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

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(ProjectView {
                id: row.get("id"),
                slug: row.get("slug"),
                name: row.get("name"),
                declared_domains: parse_str_vec(row.get("declared_domains_json")),
                exclusive_domains: parse_str_vec(row.get("exclusive_domains_json")),
                default_max_accounts_per_proxy: row.get("default_max_accounts_per_proxy"),
                allow_direct_credentials: row.get::<i64, _>("allow_direct_credentials") != 0,
                active_slots_count: row.get("slot_cnt"),
                created_at: parse_dt(row.get("created_at")),
            });
        }
        Ok(out)
    }

    pub async fn get_project_by_slug(&self, slug: &str) -> Result<Option<ProjectView>> {
        let projects = self.list_projects().await?;
        Ok(projects.into_iter().find(|p| p.slug == slug))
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

        let overrides = self.load_all_slot_overrides().await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.get("id");
            let token_enc: String = row.get("token_enc");
            let token = self.vault.decrypt(&token_enc).unwrap_or_default();
            let http_proxy_url = format!("http://{}:{}@{}", id, token, self.proxy_listen_display);
            let socks5_proxy_url =
                format!("socks5://{}:{}@{}", id, token, self.proxy_listen_display);

            out.push(SlotView {
                project_id: row.get("project_id"),
                project_slug: row.get("project_slug"),
                external_identity_id: row.get("external_identity_id"),
                label: row.get("label"),
                required_tags: parse_str_vec(row.get("required_tags_json")),
                target_domains: parse_str_vec(row.get("target_domains_json")),
                isolation_mode: IsolationMode::from_db(
                    row.get::<String, _>("isolation_mode").as_str(),
                ),
                failover_mode: FailoverMode::from_db(row.get::<String, _>("failover_mode").as_str()),
                max_accounts_per_proxy_override: row.get("max_accounts_per_proxy_override"),
                primary_proxy_id: row.get("primary_proxy_id"),
                primary_proxy_label: row.get("proxy_label"),
                primary_exit_ip: row.get("exit_ip"),
                pinned: row.get::<i64, _>("pinned") != 0,
                domain_overrides: overrides.get(&id).cloned().unwrap_or_default(),
                http_proxy_url,
                socks5_proxy_url,
                created_at: parse_dt(row.get("created_at")),
                updated_at: parse_dt(row.get("updated_at")),
                id,
            });
        }
        Ok(out)
    }

    pub async fn get_slot(&self, slot_id: &str) -> Result<Option<SlotView>> {
        let slots = self.list_slots().await?;
        Ok(slots.into_iter().find(|s| s.id == slot_id))
    }

    pub async fn delete_slot(&self, slot_id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM slots WHERE id = ?")
            .bind(slot_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn insert_slot(
        &self,
        project_id: &str,
        project_slug: &str,
        external_identity_id: &str,
        label: &str,
        required_tags: &[String],
        target_domains: &[String],
        isolation_mode: IsolationMode,
        failover_mode: FailoverMode,
        max_accounts_override: Option<i64>,
        primary_proxy_id: Option<&str>,
        pinned: bool,
    ) -> Result<String> {
        let id = make_slot_id(project_slug);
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
        .bind(project_id)
        .bind(external_identity_id)
        .bind(label)
        .bind(serde_json::to_string(required_tags)?)
        .bind(serde_json::to_string(target_domains)?)
        .bind(isolation_mode.as_str())
        .bind(failover_mode.as_str())
        .bind(max_accounts_override)
        .bind(token_hash)
        .bind(token_enc)
        .bind(primary_proxy_id)
        .bind(if pinned { 1i64 } else { 0i64 })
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

    pub async fn upsert_domain_health(
        &self,
        proxy_id: &str,
        domain_key: &str,
        state: DomainHealthState,
        banned_until: Option<DateTime<Utc>>,
        fail_streak: i64,
        ewma_latency_ms: Option<f64>,
        delta_l4: i64,
        delta_403: i64,
        delta_429: i64,
        delta_200: i64,
        last_error_code: Option<&str>,
    ) -> Result<()> {
        let domain = normalize_domain_key(domain_key);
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
        .bind(proxy_id)
        .bind(&domain)
        .bind(state.as_str())
        .bind(banned_until.map(|d| d.to_rfc3339()))
        .bind(fail_streak)
        .bind(ewma_latency_ms)
        .bind(delta_l4)
        .bind(delta_403)
        .bind(delta_429)
        .bind(delta_200)
        .bind(last_error_code)
        .bind(&now)
        .bind(delta_l4)
        .bind(delta_403)
        .bind(delta_429)
        .bind(delta_200)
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

    pub async fn create_alert(
        &self,
        kind: &str,
        severity: AlertSeverity,
        proxy_id: Option<&str>,
        slot_id: Option<&str>,
        domain_key: Option<&str>,
        message: &str,
    ) -> Result<String> {
        let (id, _) = self
            .create_alert_dedup_i18n(
                kind,
                severity,
                proxy_id,
                slot_id,
                domain_key,
                message,
                None,
                None,
                24,
            )
            .await?;
        Ok(id)
    }

    pub async fn create_alert_i18n(
        &self,
        kind: &str,
        severity: AlertSeverity,
        proxy_id: Option<&str>,
        slot_id: Option<&str>,
        domain_key: Option<&str>,
        message: &str,
        message_code: &str,
        message_params: serde_json::Value,
    ) -> Result<String> {
        let (id, _) = self
            .create_alert_dedup_i18n(
                kind,
                severity,
                proxy_id,
                slot_id,
                domain_key,
                message,
                Some(message_code),
                Some(&message_params),
                24,
            )
            .await?;
        Ok(id)
    }

    /// Creates an alert with smart anti-spam protection:
    /// - If an unacknowledged alert with the same `(kind, proxy_id, slot_id, domain_key)` exists,
    ///   updates its message in-place and returns `(id, false)` (no duplicate row, no toast spam).
    /// - If the user already acknowledged an identical alert within `snooze_hours`, respects the Ack
    ///   and returns `(id, false)` without reopening it.
    pub async fn create_alert_dedup(
        &self,
        kind: &str,
        severity: AlertSeverity,
        proxy_id: Option<&str>,
        slot_id: Option<&str>,
        domain_key: Option<&str>,
        message: &str,
        snooze_hours: i64,
    ) -> Result<(String, bool)> {
        self.create_alert_dedup_i18n(
            kind,
            severity,
            proxy_id,
            slot_id,
            domain_key,
            message,
            None,
            None,
            snooze_hours,
        )
        .await
    }

    pub async fn create_alert_dedup_i18n(
        &self,
        kind: &str,
        severity: AlertSeverity,
        proxy_id: Option<&str>,
        slot_id: Option<&str>,
        domain_key: Option<&str>,
        message: &str,
        message_code: Option<&str>,
        message_params: Option<&serde_json::Value>,
        snooze_hours: i64,
    ) -> Result<(String, bool)> {
        let params_json = message_params.and_then(|v| serde_json::to_string(v).ok());

        // 1. Deduplicate against active unacknowledged alert.
        let existing_open: Option<(String,)> = sqlx::query_as(
            r#"SELECT id FROM alerts
               WHERE kind = ? AND acknowledged = 0
                 AND COALESCE(proxy_id, '') = COALESCE(?, '')
                 AND COALESCE(slot_id, '') = COALESCE(?, '')
                 AND COALESCE(domain_key, '') = COALESCE(?, '')
               LIMIT 1"#,
        )
        .bind(kind)
        .bind(proxy_id)
        .bind(slot_id)
        .bind(domain_key)
        .fetch_optional(&self.pool)
        .await?;

        if let Some((id,)) = existing_open {
            sqlx::query(
                "UPDATE alerts SET message = ?, severity = ?, message_code = ?, message_params_json = ? WHERE id = ?",
            )
            .bind(message)
            .bind(severity.as_str())
            .bind(message_code)
            .bind(params_json.as_deref())
            .bind(&id)
            .execute(&self.pool)
            .await?;
            return Ok((id, false));
        }

        // 2. Respect recent user Ack (snooze window) for identical alert message.
        if snooze_hours > 0 {
            let cutoff = (Utc::now() - chrono::Duration::hours(snooze_hours)).to_rfc3339();
            let recent_ack: Option<(String,)> = sqlx::query_as(
                r#"SELECT id FROM alerts
                   WHERE kind = ? AND acknowledged = 1
                     AND COALESCE(proxy_id, '') = COALESCE(?, '')
                     AND COALESCE(slot_id, '') = COALESCE(?, '')
                     AND COALESCE(domain_key, '') = COALESCE(?, '')
                     AND message = ?
                     AND created_at >= ?
                   ORDER BY created_at DESC
                   LIMIT 1"#,
            )
            .bind(kind)
            .bind(proxy_id)
            .bind(slot_id)
            .bind(domain_key)
            .bind(message)
            .bind(&cutoff)
            .fetch_optional(&self.pool)
            .await?;

            if let Some((id,)) = recent_ack {
                return Ok((id, false));
            }
        }

        let id = format!("alt_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
        sqlx::query(
            r#"INSERT INTO alerts (id, kind, severity, proxy_id, slot_id, domain_key, message, message_code, message_params_json, acknowledged, created_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?)"#,
        )
        .bind(&id)
        .bind(kind)
        .bind(severity.as_str())
        .bind(proxy_id)
        .bind(slot_id)
        .bind(domain_key)
        .bind(message)
        .bind(message_code)
        .bind(params_json.as_deref())
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok((id, true))
    }

    /// Auto-acknowledges open alerts of a given kind/domain once the condition clears (e.g. balance topped up).
    pub async fn resolve_alerts_by_kind(
        &self,
        kind: &str,
        domain_key: Option<&str>,
    ) -> Result<u64> {
        let res = sqlx::query(
            r#"UPDATE alerts SET acknowledged = 1
               WHERE kind = ? AND acknowledged = 0
                 AND COALESCE(domain_key, '') = COALESCE(?, '')"#,
        )
        .bind(kind)
        .bind(domain_key)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn list_alerts(&self, only_unacked: bool) -> Result<Vec<AlertView>> {
        let query = if only_unacked {
            "SELECT id, kind, severity, proxy_id, slot_id, domain_key, message, message_code, message_params_json, acknowledged, created_at FROM alerts WHERE acknowledged = 0 ORDER BY created_at DESC LIMIT 200"
        } else {
            "SELECT id, kind, severity, proxy_id, slot_id, domain_key, message, message_code, message_params_json, acknowledged, created_at FROM alerts ORDER BY acknowledged ASC, created_at DESC LIMIT 200"
        };
        let rows = sqlx::query(query).fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let params_raw: Option<String> = r.get("message_params_json");
                let message_params = params_raw
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
                AlertView {
                    id: r.get("id"),
                    kind: r.get("kind"),
                    severity: AlertSeverity::from_db(r.get::<String, _>("severity").as_str()),
                    proxy_id: r.get("proxy_id"),
                    slot_id: r.get("slot_id"),
                    domain_key: r.get("domain_key"),
                    message: r.get("message"),
                    message_code: r.get("message_code"),
                    message_params,
                    acknowledged: r.get::<i64, _>("acknowledged") != 0,
                    created_at: parse_dt(r.get("created_at")),
                }
            })
            .collect())
    }

    pub async fn get_app_setting(&self, key: &str) -> Result<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as("SELECT value FROM app_settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|(v,)| v))
    }

    pub async fn set_app_setting(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query(
            r#"INSERT INTO app_settings (key, value, updated_at)
               VALUES (?, ?, ?)
               ON CONFLICT(key) DO UPDATE SET
                   value = excluded.value,
                   updated_at = excluded.updated_at"#,
        )
        .bind(key)
        .bind(value)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn acknowledge_alert(&self, alert_id: &str) -> Result<bool> {
        let res = sqlx::query("UPDATE alerts SET acknowledged = 1 WHERE id = ?")
            .bind(alert_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn acknowledge_all_alerts(&self) -> Result<u64> {
        let res = sqlx::query("UPDATE alerts SET acknowledged = 1 WHERE acknowledged = 0")
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    pub async fn resolve_proxy_domain_alerts(&self, proxy_id: &str, domain_key: &str) -> Result<u64> {
        let domain = normalize_domain_key(domain_key);
        let res = sqlx::query(
            r#"UPDATE alerts SET acknowledged = 1
               WHERE kind = 'domain_banned' AND acknowledged = 0
                 AND proxy_id = ? AND domain_key = ?"#,
        )
        .bind(proxy_id)
        .bind(&domain)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn record_event(
        &self,
        event_type: &str,
        proxy_id: Option<&str>,
        slot_id: Option<&str>,
        domain_key: Option<&str>,
        detail: &str,
    ) -> Result<()> {
        let id = format!("evt_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
        sqlx::query(
            "INSERT INTO events (id, event_type, proxy_id, slot_id, domain_key, detail, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(event_type)
        .bind(proxy_id)
        .bind(slot_id)
        .bind(domain_key)
        .bind(detail)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        // Keep event log bounded to latest 2000 rows so SQLite stays tiny.
        sqlx::query(
            "DELETE FROM events WHERE id NOT IN (SELECT id FROM events ORDER BY created_at DESC LIMIT 2000)",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_events(&self, limit: i64) -> Result<Vec<EventLogEntry>> {
        let rows = sqlx::query(
            "SELECT id, event_type, proxy_id, slot_id, domain_key, detail, created_at FROM events ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 500))
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| EventLogEntry {
                id: r.get("id"),
                event_type: r.get("event_type"),
                proxy_id: r.get("proxy_id"),
                slot_id: r.get("slot_id"),
                domain_key: r.get("domain_key"),
                detail: r.get("detail"),
                created_at: parse_dt(r.get("created_at")),
            })
            .collect())
    }

    async fn load_all_tags(&self) -> Result<HashMap<String, Vec<String>>> {
        let rows = sqlx::query("SELECT proxy_id, tag FROM proxy_tags ORDER BY tag")
            .fetch_all(&self.pool)
            .await?;
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for r in rows {
            map.entry(r.get("proxy_id")).or_default().push(r.get("tag"));
        }
        Ok(map)
    }

    async fn load_all_intel(&self) -> Result<HashMap<String, ProxyIntelView>> {
        let rows = sqlx::query(
            r#"SELECT proxy_id, exit_ip, country_code, country_name, city, asn, asn_org,
                      ip_type, fraud_score, blocklist_hits_json, ping_ms, connect_ms,
                      dns_ok, last_error, checked_at
               FROM proxy_intel"#,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut map = HashMap::with_capacity(rows.len());
        for r in rows {
            let pid: String = r.get("proxy_id");
            map.insert(
                pid,
                ProxyIntelView {
                    exit_ip: r.get("exit_ip"),
                    country_code: r.get("country_code"),
                    country_name: r.get("country_name"),
                    city: r.get("city"),
                    asn: r.get::<Option<i64>, _>("asn").map(|v| v as u32),
                    asn_org: r.get("asn_org"),
                    ip_type: r.get("ip_type"),
                    fraud_score: r.get::<Option<i64>, _>("fraud_score").map(|v| v as u8),
                    blocklist_hits: parse_str_vec(r.get("blocklist_hits_json")),
                    ping_ms: r.get("ping_ms"),
                    connect_ms: r.get("connect_ms"),
                    dns_ok: r.get::<i64, _>("dns_ok") != 0,
                    last_error: r.get("last_error"),
                    checked_at: parse_dt(r.get("checked_at")),
                },
            );
        }
        Ok(map)
    }

    async fn load_all_domain_health(&self) -> Result<HashMap<String, Vec<DomainHealthView>>> {
        let all = self.list_all_domain_health_flat().await?;
        let mut map: HashMap<String, Vec<DomainHealthView>> = HashMap::new();
        for item in all {
            map.entry(item.proxy_id.clone()).or_default().push(item);
        }
        Ok(map)
    }

    async fn load_proxy_slot_counts(&self) -> Result<HashMap<String, ProxySlotCounts>> {
        let rows = sqlx::query(
            r#"SELECT proxy_id, COUNT(DISTINCT slot_id) AS total_cnt,
                      COUNT(DISTINCT CASE WHEN is_account = 1 THEN slot_id END) AS account_cnt
               FROM (
                   SELECT primary_proxy_id AS proxy_id, id AS slot_id,
                          CASE WHEN isolation_mode != 'shared_readonly' THEN 1 ELSE 0 END AS is_account
                   FROM slots WHERE primary_proxy_id IS NOT NULL
                   UNION ALL
                   SELECT proxy_id, slot_id, 0 AS is_account FROM slot_domain_overrides
               ) GROUP BY proxy_id"#,
        )
        .fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| {
            let total: i64 = r.get("total_cnt");
            let account: i64 = r.get("account_cnt");
            (r.get("proxy_id"), ProxySlotCounts { total, account, aux: (total - account).max(0) })
        }).collect())
    }

    async fn load_all_slot_overrides(&self) -> Result<HashMap<String, Vec<SlotDomainOverrideView>>> {
        let rows = sqlx::query(
            "SELECT slot_id, domain_key, proxy_id, reason, created_at, expires_at FROM slot_domain_overrides",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut map: HashMap<String, Vec<SlotDomainOverrideView>> = HashMap::new();
        for r in rows {
            map.entry(r.get("slot_id"))
                .or_default()
                .push(SlotDomainOverrideView {
                    domain_key: r.get("domain_key"),
                    proxy_id: r.get("proxy_id"),
                    reason: r.get("reason"),
                    created_at: parse_dt(r.get("created_at")),
                    expires_at: parse_opt_dt(r.get("expires_at")),
                });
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

    pub async fn list_all_tags_distinct(&self) -> Result<Vec<String>> {
        let tags: Vec<String> = sqlx::query_scalar("SELECT DISTINCT tag FROM proxy_tags ORDER BY tag")
            .fetch_all(&self.pool)
            .await?;
        Ok(tags)
    }

    pub async fn get_subnet_and_asn_for_proxies(&self) -> Result<HashMap<String, (Option<String>, Option<u32>)>> {
        let intel = self.load_all_intel().await?;
        let mut out = HashMap::new();
        for (pid, info) in intel {
            let subnet = info.exit_ip.as_deref().and_then(ipv4_slash24);
            out.insert(pid, (subnet, info.asn));
        }
        Ok(out)
    }

    pub async fn get_project_domain_sets(
        &self,
    ) -> Result<HashMap<String, (HashSet<String>, HashSet<String>, i64)>> {
        let projects = self.list_projects().await?;
        let mut out = HashMap::new();
        for p in projects {
            out.insert(
                p.id,
                (
                    p.declared_domains.into_iter().collect(),
                    p.exclusive_domains.into_iter().collect(),
                    p.default_max_accounts_per_proxy,
                ),
            );
        }
        Ok(out)
    }

    // ─── Providers (API integrations like ShardX) ───────────────────────────────

    pub async fn upsert_provider(
        &self,
        name: &str,
        kind: &str,
        api_key_plain: Option<&str>,
        preferred_protocol: ProxyProtocol,
        sync_enabled: bool,
    ) -> Result<ProviderView> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            bail!("provider name must not be empty");
        }
        let now = Utc::now().to_rfc3339();
        let existing: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT id, config_enc FROM providers WHERE kind = ? AND name = ?")
                .bind(kind)
                .bind(clean_name)
                .fetch_optional(&self.pool)
                .await?;

        let provider_id = if let Some((id, existing_enc)) = existing {
            let final_api_key = match api_key_plain {
                Some(k) if !k.trim().is_empty() => Some(k.trim().to_string()),
                _ => existing_enc
                    .as_deref()
                    .and_then(|enc| self.vault.decrypt(enc).ok())
                    .and_then(|json| serde_json::from_str::<ProviderConfigSecret>(&json).ok())
                    .map(|c| c.api_key),
            };
            let config_enc = match final_api_key {
                Some(key) => {
                    let payload = serde_json::to_string(&ProviderConfigSecret {
                        api_key: key,
                        preferred_protocol,
                    })?;
                    Some(self.vault.encrypt(&payload)?)
                }
                None => None,
            };
            sqlx::query(
                "UPDATE providers SET config_enc = ?, sync_enabled = ?, updated_at = ? WHERE id = ?",
            )
            .bind(config_enc)
            .bind(if sync_enabled { 1i64 } else { 0i64 })
            .bind(&now)
            .bind(&id)
            .execute(&self.pool)
            .await?;
            id
        } else {
            let id = format!(
                "prv_{}",
                ulid::Ulid::new().to_string().to_ascii_lowercase()
            );
            let config_enc = match api_key_plain {
                Some(k) if !k.trim().is_empty() => {
                    let payload = serde_json::to_string(&ProviderConfigSecret {
                        api_key: k.trim().to_string(),
                        preferred_protocol,
                    })?;
                    Some(self.vault.encrypt(&payload)?)
                }
                _ => None,
            };
            sqlx::query(
                r#"INSERT INTO providers (id, name, kind, config_enc, sync_enabled, created_at, updated_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?)"#,
            )
            .bind(&id)
            .bind(clean_name)
            .bind(kind)
            .bind(config_enc)
            .bind(if sync_enabled { 1i64 } else { 0i64 })
            .bind(&now)
            .bind(&now)
            .execute(&self.pool)
            .await?;
            id
        };

        self.get_provider(&provider_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("upserted provider disappeared"))
    }

    pub async fn list_providers(&self) -> Result<Vec<ProviderView>> {
        let rows = sqlx::query(
            r#"SELECT p.id, p.name, p.kind, p.config_enc, p.balance_cache, p.sync_enabled,
                      p.last_synced_at, p.created_at, p.updated_at,
                      (SELECT COUNT(*) FROM proxies pr WHERE pr.provider_id = p.id) AS proxy_cnt
               FROM providers p ORDER BY p.created_at ASC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let config_enc: Option<String> = row.get("config_enc");
            let preferred_protocol = config_enc
                .as_deref()
                .and_then(|enc| self.vault.decrypt(enc).ok())
                .and_then(|json| serde_json::from_str::<ProviderConfigSecret>(&json).ok())
                .map(|c| c.preferred_protocol)
                .unwrap_or(ProxyProtocol::Http);
            let balance_cache = row
                .get::<Option<String>, _>("balance_cache")
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
            out.push(ProviderView {
                id: row.get("id"),
                name: row.get("name"),
                kind: row.get("kind"),
                has_credentials: config_enc.is_some(),
                preferred_protocol,
                balance_cache,
                sync_enabled: row.get::<i64, _>("sync_enabled") != 0,
                last_synced_at: parse_opt_dt(row.get("last_synced_at")),
                proxies_count: row.get("proxy_cnt"),
                created_at: parse_dt(row.get("created_at")),
                updated_at: parse_dt(row.get("updated_at")),
            });
        }
        Ok(out)
    }

    pub async fn get_provider(&self, id: &str) -> Result<Option<ProviderView>> {
        let all = self.list_providers().await?;
        Ok(all.into_iter().find(|p| p.id == id))
    }

    pub async fn get_provider_secret(&self, id: &str) -> Result<Option<ProviderConfigSecret>> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT config_enc FROM providers WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let Some((Some(enc),)) = row else {
            return Ok(None);
        };
        let raw = self.vault.decrypt(&enc)?;
        let cfg: ProviderConfigSecret = serde_json::from_str(&raw)?;
        Ok(Some(cfg))
    }

    pub async fn delete_provider(&self, id: &str) -> Result<bool> {
        // Clear provider metadata on linked proxies (FK sets provider_id = NULL automatically).
        sqlx::query("UPDATE proxies SET provider_order_id = NULL, provider_meta_json = '{}' WHERE provider_id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        let res = sqlx::query("DELETE FROM providers WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn update_provider_sync_cache(
        &self,
        id: &str,
        balance_cache: &serde_json::Value,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE providers SET balance_cache = ?, last_synced_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(serde_json::to_string(balance_cache)?)
        .bind(&now)
        .bind(&now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn update_proxy_provider_meta(
        &self,
        proxy_id: &str,
        meta: &ProxyProviderMeta,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE proxies SET provider_meta_json = ?, updated_at = ? WHERE id = ?",
        )
        .bind(serde_json::to_string(meta)?)
        .bind(&now)
        .bind(proxy_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn update_order_auto_renewal_meta(
        &self,
        provider_id: &str,
        order_id: i64,
        auto_renewal: bool,
    ) -> Result<()> {
        let rows = sqlx::query(
            "SELECT id, provider_meta_json FROM proxies WHERE provider_id = ? AND provider_order_id = ?",
        )
        .bind(provider_id)
        .bind(order_id)
        .fetch_all(&self.pool)
        .await?;
        let now = Utc::now().to_rfc3339();
        for row in rows {
            let pid: String = row.get("id");
            let meta_raw: String = row.get("provider_meta_json");
            let mut meta: ProxyProviderMeta =
                serde_json::from_str(&meta_raw).unwrap_or_default();
            meta.auto_renewal = Some(auto_renewal);
            sqlx::query(
                "UPDATE proxies SET provider_meta_json = ?, updated_at = ? WHERE id = ?",
            )
            .bind(serde_json::to_string(&meta)?)
            .bind(&now)
            .bind(&pid)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// Upserts active proxies synced from an upstream provider API (e.g. ShardX).
    /// Seamlessly links already-imported proxies matching by `(host, port | alt_port)` without breaking slots/tags.
    pub async fn sync_provider_proxies(
        &self,
        provider_id: &str,
        items: &[ProviderProxySyncItem],
        default_max_slots: i64,
    ) -> Result<ProviderSyncReport> {
        let mut imported = 0usize;
        let mut updated = 0usize;
        let mut new_proxy_ids = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let now = Utc::now().to_rfc3339();

        for item in items {
            let fingerprint = compute_endpoint_fingerprint(
                item.protocol,
                &item.host,
                item.port,
                item.username.as_deref(),
                item.password.as_deref(),
            );

            // Try matching: 1) fingerprint, 2) same host + primary port, 3) same host + alt_port (e.g. imported via HTTP, synced via SOCKS or vice versa)
            let existing: Option<(String, String, String)> = sqlx::query_as(
                "SELECT id, label, status FROM proxies WHERE endpoint_fingerprint = ? LIMIT 1",
            )
            .bind(&fingerprint)
            .fetch_optional(&self.pool)
            .await?;

            let existing = match existing {
                Some(hit) => Some(hit),
                None => {
                    let alt = item.alt_port.unwrap_or(item.port);
                    sqlx::query_as(
                        "SELECT id, label, status FROM proxies WHERE LOWER(host) = LOWER(?) AND (port = ? OR port = ?) LIMIT 1",
                    )
                    .bind(&item.host)
                    .bind(i64::from(item.port))
                    .bind(i64::from(alt))
                    .fetch_optional(&self.pool)
                    .await?
                }
            };

            let (creds_enc, has_auth) = match (&item.username, &item.password) {
                (Some(u), p) if !u.is_empty() => {
                    let payload = serde_json::to_string(&ProxyCredentials {
                        username: u.clone(),
                        password: p.clone().unwrap_or_default(),
                    })?;
                    (Some(self.vault.encrypt(&payload)?), 1i64)
                }
                _ => (None, 0i64),
            };
            let expires_str = item.expires_at.map(|d| d.to_rfc3339());
            let meta_json = serde_json::to_string(&item.meta)?;

            if let Some((existing_id, _existing_label, existing_status)) = existing {
                // Preserve existing del_np if upstream API didn't explicitly return it (ShardX active list doesn't include del_np flag).
                let prev_meta_raw: Option<(String,)> =
                    sqlx::query_as("SELECT provider_meta_json FROM proxies WHERE id = ?")
                        .bind(&existing_id)
                        .fetch_optional(&self.pool)
                        .await?;
                let mut merged_meta = item.meta.clone();
                if let Some((raw,)) = prev_meta_raw {
                    if let Ok(prev_meta) = serde_json::from_str::<ProxyProviderMeta>(&raw) {
                        if prev_meta.del_np && !merged_meta.del_np {
                            merged_meta.del_np = true;
                        }
                    }
                }
                let merged_meta_json = serde_json::to_string(&merged_meta)?;

                // Re-activate if it was previously marked expired and is now renewed at provider.
                let next_status = if existing_status == "expired" {
                    "active"
                } else {
                    existing_status.as_str()
                };

                sqlx::query(
                    r#"UPDATE proxies SET
                        creds_enc = ?, has_auth = ?, expires_at = ?,
                        provider_id = ?, provider_order_id = ?, provider_meta_json = ?,
                        status = ?, updated_at = ?
                       WHERE id = ?"#,
                )
                .bind(creds_enc)
                .bind(has_auth)
                .bind(&expires_str)
                .bind(provider_id)
                .bind(item.order_id)
                .bind(&merged_meta_json)
                .bind(next_status)
                .bind(&now)
                .bind(&existing_id)
                .execute(&self.pool)
                .await?;

                // Clean up legacy 'none' tag from earlier provider syncs if present.
                sqlx::query("DELETE FROM proxy_tags WHERE proxy_id = ? AND tag = 'none'")
                    .bind(&existing_id)
                    .execute(&self.pool)
                    .await?;
                for tag in &item.tags {
                    let clean = tag.trim().to_ascii_lowercase();
                    if !clean.is_empty() {
                        sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                            .bind(&existing_id)
                            .bind(clean)
                            .execute(&self.pool)
                            .await?;
                    }
                }
                seen_ids.insert(existing_id);
                updated += 1;
            } else {
                let id = format!(
                    "prx_{}",
                    ulid::Ulid::new().to_string().to_ascii_lowercase()
                );
                sqlx::query(
                    r#"INSERT INTO proxies (
                        id, label, kind, protocol, host, port, creds_enc, has_auth,
                        endpoint_fingerprint, max_slots, expires_at,
                        provider_id, provider_order_id, provider_meta_json,
                        status, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)"#,
                )
                .bind(&id)
                .bind(&item.label)
                .bind(item.kind.as_str())
                .bind(item.protocol.as_str())
                .bind(&item.host)
                .bind(i64::from(item.port))
                .bind(creds_enc)
                .bind(has_auth)
                .bind(&fingerprint)
                .bind(default_max_slots.max(1))
                .bind(&expires_str)
                .bind(provider_id)
                .bind(item.order_id)
                .bind(&meta_json)
                .bind(&now)
                .bind(&now)
                .execute(&self.pool)
                .await?;

                for tag in &item.tags {
                    let clean = tag.trim().to_ascii_lowercase();
                    if !clean.is_empty() {
                        sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                            .bind(&id)
                            .bind(clean)
                            .execute(&self.pool)
                            .await?;
                    }
                }
                seen_ids.insert(id.clone());
                new_proxy_ids.push(id);
                imported += 1;
            }
        }

        // Any proxy previously linked to this provider that disappeared from the active list -> mark expired.
        let linked_rows: Vec<(String, String, String, i64, String)> = sqlx::query_as(
            "SELECT id, label, host, port, status FROM proxies WHERE provider_id = ?",
        )
        .bind(provider_id)
        .fetch_all(&self.pool)
        .await?;

        let slot_counts = self.load_proxy_slot_counts().await?;
        let mut expired = 0usize;
        for (pid, label, host, port, status) in linked_rows {
            if !seen_ids.contains(&pid) && status != "expired" && status != "disabled" {
                sqlx::query("UPDATE proxies SET status = 'expired', updated_at = ? WHERE id = ?")
                    .bind(&now)
                    .bind(&pid)
                    .execute(&self.pool)
                    .await?;
                expired += 1;
                if slot_counts.get(&pid).map(|c| c.total).unwrap_or(0) > 0 {
                    let proxy_addr = format!("{host}:{port}");
                    self.create_alert_i18n(
                        "expired",
                        AlertSeverity::Critical,
                        Some(&pid),
                        None,
                        None,
                        &format!(
                            "Provider proxy '{}' ({}) is no longer active at provider — swap bound slots",
                            label, proxy_addr
                        ),
                        "alert.provider_proxy_inactive",
                        serde_json::json!({ "label": label, "proxy": proxy_addr }),
                    )
                    .await?;
                }
            }
        }

        if imported > 0 || expired > 0 {
            self.record_event(
                "provider_synced",
                None,
                None,
                None,
                &format!(
                    "Synced provider {}: {} imported, {} updated, {} expired",
                    provider_id, imported, updated, expired
                ),
            )
            .await?;
        }

        Ok(ProviderSyncReport {
            imported,
            updated,
            expired,
            total_active: seen_ids.len(),
            new_proxy_ids,
        })
    }
}

fn parse_provider_meta(raw: &str, has_provider: bool) -> Option<ProxyProviderMeta> {
    if !has_provider && (raw.is_empty() || raw == "{}") {
        return None;
    }
    let meta: ProxyProviderMeta = serde_json::from_str(raw).ok()?;
    if meta.order_id.is_none()
        && meta.provider_kind.is_none()
        && meta.p0f_signature.is_none()
        && !meta.del_np
    {
        None
    } else {
        Some(meta)
    }
}

fn ipv4_slash24(ip: &str) -> Option<String> {
    let parsed: std::net::Ipv4Addr = ip.parse().ok()?;
    let o = parsed.octets();
    Some(format!("{}.{}.{}.0/24", o[0], o[1], o[2]))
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

fn parse_str_vec(raw: String) -> Vec<String> {
    serde_json::from_str(&raw).unwrap_or_default()
}

fn parse_dt(raw: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn parse_opt_dt(raw: Option<String>) -> Option<DateTime<Utc>> {
    raw.and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&Utc))
}

async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    let migrator = sqlx::migrate!("./migrations");
    match migrator.run(pool).await {
        Ok(()) => Ok(()),
        Err(sqlx::migrate::MigrateError::VersionMismatch(1)) => {
            // Recover gracefully from comment-only edits to 0001_initial.sql without losing existing user data.
            if let Some(m1) = migrator.iter().find(|m| m.version == 1) {
                sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = 1")
                    .bind(m1.checksum.as_ref())
                    .execute(pool)
                    .await?;
            }
            migrator
                .run(pool)
                .await
                .context("failed to run SQLite migrations after checksum sync")
        }
        Err(e) => Err(e).context("failed to run SQLite migrations"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_bulk_proxies;

    #[tokio::test]
    async fn provider_crud_and_sync_links_existing_manual_proxies() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([7u8; 32]))
            .await
            .unwrap();

        // 1. User manually imports a proxy first (like before connecting ShardX API).
        let parsed = parse_bulk_proxies(
            "http://u1:p1@198.51.100.10:41000 #my-tag",
            ProxyProtocol::Http,
            ProxyKind::StaticIsp,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();

        // 2. User configures ShardX provider (API key stored encrypted).
        let prov = store
            .upsert_provider("ShardX", "shardx", Some("sk_test_secret_123"), ProxyProtocol::Http, true)
            .await
            .unwrap();
        assert!(prov.has_credentials);
        assert!(prov.sync_enabled);
        let secret = store.get_provider_secret(&prov.id).await.unwrap().unwrap();
        assert_eq!(secret.api_key, "sk_test_secret_123");

        // 3. Sync returns the existing IP + one new IP.
        let exp = Utc::now() + chrono::Duration::days(28);
        let rep = store
            .sync_provider_proxies(
                &prov.id,
                &[
                    ProviderProxySyncItem {
                        protocol: ProxyProtocol::Http,
                        kind: ProxyKind::StaticIsp,
                        host: "198.51.100.10".into(),
                        port: 41000,
                        alt_port: Some(41001),
                        username: Some("u1".into()),
                        password: Some("p1_rotated".into()),
                        expires_at: Some(exp),
                        order_id: Some(777),
                        label: "198.51.100.10:41000".into(),
                        tags: vec!["shardx".into()],
                        meta: ProxyProviderMeta {
                            provider_kind: Some("shardx".into()),
                            provider_name: Some("ShardX".into()),
                            order_id: Some(777),
                            product_name: Some("ISP Proxy".into()),
                            order_tag: Some("eu-isp".into()),
                            auto_renewal: Some(true),
                            del_np: false,
                            p0f_signature: Some("win11".into()),
                            http_port: Some(41000),
                            socks_port: Some(41001),
                        },
                    },
                    ProviderProxySyncItem {
                        protocol: ProxyProtocol::Http,
                        kind: ProxyKind::StaticIsp,
                        host: "198.51.100.11".into(),
                        port: 41002,
                        alt_port: Some(41003),
                        username: Some("u2".into()),
                        password: Some("p2".into()),
                        expires_at: Some(exp),
                        order_id: Some(777),
                        label: "198.51.100.11:41002".into(),
                        tags: vec!["shardx".into()],
                        meta: ProxyProviderMeta {
                            provider_kind: Some("shardx".into()),
                            provider_name: Some("ShardX".into()),
                            order_id: Some(777),
                            product_name: Some("ISP Proxy".into()),
                            order_tag: None,
                            auto_renewal: Some(true),
                            del_np: false,
                            p0f_signature: None,
                            http_port: Some(41002),
                            socks_port: Some(41003),
                        },
                    },
                ],
                4,
            )
            .await
            .unwrap();

        assert_eq!(rep.updated, 1);
        assert_eq!(rep.imported, 1);
        assert_eq!(rep.expired, 0);

        let proxies = store.list_proxies().await.unwrap();
        assert_eq!(proxies.len(), 2);
        let linked = proxies.iter().find(|p| p.host == "198.51.100.10").unwrap();
        assert_eq!(linked.provider_id.as_deref(), Some(prov.id.as_str()));
        assert!(linked.tags.contains(&"my-tag".to_string()));
        assert!(linked.tags.contains(&"shardx".to_string()));
        assert_eq!(
            linked.provider_meta.as_ref().and_then(|m| m.p0f_signature.as_deref()),
            Some("win11")
        );
    }

    #[tokio::test]
    async fn alert_dedup_respects_ack_snooze_and_auto_resolves() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([9u8; 32]))
            .await
            .unwrap();

        let (id1, created1) = store
            .create_alert_dedup("low_balance", AlertSeverity::Warning, None, None, Some("shardx"), "low $1", 24)
            .await
            .unwrap();
        assert!(created1);

        // Second identical call while open does NOT create a duplicate.
        let (id2, created2) = store
            .create_alert_dedup("low_balance", AlertSeverity::Warning, None, None, Some("shardx"), "low $1", 24)
            .await
            .unwrap();
        assert!(!created2);
        assert_eq!(id1, id2);

        // User acknowledges -> identical alert within 24h snooze is NOT reopened!
        store.acknowledge_alert(&id1).await.unwrap();
        let (_, created3) = store
            .create_alert_dedup("low_balance", AlertSeverity::Warning, None, None, Some("shardx"), "low $1", 24)
            .await
            .unwrap();
        assert!(!created3);
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 0);

        // Different message (e.g. balance dropped further) DOES notify, and resolve clears it.
        let (_, created4) = store
            .create_alert_dedup("low_balance", AlertSeverity::Warning, None, None, Some("shardx"), "low $5", 24)
            .await
            .unwrap();
        assert!(created4);
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 1);
        store.resolve_alerts_by_kind("low_balance", Some("shardx")).await.unwrap();
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn alert_i18n_metadata_updates_in_place_and_app_settings_persist() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([11u8; 32]))
            .await
            .unwrap();

        let (id1, created1) = store
            .create_alert_dedup_i18n(
                "low_balance",
                AlertSeverity::Warning,
                None,
                None,
                Some("shardx"),
                "ShardX (a@b.com): balance $1.00 is below upcoming 72h renewals ($5.00)",
                Some("alert.low_balance_shardx"),
                Some(&serde_json::json!({ "email": "a@b.com", "balance": "1.00", "required": "5.00" })),
                24,
            )
            .await
            .unwrap();
        assert!(created1);

        let (id2, created2) = store
            .create_alert_dedup_i18n(
                "low_balance",
                AlertSeverity::Critical,
                None,
                None,
                Some("shardx"),
                "ShardX (a@b.com): balance $0.50 is below upcoming 72h renewals ($5.00)",
                Some("alert.low_balance_shardx"),
                Some(&serde_json::json!({ "email": "a@b.com", "balance": "0.50", "required": "5.00" })),
                24,
            )
            .await
            .unwrap();
        assert!(!created2);
        assert_eq!(id1, id2);

        let alerts = store.list_alerts(true).await.unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Critical);
        assert_eq!(alerts[0].message_code.as_deref(), Some("alert.low_balance_shardx"));
        assert_eq!(
            alerts[0].message_params.as_ref().and_then(|v| v.get("balance")).and_then(|v| v.as_str()),
            Some("0.50")
        );

        assert_eq!(store.get_app_setting("locale").await.unwrap(), None);
        store.set_app_setting("locale", "ru").await.unwrap();
        assert_eq!(store.get_app_setting("locale").await.unwrap().as_deref(), Some("ru"));
        store.set_app_setting("locale", "en").await.unwrap();
        assert_eq!(store.get_app_setting("locale").await.unwrap().as_deref(), Some("en"));
    }
}
