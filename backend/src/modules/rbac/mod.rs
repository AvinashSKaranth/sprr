//! Roles, the role × module permission matrix, members and invites for the active workspace.
use std::collections::BTreeMap;

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, put},
    Json, Router,
};
use chrono::Duration;
use dbmr::{DbValue, Model, RowMap};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::authz::{principal, Action, Level, Perm, Principal};
use crate::db::Db;
use crate::modules::audit::record;
use crate::modules::auth::{password::hash_password, tokens};
use crate::modules::outbox;
use crate::modules::auth::providers::AuthProvidersConfig;
use crate::util::{
    bad_request, conflict, forbidden, get_bool, get_i64, get_str, normalize_email, not_found, now,
    random_token, sha256_hex, ts, valid_email, ApiResult,
};


#[derive(Clone)]
pub struct RbacState {
    pub db: Db,
    pub audit: Model,
    pub providers: AuthProvidersConfig,
    pub is_development: bool,
    pub superadmins: std::sync::Arc<Vec<String>>,
}

pub fn rbac_router(state: RbacState) -> Router {
    Router::new()
        .route("/modules", get(list_modules))
        .route("/roles", get(list_roles).post(create_role))
        .route(
            "/roles/{role_id}",
            get(get_role).patch(update_role).delete(delete_role),
        )
        .route("/roles/{role_id}/permissions", put(set_permissions))
        .route("/members", get(list_members).post(create_member))
        .route(
            "/members/{user_id}",
            axum::routing::delete(remove_member),
        )
        .route("/members/{user_id}/roles", put(set_member_roles))
        .route("/invites", get(list_invites).post(create_invite))
        .route("/invites/{invite_id}", axum::routing::delete(revoke_invite))
        .with_state(state)
}

pub fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

// ---------------------------------------------------------------------------
// System roles + tenant provisioning
// ---------------------------------------------------------------------------

fn full(tenant: bool, approve: bool) -> Perm {
    Perm {
        read: true,
        write: true,
        update: true,
        delete: true,
        approve,
        tenant,
        global: false,
    }
}

/// Out-of-the-box workspace system role: `Tenant Admin` (full tenant-scoped control, never global).
/// Superadmin is platform-wide via `users.is_superadmin`.
pub fn system_roles(modules: &[String], _business: &[String]) -> Vec<(&'static str, &'static str, BTreeMap<String, Perm>)> {
    let pick = |keys: &[&str], p: Perm| -> BTreeMap<String, Perm> {
        modules
            .iter()
            .filter(|m| keys.contains(&m.as_str()))
            .map(|m| (m.clone(), p))
            .collect()
    };
    let all: Vec<&str> = modules.iter().map(String::as_str).collect();
    vec![("Tenant Admin", "Full control of the workspace", pick(&all, full(true, true)))]
}

#[allow(dead_code)]
async fn business_module_keys(db: &Db) -> ApiResult<Vec<String>> {
    Ok(db
        .query("SELECT module_key FROM modules WHERE business = ? ORDER BY sort_order", &[DbValue::Bool(true)])
        .await?
        .iter()
        .filter_map(|r| get_str(r, "module_key"))
        .collect())
}

async fn module_keys(db: &Db) -> ApiResult<Vec<String>> {
    Ok(db
        .query("SELECT module_key FROM modules ORDER BY sort_order", &[])
        .await?
        .iter()
        .filter_map(|r| get_str(r, "module_key"))
        .collect())
}

async fn write_permissions(db: &Db, role_id: i64, perms: &BTreeMap<String, Perm>) -> ApiResult<()> {
    db.query(
        "DELETE FROM role_permissions WHERE role_id = ?",
        &[DbValue::from(role_id)],
    )
    .await?;
    for (module, p) in perms {
        if p.values().iter().all(|v| !v) {
            continue;
        }
        let mut params = vec![DbValue::from(role_id), DbValue::from(module.as_str())];
        params.extend(p.values().iter().map(|b| DbValue::Bool(*b)));
        db.query(
            &format!(
                "INSERT INTO role_permissions (role_id, module_key, {}) VALUES (?, ?, {})",
                Perm::COLUMNS.join(", "),
                placeholders(7)
            ),
            &params,
        )
        .await?;
    }
    Ok(())
}

