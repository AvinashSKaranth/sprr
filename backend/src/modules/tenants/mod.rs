//! Workspaces the caller belongs to: list, create, switch, rename.
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use dbmr::{DatabaseAdapter, DbValue, Model, Query};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::authz::{principal, Action, Level, Principal};
use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::modules::rbac::provision_tenant;
use crate::util::{bad_request, forbidden, get_str, not_found, ApiResult};

#[derive(Clone)]
pub struct TenantModuleState {
    pub db: Db,
    pub audit: Model,
}

/// dbmr model, used for the OpenAPI schema and system lookups.
pub fn build_tenant_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "tenants")
        .primary_key("tenant_id")
        .column("tenant_id", "required|string")
        .column("name", "required|string|maxLength:100")
        .column("status", "string")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .unique(["tenant_id"])
        .search_columns(["name", "tenant_id"])
        .build()
}

pub fn tenants_router(state: TenantModuleState) -> Router {
    Router::new()
        .route("/", get(list_mine).post(create))
        .route("/switch", post(switch))
        .route("/current", get(current).patch(rename))
        .with_state(state)
}

async fn list_mine(State(st): State<TenantModuleState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let rows = st
        .db
        .query(
            "SELECT t.tenant_id, t.name, t.status, t.created_at, r.name AS role_name \
             FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             LEFT JOIN membership_roles mr ON mr.membership_id = m.membership_id \
             LEFT JOIN roles r ON r.role_id = mr.role_id \
             WHERE m.user_id = ? ORDER BY t.name, t.tenant_id, r.role_id",
            &[DbValue::from(p.user_id)],
        )
        .await?;
    let mut data: Vec<Value> = Vec::new();
    for r in &rows {
        let tid = get_str(r, "tenant_id");
        if data.last().is_none_or(|v| v["tenant_id"].as_str() != tid.as_deref()) {
            data.push(json!({
                "tenant_id": tid,
                "name": get_str(r, "name"),
                "status": get_str(r, "status"),
                "created_at": get_str(r, "created_at"),
                "current": tid == p.tenant_id,
                "roles": [],
            }));
        }
        if let (Some(role), Some(last)) = (get_str(r, "role_name"), data.last_mut()) {
            if let Some(a) = last["roles"].as_array_mut() {
                a.push(json!(role));
            }
        }
    }
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
struct NamePayload {
    name: String,
}

fn clean_name(n: &str) -> ApiResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 100 {
        return Err(bad_request("Workspace name is required (max 100 characters)."));
    }
    Ok(n.to_string())
}

/// Any signed-in user may create a workspace; they become its Admin.
async fn create(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<NamePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    if p.api_key_id.is_some() {
        return Err(forbidden("API keys cannot create workspaces."));
    }
    let name = clean_name(&body.name)?;
    let tenant_id = provision_tenant(&st.db, &name, p.user_id).await?;
    let _ = log_audit_event(&st.audit, &tenant_id, &p.user_id.to_string(), "TENANT_CREATE", "tenants", &tenant_id, Some(json!({ "name": name }))).await;
    Ok((StatusCode::CREATED, Json(json!({ "tenant_id": tenant_id, "name": name }))))
}

#[derive(Deserialize)]
struct SwitchPayload {
    tenant_id: String,
}

async fn switch(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<SwitchPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let sid = p
        .session_id
        .clone()
        .ok_or_else(|| forbidden("API keys are bound to one workspace."))?;
    let member = st
        .db
        .query(
            "SELECT 1 AS x FROM memberships WHERE user_id = ? AND tenant_id = ?",
            &[DbValue::from(p.user_id), DbValue::from(body.tenant_id.as_str())],
        )
        .await?;
    if member.is_empty() {
        return Err(forbidden("You are not a member of that workspace."));
    }
    st.db
        .query(
            "UPDATE user_sessions SET tenant_id = ? WHERE session_id = ?",
            &[DbValue::from(body.tenant_id.as_str()), DbValue::from(sid)],
        )
        .await?;
    let _ = log_audit_event(&st.audit, &body.tenant_id, &p.user_id.to_string(), "SWITCH_TENANT", "tenants", &body.tenant_id, None).await;
    Ok(Json(json!({ "message": "Workspace switched", "type": "success", "tenant_id": body.tenant_id })))
}

async fn current(State(st): State<TenantModuleState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tid = p.tenant()?;
    let t = build_tenant_model(st.db.adapter.clone())?
        .find_one(Query::new().eq("tenant_id", tid), &dbmr::Context::system())
        .await?
        .ok_or_else(|| not_found("Workspace not found."))?;
    Ok(Json(dbmr::core::types::row_to_json(&t)))
}

async fn rename(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<NamePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("tenants", Action::Update, Level::Tenant)?;
    let tid = p.tenant()?.to_string();
    let name = clean_name(&body.name)?;
    st.db
        .query("UPDATE tenants SET name = ? WHERE tenant_id = ?", &[DbValue::from(name.as_str()), DbValue::from(tid.as_str())])
        .await?;
    let _ = log_audit_event(&st.audit, &tid, &p.user_id.to_string(), "TENANT_RENAME", "tenants", &tid, Some(json!({ "name": name }))).await;
    Ok(Json(json!({ "tenant_id": tid, "name": name })))
}
