//! Who is calling (sessions, API keys, CSRF) and what they may do (role × module matrix).
//!
//! * `principal_middleware` resolves credentials into a [`Principal`] extension.
//! * `authorize` (per router) turns the principal's permission level for a module into a
//!   dbmr [`Scope`]: own -> `{tenant_id, <owner col>: me}`, tenant -> `{tenant_id}`,
//!   global -> `{tenant_id: [every tenant]}`.
use std::collections::BTreeMap;

use axum::{
    extract::{MatchedPath, Request, State},
    http::{header, HeaderMap, Method},
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::Duration;
use dbmr::{CurrentUser, DbValue, Scope};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Db;
use crate::util::{
    forbidden, get_bool, get_i64, get_str, get_ts, now, sha256_hex, ts, unauthorized, ApiError,
    ApiResult,
};

pub const SESSION_COOKIE: &str = "sprr_session";
pub const CSRF_COOKIE: &str = "sprr_csrf";
pub const CSRF_HEADER: &str = "x-csrf-token";
pub const API_KEY_PREFIX: &str = "sprr_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Read,
    Write,
    Update,
    Delete,
    Approve,
}

impl Action {
    pub fn from_method(m: &Method) -> Self {
        match *m {
            Method::POST => Action::Write,
            Method::PUT | Method::PATCH => Action::Update,
            Method::DELETE => Action::Delete,
            _ => Action::Read,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Own,
    Tenant,
    Global,
}

/// One cell row of the permission matrix (also the API shape).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Perm {
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub write: bool,
    #[serde(default)]
    pub update: bool,
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub approve: bool,
    #[serde(default)]
    pub tenant: bool,
    #[serde(default)]
    pub global: bool,
}

impl Perm {
    pub const COLUMNS: [&'static str; 7] = [
        "can_read",
        "can_write",
        "can_update",
        "can_delete",
        "can_approve",
        "can_tenant",
        "can_global",
    ];

    pub fn allows(&self, a: Action) -> bool {
        match a {
            Action::Read => self.read,
            Action::Write => self.write,
            Action::Update => self.update,
            Action::Delete => self.delete,
            Action::Approve => self.approve,
        }
    }

    pub fn union(&mut self, o: &Perm) {
        self.read |= o.read;
        self.write |= o.write;
        self.update |= o.update;
        self.delete |= o.delete;
        self.approve |= o.approve;
        self.tenant |= o.tenant;
        self.global |= o.global;
    }

    /// `self` grants nothing `other` lacks.
    pub fn within(&self, other: &Perm) -> bool {
        let a = self.values();
        let b = other.values();
        a.iter().zip(b.iter()).all(|(x, y)| !x || *y)
    }

    pub fn values(&self) -> [bool; 7] {
        [
            self.read,
            self.write,
            self.update,
            self.delete,
            self.approve,
            self.tenant,
            self.global,
        ]
    }

