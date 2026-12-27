//! Workspaces the caller belongs to: list, create, switch, update billing/name, archive, lock, restore.
use axum::{
    extract::{Extension, Path, Query as AxumQuery, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, patch, post},
    Json, Router,
};
use dbmr::{DatabaseAdapter, DbValue, Model, Query};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::authz::{load_membership, principal, Action, Level, Principal};
use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::modules::rbac::provision_tenant;
use crate::util::{bad_request, forbidden, get_str, not_found, valid_email, ApiResult};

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
        .column("billing_name", "string|nullable")
        .column("billing_email", "string|nullable")
        .column("billing_plan", "string")
        .column("billing_address", "string|nullable")
        .column("tax_id", "string|nullable")
        .column("ui_style", "string")
        .column("ui_theme", "string")
        .column("ui_font", "string")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .unique(["tenant_id"])
        .search_columns(["name", "tenant_id", "billing_name", "billing_email"])
        .build()
}

pub fn tenants_router(state: TenantModuleState) -> Router {
    Router::new()
        .route("/", get(list_mine).post(create))
        .route("/switch", post(switch))
        .route("/current", get(current).patch(rename))
        .route("/{tenant_id}", patch(update_tenant))
        .route("/{tenant_id}/archive", post(archive_tenant))
        .route("/{tenant_id}/lock", post(lock_tenant))
        .route("/{tenant_id}/restore", post(restore_tenant))
        .with_state(state)
}

async fn require_tenant_admin(db: &Db, p: &Principal, tenant_id: &str) -> ApiResult<String> {
    if p.api_key_id.is_some() {
        return Err(forbidden("Workspace management requires a user session."));
    }
    let rows = db
        .query("SELECT status FROM tenants WHERE tenant_id = ?", &[DbValue::from(tenant_id)])
        .await?;
    let status = rows
        .first()
        .and_then(|r| get_str(r, "status"))
        .ok_or_else(|| not_found("Workspace not found."))?;
    if p.is_superadmin {
        return Ok(status);
    }
    let Some((_, perms)) = load_membership(db, p.user_id, tenant_id).await? else {
        return Err(forbidden("You are not a member of that workspace."));
    };
    if perms.get("tenants").is_some_and(|perm| perm.allows(Action::Update)) {
        return Ok(status);
    }
    Err(forbidden("Only workspace admins can manage workspace settings."))
}

#[derive(Deserialize, Default)]
pub struct ListTenantsQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

