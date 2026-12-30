use crate::state::AppState;
use crate::tray_i18n::{TrayLocale, api_error_ru, release_title_ru};
use crate::ui_embed::serve_ui;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, patch, post},
};
use chrono::{DateTime, Utc};
use pm_checker::CheckTier;
use pm_checker::rotator::rotate_mobile_ip;
use pm_checker::shardx::ShardXClient;
use pm_core::allocator::EnsureSlotRequest;
use pm_core::db::{CreateProjectInput, ProxyPatch};
use pm_core::models::{
    ProxyKind, ProxyProtocol, TelemetryEventInput, normalize_domain_key,
};
use pm_core::parser::parse_bulk_proxies;
use pm_dataplane::SwapPolicy;
use serde::Deserialize;
use std::convert::Infallible;
use std::time::{Duration, Instant};
use tokio_stream::StreamExt;

const APP_NAME: &str = "proxy-manager";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: &str = env!("PM_GIT_SHA");
const BUILT_AT: &str = env!("PM_BUILT_AT");
const CONTRACT_VERSION: u32 = 1;
const EMBEDDED_CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
const RELEASES_CACHE_TTL: Duration = Duration::from_secs(900);
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::CorsLayer;

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
    code: Option<&'static str>,
    params: Option<serde_json::Value>,
}

