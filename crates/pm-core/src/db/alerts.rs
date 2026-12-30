use super::{Store, parse_dt};
use crate::models::{AlertSeverity, AlertView, EventLogEntry, normalize_domain_key};
use anyhow::Result;
use chrono::Utc;
use sqlx::Row;

pub struct AlertInput<'a> {
    pub kind: &'a str,
    pub severity: AlertSeverity,
    pub proxy_id: Option<&'a str>,
    pub slot_id: Option<&'a str>,
    pub domain_key: Option<&'a str>,
    pub message: &'a str,
    pub message_code: Option<&'a str>,
    pub message_params: Option<serde_json::Value>,
    pub snooze_hours: i64,
}

impl<'a> AlertInput<'a> {
    pub fn new(kind: &'a str, severity: AlertSeverity, message: &'a str) -> Self {
        Self {
            kind,
            severity,
            proxy_id: None,
            slot_id: None,
            domain_key: None,
            message,
            message_code: None,
            message_params: None,
            snooze_hours: 24,
        }
    }

    pub fn with_proxy(mut self, proxy_id: &'a str) -> Self {
        self.proxy_id = Some(proxy_id);
        self
    }

    pub fn with_slot(mut self, slot_id: &'a str) -> Self {
        self.slot_id = Some(slot_id);
        self
    }

    pub fn with_slot_opt(mut self, slot_id: Option<&'a str>) -> Self {
        self.slot_id = slot_id;
        self
    }

    pub fn with_domain(mut self, domain_key: &'a str) -> Self {
        self.domain_key = Some(domain_key);
        self
    }

    pub fn with_i18n(mut self, code: &'a str, params: serde_json::Value) -> Self {
        self.message_code = Some(code);
        self.message_params = Some(params);
        self
    }
}

impl Store {
    pub async fn create_alert_i18n(&self, input: AlertInput<'_>) -> Result<String> {
        let (id, _) = self.create_alert_dedup(input).await?;
        Ok(id)
    }

    /// Creates an alert with smart anti-spam protection:
    /// - If an unacknowledged alert with the same `(kind, proxy_id, slot_id, domain_key)` exists,
    ///   updates its message in-place and returns `(id, false)` (no duplicate row, no toast spam).
    /// - If the user already acknowledged an identical alert within `snooze_hours`, respects the Ack
    ///   and returns `(id, false)` without reopening it.
    pub async fn create_alert_dedup(&self, input: AlertInput<'_>) -> Result<(String, bool)> {
        let params_json = input.message_params.as_ref().and_then(|v| {
            serde_json::to_string(v)
                .map_err(|e| tracing::warn!(kind = %input.kind, error = %e, "failed to serialize alert params"))
                .ok()
        });

        let existing_open: Option<(String,)> = sqlx::query_as(
            r#"SELECT id FROM alerts
               WHERE kind = ? AND acknowledged = 0
                 AND COALESCE(proxy_id, '') = COALESCE(?, '')
                 AND COALESCE(slot_id, '') = COALESCE(?, '')
                 AND COALESCE(domain_key, '') = COALESCE(?, '')
               LIMIT 1"#,
        )
        .bind(input.kind)
        .bind(input.proxy_id)
        .bind(input.slot_id)
        .bind(input.domain_key)
        .fetch_optional(&self.pool)
        .await?;

        if let Some((id,)) = existing_open {
            sqlx::query(
                "UPDATE alerts SET message = ?, severity = ?, message_code = ?, message_params_json = ? WHERE id = ?",
            )
            .bind(input.message)
            .bind(input.severity.as_str())
            .bind(input.message_code)
            .bind(params_json.as_deref())
            .bind(&id)
            .execute(&self.pool)
            .await?;
            return Ok((id, false));
        }

        if input.snooze_hours > 0 {
            let cutoff = (Utc::now() - chrono::Duration::hours(input.snooze_hours)).to_rfc3339();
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
            .bind(input.kind)
            .bind(input.proxy_id)
            .bind(input.slot_id)
            .bind(input.domain_key)
            .bind(input.message)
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
        .bind(input.kind)
        .bind(input.severity.as_str())
        .bind(input.proxy_id)
        .bind(input.slot_id)
        .bind(input.domain_key)
        .bind(input.message)
        .bind(input.message_code)
        .bind(params_json.as_deref())
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok((id, true))
    }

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
                let message_params = params_raw.as_deref().and_then(|s| {
                    serde_json::from_str::<serde_json::Value>(s)
                        .map_err(|e| tracing::warn!(error = %e, "invalid alert message_params_json in SQLite"))
                        .ok()
                });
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

    pub async fn resolve_proxy_domain_alerts(
        &self,
        proxy_id: &str,
        domain_key: &str,
    ) -> Result<u64> {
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
}
