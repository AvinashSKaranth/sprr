//! Tenant-scoped API keys bound to one role. The key is shown once; only its SHA-256 is
//! stored. A key can never exceed its creator's permissions at creation time and dies
//! with the creator's membership (see `authz::resolve_api_key`).
use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get},
    Json, Router,
};
use chrono::Duration;
use dbmr::{DbValue, Model};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::authz::{load_role, principal, Action, Level, Principal, API_KEY_PREFIX};
use crate::db::Db;
use crate::modules::audit::record as audit_record;
use crate::util::{bad_request, forbidden, get_i64, get_str, not_found, now, random_token, sha256_hex, ts, ApiResult};

#[derive(Clone)]
pub struct ApiKeyState {
    pub db: Db,
    pub audit: Model,
}

pub fn api_keys_router(state: ApiKeyState) -> Router {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{api_key_id}", delete(revoke))
        .with_state(state)
}

async fn list(State(st): State<ApiKeyState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let level = p.require("api_keys", Action::Read, Level::Own)?;
    let mut sql = "SELECT k.api_key_id, k.name, k.key_prefix, k.role_id, r.name AS role_name, k.created_by, \
                   k.last_used_at, k.expires_at, k.revoked_at, k.created_at \
                   FROM api_keys k JOIN roles r ON r.role_id = k.role_id WHERE k.tenant_id = ?"
        .to_string();
    let mut params = vec![DbValue::from(p.tenant()?)];
    if level == Level::Own {
        sql.push_str(" AND k.created_by = ?");
        params.push(DbValue::from(p.user_id.to_string()));
    }
    sql.push_str(" ORDER BY k.api_key_id DESC");
    let rows = st.db.query(&sql, &params).await?;
    let data: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "api_key_id": get_i64(r, "api_key_id"),
                "name": get_str(r, "name"),
                "key_prefix": get_str(r, "key_prefix"),
                "role_id": get_i64(r, "role_id"),
                "role_name": get_str(r, "role_name"),
                "created_by": get_str(r, "created_by"),
                "last_used_at": get_str(r, "last_used_at"),
                "expires_at": get_str(r, "expires_at"),
                "revoked_at": get_str(r, "revoked_at"),
                "created_at": get_str(r, "created_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
struct CreatePayload {
    name: String,
    role_id: i64,
    expires_in_days: Option<i64>,
}

async fn create(
    State(st): State<ApiKeyState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<CreatePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    if p.api_key_id.is_some() {
        return Err(forbidden("API keys cannot mint API keys."));
    }
    if !p.email_verified {
        return Err(forbidden("Verify your email address before creating API keys."));
    }
    p.require("api_keys", Action::Write, Level::Own)?;
    let tenant = p.tenant()?.to_string();
    let t_status = st
        .db
        .query("SELECT status FROM tenants WHERE tenant_id = ?", &[DbValue::from(tenant.as_str())])
        .await?
        .first()
        .and_then(|r| get_str(r, "status"))
        .unwrap_or_else(|| "active".into());
    if t_status == "locked" || t_status == "archived" {
        return Err(forbidden(format!("Workspace is {t_status}.")));
    }
    let name = body.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(bad_request("Key name is required (max 100 characters)."));
    }
    let role = st
        .db
        .query(
            "SELECT role_id FROM roles WHERE role_id = ? AND tenant_id = ?",
            &[DbValue::from(body.role_id), DbValue::from(tenant.as_str())],
        )
        .await?;
    if role.is_empty() {
        return Err(bad_request("Unknown role for this workspace."));
    }
    let (_, perms) = load_role(&st.db, body.role_id).await?;
    if !p.is_superadmin {
        for (module, want) in &perms {
            let mut want = *want;
            want.global = false;
            if !want.within(&p.perms.get(module).copied().unwrap_or_default()) {
                return Err(forbidden(format!(
                    "That role grants more on '{module}' than you hold; pick a narrower role."
                )));
            }
        }
    }
    let prefix: String = random_token(6).replace(['-', '_'], "x").chars().take(8).collect();
    let key = format!("{API_KEY_PREFIX}{prefix}_{}", random_token(32));
    let expires = body
        .expires_in_days
        .filter(|d| *d > 0)
        .map(|d| ts(now() + Duration::days(d.min(3650))));
    let rows = st
        .db
        .query(
            &format!(
                "INSERT INTO api_keys (tenant_id, role_id, name, key_prefix, key_hash, created_by, expires_at) \
                 VALUES (?, ?, ?, ?, ?, ?, {}) RETURNING api_key_id",
                st.db.ts()
            ),
            &[
                DbValue::from(tenant.as_str()),
                DbValue::from(body.role_id),
                DbValue::from(name),
                DbValue::from(prefix.as_str()),
                DbValue::from(sha256_hex(&key)),
                DbValue::from(p.user_id.to_string()),
                expires.clone().map_or(DbValue::Null, DbValue::from),
            ],
        )
        .await?;
    let id = rows.first().and_then(|r| get_i64(r, "api_key_id"));
    audit_record(&st.audit, &p, &tenant, "API_KEY_CREATE", "api_keys", &id.unwrap_or_default().to_string(), json!({ "name": name, "role_id": body.role_id })).await;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "api_key_id": id,
            "name": name,
            "key_prefix": prefix,
            "role_id": body.role_id,
            "expires_at": expires,
            "key": key,
            "message": "Copy this key now; it will not be shown again.",
        })),
    ))
}

async fn revoke(
    State(st): State<ApiKeyState>,
    p: Option<Extension<Principal>>,
    Path(id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let level = p.require("api_keys", Action::Delete, Level::Own)?;
    let tenant = p.tenant()?.to_string();
    let t_status = st
        .db
        .query("SELECT status FROM tenants WHERE tenant_id = ?", &[DbValue::from(tenant.as_str())])
        .await?
        .first()
        .and_then(|r| get_str(r, "status"))
        .unwrap_or_else(|| "active".into());
    if t_status == "locked" || t_status == "archived" {
        return Err(forbidden(format!("Workspace is {t_status}.")));
    }
    let mut sql = format!(
        "UPDATE api_keys SET revoked_at = {} WHERE api_key_id = ? AND tenant_id = ? AND revoked_at IS NULL",
        st.db.ts()
    );
    let mut params = vec![DbValue::from(ts(now())), DbValue::from(id), DbValue::from(tenant.as_str())];
    if level == Level::Own {
        sql.push_str(" AND created_by = ?");
        params.push(DbValue::from(p.user_id.to_string()));
    }
    sql.push_str(" RETURNING api_key_id, key_hash");
    let rows = st.db.query(&sql, &params).await?;
    let Some(row) = rows.first() else {
        return Err(not_found("API key not found."));
    };
    if let Some(h) = get_str(row, "key_hash") {
        st.db.cache_del(&format!("apikey:{h}")).await;
    }
    audit_record(&st.audit, &p, &tenant, "API_KEY_REVOKE", "api_keys", &id.to_string(), json!({})).await;
    Ok(Json(json!({ "message": "API key revoked", "type": "success" })))
}