async fn insert_role(
    db: &Db,
    tenant_id: &str,
    name: &str,
    description: Option<&str>,
    is_system: bool,
) -> ApiResult<i64> {
    let rows = db
        .query(
            "INSERT INTO roles (tenant_id, name, description, is_system) VALUES (?, ?, ?, ?) RETURNING role_id",
            &[
                DbValue::from(tenant_id),
                DbValue::from(name),
                description.map_or(DbValue::Null, DbValue::from),
                DbValue::Bool(is_system),
            ],
        )
        .await?;
    rows.first()
        .and_then(|r| get_i64(r, "role_id"))
        .ok_or_else(|| "role insert returned no id".to_string().into())
}

/// Membership with the given roles; returns membership_id.
pub async fn add_membership(db: &Db, user_id: i64, tenant_id: &str, role_ids: &[i64]) -> ApiResult<i64> {
    let existing = db
        .query(
            "SELECT membership_id FROM memberships WHERE user_id = ? AND tenant_id = ?",
            &[DbValue::from(user_id), DbValue::from(tenant_id)],
        )
        .await?;
    let membership_id = match existing.first().and_then(|r| get_i64(r, "membership_id")) {
        Some(id) => id,
        None => db
            .query(
                "INSERT INTO memberships (user_id, tenant_id) VALUES (?, ?) RETURNING membership_id",
                &[DbValue::from(user_id), DbValue::from(tenant_id)],
            )
            .await?
            .first()
            .and_then(|r| get_i64(r, "membership_id"))
            .ok_or_else(|| "membership insert returned no id".to_string())?,
    };
    for rid in role_ids {
        let has = db
            .query(
                "SELECT 1 AS x FROM membership_roles WHERE membership_id = ? AND role_id = ?",
                &[DbValue::from(membership_id), DbValue::from(*rid)],
            )
            .await?;
        if has.is_empty() {
            db.query(
                "INSERT INTO membership_roles (membership_id, role_id) VALUES (?, ?)",
                &[DbValue::from(membership_id), DbValue::from(*rid)],
            )
            .await?;
        }
    }
    db.cache_del(&format!("perm:{user_id}:{tenant_id}")).await;
    Ok(membership_id)
}

/// New workspace with the `Tenant Admin` system role; `owner` becomes its Tenant Admin.
pub async fn provision_tenant(db: &Db, name: &str, owner: i64) -> ApiResult<String> {
    let tenant_id = format!("tenant-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let (tx, txdb) = db.begin().await?;
    txdb.query(
        "INSERT INTO tenants (tenant_id, name, status) VALUES (?, ?, 'active')",
        &[DbValue::from(tenant_id.as_str()), DbValue::from(name)],
    )
    .await?;
    let modules = module_keys(&txdb).await?;
    let mut admin_role = 0;
    for (role, desc, perms) in system_roles(&modules, &[]) {
        let id = insert_role(&txdb, &tenant_id, role, Some(desc), true).await?;
        write_permissions(&txdb, id, &perms).await?;
        if role == "Tenant Admin" {
            admin_role = id;
        }
    }
    add_membership(&txdb, owner, &tenant_id, &[admin_role]).await?;
    drop(txdb);
    tx.commit().await?;
    db.cache_del("all_tenants").await;
    Ok(tenant_id)
}

pub async fn role_id_by_name(db: &Db, tenant_id: &str, name: &str) -> ApiResult<Option<i64>> {
    Ok(db
        .query(
            "SELECT role_id FROM roles WHERE tenant_id = ? AND name = ?",
            &[DbValue::from(tenant_id), DbValue::from(name)],
        )
        .await?
        .first()
        .and_then(|r| get_i64(r, "role_id")))
}

/// Role ids must exist in `tenant_id`; duplicates removed.
async fn check_role_ids(db: &Db, tenant_id: &str, ids: &[i64]) -> ApiResult<Vec<i64>> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(ids);
    }
    let mut params = vec![DbValue::from(tenant_id)];
    params.extend(ids.iter().map(|i| DbValue::from(*i)));
    let found = db
        .query(
            &format!(
                "SELECT role_id FROM roles WHERE tenant_id = ? AND role_id IN ({})",
                placeholders(ids.len())
            ),
            &params,
        )
        .await?;
    if found.len() != ids.len() {
        return Err(bad_request("Unknown role for this workspace."));
    }
    Ok(ids)
}

