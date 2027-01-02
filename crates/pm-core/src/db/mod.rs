mod alerts;
mod providers;
mod proxies;
mod slots;

pub use alerts::AlertInput;
pub use providers::{ProviderConfigSecret, ProviderProxySyncItem, ProviderSyncReport};
pub use proxies::{BulkImportReport, ProxyPatch, RawProxyRecord};
pub use slots::{CreateProjectInput, DomainHealthUpdate, InsertSlotParams, ProjectPatch};

use crate::crypto::SecretVault;
use crate::models::ProxyProviderMeta;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::path::Path;
use std::str::FromStr;

#[derive(Clone)]
pub struct Store {
    pub pool: SqlitePool,
    pub vault: SecretVault,
    pub proxy_listen_display: String,
    pub(crate) recovery_streaks: crate::health::RecoveryTracker,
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
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;
        run_migrations(&pool).await?;
        Self::from_pool(pool, vault, "127.0.0.1:1080".to_string()).await
    }

    async fn from_pool(
        pool: SqlitePool,
        vault: SecretVault,
        proxy_listen_display: String,
    ) -> Result<Self> {
        let store = Self {
            pool,
            vault,
            proxy_listen_display,
            recovery_streaks: Default::default(),
        };
        store.ensure_default_project().await?;
        Ok(store)
    }

    pub async fn health_ping(&self) -> Result<()> {
        let _: (i64,) = sqlx::query_as("SELECT 1").fetch_one(&self.pool).await?;
        Ok(())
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
}

pub(super) fn parse_provider_meta(raw: &str, has_provider: bool) -> Option<ProxyProviderMeta> {
    if !has_provider && (raw.is_empty() || raw == "{}") {
        return None;
    }
    let meta: ProxyProviderMeta = serde_json::from_str(raw)
        .map_err(|e| tracing::warn!(error = %e, "invalid provider_meta_json in SQLite"))
        .ok()?;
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

pub(super) fn parse_str_vec(raw: String) -> Vec<String> {
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "invalid JSON string array in SQLite");
        Vec::new()
    })
}

pub(crate) fn parse_dt(raw: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|e| {
            tracing::warn!(raw = %raw, error = %e, "invalid RFC3339 timestamp in SQLite");
            Utc::now()
        })
}