async fn list_mine(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    AxumQuery(query): AxumQuery<ListTenantsQuery>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    if p.api_key_id.is_some() {
        return Err(forbidden("Listing workspace memberships requires a user session."));
    }
    let search = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let (limit, offset) = crate::util::page_window(query.limit, query.offset);

    let (count_sql, count_params): (&str, Vec<DbValue>) = if let Some(q) = search {
        let pattern = format!("%{}%", q.to_lowercase());
        (
            "SELECT COUNT(DISTINCT t.tenant_id) AS total \
             FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             WHERE m.user_id = ? AND (LOWER(t.name) LIKE ? OR LOWER(t.tenant_id) LIKE ?)",
            vec![DbValue::from(p.user_id), DbValue::from(pattern.clone()), DbValue::from(pattern)],
        )
    } else {
        (
            "SELECT COUNT(DISTINCT t.tenant_id) AS total \
             FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             WHERE m.user_id = ?",
            vec![DbValue::from(p.user_id)],
        )
    };
    let count_rows = st.db.query(count_sql, &count_params).await?;
    let total: i128 = count_rows
        .first()
        .and_then(|r| match r.get("total") {
            Some(DbValue::Int(n)) => Some(*n),
            _ => None,
        })
        .unwrap_or(0);

    let (ids_sql, ids_params): (&str, Vec<DbValue>) = if let Some(q) = search {
        let pattern = format!("%{}%", q.to_lowercase());
        (
            "SELECT DISTINCT t.tenant_id, t.name \
             FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             WHERE m.user_id = ? AND (LOWER(t.name) LIKE ? OR LOWER(t.tenant_id) LIKE ?) \
             ORDER BY t.name, t.tenant_id LIMIT ? OFFSET ?",
            vec![
                DbValue::from(p.user_id),
                DbValue::from(pattern.clone()),
                DbValue::from(pattern),
                DbValue::from(limit),
                DbValue::from(offset),
            ],
        )
    } else {
        (
            "SELECT DISTINCT t.tenant_id, t.name \
             FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             WHERE m.user_id = ? \
             ORDER BY t.name, t.tenant_id LIMIT ? OFFSET ?",
            vec![DbValue::from(p.user_id), DbValue::from(limit), DbValue::from(offset)],
        )
    };
    let id_rows = st.db.query(ids_sql, &ids_params).await?;
    let tenant_ids: Vec<String> = id_rows.iter().filter_map(|r| get_str(r, "tenant_id")).collect();
    if tenant_ids.is_empty() {
        return Ok(Json(json!({ "data": [], "count": 0, "total": total })));
    }

    let placeholders = std::iter::repeat_n("?", tenant_ids.len()).collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT t.tenant_id, t.name, t.status, t.billing_name, t.billing_email, \
         t.billing_plan, t.billing_address, t.tax_id, t.ui_style, t.ui_theme, t.ui_font, t.created_at, \
         r.name AS role_name, rp.can_update AS can_manage_tenant \
         FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
         LEFT JOIN membership_roles mr ON mr.membership_id = m.membership_id \
         LEFT JOIN roles r ON r.role_id = mr.role_id \
         LEFT JOIN role_permissions rp ON rp.role_id = r.role_id AND rp.module_key = 'tenants' \
         WHERE m.user_id = ? AND t.tenant_id IN ({placeholders}) \
         ORDER BY t.name, t.tenant_id, r.role_id"
    );
    let mut params = Vec::with_capacity(1 + tenant_ids.len());
    params.push(DbValue::from(p.user_id));
    for tid in &tenant_ids {
        params.push(DbValue::from(tid.as_str()));
    }
    let rows = st.db.query(&sql, &params).await?;
    let mut data: Vec<Value> = Vec::new();
    for r in &rows {
        let tid = get_str(r, "tenant_id");
        let can_manage = p.is_superadmin
            || matches!(r.get("can_manage_tenant"), Some(DbValue::Bool(true)) | Some(DbValue::Int(1)));
        if data.last().is_none_or(|v| v["tenant_id"].as_str() != tid.as_deref()) {
            data.push(json!({
                "tenant_id": tid,
                "name": get_str(r, "name"),
                "status": get_str(r, "status").unwrap_or_else(|| "active".into()),
                "billing_name": get_str(r, "billing_name"),
                "billing_email": get_str(r, "billing_email"),
                "billing_plan": get_str(r, "billing_plan").unwrap_or_else(|| "free".into()),
                "billing_address": get_str(r, "billing_address"),
                "tax_id": get_str(r, "tax_id"),
                "ui_style": get_str(r, "ui_style").unwrap_or_else(|| "material".into()),
                "ui_theme": get_str(r, "ui_theme").unwrap_or_else(|| "default".into()),
                "ui_font": get_str(r, "ui_font").unwrap_or_else(|| "auto".into()),
                "created_at": get_str(r, "created_at"),
                "current": tid == p.tenant_id,
                "can_admin": can_manage,
                "roles": [],
            }));
        } else if can_manage {
            if let Some(last) = data.last_mut() {
                last["can_admin"] = json!(true);
            }
        }
        if let (Some(role), Some(last)) = (get_str(r, "role_name"), data.last_mut()) {
            if let Some(a) = last["roles"].as_array_mut() {
                a.push(json!(role));
            }
        }
    }
    Ok(Json(json!({ "data": data, "count": data.len(), "total": total })))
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