/// Non-superadmins may only hand out permissions they hold themselves, and never `global`.
fn ensure_grantable(p: &Principal, perms: &BTreeMap<String, Perm>) -> ApiResult<()> {
    if p.is_superadmin {
        return Ok(());
    }
    for (module, want) in perms {
        if want.global {
            return Err(forbidden("Only a platform super-admin can grant global access."));
        }
        let have = p.perms.get(module).copied().unwrap_or_default();
        if !want.within(&have) {
            return Err(forbidden(format!(
                "You cannot grant permissions on '{module}' that you do not hold."
            )));
        }
    }
    Ok(())
}

async fn ensure_roles_grantable(db: &Db, p: &Principal, role_ids: &[i64]) -> ApiResult<()> {
    for rid in role_ids {
        let (_, perms) = crate::authz::load_role(db, *rid).await?;
        ensure_grantable(p, &perms)?;
    }
    Ok(())
}

/// At least one member must keep the Tenant Admin role.
async fn ensure_admin_remains(db: &Db, tenant_id: &str) -> ApiResult<()> {
    let rows = db
        .query(
            "SELECT COUNT(*) AS n FROM membership_roles mr \
             JOIN roles r ON r.role_id = mr.role_id \
             WHERE r.tenant_id = ? AND r.name = 'Tenant Admin' AND r.is_system = ?",
            &[DbValue::from(tenant_id), DbValue::Bool(true)],
        )
        .await?;
    if rows.first().and_then(|r| get_i64(r, "n")).unwrap_or(0) == 0 {
        return Err(conflict("A workspace must keep at least one Tenant Admin."));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Modules & roles
// ---------------------------------------------------------------------------

async fn list_modules(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    principal(p)?;
    let rows = st
        .db
        .query(
            "SELECT module_key, name, description, owner_column, sort_order FROM modules ORDER BY sort_order",
            &[],
        )
        .await?;
    let data: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "module_key": get_str(r, "module_key"),
                "name": get_str(r, "name"),
                "description": get_str(r, "description"),
                "has_owner": get_str(r, "owner_column").is_some(),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data })))
}

fn role_rows_to_json(rows: &[RowMap]) -> Vec<Value> {
    let mut out: Vec<(i64, Value, BTreeMap<String, Perm>)> = Vec::new();
    for r in rows {
        let Some(id) = get_i64(r, "role_id") else { continue };
        if out.last().is_none_or(|(last, _, _)| *last != id) {
            out.push((
                id,
                json!({
                    "role_id": id,
                    "name": get_str(r, "name"),
                    "description": get_str(r, "description"),
                    "is_system": get_bool(r, "is_system"),
                    "member_count": get_i64(r, "member_count").unwrap_or(0),
                }),
                BTreeMap::new(),
            ));
        }
        if let (Some(m), Some((_, _, perms))) = (get_str(r, "module_key"), out.last_mut()) {
            perms.insert(m, Perm::from_row(r));
        }
    }
    out.into_iter()
        .map(|(_, mut v, perms)| {
            v["permissions"] = json!(perms);
            v
        })
        .collect()
}

async fn fetch_roles(db: &Db, tenant_id: &str, role_id: Option<i64>) -> ApiResult<Vec<Value>> {
    let mut params = vec![DbValue::from(tenant_id)];
    let mut filter = String::new();
    if let Some(id) = role_id {
        filter = " AND r.role_id = ?".into();
        params.push(DbValue::from(id));
    }
    let rows = db
        .query(
            &format!(
                "SELECT r.role_id, r.name, r.description, r.is_system, \
                 (SELECT COUNT(*) FROM membership_roles mr WHERE mr.role_id = r.role_id) AS member_count, \
                 rp.module_key, rp.can_read, rp.can_write, rp.can_update, rp.can_delete, \
                 rp.can_approve, rp.can_tenant, rp.can_global \
                 FROM roles r LEFT JOIN role_permissions rp ON rp.role_id = r.role_id \
                 WHERE r.tenant_id = ?{filter} ORDER BY r.is_system DESC, r.role_id"
            ),
            &params,
        )
        .await?;
    Ok(role_rows_to_json(&rows))
}

async fn list_roles(State(st): State<RbacState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Read, Level::Tenant)?;
    let data = fetch_roles(&st.db, p.tenant()?, None).await?;
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