pub(super) fn parse_opt_dt(raw: Option<String>) -> Option<DateTime<Utc>> {
    raw.and_then(|s| {
        DateTime::parse_from_rfc3339(&s)
            .map_err(|e| tracing::warn!(raw = %s, error = %e, "invalid optional RFC3339 timestamp in SQLite"))
            .ok()
    })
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
    use crate::models::{AlertSeverity, ProxyKind, ProxyProtocol};
    use crate::parser::parse_bulk_proxies;

    #[tokio::test]
    async fn provider_crud_and_sync_links_existing_manual_proxies() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([7u8; 32]))
            .await
            .unwrap();

        let parsed = parse_bulk_proxies(
            "http://u1:p1@198.51.100.10:41000 #my-tag",
            ProxyProtocol::Http,
            ProxyKind::StaticIsp,
            &[],
        );
        store.import_proxies(&parsed.parsed, 4, None).await.unwrap();

        let prov = store
            .upsert_provider(
                "ShardX",
                "shardx",
                Some("sk_test_secret_123"),
                ProxyProtocol::Http,
                true,
            )
            .await
            .unwrap();
        assert!(prov.has_credentials);
        assert!(prov.sync_enabled);
        let secret = store.get_provider_secret(&prov.id).await.unwrap().unwrap();
        assert_eq!(secret.api_key, "sk_test_secret_123");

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
                &std::collections::HashSet::new(),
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
            linked
                .provider_meta
                .as_ref()
                .and_then(|m| m.p0f_signature.as_deref()),
            Some("win11")
        );
    }

    #[tokio::test]
    async fn alert_dedup_respects_ack_snooze_and_auto_resolves() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([9u8; 32]))
            .await
            .unwrap();

        let (id1, created1) = store
            .create_alert_dedup(
                AlertInput::new("low_balance", AlertSeverity::Warning, "low $1")
                    .with_domain("shardx"),
            )
            .await
            .unwrap();
        assert!(created1);

        let (id2, created2) = store
            .create_alert_dedup(
                AlertInput::new("low_balance", AlertSeverity::Warning, "low $1")
                    .with_domain("shardx"),
            )
            .await
            .unwrap();
        assert!(!created2);
        assert_eq!(id1, id2);

        store.acknowledge_alert(&id1).await.unwrap();
        let (_, created3) = store
            .create_alert_dedup(
                AlertInput::new("low_balance", AlertSeverity::Warning, "low $1")
                    .with_domain("shardx"),
            )
            .await
            .unwrap();
        assert!(!created3);
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 0);

        let (_, created4) = store
            .create_alert_dedup(
                AlertInput::new("low_balance", AlertSeverity::Warning, "low $5")
                    .with_domain("shardx"),
            )
            .await
            .unwrap();
        assert!(created4);
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 1);
        store
            .resolve_alerts_by_kind("low_balance", Some("shardx"))
            .await
            .unwrap();
        assert_eq!(store.list_alerts(true).await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn alert_i18n_metadata_updates_in_place_and_app_settings_persist() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([11u8; 32]))
            .await
            .unwrap();

        let (id1, created1) = store
            .create_alert_dedup(
                AlertInput::new(
                    "low_balance",
                    AlertSeverity::Warning,
                    "ShardX (a@b.com): balance $1.00 is below upcoming 72h renewals ($5.00)",
                )
                .with_domain("shardx")
                .with_i18n(
                    "alert.low_balance_shardx",
                    serde_json::json!({ "email": "a@b.com", "balance": "1.00", "required": "5.00" }),
                ),
            )
            .await
            .unwrap();
        assert!(created1);

        let (id2, created2) = store
            .create_alert_dedup(
                AlertInput::new(
                    "low_balance",
                    AlertSeverity::Critical,
                    "ShardX (a@b.com): balance $0.50 is below upcoming 72h renewals ($5.00)",
                )
                .with_domain("shardx")
                .with_i18n(
                    "alert.low_balance_shardx",
                    serde_json::json!({ "email": "a@b.com", "balance": "0.50", "required": "5.00" }),
                ),
            )
            .await
            .unwrap();
        assert!(!created2);
        assert_eq!(id1, id2);

        let alerts = store.list_alerts(true).await.unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Critical);
        assert_eq!(
            alerts[0].message_code.as_deref(),
            Some("alert.low_balance_shardx")
        );
        assert_eq!(
            alerts[0]
                .message_params
                .as_ref()
                .and_then(|v| v.get("balance"))
                .and_then(|v| v.as_str()),
            Some("0.50")
        );

        assert_eq!(store.get_app_setting("locale").await.unwrap(), None);
        store.set_app_setting("locale", "ru").await.unwrap();
        assert_eq!(
            store.get_app_setting("locale").await.unwrap().as_deref(),
            Some("ru")
        );
        store.set_app_setting("locale", "en").await.unwrap();
        assert_eq!(
            store.get_app_setting("locale").await.unwrap().as_deref(),
            Some("en")
        );
    }

    #[tokio::test]
    async fn upsert_provider_refuses_to_wipe_key_on_decrypt_failure() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([17u8; 32]))
            .await
            .unwrap();
        let prov = store
            .upsert_provider("ShardX", "shardx", Some("sk_keep_me"), ProxyProtocol::Http, true)
            .await
            .unwrap();
        sqlx::query("UPDATE providers SET config_enc = 'corrupted-ciphertext' WHERE id = ?")
            .bind(&prov.id)
            .execute(&store.pool)
            .await
            .unwrap();

        let res = store
            .upsert_provider("ShardX", "shardx", None, ProxyProtocol::Socks5, false)
            .await;
        assert!(res.is_err(), "decrypt failure must return Err instead of wiping config_enc");

        let (still_present,): (Option<String>,) =
            sqlx::query_as("SELECT config_enc FROM providers WHERE id = ?")
                .bind(&prov.id)
                .fetch_one(&store.pool)
                .await
                .unwrap();
        assert_eq!(still_present.as_deref(), Some("corrupted-ciphertext"));
    }

    #[tokio::test]
    async fn get_slot_returns_error_on_corrupt_token_ciphertext() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([19u8; 32]))
            .await
            .unwrap();
        let proj = store.get_project_by_slug("default").await.unwrap().unwrap();
        let slot_id = store
            .insert_slot(InsertSlotParams {
                project_id: &proj.id,
                project_slug: &proj.slug,
                external_identity_id: "acct-corrupt",
                label: "Corrupt",
                required_tags: &[],
                target_domains: &[],
                isolation_mode: crate::models::IsolationMode::SharedByDomain,
                failover_mode: crate::models::FailoverMode::PerDomain,
                max_accounts_override: None,
                primary_proxy_id: None,
                pinned: false,
            })
            .await
            .unwrap();
        sqlx::query("UPDATE slots SET token_enc = 'not-valid-aes-gcm' WHERE id = ?")
            .bind(&slot_id)
            .execute(&store.pool)
            .await
            .unwrap();

        assert!(store.get_slot(&slot_id).await.is_err());
        assert!(store.list_slots().await.is_err());
    }

    #[tokio::test]
    async fn update_order_auto_renewal_meta_preserves_corrupt_json() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([21u8; 32]))
            .await
            .unwrap();
        let prov = store
            .upsert_provider("ShardX", "shardx", Some("sk_meta"), ProxyProtocol::Http, true)
            .await
            .unwrap();
        let parsed = parse_bulk_proxies("http://u:p@198.51.100.40:41000", ProxyProtocol::Http, ProxyKind::StaticIsp, &[]);
        let rep = store.import_proxies(&parsed.parsed, 4, None).await.unwrap();
        let pid = &rep.proxy_ids[0];
        sqlx::query(
            "UPDATE proxies SET provider_id = ?, provider_order_id = 55, provider_meta_json = '{broken' WHERE id = ?",
        )
        .bind(&prov.id)
        .bind(pid)
        .execute(&store.pool)
        .await
        .unwrap();

        store
            .update_order_auto_renewal_meta(&prov.id, 55, false)
            .await
            .unwrap();

        let (meta_after,): (String,) =
            sqlx::query_as("SELECT provider_meta_json FROM proxies WHERE id = ?")
                .bind(pid)
                .fetch_one(&store.pool)
                .await
                .unwrap();
        assert_eq!(meta_after, "{broken");
    }

    #[tokio::test]
    async fn sync_provider_proxies_skips_expiring_incomplete_orders() {
        let store = Store::connect_in_memory(SecretVault::from_bytes([23u8; 32]))
            .await
            .unwrap();
        let prov = store
            .upsert_provider("ShardX", "shardx", Some("sk_inc"), ProxyProtocol::Http, true)
            .await
            .unwrap();
        let item = ProviderProxySyncItem {
            protocol: ProxyProtocol::Http,
            kind: ProxyKind::StaticIsp,
            host: "198.51.100.77".into(),
            port: 41000,
            alt_port: None,
            username: Some("u".into()),
            password: Some("p".into()),
            expires_at: None,
            order_id: Some(42),
            label: "198.51.100.77:41000".into(),
            tags: vec!["shardx".into()],
            meta: ProxyProviderMeta {
                order_id: Some(42),
                provider_kind: Some("shardx".into()),
                ..Default::default()
            },
        };
        store
            .sync_provider_proxies(&prov.id, &[item], 4, &std::collections::HashSet::new())
            .await
            .unwrap();

        let incomplete = std::collections::HashSet::from([42i64]);
        let rep = store
            .sync_provider_proxies(&prov.id, &[], 4, &incomplete)
            .await
            .unwrap();
        assert_eq!(rep.expired, 0);
        let proxies = store.list_proxies().await.unwrap();
        assert_eq!(proxies[0].status, crate::models::ProxyStatus::Active);

        // Corrupt provider_meta_json must also survive sync untouched (F-03).
        let pid = &proxies[0].id;
        sqlx::query("UPDATE proxies SET provider_meta_json = '{corrupt' WHERE id = ?")
            .bind(pid)
            .execute(&store.pool)
            .await
            .unwrap();
        store
            .sync_provider_proxies(
                &prov.id,
                &[ProviderProxySyncItem {
                    protocol: ProxyProtocol::Http,
                    kind: ProxyKind::StaticIsp,
                    host: "198.51.100.77".into(),
                    port: 41000,
                    alt_port: None,
                    username: Some("u".into()),
                    password: Some("p".into()),
                    expires_at: None,
                    order_id: Some(42),
                    label: "198.51.100.77:41000".into(),
                    tags: vec!["shardx".into()],
                    meta: ProxyProviderMeta {
                        order_id: Some(42),
                        provider_kind: Some("shardx".into()),
                        del_np: false,
                        ..Default::default()
                    },
                }],
                4,
                &std::collections::HashSet::new(),
            )
            .await
            .unwrap();
        let (raw_meta,): (String,) =
            sqlx::query_as("SELECT provider_meta_json FROM proxies WHERE id = ?")
                .bind(pid)
                .fetch_one(&store.pool)
                .await
                .unwrap();
        assert_eq!(raw_meta, "{corrupt");
    }
}