fn clean_opt(val: Option<String>, max_len: usize, label: &str) -> ApiResult<Option<Option<String>>> {
    let Some(v) = val else { return Ok(None) };
    let t = v.trim();
    if t.is_empty() {
        return Ok(Some(None));
    }
    if t.chars().count() > max_len {
        return Err(bad_request(format!("{label} must be at most {max_len} characters.")));
    }
    Ok(Some(Some(t.to_string())))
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
            "SELECT t.status FROM memberships m JOIN tenants t ON t.tenant_id = m.tenant_id \
             WHERE m.user_id = ? AND m.tenant_id = ?",
            &[DbValue::from(p.user_id), DbValue::from(body.tenant_id.as_str())],
        )
        .await?;
    let row = member.first().ok_or_else(|| forbidden("You are not a member of that workspace."))?;
    if get_str(row, "status").as_deref() == Some("archived") {
        return Err(forbidden("This workspace is archived."));
    }
    let rows = st
        .db
        .query(
            "UPDATE user_sessions SET tenant_id = ? WHERE session_id = ? RETURNING token_hash",
            &[DbValue::from(body.tenant_id.as_str()), DbValue::from(sid)],
        )
        .await?;
    if let Some(h) = rows.first().and_then(|r| get_str(r, "token_hash")) {
        st.db.cache_del(&format!("sess:{h}")).await;
    }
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

#[derive(Deserialize)]
struct UpdateTenantPayload {
    name: Option<String>,
    billing_name: Option<String>,
    billing_email: Option<String>,
    billing_plan: Option<String>,
    billing_address: Option<String>,
    tax_id: Option<String>,
    ui_style: Option<String>,
    ui_theme: Option<String>,
    ui_font: Option<String>,
}

async fn update_tenant(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Path(tenant_id): Path<String>,
    Json(body): Json<UpdateTenantPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    require_tenant_admin(&st.db, &p, &tenant_id).await?;

    let mut sets: Vec<&'static str> = Vec::new();
    let mut params: Vec<DbValue> = Vec::new();
    let mut changed = serde_json::Map::new();

    if let Some(n) = body.name {
        let n = clean_name(&n)?;
        sets.push("name = ?");
        changed.insert("name".into(), json!(n));
        params.push(DbValue::from(n));
    }
    if let Some(bn) = clean_opt(body.billing_name, 200, "Billing name")? {
        sets.push("billing_name = ?");
        changed.insert("billing_name".into(), json!(bn));
        params.push(bn.map(DbValue::from).unwrap_or(DbValue::Null));
    }
    if let Some(be) = clean_opt(body.billing_email, 254, "Billing email")? {
        if let Some(ref email) = be {
            if !valid_email(email) {
                return Err(bad_request("Invalid billing email address."));
            }
        }
        sets.push("billing_email = ?");
        changed.insert("billing_email".into(), json!(be));
        params.push(be.map(DbValue::from).unwrap_or(DbValue::Null));
    }
    if let Some(plan) = body.billing_plan {
        if !p.is_superadmin {
            return Err(forbidden("Only platform super-admins can change billing plans."));
        }
        let plan = plan.trim().to_ascii_lowercase();
        if !matches!(plan.as_str(), "free" | "pro" | "enterprise") {
            return Err(bad_request("Billing plan must be 'free', 'pro', or 'enterprise'."));
        }
        sets.push("billing_plan = ?");
        changed.insert("billing_plan".into(), json!(plan));
        params.push(DbValue::from(plan));
    }
    if let Some(ba) = clean_opt(body.billing_address, 300, "Billing address")? {
        sets.push("billing_address = ?");
        changed.insert("billing_address".into(), json!(ba));
        params.push(ba.map(DbValue::from).unwrap_or(DbValue::Null));
    }
    if let Some(tax) = clean_opt(body.tax_id, 64, "Tax ID")? {
        sets.push("tax_id = ?");
        changed.insert("tax_id".into(), json!(tax));
        params.push(tax.map(DbValue::from).unwrap_or(DbValue::Null));
    }
    if let Some(style) = body.ui_style {
        let style = style.trim().to_ascii_lowercase();
        if !matches!(
            style.as_str(),
            "material" | "material3" | "fluent" | "brutalist" | "pixel" | "neon" | "metro" | "bootstrap" | "cartoon" | "illustration" | "carbon" | "liquid-glass"
        ) {
            return Err(bad_request("Unsupported UI style."));
        }
        sets.push("ui_style = ?");
        changed.insert("ui_style".into(), json!(style));
        params.push(DbValue::from(style));
    }
    if let Some(theme) = body.ui_theme {
        let theme = theme.trim().to_ascii_lowercase();
        if !matches!(
            theme.as_str(),
            "default" | "ocean" | "forest" | "rose" | "midnight" | "gold" | "slate" | "candy" | "storm" | "royal"
        ) {
            return Err(bad_request("Unsupported UI theme."));
        }
        sets.push("ui_theme = ?");
        changed.insert("ui_theme".into(), json!(theme));
        params.push(DbValue::from(theme));
    }
    if let Some(font) = body.ui_font {
        let font = font.trim().to_string();
        if font.is_empty() || font.len() > 120 || font.contains(';') || font.contains('{') || font.contains('}') {
            return Err(bad_request("Invalid UI font value."));
        }
        sets.push("ui_font = ?");
        changed.insert("ui_font".into(), json!(font));
        params.push(DbValue::from(font));
    }

    if !sets.is_empty() {
        params.push(DbValue::from(tenant_id.as_str()));
        let sql = format!("UPDATE tenants SET {} WHERE tenant_id = ?", sets.join(", "));
        st.db.query(&sql, &params).await?;
        let _ = log_audit_event(
            &st.audit,
            &tenant_id,
            &p.user_id.to_string(),
            "TENANT_UPDATE",
            "tenants",
            &tenant_id,
            Some(Value::Object(changed)),
        )
        .await;
    }

    let t = build_tenant_model(st.db.adapter.clone())?
        .find_one(Query::new().eq("tenant_id", tenant_id.as_str()), &dbmr::Context::system())
        .await?
        .ok_or_else(|| not_found("Workspace not found."))?;
    Ok(Json(dbmr::core::types::row_to_json(&t)))
}