async fn get_role(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(role_id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Read, Level::Tenant)?;
    let role = fetch_roles(&st.db, p.tenant()?, Some(role_id))
        .await?
        .pop()
        .ok_or_else(|| not_found("Role not found."))?;
    Ok(Json(role))
}

#[derive(Deserialize)]
struct RolePayload {
    name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    permissions: Option<BTreeMap<String, Perm>>,
}

async fn validate_modules(db: &Db, perms: &BTreeMap<String, Perm>) -> ApiResult<()> {
    let known = module_keys(db).await?;
    if let Some(m) = perms.keys().find(|k| !known.contains(k)) {
        return Err(bad_request(format!("Unknown module '{m}'.")));
    }
    Ok(())
}

async fn create_role(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<RolePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Write, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let name = body.name.as_deref().map(str::trim).unwrap_or_default();
    if name.is_empty() || name.len() > 60 {
        return Err(bad_request("Role name is required (max 60 characters)."));
    }
    let perms = body.permissions.unwrap_or_default();
    validate_modules(&st.db, &perms).await?;
    ensure_grantable(&p, &perms)?;
    if role_id_by_name(&st.db, &tenant, name).await?.is_some() {
        return Err(conflict("A role with this name already exists."));
    }
    let (tx, txdb) = st.db.begin().await?;
    let role_id = insert_role(&txdb, &tenant, name, body.description.as_deref(), false).await?;
    write_permissions(&txdb, role_id, &perms).await?;
    drop(txdb);
    tx.commit().await?;
    record(&st.audit, &p, &tenant, "ROLE_CREATE", "roles", &role_id.to_string(), json!({ "name": name, "permissions": perms })).await;
    let role = fetch_roles(&st.db, &tenant, Some(role_id)).await?.pop();
    Ok((StatusCode::CREATED, Json(role)))
}

async fn load_tenant_role(db: &Db, tenant: &str, role_id: i64) -> ApiResult<RowMap> {
    db.query(
        "SELECT role_id, name, is_system FROM roles WHERE role_id = ? AND tenant_id = ?",
        &[DbValue::from(role_id), DbValue::from(tenant)],
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| not_found("Role not found."))
}

async fn update_role(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(role_id): Path<i64>,
    Json(body): Json<RolePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Update, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let role = load_tenant_role(&st.db, &tenant, role_id).await?;
    if let Some(name) = body.name.as_deref().map(str::trim) {
        if get_bool(&role, "is_system") {
            return Err(bad_request("System roles cannot be renamed."));
        }
        if name.is_empty() || name.len() > 60 {
            return Err(bad_request("Role name is required (max 60 characters)."));
        }
        if role_id_by_name(&st.db, &tenant, name).await?.is_some_and(|id| id != role_id) {
            return Err(conflict("A role with this name already exists."));
        }
        st.db
            .query("UPDATE roles SET name = ? WHERE role_id = ?", &[DbValue::from(name), DbValue::from(role_id)])
            .await?;
    }
    if let Some(d) = body.description.as_deref() {
        st.db
            .query("UPDATE roles SET description = ? WHERE role_id = ?", &[DbValue::from(d), DbValue::from(role_id)])
            .await?;
    }
    if let Some(perms) = body.permissions {
        apply_permissions(&st, &p, &tenant, &role, perms).await?;
    }
    record(&st.audit, &p, &tenant, "ROLE_UPDATE", "roles", &role_id.to_string(), json!({ "name": body.name, "description": body.description })).await;
    Ok(Json(fetch_roles(&st.db, &tenant, Some(role_id)).await?.pop()))
}

async fn apply_permissions(
    st: &RbacState,
    p: &Principal,
    tenant: &str,
    role: &RowMap,
    perms: BTreeMap<String, Perm>,
) -> ApiResult<()> {
    let role_id = get_i64(role, "role_id").unwrap_or_default();
    if get_bool(role, "is_system") && get_str(role, "name").as_deref() == Some("Tenant Admin") {
        return Err(bad_request("The Tenant Admin role's permissions are fixed."));
    }
    validate_modules(&st.db, &perms).await?;
    ensure_grantable(p, &perms)?;
    let (tx, txdb) = st.db.begin().await?;
    write_permissions(&txdb, role_id, &perms).await?;
    drop(txdb);
    tx.commit().await?;
    st.db.cache_incr(&format!("perm_ver:{tenant}")).await;
    record(&st.audit, p, tenant, "ROLE_PERMISSIONS", "roles", &role_id.to_string(), json!({ "permissions": perms })).await;
    Ok(())
}

