use super::{Store, parse_dt, parse_opt_dt, parse_provider_meta, parse_str_vec};
use crate::models::{
    DomainHealthView, ProxyCredentials, ProxyIntelView, ProxyKind, ProxyProtocol, ProxySlotCounts,
    ProxyStatus, ProxyView, RevealedProxySecret,
};
use crate::parser::{ParsedProxyLine, format_proxy_url};
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteExecutor};
use std::collections::HashMap;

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

#[derive(Debug, Clone, Serialize)]
pub struct BulkImportReport {
    pub imported: usize,
    pub updated: usize,
    pub skipped_duplicates: usize,
    pub proxy_ids: Vec<String>,
}

impl Store {
    pub(super) fn encrypt_creds(
        &self,
        username: Option<&str>,
        password: Option<&str>,
    ) -> Result<(Option<String>, i64)> {
        match username.filter(|u| !u.is_empty()) {
            Some(u) => {
                let payload = serde_json::to_string(&ProxyCredentials {
                    username: u.to_string(),
                    password: password.unwrap_or_default().to_string(),
                })?;
                Ok((Some(self.vault.encrypt(&payload)?), 1))
            }
            None => Ok((None, 0)),
        }
    }

    pub(super) async fn replace_or_add_tags<'e, E: SqliteExecutor<'e> + Copy>(
        executor: E,
        proxy_id: &str,
        tags: &[String],
        replace: bool,
    ) -> Result<bool> {
        if replace {
            sqlx::query("DELETE FROM proxy_tags WHERE proxy_id = ?")
                .bind(proxy_id)
                .execute(executor)
                .await?;
        }
        let mut changed = false;
        for tag in tags {
            let clean = tag.trim().to_ascii_lowercase();
            if !clean.is_empty() {
                let res =
                    sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                        .bind(proxy_id)
                        .bind(clean)
                        .execute(executor)
                        .await?;
                if res.rows_affected() > 0 {
                    changed = true;
                }
            }
        }
        Ok(changed)
    }