async fn set_tenant_status(
    st: &TenantModuleState,
    p: &Principal,
    tenant_id: &str,
    new_status: &'static str,
    audit_action: &'static str,
    message: &'static str,
) -> ApiResult<impl IntoResponse> {
    require_tenant_admin(&st.db, p, tenant_id).await?;
    if new_status == "archived" && p.tenant_id.as_deref() == Some(tenant_id) {
        return Err(bad_request(
            "Cannot archive your currently active workspace. Switch to another workspace first.",
        ));
    }
    st.db
        .query(
            "UPDATE tenants SET status = ? WHERE tenant_id = ?",
            &[DbValue::from(new_status), DbValue::from(tenant_id)],
        )
        .await?;
    st.db.cache_del(&format!("tenant_status:{tenant_id}")).await;
    let _ = log_audit_event(
        &st.audit,
        tenant_id,
        &p.user_id.to_string(),
        audit_action,
        "tenants",
        tenant_id,
        Some(json!({ "status": new_status })),
    )
    .await;
    Ok(Json(json!({
        "tenant_id": tenant_id,
        "status": new_status,
        "message": message,
    })))
}

async fn archive_tenant(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Path(tenant_id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    set_tenant_status(&st, &p, &tenant_id, "archived", "TENANT_ARCHIVE", "Workspace archived").await
}

async fn lock_tenant(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Path(tenant_id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    set_tenant_status(&st, &p, &tenant_id, "locked", "TENANT_LOCK", "Workspace locked").await
}

async fn restore_tenant(
    State(st): State<TenantModuleState>,
    p: Option<Extension<Principal>>,
    Path(tenant_id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    set_tenant_status(&st, &p, &tenant_id, "active", "TENANT_RESTORE", "Workspace restored to active").await
}
