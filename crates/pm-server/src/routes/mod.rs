mod providers;
mod proxies;
mod slots;

use crate::state::AppState;
use crate::tray_i18n::{TrayLocale, api_error_ru, release_title_ru};
use crate::ui_embed::serve_ui;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{Method, StatusCode, Uri, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, patch, post},
};
use pm_checker::intel::FeedsStatus;
use pm_core::models::TelemetryEventInput;
use serde::Deserialize;
use std::convert::Infallible;
use std::time::{Duration, Instant};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::{AllowOrigin, CorsLayer};

const APP_NAME: &str = "proxy-manager";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: &str = env!("PM_GIT_SHA");
const BUILT_AT: &str = env!("PM_BUILT_AT");
const CONTRACT_VERSION: u32 = 1;
const EMBEDDED_CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
const RELEASES_CACHE_TTL: Duration = Duration::from_secs(900);

#[derive(Debug)]
pub struct ApiError {
    pub(super) status: StatusCode,
    pub(super) message: String,
    pub(super) code: Option<&'static str>,
    pub(super) params: Option<serde_json::Value>,
}

impl ApiError {
    pub(super) fn coded(
        status: StatusCode,
        code: &'static str,
        message: impl Into<String>,
        params: Option<serde_json::Value>,
    ) -> Self {
        Self {
            status,
            message: message.into(),
            code: Some(code),
            params,
        }
    }
}

pub(super) fn scrub_secrets(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;

    while let Some(scheme_pos) = rest.find("://") {
        let after_scheme = scheme_pos + 3;
        out.push_str(&rest[..after_scheme]);
        let tail = &rest[after_scheme..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>' | ','))
            .unwrap_or(tail.len());
        let segment = &tail[..end];
        if let Some(at_pos) = segment.rfind('@') {
            out.push_str("***@");
            out.push_str(&segment[at_pos + 1..]);
        } else {
            out.push_str(segment);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);

    for marker in ["Bearer ", "bearer ", "api_key=", "password=", "token="] {
        let mut search_from = 0usize;
        while let Some(rel_pos) = out[search_from..].find(marker) {
            let pos = search_from + rel_pos;
            let val_start = pos + marker.len();
            let tail = &out[val_start..];
            let val_end = tail
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | ';'))
                .unwrap_or(tail.len());
            if &tail[..val_end] == "***" {
                search_from = val_start + 3;
                continue;
            }
            out.replace_range(val_start..val_start + val_end, "***");
            search_from = val_start + 3;
        }
    }

    let first_line = out.lines().next().unwrap_or("").trim();
    if first_line.chars().count() > 240 {
        let prefix: String = first_line.chars().take(240).collect();
        format!("{prefix}...")
    } else {
        first_line.to_string()
    }
}

fn scrub_json_value(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(s) => serde_json::Value::String(scrub_secrets(&s)),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(scrub_json_value).collect())
        }
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, scrub_json_value(v)))
                .collect(),
        ),
        other => other,
    }
}

fn is_allowed_loopback_origin(origin: &axum::http::HeaderValue) -> bool {
    let Ok(raw) = origin.to_str() else {
        return false;
    };
    let Ok(uri) = raw.parse::<Uri>() else {
        return false;
    };
    matches!(uri.scheme_str(), Some("http" | "https"))
        && matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]" | "::1"))
}

