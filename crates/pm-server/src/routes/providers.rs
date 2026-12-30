use super::ApiError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use pm_checker::shardx::ShardXClient;
use pm_core::models::{ProxyProtocol, ProxyProviderMeta, ProxyView};
use serde::Deserialize;

pub(super) async fn list_providers(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let providers = state.store.list_providers().await?;
    Ok(Json(serde_json::json!({ "providers": providers })))
}

#[derive(Deserialize)]
pub(super) struct UpsertShardXReq {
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
fn default_http() -> ProxyProtocol {
    ProxyProtocol::Http
}
fn default_true() -> bool {
    true
}

pub(super) async fn upsert_shardx_provider(
    State(state): State<AppState>,
    Json(req): Json<UpsertShardXReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if let Some(ref key) = req.api_key
        && !key.trim().is_empty()
    {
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

pub(super) async fn delete_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let deleted = state.store.delete_provider(&id).await?;
    if !deleted {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.provider_not_found",
            "provider not found",
            None,
        ));
    }
    state.notify_change("providers");
    state.notify_change("proxies");
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(super) async fn sync_provider(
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

async fn load_shardx_client(
    state: &AppState,
    provider_id: &str,
    not_found_status: StatusCode,
) -> Result<ShardXClient, ApiError> {
    let Some(secret) = state.store.get_provider_secret(provider_id).await? else {
        return Err(ApiError::coded(
            not_found_status,
            "err.shardx_key_not_found",
            "ShardX API key not found",
            None,
        ));
    };
    Ok(ShardXClient::new(
        secret.api_key,
        secret.preferred_protocol,
    )?)
}

async fn load_shardx_proxy_ctx(
    state: &AppState,
    proxy_id: &str,
) -> Result<(ProxyView, ProxyProviderMeta, i64, ShardXClient), ApiError> {
    let Some(proxy) = state.store.get_proxy_view(proxy_id).await? else {
        return Err(ApiError::coded(
            StatusCode::NOT_FOUND,
            "err.proxy_not_found",
            "proxy not found",
            None,
        ));
    };
    let Some(provider_id) = proxy.provider_id.as_deref() else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.proxy_not_shardx",
            "This proxy is not linked to a ShardX provider",
            None,
        ));
    };
    let meta = proxy.provider_meta.clone().unwrap_or_default();
    let Some(order_id) = meta.order_id else {
        return Err(ApiError::coded(
            StatusCode::BAD_REQUEST,
            "err.shardx_order_id_missing",
            "Proxy is missing a ShardX order_id",
            None,
        ));
    };
    let client = load_shardx_client(state, provider_id, StatusCode::BAD_REQUEST).await?;
    Ok((proxy, meta, order_id, client))
}

#[derive(Deserialize)]
pub(super) struct DelNpReq {
    value: bool,
}

pub(super) async fn shardx_proxy_del_np(
    State(state): State<AppState>,
    Path(proxy_id): Path<String>,
    Json(req): Json<DelNpReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (proxy, mut meta, order_id, client) = load_shardx_proxy_ctx(&state, &proxy_id).await?;
    let msg = client.set_del_np(order_id, &proxy.host, req.value).await?;

    meta.del_np = req.value;
    state
        .store
        .update_proxy_provider_meta(&proxy_id, &meta)
        .await?;
    if let Err(e) = state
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
        .await
    {
        tracing::warn!(proxy_id = %proxy_id, error = %e, "failed to record shardx_del_np event");
    }
    if let Err(e) = state.reload_snapshot().await {
        tracing::warn!(proxy_id = %proxy_id, error = %e, "failed to reload snapshot after shardx_del_np");
    }
    state.notify_change("proxies");

    Ok(Json(serde_json::json!({
        "ok": true,
        "del_np": req.value,
        "message": msg,
    })))
}

#[derive(Deserialize)]
pub(super) struct SignatureReq {
    signature: String,
}

pub(super) async fn shardx_proxy_signature(
    State(state): State<AppState>,
    Path(proxy_id): Path<String>,
    Json(req): Json<SignatureReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (proxy, mut meta, order_id, client) = load_shardx_proxy_ctx(&state, &proxy_id).await?;
    let msg = client
        .set_p0f_signature(order_id, &proxy.host, &req.signature)
        .await?;

    let clean_sig = req.signature.trim().to_ascii_lowercase();
    meta.p0f_signature = Some(clean_sig.clone());
    state
        .store
        .update_proxy_provider_meta(&proxy_id, &meta)
        .await?;
    if let Err(e) = state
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
        .await
    {
        tracing::warn!(proxy_id = %proxy_id, error = %e, "failed to record shardx_p0f_signature event");
    }
    state.notify_change("proxies");

    Ok(Json(serde_json::json!({
        "ok": true,
        "signature": clean_sig,
        "message": msg,
    })))
}

#[derive(Deserialize)]
pub(super) struct AutoRenewalReq {
    auto_renewal: bool,
}

pub(super) async fn shardx_order_auto_renewal(
    State(state): State<AppState>,
    Path((provider_id, order_id)): Path<(String, i64)>,
    Json(req): Json<AutoRenewalReq>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let client = load_shardx_client(&state, &provider_id, StatusCode::NOT_FOUND).await?;
    let msg = client.set_auto_renewal(order_id, req.auto_renewal).await?;
    state
        .store
        .update_order_auto_renewal_meta(&provider_id, order_id, req.auto_renewal)
        .await?;
    if let Err(e) = state.sync_shardx_provider(&provider_id, false).await {
        tracing::warn!(provider_id = %provider_id, order_id, error = %e, "failed to re-sync ShardX after auto-renewal toggle");
    }
    Ok(Json(serde_json::json!({
        "ok": true,
        "auto_renewal": req.auto_renewal,
        "message": msg,
    })))
}

pub(super) async fn shardx_order_renew(
    State(state): State<AppState>,
    Path((provider_id, order_id)): Path<(String, i64)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let client = load_shardx_client(&state, &provider_id, StatusCode::NOT_FOUND).await?;
    let msg = client.renew_order(order_id).await?;
    if let Err(e) = state.sync_shardx_provider(&provider_id, true).await {
        tracing::warn!(provider_id = %provider_id, order_id, error = %e, "failed to re-sync ShardX after order renewal");
    }
    Ok(Json(serde_json::json!({
        "ok": true,
        "message": msg,
    })))
}