impl ApiError {
    fn coded(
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

fn scrub_secrets(raw: &str) -> String {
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
        while let Some(pos) = out.find(marker) {
            let val_start = pos + marker.len();
            let tail = &out[val_start..];
            if tail.starts_with("***") {
                break;
            }
            let val_end = tail
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | ';'))
                .unwrap_or(tail.len());
            out.replace_range(val_start..val_start + val_end, "***");
        }
    }

    let first_line = out.lines().next().unwrap_or("").trim();
    if first_line.len() > 240 {
        format!("{}...", &first_line[..240])
    } else {
        first_line.to_string()
    }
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
        body.insert("error_severity".into(), serde_json::Value::String(severity.into()));
        body.insert("message_ru".into(), serde_json::Value::String(message_ru.into()));
        if let Some(hint) = action_hint_ru {
            body.insert("action_hint_ru".into(), serde_json::Value::String(hint.into()));
        }
        body.insert("retryable".into(), serde_json::Value::Bool(retryable));
        body.insert("technical_detail".into(), serde_json::Value::String(sanitized));
        if let Some(params) = self.params {
            body.insert("error_params".into(), params);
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
        .route("/proxies", get(list_proxies))
        .route("/proxies/import", post(import_proxies))
        .route("/proxies/check", post(check_proxies))
        .route("/proxies/{id}", patch(patch_proxy).delete(delete_proxy))
        .route("/proxies/{id}/reveal", post(reveal_proxy))
        .route("/proxies/{id}/rotate", post(rotate_proxy))
        .route("/proxies/{id}/swap-all", post(swap_all_on_proxy))
        .route("/proxies/{id}/domains/{domain}/ban", post(ban_proxy_domain))
        .route("/proxies/{id}/domains/{domain}/unban", post(unban_proxy_domain))
        .route("/proxies/{id}/shardx/del-np", post(shardx_proxy_del_np))
        .route("/proxies/{id}/shardx/signature", post(shardx_proxy_signature))
        .route("/providers", get(list_providers))
        .route("/providers/shardx", post(upsert_shardx_provider))
        .route("/providers/{id}", delete(delete_provider))
        .route("/providers/{id}/sync", post(sync_provider))
        .route(
            "/providers/{id}/shardx/orders/{order_id}/auto-renewal",
            post(shardx_order_auto_renewal),
        )
        .route(
            "/providers/{id}/shardx/orders/{order_id}/renew",
            post(shardx_order_renew),
        )
        .route("/projects", get(list_projects).post(create_project))
        .route("/slots", get(list_slots))
        .route("/slots/ensure", post(ensure_slot))
        .route("/slots/{id}", delete(delete_slot))
        .route("/slots/{id}/swap", post(swap_slot))
        .route("/slots/{id}/lease", post(lease_slot_direct))
        .route("/telemetry/events", post(ingest_telemetry))
        .route("/alerts", get(list_alerts))
        .route("/alerts/ack-all", post(ack_all_alerts))
        .route("/alerts/{id}/ack", post(ack_alert))
        .route("/feeds/status", get(get_feeds_status))
        .route("/feeds/refresh", post(refresh_feeds))
        .route("/settings/locale", get(get_locale).put(put_locale));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/health", get(api_health))
        .route("/api/health", get(api_health))
        .route("/api/version", get(api_version))
        .route("/api/releases/latest", get(api_releases_latest))
        .nest("/api/v1", api)
        .fallback(serve_ui)
        .layer(CorsLayer::permissive())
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
    let feeds_loaded =
        feeds.ipsum_entries > 0 || feeds.vpn_cidrs > 0 || feeds.datacenter_cidrs > 0;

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
    let mut section = 0u8; // 1 = RU, 2 = EN, 3 = tech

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
            if line.contains("(RU)") {
                section = 1;
            } else if line.contains("(EN)") {
                section = 2;
            } else {
                section = 3;
            }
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
            if let Some((fetched_at, payload)) = guard.as_ref() {
                if fetched_at.elapsed() < RELEASES_CACHE_TTL {
                    return Json(payload.clone());
                }
            }
        }

        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
        {
            if let Ok(resp) = client.get(url).send().await {
                if resp.status().is_success() {
                    if let Ok(payload) = resp.json::<serde_json::Value>().await {
                        if payload.get("version").and_then(|v| v.as_str()).is_some() {
                            let mut guard = state.cached_release.write().await;
                            *guard = Some((Instant::now(), payload.clone()));
                            return Json(payload);
                        }
                    }
                }
            }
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

async fn list_proxies(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let proxies = state.store.list_proxies().await?;
    Ok(Json(serde_json::json!({ "proxies": proxies })))
}

#[derive(Deserialize)]
struct ImportRequest {
    raw: String,
    #[serde(default = "default_http")]
    default_protocol: ProxyProtocol,
    #[serde(default = "default_dc")]
    default_kind: ProxyKind,
    #[serde(default)]
    default_tags: Vec<String>,
    #[serde(default = "default_max_slots")]
    max_slots: i64,
    expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    auto_check: bool,
}
fn default_http() -> ProxyProtocol {
    ProxyProtocol::Http
}
fn default_dc() -> ProxyKind {
    ProxyKind::StaticDc
}
fn default_max_slots() -> i64 {
    4
}

async fn import_proxies(
    State(state): State<AppState>,
    Json(req): Json<ImportRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let parsed = parse_bulk_proxies(
        &req.raw,
        req.default_protocol,
        req.default_kind,
        &req.default_tags,
    );

    if req.dry_run {
        // Redact passwords in preview response (never echo secrets unnecessarily).
        let preview: Vec<serde_json::Value> = parsed
            .parsed
            .iter()
            .map(|p| {
                serde_json::json!({
                    "line_number": p.line_number,
                    "protocol": p.protocol,
                    "kind": p.kind,
                    "host": p.host,
                    "port": p.port,
                    "has_auth": p.username.is_some(),
                    "has_rotation_url": p.rotation_url.is_some(),
                    "label": p.label,
                    "tags": p.tags,
                })
            })
            .collect();
        return Ok(Json(serde_json::json!({
            "dry_run": true,
            "preview": preview,
            "errors": parsed.errors,
            "duplicates_in_batch": parsed.duplicates_in_batch,
        })));
    }

    let report = state
        .store
        .import_proxies(&parsed.parsed, req.max_slots, req.expires_at)
        .await?;
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");

    if req.auto_check && !report.proxy_ids.is_empty() {
        let _ = state.start_check_job(report.proxy_ids.clone(), CheckTier::Tier1Intel, vec![]);
    }

    Ok(Json(serde_json::json!({
        "dry_run": false,
        "report": report,
        "errors": parsed.errors,
        "duplicates_in_batch": parsed.duplicates_in_batch,
    })))
}

#[derive(Deserialize)]
struct CheckRequest {
    #[serde(default)]
    proxy_ids: Vec<String>,
    #[serde(default)]
    tier: CheckTier,
    #[serde(default)]
    domains: Vec<String>,
}

async fn check_proxies(
    State(state): State<AppState>,
    Json(req): Json<CheckRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let ids = if req.proxy_ids.is_empty() {
        state
            .store
            .list_proxies()
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect()
    } else {
        req.proxy_ids
    };
    let (started_ids, skipped_in_flight) = state.start_check_job(ids, req.tier, req.domains);

    Ok(Json(serde_json::json!({
        "started": !started_ids.is_empty(),
        "total": started_ids.len(),
        "skipped_in_flight": skipped_in_flight,
        "started_ids": started_ids,
        "tier": req.tier,
    })))
}

async fn patch_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<ProxyPatch>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let found = state.store.patch_proxy(&id, patch).await?;
    if !found {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    }
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn delete_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let cancelled = state.registry.apply_for_proxy(&id, SwapPolicy::ForceCancel);
    let found = state.store.delete_proxy(&id).await?;
    if !found {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    }
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled })))
}