fn default_error_code(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "HTTP_400",
        401 => "HTTP_401",
        403 => "HTTP_403",
        404 => "HTTP_404",
        409 => "HTTP_409",
        422 => "HTTP_422",
        429 => "HTTP_429",
        502 => "HTTP_502",
        503 => "HTTP_503",
        504 => "HTTP_504",
        _ => "HTTP_500",
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status_code = self.status.as_u16();
        let sanitized = scrub_secrets(&self.message);
        let code = self.code.unwrap_or_else(|| default_error_code(self.status));
        let (message_ru, action_hint_ru) = api_error_ru(self.code, status_code);
        let severity = match status_code {
            404 | 409 | 422 => "warning",
            _ => "error",
        };
        let retryable = matches!(status_code, 408 | 429 | 502..=504);

        let mut body = serde_json::Map::new();
        body.insert("ok".into(), serde_json::Value::Bool(false));
        body.insert("error".into(), serde_json::Value::String(sanitized.clone()));
        body.insert("error_code".into(), serde_json::Value::String(code.into()));
        body.insert(
            "error_severity".into(),
            serde_json::Value::String(severity.into()),
        );
        body.insert(
            "message_ru".into(),
            serde_json::Value::String(message_ru.into()),
        );
        if let Some(hint) = action_hint_ru {
            body.insert(
                "action_hint_ru".into(),
                serde_json::Value::String(hint.into()),
            );
        }
        body.insert("retryable".into(), serde_json::Value::Bool(retryable));
        body.insert(
            "technical_detail".into(),
            serde_json::Value::String(sanitized),
        );
        if let Some(params) = self.params {
            body.insert("error_params".into(), scrub_json_value(params));
        }
        (self.status, Json(serde_json::Value::Object(body))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: err.to_string(),
            code: None,
            params: None,
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/summary", get(get_summary))
        .route("/events", get(sse_events))
        .route("/activity", get(get_activity))
        .route("/tags", get(get_tags))
        .route("/proxies", get(proxies::list_proxies))
        .route("/proxies/import", post(proxies::import_proxies))
        .route("/proxies/check", post(proxies::check_proxies))
        .route(
            "/proxies/{id}",
            patch(proxies::patch_proxy).delete(proxies::delete_proxy),
        )
        .route("/proxies/{id}/reveal", post(proxies::reveal_proxy))
        .route("/proxies/{id}/rotate", post(proxies::rotate_proxy))
        .route("/proxies/{id}/swap-all", post(proxies::swap_all_on_proxy))
        .route(
            "/proxies/{id}/domains/{domain}/ban",
            post(proxies::ban_proxy_domain),
        )
        .route(
            "/proxies/{id}/domains/{domain}/unban",
            post(proxies::unban_proxy_domain),
        )
        .route(
            "/proxies/{id}/shardx/del-np",
            post(providers::shardx_proxy_del_np),
        )
        .route(
            "/proxies/{id}/shardx/signature",
            post(providers::shardx_proxy_signature),
        )
        .route("/providers", get(providers::list_providers))
        .route("/providers/shardx", post(providers::upsert_shardx_provider))
        .route("/providers/{id}", delete(providers::delete_provider))
        .route("/providers/{id}/sync", post(providers::sync_provider))
        .route(
            "/providers/{id}/shardx/orders/{order_id}/auto-renewal",
            post(providers::shardx_order_auto_renewal),
        )
        .route(
            "/providers/{id}/shardx/orders/{order_id}/renew",
            post(providers::shardx_order_renew),
        )
        .route(
            "/projects",
            get(slots::list_projects).post(slots::create_project),
        )
        .route("/projects/{slug}", patch(slots::patch_project))
        .route("/slots", get(slots::list_slots))
        .route("/slots/ensure", post(slots::ensure_slot))
        .route("/slots/{id}", delete(slots::delete_slot))
        .route("/slots/{id}/swap", post(slots::swap_slot))
        .route("/slots/{id}/lease", post(slots::lease_slot_direct))
        .route("/rebalance/plan", post(slots::rebalance_plan))
        .route("/rebalance/apply", post(slots::rebalance_apply))
        .route("/telemetry/events", post(ingest_telemetry))
        .route("/telemetry/endpoints", get(list_endpoint_metrics))
        .route("/alerts", get(list_alerts))
        .route("/alerts/ack-all", post(ack_all_alerts))
        .route("/alerts/{id}/ack", post(ack_alert))
        .route("/feeds/status", get(get_feeds_status))
        .route("/feeds/refresh", post(refresh_feeds))
        .route("/settings/locale", get(get_locale).put(put_locale));

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            is_allowed_loopback_origin(origin)
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT, header::AUTHORIZATION]);

    Router::new()
        .route("/healthz", get(healthz))
        .route("/health", get(api_health))
        .route("/api/health", get(api_health))
        .route("/api/version", get(api_version))
        .route("/api/releases/latest", get(api_releases_latest))
        .nest("/api/v1", api)
        .fallback(serve_ui)
        .layer(cors)
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "proxy_bind": state.proxy_bind_display,
        "snapshot_version": state.snapshot.load().version,
        "active_tunnels": state.registry.active_count(),
    }))
}

