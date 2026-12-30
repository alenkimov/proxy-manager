use super::ApiError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use pm_checker::CheckTier;
use pm_checker::rotator::{RotationReport, rotate_mobile_ip};
use pm_core::db::ProxyPatch;
use pm_core::models::{ProxyKind, ProxyProtocol, RevealedProxySecret, normalize_domain_key};
use pm_core::parser::parse_bulk_proxies;
use pm_dataplane::SwapPolicy;
use serde::Deserialize;

pub(super) async fn list_proxies(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let proxies = state.store.list_proxies().await?;
    Ok(Json(serde_json::json!({ "proxies": proxies })))
}

#[derive(Deserialize)]
pub(super) struct ImportRequest {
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

pub(super) async fn import_proxies(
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
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(error = %e, "failed to reload snapshot after import_proxies");
    }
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
pub(super) struct CheckRequest {
    #[serde(default)]
    proxy_ids: Vec<String>,
    #[serde(default)]
    tier: CheckTier,
    #[serde(default)]
    domains: Vec<String>,
}

pub(super) async fn check_proxies(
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

pub(super) async fn patch_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<ProxyPatch>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let found = state.store.patch_proxy(&id, patch).await?;
    if !found {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    }
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %id, error = %e, "failed to reload snapshot after patch_proxy");
    }
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(super) async fn delete_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let cancelled = state.registry.apply_for_proxy(&id, SwapPolicy::ForceCancel);
    let found = state.store.delete_proxy(&id).await?;
    if !found {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    }
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %id, error = %e, "failed to reload snapshot after delete_proxy");
    }
    state.notify_change("proxies");
    Ok(Json(
        serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled }),
    ))
}

pub(super) async fn reveal_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RevealedProxySecret>, ApiError> {
    let Some(secret) = state.store.reveal_proxy_secret(&id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    };
    Ok(Json(secret))
}

pub(super) async fn rotate_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RotationReport>, ApiError> {
    let Some(raw) = state.store.get_raw_proxy(&id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    };
    let before_ip = state
        .store
        .get_proxy_view(&id)
        .await?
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
    if let Err(e) = state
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
        .await
    {
        tracing::warn!(proxy_id = %id, error = %e, "failed to record proxy_rotated event");
    }
    if let Err(e) = state
        .checker
        .check_single(&id, CheckTier::Tier1Intel, &[])
        .await
    {
        tracing::warn!(proxy_id = %id, error = %e, "post-rotation Tier1 check failed");
    }
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %id, error = %e, "failed to reload snapshot after rotate_proxy");
    }
    state.notify_change("proxies");
    Ok(Json(report))
}

#[derive(Deserialize)]
pub(super) struct SwapAllReq {
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    force: bool,
}

pub(super) async fn swap_all_on_proxy(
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
        if let Err(e) = state.reload_snapshot().await {
            tracing::warn!(proxy_id = %id, error = %e, "failed to reload snapshot after swap_all_on_proxy");
        }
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
pub(super) struct BanDomainReq {
    ttl_minutes: Option<i64>,
    #[serde(default = "default_manual_ban")]
    reason: String,
}
fn default_manual_ban() -> String {
    "manual_ban".to_string()
}

pub(super) async fn ban_proxy_domain(
    State(state): State<AppState>,
    Path((id, domain)): Path<(String, String)>,
    Json(req): Json<BanDomainReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let domain_key = normalize_domain_key(&domain);
    state
        .store
        .set_domain_ban(&id, &domain_key, true, req.ttl_minutes, &req.reason)
        .await?;
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %id, domain = %domain_key, error = %e, "failed to reload snapshot after ban_proxy_domain");
    }
    // Cancel ONLY tunnels on `(proxy, domain)` — keep all other domains alive!
    let cancelled =
        state
            .registry
            .apply_for_proxy_domain(&id, &domain_key, SwapPolicy::ForceCancel);
    state.notify_change("proxies");
    state.notify_change("slots");
    Ok(Json(
        serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled }),
    ))
}

pub(super) async fn unban_proxy_domain(
    State(state): State<AppState>,
    Path((id, domain)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let domain_key = normalize_domain_key(&domain);
    state
        .store
        .set_domain_ban(&id, &domain_key, false, None, "manual_unban")
        .await?;
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %id, domain = %domain_key, error = %e, "failed to reload snapshot after unban_proxy_domain");
    }
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}
