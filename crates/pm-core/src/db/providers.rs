use super::{AlertInput, Store, parse_dt, parse_opt_dt};
use crate::models::{AlertSeverity, ProviderView, ProxyKind, ProxyProtocol, ProxyProviderMeta};
use crate::parser::compute_endpoint_fingerprint;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashSet;
use tracing::warn;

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
    fn build_provider_config_enc(
        &self,
        api_key: Option<&str>,
        preferred_protocol: ProxyProtocol,
    ) -> Result<Option<String>> {
        match api_key.map(str::trim).filter(|k| !k.is_empty()) {
            Some(key) => {
                let payload = serde_json::to_string(&ProviderConfigSecret {
                    api_key: key.to_string(),
                    preferred_protocol,
                })?;
                Ok(Some(self.vault.encrypt(&payload)?))
            }
            None => Ok(None),
        }
    }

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
            let final_api_key = match api_key_plain.map(str::trim).filter(|k| !k.is_empty()) {
                Some(k) => Some(k.to_string()),
                None => match existing_enc.as_deref() {
                    Some(enc) => {
                        let json = self.vault.decrypt(enc).context(
                            "failed to decrypt existing provider credentials; refusing to overwrite",
                        )?;
                        let cfg: ProviderConfigSecret = serde_json::from_str(&json).context(
                            "failed to parse existing provider credentials; refusing to overwrite",
                        )?;
                        Some(cfg.api_key)
                    }
                    None => None,
                },
            };
            let config_enc =
                self.build_provider_config_enc(final_api_key.as_deref(), preferred_protocol)?;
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
            let id = format!("prv_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
            let config_enc = self.build_provider_config_enc(api_key_plain, preferred_protocol)?;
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
        Ok(rows
            .into_iter()
            .map(|r| self.row_to_provider_view(r))
            .collect())
    }

    pub async fn get_provider(&self, id: &str) -> Result<Option<ProviderView>> {
        let row = sqlx::query(
            r#"SELECT p.id, p.name, p.kind, p.config_enc, p.balance_cache, p.sync_enabled,
                      p.last_synced_at, p.created_at, p.updated_at,
                      (SELECT COUNT(*) FROM proxies pr WHERE pr.provider_id = p.id) AS proxy_cnt
               FROM providers p WHERE p.id = ?"#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| self.row_to_provider_view(r)))
    }

    fn row_to_provider_view(&self, row: sqlx::sqlite::SqliteRow) -> ProviderView {
        let id: String = row.get("id");
        let config_enc: Option<String> = row.get("config_enc");
        let preferred_protocol = match config_enc.as_deref() {
            Some(enc) => self
                .vault
                .decrypt(enc)
                .map_err(|e| warn!(provider_id = %id, error = %e, "failed to decrypt provider config"))
                .ok()
                .and_then(|json| {
                    serde_json::from_str::<ProviderConfigSecret>(&json)
                        .map_err(|e| warn!(provider_id = %id, error = %e, "failed to parse provider config JSON"))
                        .ok()
                })
                .map(|c| c.preferred_protocol)
                .unwrap_or(ProxyProtocol::Http),
            None => ProxyProtocol::Http,
        };
        let balance_cache = row
            .get::<Option<String>, _>("balance_cache")
            .and_then(|raw| {
                serde_json::from_str::<serde_json::Value>(&raw)
                    .map_err(|e| warn!(provider_id = %id, error = %e, "failed to parse provider balance_cache JSON"))
                    .ok()
            });
        ProviderView {
            id,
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
        }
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
        sqlx::query(
            "UPDATE proxies SET provider_order_id = NULL, provider_meta_json = '{}' WHERE provider_id = ?",
        )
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
        sqlx::query("UPDATE proxies SET provider_meta_json = ?, updated_at = ? WHERE id = ?")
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
            let mut meta: ProxyProviderMeta = match serde_json::from_str(&meta_raw) {
                Ok(parsed) => parsed,
                Err(e) => {
                    warn!(
                        proxy_id = %pid,
                        order_id,
                        error = %e,
                        "Skipping auto_renewal update to avoid overwriting corrupt provider_meta_json"
                    );
                    continue;
                }
            };
            meta.auto_renewal = Some(auto_renewal);
            sqlx::query("UPDATE proxies SET provider_meta_json = ?, updated_at = ? WHERE id = ?")
                .bind(serde_json::to_string(&meta)?)
                .bind(&now)
                .bind(&pid)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    async fn upsert_synced_proxy(
        &self,
        provider_id: &str,
        item: &ProviderProxySyncItem,
        default_max_slots: i64,
        now: &str,
    ) -> Result<(String, bool)> {
        let fingerprint = compute_endpoint_fingerprint(
            item.protocol,
            &item.host,
            item.port,
            item.username.as_deref(),
            item.password.as_deref(),
        );
        let existing: Option<(String, String)> =
            sqlx::query_as("SELECT id, status FROM proxies WHERE endpoint_fingerprint = ? LIMIT 1")
                .bind(&fingerprint)
                .fetch_optional(&self.pool)
                .await?;
        let existing = match existing {
            Some(hit) => Some(hit),
            None => {
                let alt = item.alt_port.unwrap_or(item.port);
                sqlx::query_as(
                    "SELECT id, status FROM proxies WHERE LOWER(host) = LOWER(?) AND (port = ? OR port = ?) LIMIT 1",
                )
                .bind(&item.host)
                .bind(i64::from(item.port))
                .bind(i64::from(alt))
                .fetch_optional(&self.pool)
                .await?
            }
        };

        let (creds_enc, has_auth) =
            self.encrypt_creds(item.username.as_deref(), item.password.as_deref())?;
        let expires_str = item.expires_at.map(|d| d.to_rfc3339());

        if let Some((existing_id, existing_status)) = existing {
            // Preserve existing del_np if upstream API didn't explicitly return it.
            let prev_meta_raw: Option<(String,)> =
                sqlx::query_as("SELECT provider_meta_json FROM proxies WHERE id = ?")
                    .bind(&existing_id)
                    .fetch_optional(&self.pool)
                    .await?;
            let merged_meta_json = if let Some((raw,)) = prev_meta_raw {
                match serde_json::from_str::<ProxyProviderMeta>(&raw) {
                    Ok(prev_meta) => {
                        let mut merged_meta = item.meta.clone();
                        if prev_meta.del_np && !merged_meta.del_np {
                            merged_meta.del_np = true;
                        }
                        serde_json::to_string(&merged_meta)?
                    }
                    Err(e) => {
                        warn!(
                            proxy_id = %existing_id,
                            error = %e,
                            "Preserving corrupt provider_meta_json during provider sync"
                        );
                        raw
                    }
                }
            } else {
                serde_json::to_string(&item.meta)?
            };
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
            .bind(now)
            .bind(&existing_id)
            .execute(&self.pool)
            .await?;

            sqlx::query("DELETE FROM proxy_tags WHERE proxy_id = ? AND tag = 'none'")
                .bind(&existing_id)
                .execute(&self.pool)
                .await?;
            self.replace_or_add_tags_pool(&existing_id, &item.tags, false)
                .await?;
            Ok((existing_id, false))
        } else {
            let id = format!("prx_{}", ulid::Ulid::new().to_string().to_ascii_lowercase());
            let meta_json = serde_json::to_string(&item.meta)?;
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
            .bind(now)
            .bind(now)
            .execute(&self.pool)
            .await?;
            self.replace_or_add_tags_pool(&id, &item.tags, false)
                .await?;
            Ok((id, true))
        }
    }

    async fn expire_missing_provider_proxies(
        &self,
        provider_id: &str,
        seen_ids: &HashSet<String>,
        incomplete_order_ids: &HashSet<i64>,
        now: &str,
    ) -> Result<usize> {
        let linked_rows: Vec<(String, String, String, i64, String, Option<i64>)> = sqlx::query_as(
            "SELECT id, label, host, port, status, provider_order_id FROM proxies WHERE provider_id = ?",
        )
        .bind(provider_id)
        .fetch_all(&self.pool)
        .await?;

        let slot_counts = self.load_proxy_slot_counts().await?;
        let mut expired = 0usize;
        for (pid, label, host, port, status, order_id) in linked_rows {
            if order_id.is_some_and(|oid| incomplete_order_ids.contains(&oid)) {
                continue;
            }
            if !seen_ids.contains(&pid) && status != "expired" && status != "disabled" {
                sqlx::query("UPDATE proxies SET status = 'expired', updated_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(&pid)
                    .execute(&self.pool)
                    .await?;
                expired += 1;
                if slot_counts.get(&pid).map(|c| c.total).unwrap_or(0) > 0 {
                    let proxy_addr = format!("{host}:{port}");
                    let msg = format!(
                        "Provider proxy '{}' ({}) is no longer active at provider — swap bound slots",
                        label, proxy_addr
                    );
                    self.create_alert_i18n(
                        AlertInput::new("expired", AlertSeverity::Critical, &msg)
                            .with_proxy(&pid)
                            .with_i18n(
                                "alert.provider_proxy_inactive",
                                serde_json::json!({ "label": label, "proxy": proxy_addr }),
                            ),
                    )
                    .await?;
                }
            }
        }
        Ok(expired)
    }

    /// Upserts active proxies synced from an upstream provider API (e.g. ShardX).
    /// Seamlessly links already-imported proxies matching by `(host, port | alt_port)` without breaking slots/tags.
    /// Proxies belonging to `incomplete_order_ids` are never expired during a partial upstream outage.
    pub async fn sync_provider_proxies(
        &self,
        provider_id: &str,
        items: &[ProviderProxySyncItem],
        default_max_slots: i64,
        incomplete_order_ids: &HashSet<i64>,
    ) -> Result<ProviderSyncReport> {
        let mut imported = 0usize;
        let mut updated = 0usize;
        let mut new_proxy_ids = Vec::new();
        let mut seen_ids = HashSet::new();
        let now = Utc::now().to_rfc3339();

        for item in items {
            let (id, is_new) = self
                .upsert_synced_proxy(provider_id, item, default_max_slots, &now)
                .await?;
            if is_new {
                new_proxy_ids.push(id.clone());
                imported += 1;
            } else {
                updated += 1;
            }
            seen_ids.insert(id);
        }

        let expired = self
            .expire_missing_provider_proxies(provider_id, &seen_ids, incomplete_order_ids, &now)
            .await?;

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