async fn api_health(State(state): State<AppState>) -> (StatusCode, Json<serde_json::Value>) {
    let db_ok = state.store.health_ping().await.is_ok();
    let feeds = state.checker.intel.status();
    let feeds_loaded = feeds.ipsum_entries > 0 || feeds.vpn_cidrs > 0 || feeds.datacenter_cidrs > 0;

    let (http_status, status_str, ok) = if !db_ok {
        (StatusCode::SERVICE_UNAVAILABLE, "unhealthy", false)
    } else if !feeds_loaded {
        (StatusCode::OK, "degraded", true)
    } else {
        (StatusCode::OK, "healthy", true)
    };

    (
        http_status,
        Json(serde_json::json!({
            "ok": ok,
            "status": status_str,
            "service": APP_NAME,
            "version": APP_VERSION,
            "uptime_sec": state.started_at.elapsed().as_secs(),
            "checks": {
                "db": if db_ok { "ok" } else { "error" },
                "dataplane": "ok",
                "feeds": if feeds_loaded { "ok" } else { "degraded" },
            }
        })),
    )
}

async fn api_version() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "app": APP_NAME,
        "version": APP_VERSION,
        "git_sha": GIT_SHA,
        "built_at": BUILT_AT,
        "contract_version": CONTRACT_VERSION,
        "modules": {
            "server": APP_VERSION,
            "ui": APP_VERSION,
        }
    }))
}

fn parse_latest_changelog_notes() -> (Vec<String>, Vec<String>, String) {
    let mut notes_ru = Vec::new();
    let mut notes_en = Vec::new();
    let mut tech = Vec::new();
    let mut in_latest = false;
    let mut section = 0u8;

    for raw in EMBEDDED_CHANGELOG.lines() {
        let line = raw.trim();
        if line.starts_with("## [") {
            if in_latest {
                break;
            }
            in_latest = true;
            section = 0;
            continue;
        }
        if !in_latest {
            continue;
        }
        if line.starts_with("### ") {
            section = if line.contains("(RU)") {
                1
            } else if line.contains("(EN)") {
                2
            } else {
                3
            };
            continue;
        }
        if let Some(item) = line.strip_prefix("- ") {
            let clean = item.trim().to_string();
            if clean.is_empty() {
                continue;
            }
            match section {
                1 => notes_ru.push(clean),
                2 => notes_en.push(clean),
                3 => tech.push(clean),
                _ => {}
            }
        }
    }

    let technical_notes = if tech.is_empty() {
        format!("commit {GIT_SHA} · contract v{CONTRACT_VERSION}")
    } else {
        format!("commit {GIT_SHA} · {}", tech.join(" · "))
    };
    (notes_ru, notes_en, technical_notes)
}

fn build_local_release_manifest() -> serde_json::Value {
    let (notes_ru, notes_en, technical_notes) = parse_latest_changelog_notes();
    serde_json::json!({
        "app": APP_NAME,
        "version": APP_VERSION,
        "published_at": BUILT_AT,
        "urgency": "normal",
        "min_supported_version": APP_VERSION,
        "title_ru": release_title_ru(APP_VERSION),
        "title_en": format!("Update {APP_VERSION}"),
        "release_notes_ru": notes_ru,
        "release_notes_en": notes_en,
        "technical_notes": technical_notes,
        "platforms": {}
    })
}

async fn api_releases_latest(State(state): State<AppState>) -> Json<serde_json::Value> {
    if let Some(url) = state.releases_url.as_deref() {
        {
            let guard = state.cached_release.read().await;
            if let Some((fetched_at, payload)) = guard.as_ref()
                && fetched_at.elapsed() < RELEASES_CACHE_TTL
            {
                return Json(payload.clone());
            }
        }

        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            && let Ok(resp) = client.get(url).send().await
            && resp.status().is_success()
            && let Ok(payload) = resp.json::<serde_json::Value>().await
            && payload.get("version").and_then(|v| v.as_str()).is_some()
        {
            let mut guard = state.cached_release.write().await;
            *guard = Some((Instant::now(), payload.clone()));
            return Json(payload);
        }
    }

    Json(build_local_release_manifest())
}

async fn get_summary(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let summary = state.compute_summary().await?;
    let feeds = state.checker.intel.status();
    Ok(Json(serde_json::json!({
        "summary": summary,
        "feeds": feeds,
        "proxy_bind": state.proxy_bind_display,
        "ui_url": state.ui_url,
        "locale": state.current_locale().as_code(),
    })))
}