async fn reveal_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(secret) = state.store.reveal_proxy_secret(&id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    };
    Ok(Json(serde_json::to_value(secret).unwrap()))
}

async fn rotate_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(raw) = state.store.get_raw_proxy(&id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    };
    let proxies = state.store.list_proxies().await?;
    let before_ip = proxies
        .into_iter()
        .find(|p| p.id == id)
        .and_then(|p| p.intel)
        .and_then(|i| i.exit_ip);

    let report = rotate_mobile_ip(
        &raw,
        before_ip,
        &state.checker.intel,
        state.allow_private_rotation,
    )
    .await?;

    state.store.mark_proxy_rotated(&id).await?;
    let _ = state
        .store
        .record_event(
            "proxy_rotated",
            Some(&id),
            None,
            None,
            &format!(
                "Mobile IP rotated: {:?} -> {:?} (changed={}, polls={})",
                report.before_ip, report.after_ip, report.ip_changed, report.poll_attempts
            ),
        )
        .await;
    // Refresh intel immediately if IP changed.
    let _ = state
        .checker
        .check_single(&id, CheckTier::Tier1Intel, &[])
        .await;
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");
    Ok(Json(serde_json::to_value(report).unwrap()))
}

#[derive(Deserialize)]
struct SwapAllReq {
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    force: bool,
}

async fn swap_all_on_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SwapAllReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plan = state
        .store
        .swap_all_slots_on_proxy(&id, req.dry_run)
        .await?;
    let mut cancelled = 0usize;
    if !req.dry_run {
        let _ = state.reload_snapshot().await;
        let policy = if req.force {
            SwapPolicy::ForceCancel
        } else {
            SwapPolicy::DrainNewOnly
        };
        cancelled = state.registry.apply_for_proxy(&id, policy);
        state.notify_change("slots");
        state.notify_change("proxies");
    }
    Ok(Json(serde_json::json!({
        "dry_run": req.dry_run,
        "plan": plan,
        "cancelled_tunnels": cancelled,
    })))
}

#[derive(Deserialize)]
struct BanDomainReq {
    ttl_minutes: Option<i64>,
    #[serde(default = "default_manual_ban")]
    reason: String,
}
fn default_manual_ban() -> String {
    "manual_ban".to_string()
}

async fn ban_proxy_domain(
    State(state): State<AppState>,
    Path((id, domain)): Path<(String, String)>,
    Json(req): Json<BanDomainReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let domain_key = normalize_domain_key(&domain);
    state
        .store
        .set_domain_ban(&id, &domain_key, true, req.ttl_minutes, &req.reason)
        .await?;
    let _ = state.reload_snapshot().await;
    // Cancel ONLY tunnels on `(proxy, domain)` — keep all other domains alive!
    let cancelled = state
        .registry
        .apply_for_proxy_domain(&id, &domain_key, SwapPolicy::ForceCancel);
    state.notify_change("proxies");
    state.notify_change("slots");
    Ok(Json(serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled })))
}