    pub(super) async fn replace_or_add_tags_pool(
        &self,
        proxy_id: &str,
        tags: &[String],
        replace: bool,
    ) -> Result<bool> {
        Self::replace_or_add_tags(&self.pool, proxy_id, tags, replace).await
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
            let existing: Option<(String,)> =
                sqlx::query_as("SELECT id FROM proxies WHERE endpoint_fingerprint = ?")
                    .bind(&item.fingerprint)
                    .fetch_optional(&self.pool)
                    .await?;

            if let Some((existing_id,)) = existing {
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
                if self
                    .replace_or_add_tags_pool(&existing_id, &item.tags, false)
                    .await?
                {
                    touched = true;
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
            let (creds_enc, has_auth) =
                self.encrypt_creds(item.username.as_deref(), item.password.as_deref())?;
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

            self.replace_or_add_tags_pool(&id, &item.tags, false)
                .await?;
            imported += 1;
            proxy_ids.push(id);
        }

        if imported > 0 {
            self.record_event(
                "proxies_imported",
                None,
                None,
                None,
                &format!(
                    "Imported {imported} proxies ({updated} updated, {skipped_duplicates} duplicates)"
                ),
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
            out.push(row_to_proxy_view(
                row,
                &tags_map,
                &intel_map,
                &health_map,
                &slot_counts,
            ));
        }
        Ok(out)
    }

    pub async fn get_proxy_view(&self, proxy_id: &str) -> Result<Option<ProxyView>> {
        let row = sqlx::query(
            r#"SELECT id, label, kind, protocol, host, port, has_auth, has_rotation_url,
                      rotation_cooldown_sec, last_rotated_at, max_slots, expires_at,
                      provider_id, provider_meta_json,
                      status, notes, bytes_in, bytes_out, created_at, updated_at
               FROM proxies WHERE id = ?"#,
        )
        .bind(proxy_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };

        let tags: Vec<String> =
            sqlx::query_scalar("SELECT tag FROM proxy_tags WHERE proxy_id = ? ORDER BY tag")
                .bind(proxy_id)
                .fetch_all(&self.pool)
                .await?;
        let intel = self.load_intel_for_proxy(proxy_id).await?;
        let domain_health = self.list_domain_health_for_proxy(proxy_id).await?;
        let sc = self.load_slot_counts_for_proxy(proxy_id).await?;

        let tags_map = HashMap::from([(proxy_id.to_string(), tags)]);
        let mut intel_map = HashMap::new();
        if let Some(i) = intel {
            intel_map.insert(proxy_id.to_string(), i);
        }
        let health_map = HashMap::from([(proxy_id.to_string(), domain_health)]);
        let slot_counts = HashMap::from([(proxy_id.to_string(), sc)]);
        Ok(Some(row_to_proxy_view(
            row,
            &tags_map,
            &intel_map,
            &health_map,
            &slot_counts,
        )))
    }

    fn decode_raw_proxy_row(
        &self,
        row: sqlx::sqlite::SqliteRow,
        tags: Vec<String>,
    ) -> Result<RawProxyRecord> {
        let creds_enc: Option<String> = row.get("creds_enc");
        let credentials = match creds_enc {
            Some(enc) => Some(serde_json::from_str::<ProxyCredentials>(
                &self.vault.decrypt(&enc)?,
            )?),
            None => None,
        };
        let rot_enc: Option<String> = row.get("rotation_url_enc");
        let rotation_url = match rot_enc {
            Some(enc) => Some(self.vault.decrypt(&enc)?),
            None => None,
        };
        Ok(RawProxyRecord {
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
        })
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
        let tags: Vec<String> =
            sqlx::query_scalar("SELECT tag FROM proxy_tags WHERE proxy_id = ? ORDER BY tag")
                .bind(proxy_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(Some(self.decode_raw_proxy_row(row, tags)?))
    }

    pub async fn list_all_raw_proxies(&self) -> Result<Vec<RawProxyRecord>> {
        let rows = sqlx::query(
            r#"SELECT id, label, kind, protocol, host, port, creds_enc, rotation_url_enc,
                      rotation_cooldown_sec, last_rotated_at, max_slots, expires_at, status
               FROM proxies"#,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut tags_map = self.load_all_tags().await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.get("id");
            let tags = tags_map.remove(&id).unwrap_or_default();
            out.push(self.decode_raw_proxy_row(row, tags)?);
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
        let mut tx = self.pool.begin().await?;
        let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM proxies WHERE id = ?")
            .bind(proxy_id)
            .fetch_optional(&mut *tx)
            .await?;
        if exists.is_none() {
            return Ok(false);
        }

        let now = Utc::now().to_rfc3339();
        let mut qb: QueryBuilder<'_, Sqlite> =
            QueryBuilder::new("UPDATE proxies SET updated_at = ");
        qb.push_bind(&now);
        if let Some(label) = patch.label {
            qb.push(", label = ").push_bind(label);
        }
        if let Some(kind) = patch.kind {
            qb.push(", kind = ").push_bind(kind.as_str().to_string());
        }
        if let Some(max_slots) = patch.max_slots {
            qb.push(", max_slots = ").push_bind(max_slots.max(1));
        }
        if let Some(expires_at) = patch.expires_at {
            qb.push(", expires_at = ")
                .push_bind(expires_at.map(|d| d.to_rfc3339()));
        }
        if let Some(status) = patch.status {
            qb.push(", status = ")
                .push_bind(status.as_str().to_string());
        }
        if let Some(notes) = patch.notes {
            qb.push(", notes = ").push_bind(notes);
        }
        if let Some(cooldown) = patch.rotation_cooldown_sec {
            qb.push(", rotation_cooldown_sec = ")
                .push_bind(cooldown.max(5));
        }
        if let Some(rot_opt) = patch.rotation_url {
            match rot_opt {
                Some(url) if !url.trim().is_empty() => {
                    let enc = self.vault.encrypt(url.trim())?;
                    qb.push(", rotation_url_enc = ")
                        .push_bind(enc)
                        .push(", has_rotation_url = 1");
                }
                _ => {
                    qb.push(", rotation_url_enc = NULL, has_rotation_url = 0");
                }
            }
        }
        qb.push(" WHERE id = ").push_bind(proxy_id);
        qb.build().execute(&mut *tx).await?;

        if let Some(tags) = patch.tags {
            sqlx::query("DELETE FROM proxy_tags WHERE proxy_id = ?")
                .bind(proxy_id)
                .execute(&mut *tx)
                .await?;
            for tag in tags {
                let clean = tag.trim().to_ascii_lowercase();
                if !clean.is_empty() {
                    sqlx::query("INSERT OR IGNORE INTO proxy_tags (proxy_id, tag) VALUES (?, ?)")
                        .bind(proxy_id)
                        .bind(clean)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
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

    pub async fn add_proxy_traffic(
        &self,
        proxy_id: &str,
        bytes_in: u64,
        bytes_out: u64,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE proxies SET bytes_in = bytes_in + ?, bytes_out = bytes_out + ? WHERE id = ?",
        )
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
            map.insert(pid, row_to_intel(&r));
        }
        Ok(map)
    }

    async fn load_intel_for_proxy(&self, proxy_id: &str) -> Result<Option<ProxyIntelView>> {
        let row = sqlx::query(
            r#"SELECT proxy_id, exit_ip, country_code, country_name, city, asn, asn_org,
                      ip_type, fraud_score, blocklist_hits_json, ping_ms, connect_ms,
                      dns_ok, last_error, checked_at
               FROM proxy_intel WHERE proxy_id = ?"#,
        )
        .bind(proxy_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| row_to_intel(&r)))
    }

    async fn load_all_domain_health(&self) -> Result<HashMap<String, Vec<DomainHealthView>>> {
        let all = self.list_all_domain_health_flat().await?;
        let mut map: HashMap<String, Vec<DomainHealthView>> = HashMap::new();
        for item in all {
            map.entry(item.proxy_id.clone()).or_default().push(item);
        }
        Ok(map)
    }

    pub(super) async fn load_proxy_slot_counts(&self) -> Result<HashMap<String, ProxySlotCounts>> {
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
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let total: i64 = r.get("total_cnt");
                let account: i64 = r.get("account_cnt");
                (
                    r.get("proxy_id"),
                    ProxySlotCounts {
                        total,
                        account,
                        aux: (total - account).max(0),
                    },
                )
            })
            .collect())
    }

    async fn load_slot_counts_for_proxy(&self, proxy_id: &str) -> Result<ProxySlotCounts> {
        let row = sqlx::query(
            r#"SELECT COUNT(DISTINCT slot_id) AS total_cnt,
                      COUNT(DISTINCT CASE WHEN is_account = 1 THEN slot_id END) AS account_cnt
               FROM (
                   SELECT id AS slot_id,
                          CASE WHEN isolation_mode != 'shared_readonly' THEN 1 ELSE 0 END AS is_account
                   FROM slots WHERE primary_proxy_id = ?
                   UNION ALL
                   SELECT slot_id, 0 AS is_account FROM slot_domain_overrides WHERE proxy_id = ?
               )"#,
        )
        .bind(proxy_id)
        .bind(proxy_id)
        .fetch_one(&self.pool)
        .await?;
        let total: i64 = row.get("total_cnt");
        let account: i64 = row.get("account_cnt");
        Ok(ProxySlotCounts {
            total,
            account,
            aux: (total - account).max(0),
        })
    }

    pub async fn list_all_tags_distinct(&self) -> Result<Vec<String>> {
        let tags: Vec<String> =
            sqlx::query_scalar("SELECT DISTINCT tag FROM proxy_tags ORDER BY tag")
                .fetch_all(&self.pool)
                .await?;
        Ok(tags)
    }
}

fn row_to_intel(r: &sqlx::sqlite::SqliteRow) -> ProxyIntelView {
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
    }
}

fn row_to_proxy_view(
    row: sqlx::sqlite::SqliteRow,
    tags_map: &HashMap<String, Vec<String>>,
    intel_map: &HashMap<String, ProxyIntelView>,
    health_map: &HashMap<String, Vec<DomainHealthView>>,
    slot_counts: &HashMap<String, ProxySlotCounts>,
) -> ProxyView {
    let id: String = row.get("id");
    let provider_id: Option<String> = row.get("provider_id");
    let meta_raw: String = row.get("provider_meta_json");
    let provider_meta = parse_provider_meta(&meta_raw, provider_id.is_some());
    let sc = slot_counts.get(&id).copied().unwrap_or_default();
    ProxyView {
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
        active_slots_count: sc.total,
        account_slots_count: sc.account,
        aux_slots_count: sc.aux,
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
    }
}