async fn sse_events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.sse_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(payload) => serde_json::to_string(&payload)
            .ok()
            .map(|json| Ok(Event::default().data(json))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct ActivityQuery {
    #[serde(default = "default_activity_limit")]
    limit: i64,
}
fn default_activity_limit() -> i64 {
    100
}

async fn get_activity(
    State(state): State<AppState>,
    Query(q): Query<ActivityQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let events = state.store.list_events(q.limit).await?;
    Ok(Json(serde_json::json!({ "events": events })))
}

async fn get_tags(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let tags = state.store.list_all_tags_distinct().await?;
    Ok(Json(serde_json::json!({ "tags": tags })))
}

#[derive(Deserialize)]
struct TelemetryBatchReq {
    events: Vec<TelemetryEventInput>,
}

async fn ingest_telemetry(
    State(state): State<AppState>,
    Json(req): Json<TelemetryBatchReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let total = req.events.len();
    let valid: Vec<TelemetryEventInput> = req
        .events
        .into_iter()
        .filter(|ev| ev.status_code.is_some())
        .collect();
    let accepted = valid.len();
    let skipped = total.saturating_sub(accepted);

    if accepted == 0 {
        return Ok(Json(serde_json::json!({
            "processed": 0,
            "accepted": 0,
            "skipped": skipped,
            "dropped": 0,
        })));
    }

    match state.telemetry_tx.try_send(valid) {
        Ok(()) => Ok(Json(serde_json::json!({
            "processed": accepted,
            "accepted": accepted,
            "skipped": skipped,
            "dropped": 0,
        }))),
        Err(tokio::sync::mpsc::error::TrySendError::Full(batch)) => Ok(Json(serde_json::json!({
            "processed": 0,
            "accepted": 0,
            "skipped": skipped,
            "dropped": batch.len(),
        }))),
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => Err(ApiError::coded(
            StatusCode::SERVICE_UNAVAILABLE,
            "err.telemetry_shutting_down",
            "telemetry worker shutting down",
            None,
        )),
    }
}

#[derive(Deserialize)]
struct EndpointMetricsQuery {
    proxy_id: Option<String>,
    domain: Option<String>,
    endpoint_class: Option<String>,
}

async fn list_endpoint_metrics(
    State(state): State<AppState>,
    Query(q): Query<EndpointMetricsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let metrics = state
        .store
        .list_endpoint_metrics(
            q.proxy_id.as_deref(),
            q.domain.as_deref(),
            q.endpoint_class.as_deref(),
            chrono::Utc::now(),
        )
        .await?;
    Ok(Json(serde_json::json!({ "metrics": metrics })))
}

#[derive(Deserialize)]
struct AlertQuery {
    #[serde(default)]
    only_unacked: bool,
}

async fn list_alerts(
    State(state): State<AppState>,
    Query(q): Query<AlertQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let alerts = state.store.list_alerts(q.only_unacked).await?;
    Ok(Json(serde_json::json!({ "alerts": alerts })))
}

async fn ack_alert(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let ok = state.store.acknowledge_alert(&id).await?;
    state.notify_change("alerts");
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn ack_all_alerts(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let count = state.store.acknowledge_all_alerts().await?;
    state.notify_change("alerts");
    Ok(Json(
        serde_json::json!({ "ok": true, "acknowledged": count }),
    ))
}

async fn get_feeds_status(State(state): State<AppState>) -> Json<FeedsStatus> {
    Json(state.checker.intel.status())
}

async fn refresh_feeds(State(state): State<AppState>) -> Result<Json<FeedsStatus>, ApiError> {
    let status = state.refresh_feeds_and_recompute().await?;
    Ok(Json(status))
}

async fn get_locale(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "locale": state.current_locale().as_code(),
    }))
}

#[derive(Deserialize)]
struct SetLocaleReq {
    locale: String,
}

