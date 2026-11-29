use std::sync::Arc;
use axum::{
    extract::{Extension, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration as ChronoDuration, Utc};
use dbmr::core::types::{row, row_to_json};
use dbmr::{Context, DatabaseAdapter, DbValue, Model, Query};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::modules::audit::log_audit_event;
use crate::session::{extract_token_from_headers, SessionData, SessionStore};

#[derive(Clone)]
pub struct TenantModuleState {
    pub tenants: Model,
    pub users: Model,
    pub memberships: Model,
    pub invites: Model,
    pub audit: Model,
    pub session_store: Arc<dyn SessionStore>,
    pub is_development: bool,
}

#[derive(Deserialize)]
pub struct InviteMemberPayload {
    pub email: String,
    pub role: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateTenantPayload {
    pub tenant_id: Option<String>,
    pub id: Option<String>,
    pub name: String,
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct SwitchTenantPayload {
    pub tenant_id: String,
}

#[derive(Serialize)]
pub struct SwitchTenantResponse {
    pub message: String,
    pub tenant_id: String,
    pub role: String,
    pub token: String,
}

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

pub fn build_membership_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "memberships")
        .primary_key("membership_id")
        .column("membership_id", "integer")
        .column("user_id", "required|integer")
        .column("tenant_id", "required|string")
        .column("role", "required|string")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .build()
}

pub fn build_invite_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "invites")
        .primary_key("invite_id")
        .column("invite_id", "integer")
        .column("tenant_id", "required|string")
        .column("email", "required|email")
        .column("role", "required|string")
        .column("token_hash", "required|string")
        .column("invited_by", "integer|nullable")
        .column("expires_at", "required|string")
        .column("accepted_at", "string|nullable")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .hidden(["token_hash"])
        .unique(["token_hash"])
        .build()
}

pub fn hash_invite_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    hex::encode(hasher.finalize())
}

fn make_session_cookie(token: &str, max_age: i64, is_development: bool) -> HeaderValue {
    let secure_attr = if is_development { "" } else { "; Secure" };
    let cookie = format!(
        "sprr_session={token}; Path=/; HttpOnly; SameSite=Lax{secure_attr}; Max-Age={max_age}"
    );
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub fn tenants_router(state: TenantModuleState) -> Router {
    Router::new()
        .route("/", get(list_my_tenants_handler).post(create_tenant_handler))
        .route("/switch", post(switch_tenant_handler))
        .route("/members", get(list_members_handler))
        .route("/invite", post(invite_member_handler))
        .with_state(state)
}

async fn list_my_tenants_handler(
    State(state): State<TenantModuleState>,
    session: Option<Extension<SessionData>>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Authentication required", "type": "danger" })),
        )
    })?;

    let ctx = Context::system();
    let memberships = state
        .memberships
        .find(Query::new().eq("user_id", sess.user_id), &ctx)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?;

    let mut data = Vec::new();
    for m in memberships.data {
        let tid = match m.get("tenant_id") {
            Some(DbValue::Text(t)) => t.clone(),
            _ => continue,
        };
        let role = match m.get("role") {
            Some(DbValue::Text(r)) => r.clone(),
            _ => "user".to_string(),
        };
        if let Ok(Some(t)) = state.tenants.by_id(tid.as_str(), &ctx).await {
            let mut obj = row_to_json(&t);
            if let Some(map) = obj.as_object_mut() {
                map.insert("role".to_string(), json!(role));
            }
            data.push(obj);
        }
    }

    let count = data.len();
    Ok(Json(json!({ "data": data, "count": count })))
}