async fn unban_proxy_domain(
    State(state): State<AppState>,
    Path((id, domain)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let domain_key = normalize_domain_key(&domain);
    state
        .store
        .set_domain_ban(&id, &domain_key, false, None, "manual_unban")
        .await?;
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn list_projects(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let projects = state.store.list_projects().await?;
    Ok(Json(serde_json::json!({ "projects": projects })))
}

async fn create_project(
    State(state): State<AppState>,
    Json(input): Json<CreateProjectInput>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = match state.store.create_project(input).await {
        Ok(p) => p,
        Err(err) => {
            let msg = err.to_string();
            if msg.contains("UNIQUE constraint failed") {
                return Err(ApiError::coded(
                    StatusCode::CONFLICT,
                    "err.project_slug_exists",
                    "project with this slug already exists",
                    None,
                ));
            }
            return Err(err.into());
        }
    };
    let _ = state.reload_snapshot().await;
    state.notify_change("projects");
    Ok(Json(serde_json::json!({ "project": project })))
}

async fn list_slots(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let slots = state.store.list_slots().await?;
    Ok(Json(serde_json::json!({ "slots": slots })))
}

async fn ensure_slot(
    State(state): State<AppState>,
    Json(req): Json<EnsureSlotRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let slot = state.store.ensure_slot(req).await?;
    let _ = state.reload_snapshot().await;
    state.notify_change("slots");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "slot": slot })))
}

async fn delete_slot(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let cancelled = state.registry.apply_for_slot(&id, None, SwapPolicy::ForceCancel);
    let found = state.store.delete_slot(&id).await?;
    if !found {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.slot_not_found", "slot not found", None));
    }
    let _ = state.reload_snapshot().await;
    state.notify_change("slots");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled })))
}

#[derive(Deserialize)]
struct SwapSlotReq {
    target_proxy_id: Option<String>,
    #[serde(default = "default_manual_swap")]
    reason: String,
    #[serde(default)]
    cancel_active_tunnels: bool,
}
fn default_manual_swap() -> String {
    "manual_hot_swap".to_string()
}
fn default_true() -> bool {
    true
}

async fn swap_slot(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SwapSlotReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (slot, old_proxy_id) = state
        .store
        .swap_slot(&id, req.target_proxy_id.as_deref(), &req.reason)
        .await?;
    let _ = state.reload_snapshot().await;
    let policy = if req.cancel_active_tunnels {
        SwapPolicy::ForceCancel
    } else {
        SwapPolicy::DrainNewOnly
    };
    let cancelled = state
        .registry
        .apply_for_slot(&id, old_proxy_id.as_deref(), policy);
    state.notify_change("slots");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({
        "slot": slot,
        "old_proxy_id": old_proxy_id,
        "cancelled_tunnels": cancelled,
    })))
}

/// Optional Direct Lease escape hatch — strictly blocked unless `project.allow_direct_credentials == true`.
async fn lease_slot_direct(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(slot) = state.store.get_slot(&id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.slot_not_found", "slot not found", None));
    };
    let projects = state.store.list_projects().await?;
    let allowed = projects
        .into_iter()
        .find(|p| p.id == slot.project_id)
        .map(|p| p.allow_direct_credentials)
        .unwrap_or(false);
    if !allowed {
        return Err(ApiError::coded(
            StatusCode::FORBIDDEN,
            "err.direct_lease_disabled",
            "direct credential lease is disabled for this project (Vault boundary enforced)",
            None,
        ));
    }
    let Some(ref proxy_id) = slot.primary_proxy_id else {
        return Err(ApiError::coded(
            StatusCode::SERVICE_UNAVAILABLE,
            "err.slot_no_proxy",
            "slot has no assigned proxy",
            None,
        ));
    };
    let Some(secret) = state.store.reveal_proxy_secret(proxy_id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    };
    Ok(Json(serde_json::json!({
        "slot_id": id,
        "lease_ttl_sec": 300,
        "upstream": secret,
    })))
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
        Err(tokio::sync::mpsc::error::TrySendError::Full(batch)) => {
            // Rare backpressure fallback: never block HTTP client, drop batch cleanly and report count.
            Ok(Json(serde_json::json!({
                "processed": 0,
                "accepted": 0,
                "skipped": skipped,
                "dropped": batch.len(),
            })))
        }
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => Err(ApiError::coded(
            StatusCode::SERVICE_UNAVAILABLE,
            "err.telemetry_shutting_down",
            "telemetry worker shutting down",
            None,
        )),
    }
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

async fn ack_all_alerts(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let count = state.store.acknowledge_all_alerts().await?;
    state.notify_change("alerts");
    Ok(Json(serde_json::json!({ "ok": true, "acknowledged": count })))
}

async fn get_feeds_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(state.checker.intel.status()).unwrap())
}