    pub fn from_row(r: &dbmr::RowMap) -> Self {
        Perm {
            read: get_bool(r, "can_read"),
            write: get_bool(r, "can_write"),
            update: get_bool(r, "can_update"),
            delete: get_bool(r, "can_delete"),
            approve: get_bool(r, "can_approve"),
            tenant: get_bool(r, "can_tenant"),
            global: get_bool(r, "can_global"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleRef {
    pub role_id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Principal {
    pub user_id: i64,
    pub email: String,
    pub is_superadmin: bool,
    /// Active workspace; `None` when the user has no membership there any more.
    pub tenant_id: Option<String>,
    pub session_id: Option<String>,
    pub api_key_id: Option<i64>,
    pub mfa_enabled: bool,
    pub totp_name: Option<String>,
    pub email_verified: bool,
    pub roles: Vec<RoleRef>,
    pub perms: BTreeMap<String, Perm>,
}

impl Principal {
    pub fn level(&self, module: &str, action: Action) -> Option<Level> {
        if self.is_superadmin && self.api_key_id.is_none() {
            return Some(Level::Global);
        }
        let p = self.perms.get(module)?;
        if !p.allows(action) {
            return None;
        }
        Some(if p.global {
            Level::Global
        } else if p.tenant {
            Level::Tenant
        } else {
            Level::Own
        })
    }

    pub fn tenant(&self) -> ApiResult<&str> {
        self.tenant_id
            .as_deref()
            .ok_or_else(|| forbidden("No active workspace. Switch to a workspace you belong to."))
    }

    /// Permission check for custom handlers; returns the granted level.
    pub fn require(&self, module: &str, action: Action, min: Level) -> ApiResult<Level> {
        match self.level(module, action) {
            Some(l) if l >= min => Ok(l),
            _ => Err(forbidden(format!(
                "Missing permission: {module}.{}",
                format!("{action:?}").to_lowercase()
            ))),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.user_id,
            "user_id": self.user_id,
            "email": self.email,
            "tenant_id": self.tenant_id,
            "is_superadmin": self.is_superadmin,
            "mfa_enabled": self.mfa_enabled,
            "totp_name": self.totp_name,
            "email_verified": self.email_verified,
            "roles": self.roles,
            "permissions": self.perms,
            "session_id": self.session_id,
            "api_key_id": self.api_key_id,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct CachedMembership {
    ver: String,
    data: Option<(Vec<RoleRef>, BTreeMap<String, Perm>)>,
}

/// Roles and permission union for `user_id` in `tenant_id`. `None` = not a member.
pub async fn load_membership(
    db: &Db,
    user_id: i64,
    tenant_id: &str,
) -> Result<Option<(Vec<RoleRef>, BTreeMap<String, Perm>)>, dbmr::AppError> {
    let perm_key = format!("perm:{user_id}:{tenant_id}");
    let ver_key = format!("perm_ver:{tenant_id}");
    let mut current_ver = "0".to_string();
    if let Some(cache) = &db.cache {
        let (perm_raw, ver_raw) = cache.mget2(&perm_key, &ver_key).await;
        current_ver = ver_raw.unwrap_or_else(|| "0".to_string());
        if let Some(cached) = perm_raw.and_then(|s| serde_json::from_str::<CachedMembership>(&s).ok()) {
            if cached.ver == current_ver {
                return Ok(cached.data);
            }
        }
    }

    let rows = db
        .query(
            "SELECT r.role_id, r.name, rp.module_key, rp.can_read, rp.can_write, rp.can_update, \
             rp.can_delete, rp.can_approve, rp.can_tenant, rp.can_global \
             FROM memberships m \
             LEFT JOIN membership_roles mr ON mr.membership_id = m.membership_id \
             LEFT JOIN roles r ON r.role_id = mr.role_id \
             LEFT JOIN role_permissions rp ON rp.role_id = r.role_id \
             WHERE m.user_id = ? AND m.tenant_id = ?",
            &[DbValue::from(user_id), DbValue::from(tenant_id)],
        )
        .await?;
    let data = if rows.is_empty() {
        None
    } else {
        Some(fold_perms(&rows))
    };
    if let Some(cache) = &db.cache {
        cache
            .set_json_ex(&perm_key, &CachedMembership { ver: current_ver, data: data.clone() }, cache.ttl_secs())
            .await;
    }
    Ok(data)
}

pub async fn load_role(
    db: &Db,
    role_id: i64,
) -> Result<(Vec<RoleRef>, BTreeMap<String, Perm>), dbmr::AppError> {
    let rows = db
        .query(
            "SELECT r.role_id, r.name, rp.module_key, rp.can_read, rp.can_write, rp.can_update, \
             rp.can_delete, rp.can_approve, rp.can_tenant, rp.can_global \
             FROM roles r LEFT JOIN role_permissions rp ON rp.role_id = r.role_id \
             WHERE r.role_id = ?",
            &[DbValue::from(role_id)],
        )
        .await?;
    Ok(fold_perms(&rows))
}

fn fold_perms(rows: &[dbmr::RowMap]) -> (Vec<RoleRef>, BTreeMap<String, Perm>) {
    let mut roles: Vec<RoleRef> = Vec::new();
    let mut perms: BTreeMap<String, Perm> = BTreeMap::new();
    for r in rows {
        if let Some(role_id) = get_i64(r, "role_id") {
            if !roles.iter().any(|x| x.role_id == role_id) {
                roles.push(RoleRef {
                    role_id,
                    name: get_str(r, "name").unwrap_or_default(),
                });
            }
        }
        if let Some(m) = get_str(r, "module_key") {
            perms.entry(m).or_default().union(&Perm::from_row(r));
        }
    }
    (roles, perms)
}

// ---------------------------------------------------------------------------
// Credentials
// ---------------------------------------------------------------------------

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, v)| *k == name && !v.is_empty())
        .map(|(_, v)| v.to_string())
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, tok) = v.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !tok.trim().is_empty()).then(|| tok.trim().to_string())
}

#[derive(Clone)]
pub struct AuthzState {
    pub db: Db,
}

/// Resolves the caller. Never rejects missing/invalid credentials (handlers decide);
/// rejects cookie-authenticated unsafe requests without a matching CSRF token.
pub async fn principal_middleware(
    State(st): State<AuthzState>,
    mut req: Request,
    next: Next,
) -> Response {
    // The IdP cannot send our CSRF header. This callback verifies its own
    // one-time state and browser proof before accepting a sign-in.
    if req.method() == Method::POST && req.extensions().get::<MatchedPath>()
        .is_some_and(|path| path.as_str() == "/api/auth/oauth/{provider}/callback") {
        return next.run(req).await;
    }
    let headers = req.headers();
    let resolved = match bearer(headers) {
        Some(tok) if tok.starts_with(API_KEY_PREFIX) => resolve_api_key(&st.db, &tok).await,
        Some(tok) => resolve_session(&st.db, &tok).await,
        None => match cookie(headers, SESSION_COOKIE) {
            Some(tok) => {
                let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
                let p = resolve_session(&st.db, &tok).await;
                if unsafe_method && matches!(p, Ok(Some(_))) && !csrf_ok(headers) {
                    return forbidden("CSRF token missing or invalid.").into_response();
                }
                p
            }
            None => Ok(None),
        },
    };
    match resolved {
        Ok(Some(p)) => {
            req.extensions_mut().insert(CurrentUser(json!({
                "id": p.user_id,
                "user_id": p.user_id,
                "email": p.email,
                "tenant_id": p.tenant_id,
            })));
            req.extensions_mut().insert(p);
        }
        Ok(None) => {}
        Err(e) => return e.into_response(),
    }
    next.run(req).await
}

fn csrf_ok(headers: &HeaderMap) -> bool {
    let sent = headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
    match (cookie(headers, CSRF_COOKIE), sent) {
        (Some(c), Some(h)) => crate::util::ct_eq(&c, h),
        _ => false,
    }
}

const TOUCH_EVERY_SECS: i64 = 60;

#[derive(Serialize, Deserialize)]
struct CachedSession {
    user_id: i64,
    email: String,
    is_superadmin: bool,
    tenant_id: Option<String>,
    session_id: String,
    mfa_enabled: bool,
    totp_name: Option<String>,
    email_verified: bool,
    expires_at_unix: i64,
}

pub async fn resolve_session(db: &Db, token: &str) -> ApiResult<Option<Principal>> {
    let token_hash = sha256_hex(token);
    let cache_key = format!("sess:{token_hash}");
    let n = now();

    let base = if let Some(cached) = match &db.cache {
        Some(c) => c.get_json::<CachedSession>(&cache_key).await,
        None => None,
    } {
        if cached.expires_at_unix <= n.timestamp() {
            db.cache_del(&cache_key).await;
            return Ok(None);
        }
        cached
    } else {
        let rows = db
            .query(
                "SELECT s.session_id, s.user_id, s.tenant_id, s.expires_at, s.last_seen_at, \
                 u.email, u.is_superadmin, u.totp_enabled_at, u.totp_name, u.email_verified_at \
                 FROM user_sessions s JOIN users u ON u.user_id = s.user_id \
                 WHERE s.token_hash = ? AND s.revoked_at IS NULL",
                &[DbValue::from(token_hash)],
            )
            .await?;
        let Some(r) = rows.first() else {
            return Ok(None);
        };
        let Some(exp) = get_ts(r, "expires_at").filter(|e| *e > n) else {
            return Ok(None);
        };
        let session_id = get_str(r, "session_id").unwrap_or_default();
        if get_ts(r, "last_seen_at").is_none_or(|t| n - t > Duration::seconds(TOUCH_EVERY_SECS)) {
            let sql = format!("UPDATE user_sessions SET last_seen_at = {} WHERE session_id = ?", db.ts());
            db.query(&sql, &[DbValue::from(ts(n)), DbValue::from(session_id.clone())])
                .await?;
        }
        let s = CachedSession {
            user_id: get_i64(r, "user_id").unwrap_or_default(),
            email: get_str(r, "email").unwrap_or_default(),
            is_superadmin: get_bool(r, "is_superadmin"),
            tenant_id: get_str(r, "tenant_id"),
            session_id,
            mfa_enabled: get_str(r, "totp_enabled_at").is_some(),
            totp_name: get_str(r, "totp_name"),
            email_verified: get_str(r, "email_verified_at").is_some(),
            expires_at_unix: exp.timestamp(),
        };
        if let Some(cache) = &db.cache {
            let ttl = (exp.timestamp() - n.timestamp()).clamp(1, cache.ttl_secs() as i64) as u64;
            cache.set_json_ex(&cache_key, &s, ttl).await;
        }
        s
    };

    let mut p = Principal {
        user_id: base.user_id,
        email: base.email,
        is_superadmin: base.is_superadmin,
        tenant_id: None,
        session_id: Some(base.session_id),
        api_key_id: None,
        mfa_enabled: base.mfa_enabled,
        totp_name: base.totp_name,
        email_verified: base.email_verified,
        roles: vec![],
        perms: BTreeMap::new(),
    };
    // Always read is_superadmin and email_verified_at live from DB so promotions,
    // demotions, and verification take effect immediately even while Redis cache is warm.
    let live = db
        .query(
            "SELECT is_superadmin, email_verified_at FROM users WHERE user_id = ?",
            &[DbValue::from(base.user_id)],
        )
        .await?;
    if let Some(r) = live.first() {
        p.is_superadmin = get_bool(r, "is_superadmin");
        p.email_verified = get_str(r, "email_verified_at").is_some();
    } else {
        p.is_superadmin = false;
        p.email_verified = false;
    }
    if let Some(t) = base.tenant_id {
        if let Some((roles, perms)) = load_membership(db, base.user_id, &t).await? {
            p.tenant_id = Some(t);
            p.roles = roles;
            p.perms = perms;
        }
    }
    Ok(Some(p))
}

#[derive(Serialize, Deserialize)]
struct CachedApiKey {
    principal: Principal,
    expires_at_unix: Option<i64>,
    perm_ver: u64,
}

async fn current_perm_ver(db: &Db, tenant_id: &str) -> u64 {
    match &db.cache {
        Some(c) => c.get_json::<u64>(&format!("perm_ver:{tenant_id}")).await.unwrap_or(0),
        None => 0,
    }
}

/// Keys look like `sprr_<8 char prefix>_<secret>`; only the SHA-256 of the whole key is stored.
async fn resolve_api_key(db: &Db, key: &str) -> ApiResult<Option<Principal>> {
    let key_hash = sha256_hex(key);
    let cache_key = format!("apikey:{key_hash}");
    let n = now();
    if let Some(cached) = match &db.cache {
        Some(c) => c.get_json::<CachedApiKey>(&cache_key).await,
        None => None,
    } {
        if cached.expires_at_unix.is_some_and(|e| e <= n.timestamp()) {
            db.cache_del(&cache_key).await;
            return Err(unauthorized("API key expired."));
        }
        let ver_ok = match cached.principal.tenant_id.as_deref() {
            Some(tid) => current_perm_ver(db, tid).await == cached.perm_ver,
            None => false,
        };
        if ver_ok {
            return Ok(Some(cached.principal));
        }
        db.cache_del(&cache_key).await;
    }

    let rows = db
        .query(
            "SELECT k.api_key_id, k.tenant_id, k.role_id, k.expires_at, k.last_used_at, \
             u.user_id, u.email, u.is_superadmin, u.email_verified_at \
             FROM api_keys k \
             JOIN users u ON CAST(u.user_id AS TEXT) = k.created_by \
             JOIN memberships m ON m.user_id = u.user_id AND m.tenant_id = k.tenant_id \
             JOIN roles r ON r.role_id = k.role_id AND r.tenant_id = k.tenant_id \
             WHERE k.key_hash = ? AND k.revoked_at IS NULL",
            &[DbValue::from(key_hash)],
        )
        .await?;
    let Some(r) = rows.first() else {
        return Err(unauthorized("Invalid API key."));
    };
    let exp = get_ts(r, "expires_at");
    if exp.is_some_and(|e| e <= n) {
        return Err(unauthorized("API key expired."));
    }
    let key_id = get_i64(r, "api_key_id").unwrap_or_default();
    if get_ts(r, "last_used_at").is_none_or(|t| n - t > Duration::seconds(TOUCH_EVERY_SECS)) {
        let sql = format!("UPDATE api_keys SET last_used_at = {} WHERE api_key_id = ?", db.ts());
        db.query(&sql, &[DbValue::from(ts(n)), DbValue::from(key_id)]).await?;
    }
    let (roles, mut perms) = load_role(db, get_i64(r, "role_id").unwrap_or_default()).await?;
    // Keys are tenant-bound: never cross-tenant.
    perms.values_mut().for_each(|p| p.global = false);
    let creator_id = get_i64(r, "user_id").unwrap_or_default();
    let tenant_id = get_str(r, "tenant_id");
    // Ensure a demoted creator's old key cannot exceed their current permissions.
    if !get_bool(r, "is_superadmin") {
        let Some(tid) = tenant_id.as_deref() else {
            return Err(unauthorized("Invalid API key."));
        };
        let Some((_, creator_perms)) = load_membership(db, creator_id, tid).await? else {
            return Err(unauthorized("API key owner is no longer a workspace member."));
        };
        for (module, want) in &perms {
            if !want.within(&creator_perms.get(module).copied().unwrap_or_default()) {
                return Err(unauthorized("API key exceeds its owner's current permissions."));
            }
        }
    }
    let p = Principal {
        user_id: get_i64(r, "user_id").unwrap_or_default(),
        email: get_str(r, "email").unwrap_or_default(),
        is_superadmin: false,
        tenant_id: get_str(r, "tenant_id"),
        session_id: None,
        api_key_id: Some(key_id),
        mfa_enabled: false,
        totp_name: None,
        email_verified: get_str(r, "email_verified_at").is_some(),
        roles,
        perms,
    };
    if let Some(cache) = &db.cache {
        let perm_ver = match p.tenant_id.as_deref() {
            Some(tid) => current_perm_ver(db, tid).await,
            None => 0,
        };
        let ttl = exp
            .map(|e| (e.timestamp() - n.timestamp()).clamp(1, cache.ttl_secs() as i64) as u64)
            .unwrap_or_else(|| cache.ttl_secs());
        cache
            .set_json_ex(
                &cache_key,
                &CachedApiKey {
                    principal: p.clone(),
                    expires_at_unix: exp.map(|e| e.timestamp()),
                    perm_ver,
                },
                ttl,
            )
            .await;
    }
    Ok(Some(p))
}

// ---------------------------------------------------------------------------
// Per-router authorization -> dbmr Scope
// ---------------------------------------------------------------------------

/// `from_fn_with_state(Guard::new(db, "items", Some("created_by")), authorize)`.
#[derive(Clone)]
pub struct Guard {
    pub db: Db,
    pub module: &'static str,
    /// Column holding the owner's user id; `None` = module has no "own" records.
    pub owner: Option<&'static str>,
    /// Fixed action (e.g. approve); default derives from the HTTP method.
    pub action: Option<Action>,
}

impl Guard {
    pub fn new(db: Db, module: &'static str, owner: Option<&'static str>) -> Self {
        Self {
            db,
            module,
            owner,
            action: None,
        }
    }
    pub fn action(mut self, a: Action) -> Self {
        self.action = Some(a);
        self
    }
}

pub async fn authorize(State(g): State<Guard>, mut req: Request, next: Next) -> Response {
    let p = req.extensions().get::<Principal>().cloned();
    let method = req.method().clone();
    match scope_for(&g, p, &method).await {
        Ok((scope, level)) => {
            req.extensions_mut().insert(scope);
            req.extensions_mut().insert(level);
            next.run(req).await
        }
        Err(e) => e.into_response(),
    }
}

async fn scope_for(g: &Guard, p: Option<Principal>, method: &Method) -> Result<(Scope, Level), ApiError> {
    let p = p.ok_or_else(|| unauthorized("Authentication required."))?;
    let tenant = p.tenant()?.to_string();
    let action = g.action.unwrap_or_else(|| Action::from_method(method));
    let level = p.require(g.module, action, Level::Own)?;
    if action != Action::Read {
        let status_key = format!("tenant_status:{tenant}");
        let status = if let Some(s) = match &g.db.cache {
            Some(c) => c.get_json::<String>(&status_key).await,
            None => None,
        } {
            s
        } else {
            let rows = g
                .db
                .query("SELECT status FROM tenants WHERE tenant_id = ?", &[DbValue::from(tenant.as_str())])
                .await?;
            let s = rows
                .first()
                .and_then(|r| get_str(r, "status"))
                .unwrap_or_else(|| "active".into());
            if let Some(cache) = &g.db.cache {
                cache.set_json_ex(&status_key, &s, cache.ttl_secs()).await;
            }
            s
        };
        if status == "locked" {
            return Err(forbidden("Workspace is locked."));
        }
        if status == "archived" {
            return Err(forbidden("Workspace is archived."));
        }
    }
    let scope = match (level, g.owner) {
        (Level::Own, Some(col)) => Scope::new([
            ("tenant_id", json!(tenant)),
            (col, json!(p.user_id.to_string())),
        ]),
        (Level::Own, None) => {
            return Err(forbidden(format!(
                "Missing permission: {}.tenant",
                g.module
            )))
        }
        (Level::Global, _)
            if action == Action::Read && ["audit", "files", "jobs"].contains(&g.module) =>
        {
            let ids: Vec<String> = if let Some(cached) = match &g.db.cache {
                Some(c) => c.get_json::<Vec<String>>("all_tenants").await,
                None => None,
            } {
                cached
            } else {
                let rows: Vec<String> = g
                    .db
                    .query("SELECT tenant_id FROM tenants", &[])
                    .await?
                    .iter()
                    .filter_map(|r| get_str(r, "tenant_id"))
                    .collect();
                if let Some(cache) = &g.db.cache {
                    cache.set_json_ex("all_tenants", &rows, cache.ttl_secs()).await;
                }
                rows
            };
            Scope::new([("tenant_id", Value::Array(ids.into_iter().map(Value::from).collect()))])
        }
        // Tenant-wide, and global creates land in the active workspace.
        _ => Scope::new([("tenant_id", json!(tenant))]),
    };
    Ok((scope, level))
}

/// dbmr context for a handler behind [`authorize`]: caller + the computed scope.
pub fn request_ctx(
    user: Option<axum::Extension<CurrentUser>>,
    scope: Option<axum::Extension<Scope>>,
) -> dbmr::Context {
    let mut ctx = dbmr::Context::default();
    if let Some(axum::Extension(u)) = user {
        ctx.user = u.0;
    }
    if let Some(axum::Extension(s)) = scope {
        ctx.scope = s.0;
    }
    ctx
}

/// Principal from request extensions, or 401.
pub fn principal(req_ext: Option<axum::Extension<Principal>>) -> ApiResult<Principal> {
    req_ext
        .map(|axum::Extension(p)| p)
        .ok_or_else(|| unauthorized("Authentication required."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perm_within() {
        let admin = Perm {
            read: true,
            write: true,
            tenant: true,
            ..Default::default()
        };
        let reader = Perm {
            read: true,
            ..Default::default()
        };
        assert!(reader.within(&admin));
        assert!(!admin.within(&reader));
    }

    #[test]
    fn cookie_parsing() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "a=1; sprr_session=tok; sprr_csrf=c".parse().unwrap());
        assert_eq!(cookie(&h, SESSION_COOKIE).as_deref(), Some("tok"));
        assert_eq!(cookie(&h, CSRF_COOKIE).as_deref(), Some("c"));
        assert_eq!(cookie(&h, "nope"), None);
    }
}
