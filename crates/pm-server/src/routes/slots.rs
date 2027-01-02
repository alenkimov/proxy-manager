use super::ApiError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use pm_core::allocator::EnsureSlotRequest;
use pm_core::db::{CreateProjectInput, ProjectPatch};
use pm_core::rebalance::RebalanceRequest;
use pm_dataplane::SwapPolicy;
use serde::Deserialize;

pub(super) async fn list_projects(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let projects = state.store.list_projects().await?;
    Ok(Json(serde_json::json!({ "projects": projects })))
}

pub(super) async fn create_project(
    State(state): State<AppState>,
    Json(input): Json<CreateProjectInput>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (project, changed) = state.store.upsert_project_idempotent(input).await?;
    if changed {
        if let Err(e) = state.reload_snapshot().await {
            tracing::warn!(error = %e, "failed to reload snapshot after create_project");
        }
        state.notify_change("projects");
    }
    Ok(Json(serde_json::json!({ "project": project, "changed": changed })))
}

pub(super) async fn patch_project(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(patch): Json<ProjectPatch>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(project) = state.store.patch_project(&slug, patch).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.project_not_found",
            "project not found",
            None,
        ));
    };
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(slug = %slug, error = %e, "failed to reload snapshot after patch_project");
    }
    state.notify_change("projects");
    Ok(Json(serde_json::json!({ "project": project })))
}

pub(super) async fn rebalance_plan(
    State(state): State<AppState>,
    Json(req): Json<RebalanceRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plan = state.store.plan_rebalance(&req).await.map_err(|err| {
        let msg = err.to_string();
        if msg.contains("max ") {
            ApiError::coded(StatusCode::BAD_REQUEST, "err.rebalance_too_large", msg, None)
        } else {
            err.into()
        }
    })?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub(super) async fn rebalance_apply(
    State(state): State<AppState>,
    Json(req): Json<RebalanceRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plan = state.store.apply_rebalance(&req).await.map_err(|err| {
        let msg = err.to_string();
        if msg.contains("max ") {
            ApiError::coded(StatusCode::BAD_REQUEST, "err.rebalance_too_large", msg, None)
        } else {
            err.into()
        }
    })?;
    if plan.applied && plan.applied_count > 0 {
        if let Err(e) = state.reload_snapshot().await {
            tracing::warn!(error = %e, "failed to reload snapshot after rebalance_apply");
        }
        let policy = if req.cancel_active_tunnels {
            SwapPolicy::ForceCancel
        } else {
            SwapPolicy::DrainNewOnly
        };
        for sw in &plan.swaps {
            state
                .registry
                .apply_for_slot(&sw.slot_id, sw.old_proxy_id.as_deref(), policy);
        }
        state.notify_change("slots");
        state.notify_change("proxies");
    }
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub(super) async fn list_slots(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let slots = state.store.list_slots().await?;
    Ok(Json(serde_json::json!({ "slots": slots })))
}

pub(super) async fn ensure_slot(
    State(state): State<AppState>,
    Json(req): Json<EnsureSlotRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let slot = state.store.ensure_slot(req).await?;
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(error = %e, "failed to reload snapshot after ensure_slot");
    }
    state.notify_change("slots");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "slot": slot })))
}

pub(super) async fn delete_slot(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let cancelled = state
        .registry
        .apply_for_slot(&id, None, SwapPolicy::ForceCancel);
    let found = state.store.delete_slot(&id).await?;
    if !found {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.slot_not_found",
            "slot not found",
            None,
        ));
    }
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(slot_id = %id, error = %e, "failed to reload snapshot after delete_slot");
    }
    state.notify_change("slots");
    state.notify_change("proxies");
    Ok(Json(
        serde_json::json!({ "ok": true, "cancelled_tunnels": cancelled }),
    ))
}

#[derive(Deserialize)]
pub(super) struct SwapSlotReq {
    target_proxy_id: Option<String>,
    #[serde(default = "default_manual_swap")]
    reason: String,
    #[serde(default)]
    cancel_active_tunnels: bool,
}
fn default_manual_swap() -> String {
    "manual_hot_swap".to_string()
}

pub(super) async fn swap_slot(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SwapSlotReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (slot, old_proxy_id) = state
        .store
        .swap_slot(&id, req.target_proxy_id.as_deref(), &req.reason)
        .await?;
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(slot_id = %id, error = %e, "failed to reload snapshot after swap_slot");
    }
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
pub(super) async fn lease_slot_direct(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(slot) = state.store.get_slot(&id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.slot_not_found",
            "slot not found",
            None,
        ));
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
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    };
    Ok(Json(serde_json::json!({
        "slot_id": id,
        "lease_ttl_sec": 300,
        "upstream": secret,
    })))
}