async fn refresh_feeds(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let status = state.refresh_feeds_and_recompute().await?;
    Ok(Json(serde_json::to_value(status).unwrap()))
}

// ─── Providers & ShardX Cloud API ─────────────────────────────────────────────

async fn list_providers(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    let providers = state.store.list_providers().await?;
    Ok(Json(serde_json::json!({ "providers": providers })))
}

#[derive(Deserialize)]
struct UpsertShardXReq {
    #[serde(default = "default_shardx_name")]
    name: String,
    /// Optional when updating settings (`sync_enabled` / `preferred_protocol`) on an already connected ShardX provider.
    api_key: Option<String>,
    #[serde(default = "default_http")]
    preferred_protocol: ProxyProtocol,
    #[serde(default = "default_true")]
    sync_enabled: bool,
    #[serde(default = "default_true")]
    sync_now: bool,
}
fn default_shardx_name() -> String {
    "ShardX".to_string()
}

async fn upsert_shardx_provider(
    State(state): State<AppState>,
    Json(req): Json<UpsertShardXReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    // If a new API key is supplied, verify it live against `/user/api/me` before persisting.
    if let Some(ref key) = req.api_key {
        if !key.trim().is_empty() {
            let client = ShardXClient::new(key.clone(), req.preferred_protocol)?;
            client.get_me().await.map_err(|e| {
                let detail = e.to_string();
                ApiError::coded(
                    StatusCode::BAD_REQUEST,
                    "err.shardx_verify_failed",
                    format!("Failed to verify ShardX API key: {detail}"),
                    Some(serde_json::json!({ "detail": detail })),
                )
            })?;
        }
    }

    let provider = state
        .store
        .upsert_provider(
            &req.name,
            "shardx",
            req.api_key.as_deref(),
            req.preferred_protocol,
            req.sync_enabled,
        )
        .await?;

    if !provider.has_credentials {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_key_required",
            "ShardX API key is required",
            None,
        ));
    }

    let mut sync_report = None;
    if req.sync_now {
        let (_, rep) = state.sync_shardx_provider(&provider.id, true).await?;
        sync_report = Some(rep);
    } else {
        state.notify_change("providers");
    }

    let refreshed = state
        .store
        .get_provider(&provider.id)
        .await?
        .unwrap_or(provider);

    Ok(Json(serde_json::json!({
        "provider": refreshed,
        "sync_report": sync_report,
    })))
}

async fn delete_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let deleted = state.store.delete_provider(&id).await?;
    if !deleted {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.provider_not_found", "provider not found", None));
    }
    state.notify_change("providers");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn sync_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (cached, report) = state.sync_shardx_provider(&id, true).await?;
    let provider = state.store.get_provider(&id).await?;
    Ok(Json(serde_json::json!({
        "provider": provider,
        "state": cached,
        "report": report,
    })))
}

#[derive(Deserialize)]
struct DelNpReq {
    value: bool,
}

async fn shardx_proxy_del_np(
    State(state): State<AppState>,
    Path(proxy_id): Path<String>,
    Json(req): Json<DelNpReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(proxy) = state.store.get_proxy_view(&proxy_id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    };
    let Some(provider_id) = proxy.provider_id.as_deref() else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.proxy_not_shardx",
            "This proxy is not linked to a ShardX provider",
            None,
        ));
    };
    let mut meta = proxy.provider_meta.clone().unwrap_or_default();
    let Some(order_id) = meta.order_id else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_order_id_missing",
            "Proxy is missing a ShardX order_id",
            None,
        ));
    };
    let Some(secret) = state.store.get_provider_secret(provider_id).await? else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_key_not_found",
            "ShardX API key not found",
            None,
        ));
    };

    let client = ShardXClient::new(secret.api_key, secret.preferred_protocol)?;
    let msg = client.set_del_np(order_id, &proxy.host, req.value).await?;

    meta.del_np = req.value;
    state.store.update_proxy_provider_meta(&proxy_id, &meta).await?;
    let _ = state
        .store
        .record_event(
            "shardx_del_np",
            Some(&proxy_id),
            None,
            None,
            &format!(
                "ShardX order #{order_id} IP {}: del_np={} ({msg})",
                proxy.host, req.value
            ),
        )
        .await;
    let _ = state.reload_snapshot().await;
    state.notify_change("proxies");

    Ok(Json(serde_json::json!({
        "ok": true,
        "del_np": req.value,
        "message": msg,
    })))
}