async fn set_permissions(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(role_id): Path<i64>,
    Json(perms): Json<BTreeMap<String, Perm>>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Update, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let role = load_tenant_role(&st.db, &tenant, role_id).await?;
    apply_permissions(&st, &p, &tenant, &role, perms).await?;
    Ok(Json(fetch_roles(&st.db, &tenant, Some(role_id)).await?.pop()))
}

async fn delete_role(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(role_id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("roles", Action::Delete, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let role = load_tenant_role(&st.db, &tenant, role_id).await?;
    if get_bool(&role, "is_system") {
        return Err(bad_request("System roles cannot be deleted."));
    }
    st.db
        .query("DELETE FROM roles WHERE role_id = ?", &[DbValue::from(role_id)])
        .await?;
    st.db.cache_incr(&format!("perm_ver:{tenant}")).await;
    record(&st.audit, &p, &tenant, "ROLE_DELETE", "roles", &role_id.to_string(), json!({ "name": get_str(&role, "name") })).await;
    Ok(Json(json!({ "message": "Role deleted", "type": "success" })))
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

async fn list_members(State(st): State<RbacState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Read, Level::Tenant)?;
    let tenant = p.tenant()?;
    let rows = st
        .db
        .query(
            "SELECT m.membership_id, u.user_id, u.email, u.email_verified_at, u.totp_enabled_at, \
             u.locked_until, m.created_at, r.role_id, r.name AS role_name \
             FROM memberships m JOIN users u ON u.user_id = m.user_id \
             LEFT JOIN membership_roles mr ON mr.membership_id = m.membership_id \
             LEFT JOIN roles r ON r.role_id = mr.role_id \
             WHERE m.tenant_id = ? ORDER BY u.email, r.role_id",
            &[DbValue::from(tenant)],
        )
        .await?;
    let mut data: Vec<Value> = Vec::new();
    for r in &rows {
        let uid = get_i64(r, "user_id");
        if data.last().is_none_or(|v| v["user_id"].as_i64() != uid) {
            data.push(json!({
                "user_id": uid,
                "email": get_str(r, "email"),
                "email_verified": get_str(r, "email_verified_at").is_some(),
                "mfa_enabled": get_str(r, "totp_enabled_at").is_some(),
                "locked_until": get_str(r, "locked_until"),
                "joined_at": get_str(r, "created_at"),
                "roles": [],
            }));
        }
        if let (Some(rid), Some(last)) = (get_i64(r, "role_id"), data.last_mut()) {
            if let Some(arr) = last["roles"].as_array_mut() {
                arr.push(json!({ "role_id": rid, "name": get_str(r, "role_name") }));
            }
        }
    }
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
struct MemberRolesPayload {
    role_ids: Vec<i64>,
}

async fn membership_id(db: &Db, tenant: &str, user_id: i64) -> ApiResult<i64> {
    db.query(
        "SELECT membership_id FROM memberships WHERE tenant_id = ? AND user_id = ?",
        &[DbValue::from(tenant), DbValue::from(user_id)],
    )
    .await?
    .first()
    .and_then(|r| get_i64(r, "membership_id"))
    .ok_or_else(|| not_found("Member not found."))
}

async fn set_member_roles(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(user_id): Path<i64>,
    Json(body): Json<MemberRolesPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Update, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let mid = membership_id(&st.db, &tenant, user_id).await?;
    let role_ids = check_role_ids(&st.db, &tenant, &body.role_ids).await?;
    ensure_roles_grantable(&st.db, &p, &role_ids).await?;
    let (tx, txdb) = st.db.begin().await?;
    // Serialize last-admin checks per workspace across concurrent requests.
    txdb.query(
        "SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtext('rbac-admin:' || ?))",
        &[DbValue::from(tenant.as_str())],
    )
    .await?;
    txdb.query("DELETE FROM membership_roles WHERE membership_id = ?", &[DbValue::from(mid)])
        .await?;
    add_membership(&txdb, user_id, &tenant, &role_ids).await?;
    ensure_admin_remains(&txdb, &tenant).await?;
    drop(txdb);
    tx.commit().await?;
    st.db.cache_del(&format!("perm:{user_id}:{tenant}")).await;
    st.db.cache_incr(&format!("perm_ver:{tenant}")).await;
    record(&st.audit, &p, &tenant, "MEMBER_ROLES", "users", &user_id.to_string(), json!({ "role_ids": role_ids })).await;
    Ok(Json(json!({ "message": "Roles updated", "type": "success", "role_ids": role_ids })))
}

async fn remove_member(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(user_id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Delete, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let mid = membership_id(&st.db, &tenant, user_id).await?;
    let (tx, txdb) = st.db.begin().await?;
    txdb.query(
        "SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtext('rbac-admin:' || ?))",
        &[DbValue::from(tenant.as_str())],
    )
    .await?;
    txdb.query("DELETE FROM memberships WHERE membership_id = ?", &[DbValue::from(mid)])
        .await?;
    // Revoke API keys belonging to the removed member so re-adding them never revives old keys.
    let revoked_keys = txdb
        .query(
            &format!(
                "UPDATE api_keys SET revoked_at = {} WHERE tenant_id = ? AND created_by = ? AND revoked_at IS NULL RETURNING key_hash",
                st.db.ts()
            ),
            &[DbValue::from(ts(now())), DbValue::from(tenant.as_str()), DbValue::from(user_id.to_string())],
        )
        .await?;
    ensure_admin_remains(&txdb, &tenant).await?;
    drop(txdb);
    tx.commit().await?;
    for r in &revoked_keys {
        if let Some(h) = get_str(r, "key_hash") {
            st.db.cache_del(&format!("apikey:{h}")).await;
        }
    }
    st.db.cache_del(&format!("perm:{user_id}:{tenant}")).await;
    st.db.cache_incr(&format!("perm_ver:{tenant}")).await;
    record(&st.audit, &p, &tenant, "MEMBER_REMOVE", "users", &user_id.to_string(), json!({})).await;
    Ok(Json(json!({ "message": "Member removed", "type": "success" })))
}

#[derive(Deserialize)]
struct CreateMemberPayload {
    email: String,
    #[serde(default)]
    role_ids: Vec<i64>,
    password: Option<String>,
}

/// Tenant admin creates a brand-new account directly. Existing accounts must be invited
/// (they consent by accepting).
async fn create_member(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<CreateMemberPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Write, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(bad_request("Valid email address is required."));
    }
    let role_ids = default_roles(&st.db, &tenant, &body.role_ids).await?;
    ensure_roles_grantable(&st.db, &p, &role_ids).await?;
    if st.superadmins.iter().any(|s| s == &email) {
        return Err(forbidden("This email address is reserved for platform administration."));
    }
    let exists = st
        .db
        .query("SELECT user_id FROM users WHERE email = ?", &[DbValue::from(email.as_str())])
        .await?;
    if !exists.is_empty() {
        return Err(conflict("This email already has an account; send an invite instead."));
    }
    // Never accept a caller-chosen password for an unowned email: generate an unguessable
    // password and require the recipient to set their own via the emailed link.
    let password = random_token(32);
    let hash = hash_password(&password)?;
    let (tx, txdb) = st.db.begin().await?;
    let user_id = txdb
        .query(
            "INSERT INTO users (email, password_hash) VALUES (?, ?) RETURNING user_id",
            &[DbValue::from(email.as_str()), DbValue::from(hash)],
        )
        .await?
        .first()
        .and_then(|r| get_i64(r, "user_id"))
        .ok_or_else(|| "user insert returned no id".to_string())?;
    add_membership(&txdb, user_id, &tenant, &role_ids).await?;
    drop(txdb);
    tx.commit().await?;

    let mut reset_token = None;
    if body.password.is_none() {
        let raw = random_token(32);
        tokens::issue(&st.db, tokens::PASSWORD_RESET, Some(user_id), Some(&email), None, Duration::days(3), &raw).await?;
        let link = format!("{}/reset-password?token={raw}", st.providers.public_base_url);
        outbox::queue(&st.db, Some(&tenant), &email, "account_created", &[("link", &link)]).await?;
        if st.is_development {
            reset_token = Some(raw);
        }
    }
    record(&st.audit, &p, &tenant, "MEMBER_CREATE", "users", &user_id.to_string(), json!({ "email": email, "role_ids": role_ids })).await;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "user_id": user_id, "email": email, "role_ids": role_ids, "reset_token": reset_token })),
    ))
}