async fn put_locale(
    State(state): State<AppState>,
    Json(req): Json<SetLocaleReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(locale) = TrayLocale::from_code(&req.locale) else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.invalid_locale",
            "Unsupported locale (expected 'en' or 'ru')",
            None,
        ));
    };
    state
        .store
        .set_app_setting("locale", locale.as_code())
        .await?;
    state.set_locale(locale);
    Ok(Json(serde_json::json!({
        "locale": locale.as_code(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_swap::ArcSwap;
    use dashmap::DashSet;
    use pm_checker::CheckerService;
    use pm_checker::intel::OfflineIntelEngine;
    use pm_core::crypto::SecretVault;
    use pm_core::db::Store;
    use pm_dataplane::{ActiveTunnelRegistry, DataPlaneMetrics};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU8, AtomicU64};
    use tokio::sync::{broadcast, mpsc};
    use tokio_util::sync::CancellationToken;

    async fn make_test_state() -> AppState {
        let store = Store::connect_in_memory(SecretVault::from_bytes([13u8; 32]))
            .await
            .unwrap();
        let snap = store.compile_routing_snapshot(1).await.unwrap();
        let (telemetry_tx, _) = mpsc::channel(16);
        let (sse_tx, _) = broadcast::channel(16);
        let intel = Arc::new(OfflineIntelEngine::load(
            &std::env::temp_dir().join("pm_test_intel_none"),
        ));
        let checker = CheckerService::new(store.clone(), intel, 2);
        AppState {
            store,
            snapshot: Arc::new(ArcSwap::from_pointee(snap)),
            snapshot_ver: Arc::new(AtomicU64::new(1)),
            metrics: Arc::new(DataPlaneMetrics::default()),
            registry: Arc::new(ActiveTunnelRegistry::default()),
            checker,
            in_flight_checks: Arc::new(DashSet::new()),
            telemetry_tx,
            sse_tx,
            allow_private_rotation: false,
            ui_url: "http://127.0.0.1:8090".into(),
            proxy_bind_display: "127.0.0.1:1080".into(),
            locale: Arc::new(AtomicU8::new(TrayLocale::En as u8)),
            started_at: Instant::now(),
            releases_url: None,
            cached_release: Arc::new(tokio::sync::RwLock::new(None)),
            shutdown: CancellationToken::new(),
        }
    }

    #[tokio::test]
    async fn standard_health_version_releases_and_error_envelope() {
        let state = make_test_state().await;

        let (status, Json(health)) = api_health(State(state.clone())).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(health["ok"], true);
        assert_eq!(health["service"], "proxy-manager");
        assert_eq!(health["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(health["checks"]["db"], "ok");

        let Json(ver) = api_version().await;
        assert_eq!(ver["app"], "proxy-manager");
        assert_eq!(ver["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(ver["contract_version"], 1);
        assert!(ver["git_sha"].as_str().is_some());

        let Json(rel) = api_releases_latest(State(state)).await;
        assert_eq!(rel["app"], "proxy-manager");
        assert_eq!(rel["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(rel["urgency"], "normal");
        assert!(!rel["release_notes_ru"].as_array().unwrap().is_empty());
        assert!(!rel["release_notes_en"].as_array().unwrap().is_empty());

        let scrubbed = scrub_secrets(
            "failed via http://alice:s3cr3t@1.2.3.4:8080 with Bearer tok_999 and api_key=abc123",
        );
        assert!(!scrubbed.contains("s3cr3t"));
        assert!(!scrubbed.contains("tok_999"));
        assert!(!scrubbed.contains("abc123"));
        assert!(scrubbed.contains("***@1.2.3.4:8080"));
    }

    #[tokio::test]
    async fn locale_endpoint_persists_updates_atomic_and_rejects_invalid() {
        let state = make_test_state().await;

        let Json(initial) = get_locale(State(state.clone())).await;
        assert_eq!(initial["locale"], "en");

        let Json(updated) = put_locale(
            State(state.clone()),
            Json(SetLocaleReq {
                locale: "ru".into(),
            }),
        )
        .await
        .unwrap();
        assert_eq!(updated["locale"], "ru");
        assert_eq!(state.current_locale(), TrayLocale::Ru);
        assert_eq!(
            state
                .store
                .get_app_setting("locale")
                .await
                .unwrap()
                .as_deref(),
            Some("ru")
        );

        let err = put_locale(
            State(state.clone()),
            Json(SetLocaleReq {
                locale: "de".into(),
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(err.status, StatusCode::BAD_REQUEST);
        assert_eq!(err.code, Some("err.invalid_locale"));
    }

    #[test]
    fn scrub_secrets_handles_repeated_markers_and_multibyte_utf8() {
        let multi = scrub_secrets(
            "api_key=***&api_key=SECOND_REAL_SECRET api_key=***PREFIX_SECRET Bearer ***tok_999 Bearer tok1 Bearer tok2",
        );
        assert!(!multi.contains("SECOND_REAL_SECRET"), "got: {multi}");
        assert!(!multi.contains("PREFIX_SECRET"), "got: {multi}");
        assert!(!multi.contains("tok_999"), "got: {multi}");
        assert!(!multi.contains("tok1"), "got: {multi}");
        assert!(!multi.contains("tok2"), "got: {multi}");

        // Place multibyte UTF-8 characters across byte offset 240 (would panic on byte slice).
        let multibyte = format!("a{}", "\u{00E9}".repeat(250));
        assert!(multibyte.len() > 240 && !multibyte.is_char_boundary(240));
        let truncated = scrub_secrets(&multibyte);
        assert!(truncated.ends_with("..."));
    }

    #[tokio::test]
    async fn api_error_scrubs_params_and_cors_blocks_external_origin() {
        let err = ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_verify_failed",
            "bad key",
            Some(serde_json::json!({ "detail": "failed api_key=SECRET_PARAM_VAL" })),
        );
        let resp = err.into_response();
        let bytes = axum::body::to_bytes(resp.into_body(), 4096).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!text.contains("SECRET_PARAM_VAL"), "got: {text}");

        let state = make_test_state().await;
        let app = build_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("http://{addr}/api/v1/proxies");

        let evil = client
            .request(reqwest::Method::OPTIONS, &url)
            .header("origin", "https://evil.example")
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
        assert!(
            evil.headers().get("access-control-allow-origin").is_none(),
            "external origin must not receive ACAO header"
        );

        let local = client
            .request(reqwest::Method::OPTIONS, &url)
            .header("origin", "http://127.0.0.1:5174")
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
        assert_eq!(
            local
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://127.0.0.1:5174")
        );

        let spoof = client
            .request(reqwest::Method::OPTIONS, &url)
            .header("origin", "http://127.0.0.1.evil.example")
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
        assert!(spoof.headers().get("access-control-allow-origin").is_none());
        server.abort();
    }

    #[tokio::test]
    async fn wave5_http_projects_endpoints_and_rebalance_routes() {
        use pm_core::allocator::EnsureSlotRequest;
        use pm_core::models::{FailoverMode, IsolationMode, ProxyKind, ProxyProtocol};
        use pm_core::parser::parse_bulk_proxies;

        let state = make_test_state().await;
        let parsed = parse_bulk_proxies(
            "http://10.20.1.1:8080\nhttp://10.20.2.1:8080",
            ProxyProtocol::Http,
            ProxyKind::StaticIsp,
            &[],
        );
        let rep = state.store.import_proxies(&parsed.parsed, 4, None).await.unwrap();
        let (p1, p2) = (rep.proxy_ids[0].clone(), rep.proxy_ids[1].clone());

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let base = format!("http://{addr}/api/v1");

        // 1. Idempotent POST /projects + PATCH /projects/{slug}
        let created: serde_json::Value = client
            .post(format!("{base}/projects"))
            .json(&serde_json::json!({
                "slug": "wave5",
                "name": "Wave 5",
                "declared_domains": ["api.wave5.example"],
                "default_max_accounts_per_proxy": 1
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(created["changed"], true);

        let synced: serde_json::Value = client
            .post(format!("{base}/projects"))
            .json(&serde_json::json!({
                "slug": "wave5",
                "name": "Wave 5",
                "exclusive_domains": ["api.wave5.example"]
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(synced["changed"], true);
        assert_eq!(synced["project"]["exclusive_domains"][0], "api.wave5.example");

        let preserved: serde_json::Value = client
            .post(format!("{base}/projects"))
            .json(&serde_json::json!({
                "slug": "wave5",
                "name": "Wave 5"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(preserved["changed"], false);
        assert_eq!(preserved["project"]["exclusive_domains"][0], "api.wave5.example");

        let patched: serde_json::Value = client
            .patch(format!("{base}/projects/wave5"))
            .json(&serde_json::json!({ "exclusive_domains": [] }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(patched["project"]["exclusive_domains"].as_array().unwrap().is_empty());

        let missing = client
            .patch(format!("{base}/projects/does_not_exist"))
            .json(&serde_json::json!({ "name": "Nope" }))
            .send()
            .await
            .unwrap();
        assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);

        // 2. Slot on p1 (slow=150ms) while p2 is fast (20ms) -> telemetry endpoint metrics.
        let slot = state
            .store
            .ensure_slot(EnsureSlotRequest {
                project: "wave5".into(),
                external_identity_id: "acct:1".into(),
                label: "A1".into(),
                required_tags: vec![],
                target_domains: vec![],
                isolation_mode: IsolationMode::ExclusiveProxy,
                failover_mode: FailoverMode::PerDomain,
                max_accounts_per_proxy_override: None,
                preferred_proxy_id: Some(p1.clone()),
                pinned: false,
            })
            .await
            .unwrap();
        state
            .store
            .ingest_telemetry_batch(&[TelemetryEventInput {
                slot_id: slot.id.clone(),
                domain: "api.wave5.example".into(),
                endpoint_class: None,
                status_code: Some(200),
                latency_ms: Some(150.0),
                error_code: None,
            }])
            .await
            .unwrap();
        state
            .store
            .upsert_proxy_intel(
                &p2,
                &pm_core::models::ProxyIntelView {
                    exit_ip: Some("10.20.2.1".into()),
                    country_code: Some("DE".into()),
                    country_name: None,
                    city: None,
                    asn: None,
                    asn_org: None,
                    ip_type: None,
                    fraud_score: Some(0),
                    blocklist_hits: vec![],
                    ping_ms: Some(20),
                    connect_ms: Some(20),
                    dns_ok: true,
                    last_error: None,
                    checked_at: chrono::Utc::now(),
                },
            )
            .await
            .unwrap();

        let eps: serde_json::Value = client
            .get(format!("{base}/telemetry/endpoints?proxy_id={p1}&endpoint_class=default"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(eps["metrics"].as_array().unwrap().len(), 1);
        assert_eq!(eps["metrics"][0]["endpoint_class"], "default");

        // 3. /rebalance/plan is read-only; /rebalance/apply defaults to dry_run=true.
        let plan: serde_json::Value = client
            .post(format!("{base}/rebalance/plan"))
            .json(&serde_json::json!({ "switching_cost_ms": 20.0, "cooldown_sec": 0 }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(plan["dry_run"], true);
        assert_eq!(plan["applied"], false);
        assert_eq!(plan["swaps"].as_array().unwrap().len(), 1);
        assert_eq!(plan["swaps"][0]["new_proxy_id"], p2);
        assert_eq!(
            state.store.get_slot(&slot.id).await.unwrap().unwrap().primary_proxy_id.as_deref(),
            Some(p1.as_str())
        );

        let apply_default: serde_json::Value = client
            .post(format!("{base}/rebalance/apply"))
            .json(&serde_json::json!({ "switching_cost_ms": 20.0, "cooldown_sec": 0 }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(apply_default["dry_run"], true);
        assert_eq!(apply_default["applied"], false);
        assert_eq!(
            state.store.get_slot(&slot.id).await.unwrap().unwrap().primary_proxy_id.as_deref(),
            Some(p1.as_str())
        );

        let applied: serde_json::Value = client
            .post(format!("{base}/rebalance/apply"))
            .json(&serde_json::json!({ "switching_cost_ms": 20.0, "cooldown_sec": 0, "dry_run": false }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(applied["dry_run"], false);
        assert_eq!(applied["applied"], true);
        assert_eq!(applied["applied_count"], 1);
        assert_eq!(
            state.store.get_slot(&slot.id).await.unwrap().unwrap().primary_proxy_id.as_deref(),
            Some(p2.as_str())
        );

        // Cooldown engages immediately on subsequent plan.
        let post_cooldown: serde_json::Value = client
            .post(format!("{base}/rebalance/plan"))
            .json(&serde_json::json!({ "switching_cost_ms": 0.0, "cooldown_sec": 600 }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(post_cooldown["swaps"].as_array().unwrap().len(), 0);
        assert_eq!(post_cooldown["skipped"][0]["reason"], "cooldown");

        server.abort();
    }
}