#[derive(Deserialize)]
struct SignatureReq {
    signature: String,
}

async fn shardx_proxy_signature(
    State(state): State<AppState>,
    Path(proxy_id): Path<String>,
    Json(req): Json<SignatureReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(proxy) = state.store.get_proxy_view(&proxy_id).await? else {
        return Err(ApiError::coded(StatusCode::NOT_FOUND, "err.proxy_not_found", "proxy not found", None));
    };
    let Some(provider_id) = proxy.provider_id.as_deref() else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.proxy_not_shardx",
            "This proxy is not linked to a ShardX provider",
            None,
        ));
    };
    let mut meta = proxy.provider_meta.clone().unwrap_or_default();
    let Some(order_id) = meta.order_id else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_order_id_missing",
            "Proxy is missing a ShardX order_id",
            None,
        ));
    };
    let Some(secret) = state.store.get_provider_secret(provider_id).await? else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_key_not_found",
            "ShardX API key not found",
            None,
        ));
    };

    let client = ShardXClient::new(secret.api_key, secret.preferred_protocol)?;
    let msg = client
        .set_p0f_signature(order_id, &proxy.host, &req.signature)
        .await?;

    let clean_sig = req.signature.trim().to_ascii_lowercase();
    meta.p0f_signature = Some(clean_sig.clone());
    state.store.update_proxy_provider_meta(&proxy_id, &meta).await?;
    let _ = state
        .store
        .record_event(
            "shardx_p0f_signature",
            Some(&proxy_id),
            None,
            None,
            &format!(
                "ShardX order #{order_id} IP {}: p0f signature={} ({msg})",
                proxy.host, clean_sig
            ),
        )
        .await;
    state.notify_change("proxies");

    Ok(Json(serde_json::json!({
        "ok": true,
        "signature": clean_sig,
        "message": msg,
    })))
}

#[derive(Deserialize)]
struct AutoRenewalReq {
    auto_renewal: bool,
}

async fn shardx_order_auto_renewal(
    State(state): State<AppState>,
    Path((provider_id, order_id)): Path<(String, i64)>,
    Json(req): Json<AutoRenewalReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(secret) = state.store.get_provider_secret(&provider_id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.shardx_key_not_found",
            "ShardX API key not found",
            None,
        ));
    };
    let client = ShardXClient::new(secret.api_key, secret.preferred_protocol)?;
    let msg = client.set_auto_renewal(order_id, req.auto_renewal).await?;
    state
        .store
        .update_order_auto_renewal_meta(&provider_id, order_id, req.auto_renewal)
        .await?;
    // Refresh cached provider state so the orders table updates immediately.
    let _ = state.sync_shardx_provider(&provider_id, false).await;
    Ok(Json(serde_json::json!({
        "ok": true,
        "auto_renewal": req.auto_renewal,
        "message": msg,
    })))
}

async fn shardx_order_renew(
    State(state): State<AppState>,
    Path((provider_id, order_id)): Path<(String, i64)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(secret) = state.store.get_provider_secret(&provider_id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.shardx_key_not_found",
            "ShardX API key not found",
            None,
        ));
    };
    let client = ShardXClient::new(secret.api_key, secret.preferred_protocol)?;
    let msg = client.renew_order(order_id).await?;
    let _ = state.sync_shardx_provider(&provider_id, true).await;
    Ok(Json(serde_json::json!({
        "ok": true,
        "message": msg,
    })))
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
        let intel = Arc::new(OfflineIntelEngine::load(&std::env::temp_dir().join("pm_test_intel_none")));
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
            Json(SetLocaleReq { locale: "ru".into() }),
        )
        .await
        .unwrap();
        assert_eq!(updated["locale"], "ru");
        assert_eq!(state.current_locale(), TrayLocale::Ru);
        assert_eq!(
            state.store.get_app_setting("locale").await.unwrap().as_deref(),
            Some("ru")
        );

        let err = put_locale(
            State(state.clone()),
            Json(SetLocaleReq { locale: "de".into() }),
        )
        .await
        .unwrap_err();
        assert_eq!(err.status, StatusCode::BAD_REQUEST);
        assert_eq!(err.code, Some("err.invalid_locale"));
    }
}