async fn default_roles(db: &Db, tenant: &str, ids: &[i64]) -> ApiResult<Vec<i64>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    check_role_ids(db, tenant, ids).await
}

// ---------------------------------------------------------------------------
// Invites
// ---------------------------------------------------------------------------

async fn list_invites(State(st): State<RbacState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Read, Level::Tenant)?;
    let rows = st
        .db
        .query(
            "SELECT invite_id, email, role_ids, invited_by, expires_at, accepted_at, created_at \
             FROM invites WHERE tenant_id = ? ORDER BY invite_id DESC",
            &[DbValue::from(p.tenant()?)],
        )
        .await?;
    let data: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "invite_id": get_i64(r, "invite_id"),
                "email": get_str(r, "email"),
                "role_ids": serde_json::from_str::<Value>(&get_str(r, "role_ids").unwrap_or_default()).unwrap_or(json!([])),
                "invited_by": get_i64(r, "invited_by"),
                "expires_at": get_str(r, "expires_at"),
                "accepted_at": get_str(r, "accepted_at"),
                "created_at": get_str(r, "created_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
struct InvitePayload {
    email: String,
    #[serde(default)]
    role_ids: Vec<i64>,
}

async fn create_invite(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<InvitePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Write, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(bad_request("Valid email address is required."));
    }
    let role_ids = default_roles(&st.db, &tenant, &body.role_ids).await?;
    ensure_roles_grantable(&st.db, &p, &role_ids).await?;
    let raw = random_token(32);
    let expires = ts(now() + Duration::days(7));
    let rows = st
        .db
        .query(
            &format!(
                "INSERT INTO invites (tenant_id, email, role_ids, token_hash, invited_by, expires_at) \
                 VALUES (?, ?, ?, ?, ?, {}) RETURNING invite_id",
                st.db.ts()
            ),
            &[
                DbValue::from(tenant.as_str()),
                DbValue::from(email.as_str()),
                DbValue::from(json!(role_ids).to_string()),
                DbValue::from(sha256_hex(&raw)),
                DbValue::from(p.user_id),
                DbValue::from(expires.as_str()),
            ],
        )
        .await?;
    let invite_id = rows.first().and_then(|r| get_i64(r, "invite_id"));
    let link = format!("{}/accept-invite?token={raw}", st.providers.public_base_url);
    outbox::queue(&st.db, Some(&tenant), &email, "invite", &[("inviter", &p.email), ("link", &link)]).await?;
    record(&st.audit, &p, &tenant, "INVITE_MEMBER", "invites", &email, json!({ "role_ids": role_ids })).await;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "invite_id": invite_id,
            "email": email,
            "role_ids": role_ids,
            "expires_at": expires,
            // Raw token only leaves the server in development; production delivers it by email.
            "token": st.is_development.then_some(raw),
        })),
    ))
}

async fn revoke_invite(
    State(st): State<RbacState>,
    p: Option<Extension<Principal>>,
    Path(invite_id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    p.require("users", Action::Delete, Level::Tenant)?;
    let tenant = p.tenant()?.to_string();
    let rows = st
        .db
        .query(
            "DELETE FROM invites WHERE invite_id = ? AND tenant_id = ? AND accepted_at IS NULL RETURNING invite_id",
            &[DbValue::from(invite_id), DbValue::from(tenant.as_str())],
        )
        .await?;
    if rows.is_empty() {
        return Err(not_found("Pending invite not found."));
    }
    record(&st.audit, &p, &tenant, "INVITE_REVOKE", "invites", &invite_id.to_string(), json!({})).await;
    Ok(Json(json!({ "message": "Invite revoked", "type": "success" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_roles_shape() {
        let mods: Vec<String> = ["files", "jobs", "audit", "users", "roles"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let roles = system_roles(&mods, &[]);
        assert_eq!(roles.len(), 1);
        assert_eq!(roles[0].0, "Tenant Admin");
        let admin = &roles[0].2;
        assert_eq!(admin.len(), 5);
        assert!(admin.values().all(|p| p.tenant && !p.global));
    }
}