async fn create_tenant_handler(
    State(state): State<TenantModuleState>,
    session: Option<Extension<SessionData>>,
    Json(payload): Json<CreateTenantPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Authentication required", "type": "danger" })),
        )
    })?;

    if payload.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "Tenant name is required", "type": "danger" })),
        ));
    }

    let tenant_id = payload
        .tenant_id
        .or(payload.id)
        .filter(|i| !i.trim().is_empty())
        .unwrap_or_else(|| format!("tenant-{}", &Uuid::new_v4().to_string()[..8]));

    let status = payload
        .status
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "active".to_string());

    let ctx = Context::system();
    if state
        .tenants
        .by_id(tenant_id.as_str(), &ctx)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?
        .is_some()
    {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({ "message": "Tenant ID already exists", "type": "danger" })),
        ));
    }

    let tenant_row = state
        .tenants
        .upsert(
            row([
                ("tenant_id", DbValue::Text(tenant_id.clone())),
                ("name", DbValue::Text(payload.name)),
                ("status", DbValue::Text(status)),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": "Failed to create tenant", "type": "danger" })),
            )
        })?;

    // Creator becomes admin of the newly created tenant
    let _ = state
        .memberships
        .insert(
            row([
                ("user_id", DbValue::from(sess.user_id)),
                ("tenant_id", DbValue::Text(tenant_id.clone())),
                ("role", DbValue::Text("admin".to_string())),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?;

    let _ = log_audit_event(
        &state.audit,
        &tenant_id,
        &sess.user_id.to_string(),
        "CREATE_TENANT",
        "tenants",
        &tenant_id,
        None,
    )
    .await;

    Ok((StatusCode::OK, Json(row_to_json(&tenant_row))))
}

async fn switch_tenant_handler(
    State(state): State<TenantModuleState>,
    headers: HeaderMap,
    Json(payload): Json<SwitchTenantPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let token = extract_token_from_headers(&headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Authentication required", "type": "danger" })),
        )
    })?;

    let mut session = state
        .session_store
        .get(&token)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.to_string(), "type": "danger" })),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "message": "Invalid or expired session", "type": "danger" })),
            )
        })?;

    let ctx = Context::system();
    let existing = state
        .tenants
        .find_one(Query::new().eq("tenant_id", payload.tenant_id.as_str()), &ctx)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?;

    if existing.is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({
                "message": format!("Target tenant '{}' does not exist.", payload.tenant_id),
                "type": "danger"
            })),
        ));
    }

    // Verify user has a membership in the target tenant and take role from membership
    let membership = state
        .memberships
        .find_one(
            Query::new()
                .eq("user_id", session.user_id)
                .eq("tenant_id", payload.tenant_id.as_str()),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "message": format!("You are not a member of workspace '{}'.", payload.tenant_id),
                    "type": "danger"
                })),
            )
        })?;

    let new_role = match membership.get("role") {
        Some(DbValue::Text(r)) => r.clone(),
        _ => "user".to_string(),
    };

    let old_tenant = session.tenant_id.clone();
    session.tenant_id = payload.tenant_id.clone();
    session.role = new_role.clone();

    let updated_token = state
        .session_store
        .update_session(&token, &session, 7 * 24 * 3600)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.to_string(), "type": "danger" })),
            )
        })?;

    let _ = log_audit_event(
        &state.audit,
        &payload.tenant_id,
        &session.user_id.to_string(),
        "SWITCH_TENANT",
        "tenants",
        &payload.tenant_id,
        Some(json!({ "previous_tenant_id": old_tenant, "role": new_role })),
    )
    .await;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        header::SET_COOKIE,
        make_session_cookie(&updated_token, 7 * 24 * 3600, state.is_development),
    );

    Ok((
        StatusCode::OK,
        resp_headers,
        Json(SwitchTenantResponse {
            message: format!("Switched to workspace '{}'", payload.tenant_id),
            tenant_id: payload.tenant_id,
            role: new_role,
            token: updated_token,
        }),
    ))
}

async fn list_members_handler(
    State(state): State<TenantModuleState>,
    session: Option<Extension<SessionData>>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Not authenticated", "type": "danger" })),
        )
    })?;

    let ctx = Context::system();
    let memberships = state
        .memberships
        .find(Query::new().eq("tenant_id", sess.tenant_id.as_str()), &ctx)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": e.message(), "type": "danger" })),
            )
        })?;

    let mut data = Vec::new();
    for m in memberships.data {
        let uid = match m.get("user_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => continue,
        };
        let role = match m.get("role") {
            Some(DbValue::Text(r)) => r.clone(),
            _ => "user".to_string(),
        };
        if let Ok(Some(u)) = state.users.by_id(uid, &ctx).await {
            let mut obj = row_to_json(&u);
            if let Some(map) = obj.as_object_mut() {
                map.insert("role".to_string(), json!(role));
                map.insert("tenant_id".to_string(), json!(sess.tenant_id));
            }
            data.push(obj);
        }
    }

    let count = data.len();
    Ok(Json(json!({ "data": data, "count": count })))
}

async fn invite_member_handler(
    State(state): State<TenantModuleState>,
    session: Option<Extension<SessionData>>,
    Json(payload): Json<InviteMemberPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Not authenticated", "type": "danger" })),
        )
    })?;

    if sess.role != "admin" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "message": "Only workspace admins can invite members.", "type": "danger" })),
        ));
    }

    let email_clean = payload.email.trim().to_lowercase();
    if email_clean.is_empty() || !email_clean.contains('@') {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "A valid email address is required.", "type": "danger" })),
        ));
    }

    let role = payload
        .role
        .filter(|r| matches!(r.as_str(), "admin" | "manager" | "user" | "viewer"))
        .unwrap_or_else(|| "user".to_string());

    let raw_token = Uuid::new_v4().to_string();
    let token_hash = hash_invite_token(&raw_token);
    let expires_at = (Utc::now() + ChronoDuration::hours(72)).to_rfc3339();

    let ctx = Context::system();
    let created = state
        .invites
        .insert(
            row([
                ("tenant_id", DbValue::from(sess.tenant_id.clone())),
                ("email", DbValue::from(email_clean.clone())),
                ("role", DbValue::from(role.clone())),
                ("token_hash", DbValue::from(token_hash)),
                ("invited_by", DbValue::from(sess.user_id)),
                ("expires_at", DbValue::from(expires_at.clone())),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| {
            let status = match e.status_code() {
                409 => StatusCode::CONFLICT,
                422 => StatusCode::UNPROCESSABLE_ENTITY,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (status, Json(json!({ "message": e.message(), "type": "danger" })))
        })?
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": "Failed to create invite", "type": "danger" })),
            )
        })?;

    let _ = log_audit_event(
        &state.audit,
        &sess.tenant_id,
        &sess.user_id.to_string(),
        "INVITE_MEMBER",
        "invites",
        &email_clean,
        Some(json!({ "email": email_clean, "role": role })),
    )
    .await;

    let mut out = row_to_json(&created);
    if let Some(map) = out.as_object_mut() {
        // Return the one-time invite token/link for delivery (email or admin copy)
        map.insert("invite_token".to_string(), json!(raw_token));
        map.insert(
            "accept_url".to_string(),
            json!(format!("/accept-invite?token={raw_token}")),
        );
    }

    Ok((StatusCode::CREATED, Json(out)))
}
