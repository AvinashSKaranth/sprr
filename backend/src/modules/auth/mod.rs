//! Authentication: password + lockout, TOTP MFA, DB-backed sessions (list/revoke),
//! email verification, password reset, magic code/link, OAuth, invite acceptance.
use std::sync::{Arc, LazyLock};

use axum::{
    extract::{Extension, Path, Query as AxumQuery, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, patch, post},
    Form, Json, Router,
};
use chrono::Duration;
use dbmr::{DbValue, Model, RowMap};
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Value};

pub mod idp;
pub mod mfa;
pub mod passkey;
pub mod password;
pub mod providers;
mod saml;
pub mod tokens;

use self::mfa::SecretBox;
use self::password::{hash_password, verify_password};
use self::providers::{
    build_oauth_authorize_url, exchange_oauth_code_for_email, AuthProvidersConfig, OAuthEmail,
};
use crate::authz::{cookie, resolve_session, Principal, CSRF_COOKIE, SESSION_COOKIE};
use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::modules::outbox;
use crate::modules::rbac::{add_membership, placeholders, provision_tenant, role_id_by_name};
use crate::util::{
    bad_request, check_password_policy, conflict, ct_eq, err, forbidden, get_i64, get_str, get_ts,
    normalize_email, not_found, now, random_token, sha256_hex, ts, unauthorized, valid_email,
    ApiResult,
};

pub const SESSION_TTL_DAYS: i64 = 7;
pub const MAX_FAILED_LOGINS: i64 = 5;
pub const LOCKOUT_MINUTES: i64 = 15;

const USER_COLS: &str = "user_id, email, password_hash, failed_login_count, locked_until, \
    totp_secret, totp_enabled_at, totp_recovery_codes, email_verified_at, is_superadmin";

/// Verified against when the email is unknown so both paths cost one Argon2 run.
static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash_password("timing-equalizer").unwrap_or_default());

#[derive(Clone)]
pub struct AuthState {
    pub db: Db,
    pub audit: Model,
    pub providers: AuthProvidersConfig,
    pub is_development: bool,
    pub secrets: SecretBox,
    pub superadmins: Arc<Vec<String>>,
}

pub fn auth_router(state: AuthState) -> Router {
    Router::new()
        .route("/providers", get(providers_handler))
        .route("/admin/providers", get(idp::admin_list_providers).post(idp::admin_upsert_provider))
        .route("/admin/providers/{provider_id}", patch(idp::admin_toggle_provider).delete(idp::admin_delete_provider))
        .route("/admin/settings", get(idp::admin_get_settings).patch(idp::admin_update_settings))
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/mfa/verify", post(mfa_verify))
        .route("/me", get(me))
        .route("/logout", post(logout))
        .route("/password", post(change_password))
        .route("/password/forgot", post(forgot_password))
        .route("/password/reset", post(reset_password))
        .route("/verify-email/request", post(request_verification))
        .route("/verify-email/confirm", post(confirm_verification))
        .route("/sessions", get(list_sessions))
        .route("/sessions/revoke-others", post(revoke_other_sessions))
        .route("/sessions/{session_id}", delete(revoke_session))
        .route("/mfa/setup", post(mfa_setup))
        .route("/mfa/enable", post(mfa_enable))
        .route("/mfa/disable", post(mfa_disable))
        .route("/mfa/recovery-codes", post(mfa_regenerate))
        .route("/passkeys", get(passkey::list_passkeys))
        .route("/passkeys/{passkey_id}", delete(passkey::delete_passkey))
        .route("/passkeys/register/start", post(passkey::register_start))
        .route("/passkeys/register/finish", post(passkey::register_finish))
        .route("/mfa/passkey/start", post(passkey::mfa_start))
        .route("/mfa/passkey/finish", post(passkey::mfa_finish))
        .route("/invites/accept", post(accept_invite))
        .route("/email/magic-link", post(request_magic))
        .route("/email/verify", post(verify_magic_code).get(verify_magic_link))
        .route("/oauth/{provider}", get(oauth_start))
        .route(
            "/oauth/{provider}/callback",
            get(oauth_callback_get).post(oauth_callback_post),
        )
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Sends (or, in development without a transport, logs) an email. Failures are logged,
/// never surfaced, so responses cannot be used to probe addresses.
// ponytail: direct send; the outbox table makes this durable (P4).
async fn audit(st: &AuthState, tenant: Option<&str>, user_id: i64, action: &str, details: Value) {
    if let Some(t) = tenant {
        if let Err(e) = log_audit_event(
            &st.audit,
            t,
            &user_id.to_string(),
            action,
            "auth",
            &user_id.to_string(),
            Some(details),
        )
        .await
        {
            tracing::error!(tenant = t, user_id, action, "Audit log write failed: {e}");
        }
    }
}

fn session_principal(p: Option<Extension<Principal>>) -> ApiResult<Principal> {
    let p = crate::authz::principal(p)?;
    if p.session_id.is_none() {
        return Err(forbidden("This endpoint requires an interactive session, not an API key."));
    }
    Ok(p)
}

async fn user_by_email(db: &Db, email: &str) -> ApiResult<Option<RowMap>> {
    Ok(db
        .query(&format!("SELECT {USER_COLS} FROM users WHERE email = ?"), &[DbValue::from(email)])
        .await?
        .into_iter()
        .next())
}

async fn user_by_id(db: &Db, user_id: i64) -> ApiResult<RowMap> {
    db.query(&format!("SELECT {USER_COLS} FROM users WHERE user_id = ?"), &[DbValue::from(user_id)])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("User not found."))
}

async fn insert_user(st: &AuthState, db: &Db, email: &str, password: &str, verified: bool) -> ApiResult<i64> {
    let hash = hash_password(password)?;
    let verified_at = verified.then(|| ts(now()));
    // Never grant superadmin before email ownership is verified.
    let is_superadmin = verified && st.superadmins.iter().any(|s| s == email);
    db.query(
        &format!(
            "INSERT INTO users (email, password_hash, is_superadmin, email_verified_at) \
             VALUES (?, ?, ?, {}) RETURNING user_id",
            db.ts()
        ),
        &[
            DbValue::from(email),
            DbValue::from(hash),
            DbValue::Bool(is_superadmin),
            verified_at.map_or(DbValue::Null, DbValue::from),
        ],
    )
    .await?
    .first()
    .and_then(|r| get_i64(r, "user_id"))
    .ok_or_else(|| "user insert returned no id".to_string().into())
}

async fn pick_tenant(db: &Db, user_id: i64, preferred: Option<&str>) -> ApiResult<Option<String>> {
    if let Some(t) = preferred.filter(|t| !t.trim().is_empty()) {
        let rows = db
            .query(
                "SELECT tenant_id FROM memberships WHERE user_id = ? AND tenant_id = ?",
                &[DbValue::from(user_id), DbValue::from(t.trim())],
            )
            .await?;
        if !rows.is_empty() {
            return Ok(Some(t.trim().to_string()));
        }
    }
    Ok(db
        .query(
            "SELECT tenant_id FROM memberships WHERE user_id = ? ORDER BY membership_id LIMIT 1",
            &[DbValue::from(user_id)],
        )
        .await?
        .first()
        .and_then(|r| get_str(r, "tenant_id")))
}

fn client_meta(headers: &HeaderMap) -> (DbValue, DbValue) {
    let h = |n: &str| {
        headers
            .get(n)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.chars().take(255).collect::<String>())
    };
    let ip = h("x-real-ip").or_else(|| h("x-forwarded-for").map(|v| v.split(',').next_back().unwrap_or("").trim().to_string()));
    (
        h("user-agent").map_or(DbValue::Null, DbValue::from),
        ip.map_or(DbValue::Null, DbValue::from),
    )
}

pub struct Started {
    pub token: String,
    pub csrf: String,
    pub principal: Principal,
}

/// Creates a `user_sessions` row; the raw token only lives in the cookie / response.
async fn open_session(
    st: &AuthState,
    user_id: i64,
    preferred_tenant: Option<&str>,
    headers: &HeaderMap,
    method: &str,
) -> ApiResult<Started> {
    let tenant = pick_tenant(&st.db, user_id, preferred_tenant).await?;
    let token = random_token(32);
    let (ua, ip) = client_meta(headers);
    st.db
        .query(
            &format!(
                "INSERT INTO user_sessions (session_id, user_id, token_hash, tenant_id, user_agent, ip_address, expires_at) \
                 VALUES (?, ?, ?, ?, ?, ?, {})",
                st.db.ts()
            ),
            &[
                DbValue::from(uuid::Uuid::new_v4().to_string()),
                DbValue::from(user_id),
                DbValue::from(sha256_hex(&token)),
                tenant.clone().map_or(DbValue::Null, DbValue::from),
                ua,
                ip,
                DbValue::from(ts(now() + Duration::days(SESSION_TTL_DAYS))),
            ],
        )
        .await?;
    let principal = resolve_session(&st.db, &token)
        .await?
        .ok_or_else(|| err(StatusCode::INTERNAL_SERVER_ERROR, "session not readable after insert"))?;
    audit(st, tenant.as_deref(), user_id, "LOGIN", json!({ "method": method })).await;
    Ok(Started {
        token,
        csrf: random_token(24),
        principal,
    })
}

fn cookie_headers(is_dev: bool, s: Option<&Started>) -> HeaderMap {
    let secure = if is_dev { "" } else { "; Secure" };
    let (tok, csrf, age) = match s {
        Some(s) => (s.token.as_str(), s.csrf.as_str(), SESSION_TTL_DAYS * 86_400),
        None => ("", "", 0),
    };
    let mut h = HeaderMap::new();
    for c in [
        format!("{SESSION_COOKIE}={tok}; Path=/; HttpOnly; SameSite=Lax{secure}; Max-Age={age}"),
        format!("{CSRF_COOKIE}={csrf}; Path=/; SameSite=Lax{secure}; Max-Age={age}"),
    ] {
        if let Ok(v) = HeaderValue::from_str(&c) {
            h.append(header::SET_COOKIE, v);
        }
    }
    h
}

fn session_response(st: &AuthState, status: StatusCode, s: Started) -> Response {
    let body = json!({
        "token": s.token,
        "csrf_token": s.csrf,
        "user": s.principal.to_json(),
    });
    (status, cookie_headers(st.is_development, Some(&s)), Json(body)).into_response()
}

enum LoginOutcome {
    Session(Started),
    Mfa { token: String, methods: Vec<&'static str> },
}

/// Either opens a session or, when TOTP or Passkey MFA is on, issues a 5-minute MFA challenge.
async fn complete_login(
    st: &AuthState,
    user: &RowMap,
    preferred_tenant: Option<&str>,
    headers: &HeaderMap,
    method: &str,
) -> ApiResult<LoginOutcome> {
    let user_id = get_i64(user, "user_id").unwrap_or_default();
    let totp_on = get_str(user, "totp_enabled_at").is_some();
    let has_passkeys = !st
        .db
        .query("SELECT 1 AS x FROM passkeys WHERE user_id = ? LIMIT 1", &[DbValue::from(user_id)])
        .await?
        .is_empty();
    if totp_on || has_passkeys {
        let mut methods = Vec::new();
        if totp_on {
            methods.push("totp");
        }
        if has_passkeys {
            methods.push("passkey");
        }
        let raw = random_token(32);
        tokens::issue(
            &st.db,
            tokens::MFA,
            Some(user_id),
            None,
            Some(json!({ "tenant_id": preferred_tenant, "method": method })),
            Duration::minutes(5),
            &raw,
        )
        .await?;
        return Ok(LoginOutcome::Mfa { token: raw, methods });
    }
    Ok(LoginOutcome::Session(
        open_session(st, user_id, preferred_tenant, headers, method).await?,
    ))
}

fn login_json(st: &AuthState, o: LoginOutcome) -> Response {
    match o {
        LoginOutcome::Session(s) => session_response(st, StatusCode::OK, s),
        LoginOutcome::Mfa { token, methods } => {
            Json(json!({ "mfa_required": true, "mfa_token": token, "mfa_methods": methods })).into_response()
        }
    }
}

fn login_redirect(st: &AuthState, o: LoginOutcome) -> Response {
    match o {
        LoginOutcome::Session(s) => {
            (cookie_headers(st.is_development, Some(&s)), Redirect::to("/")).into_response()
        }
        LoginOutcome::Mfa { token, .. } => Redirect::to(&format!("/login?mfa_token={token}")).into_response(),
    }
}

async fn revoke_sessions(db: &Db, user_id: i64, except: Option<&str>) -> ApiResult<()> {
    let mut params = vec![DbValue::from(ts(now())), DbValue::from(user_id)];
    let mut extra = "";
    if let Some(sid) = except {
        extra = " AND session_id <> ?";
        params.push(DbValue::from(sid));
    }
    let rows = db
        .query(
            &format!(
                "UPDATE user_sessions SET revoked_at = {} WHERE user_id = ? AND revoked_at IS NULL{extra} RETURNING token_hash",
                db.ts()
            ),
            &params,
        )
        .await?;
    let keys: Vec<String> = rows
        .iter()
        .filter_map(|r| get_str(r, "token_hash"))
        .map(|h| format!("sess:{h}"))
        .collect();
    db.cache_del_many(&keys).await;
    Ok(())
}

async fn invalidate_user_session_cache(db: &Db, user_id: i64) -> ApiResult<()> {
    if db.cache.is_none() {
        return Ok(());
    }
    let rows = db
        .query(
            "SELECT token_hash FROM user_sessions WHERE user_id = ? AND revoked_at IS NULL",
            &[DbValue::from(user_id)],
        )
        .await?;
    let keys: Vec<String> = rows
        .iter()
        .filter_map(|r| get_str(r, "token_hash"))
        .map(|h| format!("sess:{h}"))
        .collect();
    db.cache_del_many(&keys).await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Password login, registration, me, logout
// ---------------------------------------------------------------------------

async fn providers_handler(State(st): State<AuthState>) -> ApiResult<impl IntoResponse> {
    let mut providers = st.providers.enabled_providers();
    for p in idp::list_public_providers(&st).await? {
        if !providers.iter().any(|existing| existing.id == p.id) {
            providers.push(p);
        }
    }
    let allow_self_registration = idp::is_self_registration_allowed(&st.db).await?;
    Ok(Json(json!({
        "providers": providers,
        "allow_self_registration": allow_self_registration,
    })))
}

#[derive(Deserialize)]
struct RegisterPayload {
    email: String,
    password: String,
    tenant_name: Option<String>,
}

async fn register(
    State(st): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<RegisterPayload>,
) -> ApiResult<Response> {
    if !st.providers.email_password_enabled {
        return Err(forbidden("Email/password sign-up is disabled."));
    }
    if !idp::is_self_registration_allowed(&st.db).await? {
        return Err(forbidden("Workspace self-registration is disabled by the administrator."));
    }
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(bad_request("Valid email address is required."));
    }
    check_password_policy(&body.password)?;
    if user_by_email(&st.db, &email).await?.is_some() {
        return Err(conflict("An account with this email already exists."));
    }
    let user_id = insert_user(&st, &st.db, &email, &body.password, false).await?;
    let name = body
        .tenant_name
        .map(|n| n.trim().chars().take(100).collect::<String>())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Default Workspace".into());
    let tenant = match provision_tenant(&st.db, &name, user_id).await {
        Ok(t) => t,
        Err(e) => {
            let _ = st
                .db
                .query("DELETE FROM users WHERE user_id = ?", &[DbValue::from(user_id)])
                .await;
            return Err(e);
        }
    };
    audit(&st, Some(&tenant), user_id, "REGISTER", json!({ "email": email, "tenant_name": name })).await;
    send_verification(&st, user_id, &email).await?;
    let s = open_session(&st, user_id, Some(&tenant), &headers, "password").await?;
    Ok(session_response(&st, StatusCode::CREATED, s))
}

#[derive(Deserialize)]
struct LoginPayload {
    email: String,
    password: String,
    tenant_id: Option<String>,
}

async fn login(
    State(st): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<LoginPayload>,
) -> ApiResult<Response> {
    if !st.providers.email_password_enabled {
        return Err(forbidden("Email/password sign-in is disabled."));
    }
    let email = normalize_email(&body.email);
    let Some(user) = user_by_email(&st.db, &email).await? else {
        let _ = verify_password(&body.password, &DUMMY_HASH);
        return Err(unauthorized("Invalid email or password"));
    };
    let user_id = get_i64(&user, "user_id").unwrap_or_default();
    if get_ts(&user, "locked_until").is_some_and(|t| t > now()) {
        return Err(err(
            StatusCode::LOCKED,
            "Too many failed attempts. The account is temporarily locked; try again later or reset your password.",
        ));
    }
    let hash = get_str(&user, "password_hash").unwrap_or_default();
    if !verify_password(&body.password, &hash) {
        st.db
            .query(
                &format!(
                    "UPDATE users SET \
                     locked_until = CASE WHEN failed_login_count + 1 >= ? THEN {ts} ELSE locked_until END, \
                     failed_login_count = CASE WHEN failed_login_count + 1 >= ? THEN 0 ELSE failed_login_count + 1 END \
                     WHERE user_id = ?",
                    ts = st.db.ts()
                ),
                &[
                    DbValue::from(MAX_FAILED_LOGINS),
                    DbValue::from(ts(now() + Duration::minutes(LOCKOUT_MINUTES))),
                    DbValue::from(MAX_FAILED_LOGINS),
                    DbValue::from(user_id),
                ],
            )
            .await?;
        tracing::warn!(user_id, "failed login");
        return Err(unauthorized("Invalid email or password"));
    }
    if get_i64(&user, "failed_login_count").unwrap_or(0) > 0 || get_str(&user, "locked_until").is_some() {
        st.db
            .query(
                "UPDATE users SET failed_login_count = 0, locked_until = NULL WHERE user_id = ?",
                &[DbValue::from(user_id)],
            )
            .await?;
    }
    let o = complete_login(&st, &user, body.tenant_id.as_deref(), &headers, "password").await?;
    Ok(login_json(&st, o))
}

#[derive(Deserialize)]
struct MfaVerifyPayload {
    mfa_token: String,
    code: String,
}

/// Clears pre-verification credentials, MFA factors, sessions, and API keys when an
/// unverified account's email ownership is proven (prevents pre-hijacking).
async fn scrub_unverified_account(st: &AuthState, user_id: i64, reset_password: bool) -> ApiResult<()> {
    let (tx, txdb) = st.db.begin().await?;
    if reset_password {
        txdb.query(
            "UPDATE users SET password_hash = ?, totp_secret = NULL, totp_enabled_at = NULL, totp_name = NULL, totp_recovery_codes = NULL, failed_login_count = 0, locked_until = NULL WHERE user_id = ?",
            &[DbValue::from(hash_password(&random_token(32))?), DbValue::from(user_id)],
        )
        .await?;
    } else {
        txdb.query(
            "UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_name = NULL, totp_recovery_codes = NULL WHERE user_id = ?",
            &[DbValue::from(user_id)],
        )
        .await?;
    }
    txdb.query("DELETE FROM passkeys WHERE user_id = ?", &[DbValue::from(user_id)]).await?;
    let revoked_keys = txdb
        .query(
            &format!(
                "UPDATE api_keys SET revoked_at = {} WHERE created_by = ? AND revoked_at IS NULL RETURNING key_hash",
                st.db.ts()
            ),
            &[DbValue::from(ts(now())), DbValue::from(user_id.to_string())],
        )
        .await?;
    txdb.query(
        "DELETE FROM auth_tokens WHERE user_id = ? AND purpose IN (?, ?, ?, ?)",
        &[
            DbValue::from(user_id),
            DbValue::from(tokens::MFA),
            DbValue::from(passkey::PURPOSE_AUTH),
            DbValue::from(passkey::PURPOSE_REG),
            DbValue::from(tokens::PASSWORD_RESET),
        ],
    )
    .await?;
    drop(txdb);
    tx.commit().await?;
    for r in &revoked_keys {
        if let Some(h) = get_str(r, "key_hash") {
            st.db.cache_del(&format!("apikey:{h}")).await;
        }
    }
    revoke_sessions(&st.db, user_id, None).await?;
    Ok(())
}

/// Revokes pending MFA challenges and password-reset tokens for a user.
async fn revoke_pending_auth_tokens(db: &Db, user_id: i64) -> ApiResult<()> {
    db.query(
        "DELETE FROM auth_tokens WHERE user_id = ? AND purpose IN (?, ?, ?)",
        &[
            DbValue::from(user_id),
            DbValue::from(tokens::MFA),
            DbValue::from(passkey::PURPOSE_AUTH),
            DbValue::from(tokens::PASSWORD_RESET),
        ],
    )
    .await?;
    Ok(())
}

/// TOTP code or recovery code against the user's stored secrets.
async fn check_second_factor(st: &AuthState, user: &RowMap, code: &str) -> ApiResult<bool> {
    let user_id = get_i64(user, "user_id").unwrap_or_default();
    let email = get_str(user, "email").unwrap_or_default();
    if let Some(sealed) = get_str(user, "totp_secret") {
        let secret = st.secrets.open(&sealed, "users.totp_secret")?;
        if mfa::check(&secret, &email, code) {
            return Ok(true);
        }
    }
    // Consume recovery codes atomically under FOR UPDATE to prevent concurrent reuse.
    let (tx, txdb) = st.db.begin().await?;
    let rows = txdb
        .query(
            "SELECT totp_recovery_codes FROM users WHERE user_id = ? FOR UPDATE",
            &[DbValue::from(user_id)],
        )
        .await?;
    let mut hashes: Vec<String> = rows
        .first()
        .and_then(|r| get_str(r, "totp_recovery_codes"))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if mfa::use_recovery_code(&mut hashes, code) {
        txdb.query(
            "UPDATE users SET totp_recovery_codes = ? WHERE user_id = ?",
            &[DbValue::from(json!(hashes).to_string()), DbValue::from(user_id)],
        )
        .await?;
        drop(txdb);
        tx.commit().await?;
        return Ok(true);
    }
    Ok(false)
}

async fn mfa_verify(
    State(st): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<MfaVerifyPayload>,
) -> ApiResult<Response> {
    let challenges = tokens::bump(
        &st.db,
        tokens::MFA,
        "token_hash = ?",
        vec![DbValue::from(sha256_hex(body.mfa_token.trim()))],
    )
    .await?;
    let Some(ch) = challenges.into_iter().next() else {
        return Err(unauthorized("MFA challenge invalid or expired. Sign in again."));
    };
    let user_id = get_i64(&ch, "user_id").unwrap_or_default();
    let user = user_by_id(&st.db, user_id).await?;
    if get_ts(&user, "locked_until").is_some_and(|t| t > now()) {
        return Err(err(
            StatusCode::LOCKED,
            "Too many failed attempts. The account is temporarily locked; try again later or reset your password.",
        ));
    }
    if !check_second_factor(&st, &user, &body.code).await? {
        st.db
            .query(
                &format!(
                    "UPDATE users SET \
                     locked_until = CASE WHEN failed_login_count + 1 >= ? THEN {ts} ELSE locked_until END, \
                     failed_login_count = CASE WHEN failed_login_count + 1 >= ? THEN 0 ELSE failed_login_count + 1 END \
                     WHERE user_id = ?",
                    ts = st.db.ts()
                ),
                &[
                    DbValue::from(MAX_FAILED_LOGINS),
                    DbValue::from(ts(now() + Duration::minutes(LOCKOUT_MINUTES))),
                    DbValue::from(MAX_FAILED_LOGINS),
                    DbValue::from(user_id),
                ],
            )
            .await?;
        return Err(unauthorized("Invalid authentication code."));
    }
    if !tokens::mark_used(&st.db, get_i64(&ch, "auth_token_id").unwrap_or_default()).await? {
        return Err(unauthorized("MFA challenge already used."));
    }
    if get_i64(&user, "failed_login_count").unwrap_or(0) > 0 || get_str(&user, "locked_until").is_some() {
        st.db
            .query(
                "UPDATE users SET failed_login_count = 0, locked_until = NULL WHERE user_id = ?",
                &[DbValue::from(user_id)],
            )
            .await?;
    }
    let data = tokens::data(&ch);
    let s = open_session(
        &st,
        user_id,
        data["tenant_id"].as_str(),
        &headers,
        data["method"].as_str().unwrap_or("password"),
    )
    .await?;
    Ok(session_response(&st, StatusCode::OK, s))
}

async fn me(p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = crate::authz::principal(p)?;
    Ok(Json(json!({ "user": p.to_json() })))
}

async fn logout(State(st): State<AuthState>, p: Option<Extension<Principal>>) -> ApiResult<Response> {
    if let Some(Extension(p)) = p {
        if let Some(sid) = &p.session_id {
            let rows = st
                .db
                .query(
                    &format!("UPDATE user_sessions SET revoked_at = {} WHERE session_id = ? RETURNING token_hash", st.db.ts()),
                    &[DbValue::from(ts(now())), DbValue::from(sid.as_str())],
                )
                .await?;
            if let Some(h) = rows.first().and_then(|r| get_str(r, "token_hash")) {
                st.db.cache_del(&format!("sess:{h}")).await;
            }
            audit(&st, p.tenant_id.as_deref(), p.user_id, "LOGOUT", json!({})).await;
        }
    }
    Ok((
        cookie_headers(st.is_development, None),
        Json(json!({ "message": "Logged out successfully", "type": "success" })),
    )
        .into_response())
}

// ---------------------------------------------------------------------------
// Passwords
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ChangePasswordPayload {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<ChangePasswordPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    check_password_policy(&body.new_password)?;
    let user = user_by_id(&st.db, p.user_id).await?;
    if !verify_password(&body.current_password, &get_str(&user, "password_hash").unwrap_or_default()) {
        return Err(unauthorized("Current password is incorrect"));
    }
    st.db
        .query(
            "UPDATE users SET password_hash = ? WHERE user_id = ?",
            &[DbValue::from(hash_password(&body.new_password)?), DbValue::from(p.user_id)],
        )
        .await?;
    revoke_pending_auth_tokens(&st.db, p.user_id).await?;
    revoke_sessions(&st.db, p.user_id, p.session_id.as_deref()).await?;
    audit(&st, p.tenant_id.as_deref(), p.user_id, "PASSWORD_CHANGE", json!({})).await;
    Ok(Json(json!({
        "message": "Password updated; other sessions were signed out.",
        "type": "success"
    })))
}

#[derive(Deserialize)]
struct EmailPayload {
    email: String,
}

async fn forgot_password(
    State(st): State<AuthState>,
    Json(body): Json<EmailPayload>,
) -> ApiResult<impl IntoResponse> {
    let email = normalize_email(&body.email);
    let mut dev_token = None;
    if let Some(user) = user_by_email(&st.db, &email).await? {
        if tokens::recent_count(&st.db, tokens::PASSWORD_RESET, &email).await? < tokens::MAX_LIVE_PER_EMAIL {
            let raw = random_token(32);
            tokens::issue(&st.db, tokens::PASSWORD_RESET, get_i64(&user, "user_id"), Some(&email), None, Duration::hours(1), &raw).await?;
            let link = format!("{}/reset-password?token={raw}", st.providers.public_base_url);
            outbox::queue(&st.db, None, &email, "password_reset", &[("link", &link)]).await?;
            if st.is_development {
                dev_token = Some(raw);
            }
        }
    }
    // Same answer whether or not the account exists.
    Ok(Json(json!({
        "message": "If that address has an account, a reset link is on its way.",
        "type": "success",
        "dev_token": dev_token,
    })))
}

#[derive(Deserialize)]
struct ResetPasswordPayload {
    token: String,
    new_password: String,
}

async fn reset_password(
    State(st): State<AuthState>,
    Json(body): Json<ResetPasswordPayload>,
) -> ApiResult<impl IntoResponse> {
    check_password_policy(&body.new_password)?;
    let t = tokens::consume(&st.db, tokens::PASSWORD_RESET, body.token.trim())
        .await?
        .ok_or_else(|| unauthorized("Reset link is invalid or expired."))?;
    let user_id = get_i64(&t, "user_id").unwrap_or_default();
    let was_unverified = user_by_id(&st.db, user_id)
        .await
        .ok()
        .is_some_and(|u| get_str(&u, "email_verified_at").is_none());
    st.db
        .query(
            &format!(
                "UPDATE users SET password_hash = ?, failed_login_count = 0, locked_until = NULL, \
                 email_verified_at = COALESCE(email_verified_at, {}) WHERE user_id = ?",
                st.db.ts()
            ),
            &[
                DbValue::from(hash_password(&body.new_password)?),
                DbValue::from(ts(now())),
                DbValue::from(user_id),
            ],
        )
        .await?;
    if was_unverified {
        scrub_unverified_account(&st, user_id, false).await?;
    } else {
        revoke_pending_auth_tokens(&st.db, user_id).await?;
        revoke_sessions(&st.db, user_id, None).await?;
    }
    let tenant = pick_tenant(&st.db, user_id, None).await?;
    audit(&st, tenant.as_deref(), user_id, "PASSWORD_RESET", json!({})).await;
    Ok(Json(json!({ "message": "Password reset. Sign in with your new password.", "type": "success" })))
}

// ---------------------------------------------------------------------------
// Email verification
// ---------------------------------------------------------------------------

async fn send_verification(st: &AuthState, user_id: i64, email: &str) -> ApiResult<Option<String>> {
    if tokens::recent_count(&st.db, tokens::VERIFY_EMAIL, email).await? >= tokens::MAX_LIVE_PER_EMAIL {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Verification email recently sent; check your inbox."));
    }
    let raw = random_token(32);
    tokens::issue(&st.db, tokens::VERIFY_EMAIL, Some(user_id), Some(email), None, Duration::hours(24), &raw).await?;
    let link = format!("{}/verify-email?token={raw}", st.providers.public_base_url);
    outbox::queue(&st.db, None, email, "verify_email", &[("link", &link)]).await?;
    Ok(st.is_development.then_some(raw))
}

async fn request_verification(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    if p.email_verified {
        return Ok(Json(json!({ "message": "Email already verified.", "type": "success" })));
    }
    let dev_token = send_verification(&st, p.user_id, &p.email).await?;
    Ok(Json(json!({ "message": "Verification email sent.", "type": "success", "dev_token": dev_token })))
}

#[derive(Deserialize)]
struct TokenPayload {
    token: String,
}

async fn confirm_verification(
    State(st): State<AuthState>,
    Json(body): Json<TokenPayload>,
) -> ApiResult<impl IntoResponse> {
    let t = tokens::consume(&st.db, tokens::VERIFY_EMAIL, body.token.trim())
        .await?
        .ok_or_else(|| unauthorized("Verification link is invalid or expired."))?;
    // Email must not have changed since the link was sent.
    let uid = get_i64(&t, "user_id").unwrap_or_default();
    let email = get_str(&t, "email").unwrap_or_default();
    let was_unverified = user_by_id(&st.db, uid)
        .await
        .ok()
        .is_some_and(|u| get_str(&u, "email_verified_at").is_none());
    let updated = st
        .db
        .query(
            &format!(
                "UPDATE users SET email_verified_at = COALESCE(email_verified_at, {}) WHERE user_id = ? AND email = ? RETURNING user_id",
                st.db.ts()
            ),
            &[
                DbValue::from(ts(now())),
                DbValue::from(uid),
                DbValue::from(email),
            ],
        )
        .await?;
    if !updated.is_empty() && was_unverified {
        // Keep the user's current password on explicit email verification, but clear any
        // pre-verification MFA factors, passkeys, API keys, and sessions.
        scrub_unverified_account(&st, uid, false).await?;
    } else {
        invalidate_user_session_cache(&st.db, uid).await?;
    }
    Ok(Json(json!({ "message": "Email verified.", "type": "success" })))
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

async fn list_sessions(State(st): State<AuthState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let rows = st
        .db
        .query(
            &format!(
                "SELECT session_id, tenant_id, user_agent, ip_address, created_at, last_seen_at, expires_at \
                 FROM user_sessions WHERE user_id = ? AND revoked_at IS NULL AND expires_at > {} \
                 ORDER BY created_at DESC",
                st.db.ts()
            ),
            &[DbValue::from(p.user_id), DbValue::from(ts(now()))],
        )
        .await?;
    let data: Vec<Value> = rows
        .iter()
        .map(|r| {
            let sid = get_str(r, "session_id");
            json!({
                "session_id": sid,
                "current": sid == p.session_id,
                "tenant_id": get_str(r, "tenant_id"),
                "user_agent": get_str(r, "user_agent"),
                "ip_address": get_str(r, "ip_address"),
                "created_at": get_str(r, "created_at"),
                "last_seen_at": get_str(r, "last_seen_at"),
                "expires_at": get_str(r, "expires_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

async fn revoke_session(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Path(session_id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let rows = st
        .db
        .query(
            &format!(
                "UPDATE user_sessions SET revoked_at = {} WHERE session_id = ? AND user_id = ? \
                 AND revoked_at IS NULL RETURNING session_id, token_hash",
                st.db.ts()
            ),
            &[DbValue::from(ts(now())), DbValue::from(session_id.as_str()), DbValue::from(p.user_id)],
        )
        .await?;
    let Some(row) = rows.first() else {
        return Err(not_found("Session not found."));
    };
    if let Some(h) = get_str(row, "token_hash") {
        st.db.cache_del(&format!("sess:{h}")).await;
    }
    audit(&st, p.tenant_id.as_deref(), p.user_id, "SESSION_REVOKE", json!({ "session_id": session_id })).await;
    Ok(Json(json!({ "message": "Session revoked", "type": "success" })))
}

async fn revoke_other_sessions(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    revoke_pending_auth_tokens(&st.db, p.user_id).await?;
    revoke_sessions(&st.db, p.user_id, p.session_id.as_deref()).await?;
    audit(&st, p.tenant_id.as_deref(), p.user_id, "SESSION_REVOKE_OTHERS", json!({})).await;
    Ok(Json(json!({ "message": "Other sessions signed out", "type": "success" })))
}

// ---------------------------------------------------------------------------
// TOTP MFA
// ---------------------------------------------------------------------------

async fn mfa_setup(State(st): State<AuthState>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    if !p.email_verified {
        return Err(forbidden("Verify your email address before setting up two-factor authentication."));
    }
    if p.mfa_enabled {
        return Err(conflict("Two-factor authentication is already enabled."));
    }
    let secret = mfa::new_secret();
    let url = mfa::otpauth_url(&secret, &p.email)?;
    st.db
        .query(
            "UPDATE users SET totp_secret = ? WHERE user_id = ?",
            &[DbValue::from(st.secrets.seal(&secret, "users.totp_secret")?), DbValue::from(p.user_id)],
        )
        .await?;
    Ok(Json(json!({ "secret": secret, "otpauth_url": url })))
}

#[derive(Deserialize)]
struct CodePayload {
    code: String,
}

async fn issue_recovery_codes(st: &AuthState, user_id: i64, enable: bool) -> ApiResult<Vec<String>> {
    let (codes, hashes) = mfa::recovery_codes();
    let enable_sql = if enable {
        format!(", totp_enabled_at = {}", st.db.ts())
    } else {
        String::new()
    };
    let mut params = vec![DbValue::from(json!(hashes).to_string())];
    if enable {
        params.push(DbValue::from(ts(now())));
    }
    params.push(DbValue::from(user_id));
    st.db
        .query(
            &format!("UPDATE users SET totp_recovery_codes = ?{enable_sql} WHERE user_id = ?"),
            &params,
        )
        .await?;
    if enable {
        invalidate_user_session_cache(&st.db, user_id).await?;
    }
    Ok(codes)
}

#[derive(Deserialize)]
struct MfaEnablePayload {
    code: String,
    name: Option<String>,
}

async fn mfa_enable(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<MfaEnablePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    if !p.email_verified {
        return Err(forbidden("Verify your email address before enabling two-factor authentication."));
    }
    if p.mfa_enabled {
        return Err(conflict("Two-factor authentication is already enabled."));
    }
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Authenticator App")
        .chars()
        .take(80)
        .collect::<String>();
    let user = user_by_id(&st.db, p.user_id).await?;
    let sealed = get_str(&user, "totp_secret").ok_or_else(|| bad_request("Call /mfa/setup first."))?;
    if !mfa::check(&st.secrets.open(&sealed, "users.totp_secret")?, &p.email, &body.code) {
        return Err(bad_request("Invalid authentication code."));
    }
    st.db
        .query("UPDATE users SET totp_name = ? WHERE user_id = ?", &[DbValue::from(name.as_str()), DbValue::from(p.user_id)])
        .await?;
    let codes = issue_recovery_codes(&st, p.user_id, true).await?;
    // Revoke other pre-enrollment single-factor sessions.
    revoke_sessions(&st.db, p.user_id, p.session_id.as_deref()).await?;
    audit(&st, p.tenant_id.as_deref(), p.user_id, "MFA_ENABLE", json!({ "name": name })).await;
    Ok(Json(json!({ "message": "Two-factor authentication enabled.", "recovery_codes": codes })))
}

#[derive(Deserialize)]
struct MfaDisablePayload {
    password: String,
    code: String,
}

async fn mfa_disable(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<MfaDisablePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let user = user_by_id(&st.db, p.user_id).await?;
    if !verify_password(&body.password, &get_str(&user, "password_hash").unwrap_or_default())
        || !check_second_factor(&st, &user, &body.code).await?
    {
        return Err(unauthorized("Password or authentication code is incorrect."));
    }
    st.db
        .query(
            "UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_name = NULL, totp_recovery_codes = NULL WHERE user_id = ?",
            &[DbValue::from(p.user_id)],
        )
        .await?;
    invalidate_user_session_cache(&st.db, p.user_id).await?;
    audit(&st, p.tenant_id.as_deref(), p.user_id, "MFA_DISABLE", json!({})).await;
    Ok(Json(json!({ "message": "Two-factor authentication disabled.", "type": "success" })))
}

async fn mfa_regenerate(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<CodePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    if !p.mfa_enabled {
        return Err(bad_request("Two-factor authentication is not enabled."));
    }
    let user = user_by_id(&st.db, p.user_id).await?;
    if !check_second_factor(&st, &user, &body.code).await? {
        return Err(unauthorized("Invalid authentication code."));
    }
    let codes = issue_recovery_codes(&st, p.user_id, false).await?;
    Ok(Json(json!({ "recovery_codes": codes })))
}

// ---------------------------------------------------------------------------
// Invites
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct AcceptInvitePayload {
    token: String,
    password: Option<String>,
}

/// An invite for an existing account can only be accepted while signed in as that
/// account; a new account is created only for the invited email.
async fn accept_invite(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    headers: HeaderMap,
    Json(body): Json<AcceptInvitePayload>,
) -> ApiResult<Response> {
    let raw = body.token.trim();
    if raw.is_empty() {
        return Err(bad_request("Invite token is required."));
    }
    let invite = st
        .db
        .query(
            "SELECT invite_id, tenant_id, email, role_ids, invited_by, expires_at, accepted_at FROM invites WHERE token_hash = ?",
            &[DbValue::from(sha256_hex(raw))],
        )
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("Invalid or expired invite token."))?;
    if get_str(&invite, "accepted_at").is_some() {
        return Err(conflict("This invite has already been accepted."));
    }
    if get_ts(&invite, "expires_at").is_none_or(|e| e <= now()) {
        return Err(err(StatusCode::GONE, "This invite has expired."));
    }
    let invite_id = get_i64(&invite, "invite_id").unwrap_or_default();
    let tenant = get_str(&invite, "tenant_id").unwrap_or_default();
    let t_status = st
        .db
        .query("SELECT status FROM tenants WHERE tenant_id = ?", &[DbValue::from(tenant.as_str())])
        .await?
        .first()
        .and_then(|r| get_str(r, "status"))
        .unwrap_or_else(|| "active".into());
    if t_status == "archived" {
        return Err(forbidden("This workspace is archived."));
    }
    // Recheck that the inviter is still an authorized member (unless platform superadmin).
    if let Some(inviter_id) = get_i64(&invite, "invited_by") {
        let inviter_sa = user_by_id(&st.db, inviter_id)
            .await
            .ok()
            .is_some_and(|u| crate::util::get_bool(&u, "is_superadmin"));
        if !inviter_sa {
            let Some((_, inv_perms)) = crate::authz::load_membership(&st.db, inviter_id, &tenant).await? else {
                return Err(forbidden("The person who sent this invite is no longer a member of this workspace."));
            };
            if !inv_perms.get("users").is_some_and(|perm| perm.allows(crate::authz::Action::Write)) {
                return Err(forbidden("The person who sent this invite no longer has permission to invite members."));
            }
        }
    }
    let email = normalize_email(&get_str(&invite, "email").unwrap_or_default());

    let existing = user_by_email(&st.db, &email).await?;
    let caller = p.map(|Extension(p)| p);
    let (user_id, is_new) = match &existing {
        Some(u) => {
            let uid = get_i64(u, "user_id").unwrap_or_default();
            match &caller {
                Some(c) if c.user_id == uid && c.session_id.is_some() => (uid, false),
                _ => {
                    return Err(unauthorized(format!(
                        "Sign in as {email} to accept this invite."
                    )))
                }
            }
        }
        None => {
            let pw = body.password.as_deref().unwrap_or_default();
            check_password_policy(pw)?;
            // Clicking the emailed link proves control of the address.
            (insert_user(&st, &st.db, &email, pw, true).await?, true)
        }
    };

    let claimed = st
        .db
        .query(
            &format!(
                "UPDATE invites SET accepted_at = {} WHERE invite_id = ? AND accepted_at IS NULL RETURNING invite_id",
                st.db.ts()
            ),
            &[DbValue::from(ts(now())), DbValue::from(invite_id)],
        )
        .await?;
    if claimed.is_empty() {
        return Err(conflict("This invite has already been accepted."));
    }

    let wanted: Vec<i64> = get_str(&invite, "role_ids")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut role_ids: Vec<i64> = Vec::new();
    if !wanted.is_empty() {
        let mut params = vec![DbValue::from(tenant.as_str())];
        params.extend(wanted.iter().map(|i| DbValue::from(*i)));
        role_ids = st
            .db
            .query(
                &format!(
                    "SELECT role_id FROM roles WHERE tenant_id = ? AND role_id IN ({})",
                    placeholders(wanted.len())
                ),
                &params,
            )
            .await?
            .iter()
            .filter_map(|r| get_i64(r, "role_id"))
            .collect();
    }
    if role_ids.is_empty() {
        role_ids.extend(role_id_by_name(&st.db, &tenant, "Member").await?);
    }
    add_membership(&st.db, user_id, &tenant, &role_ids).await?;
    if let Err(e) = log_audit_event(
        &st.audit,
        &tenant,
        &user_id.to_string(),
        "ACCEPT_INVITE",
        "memberships",
        &email,
        Some(json!({ "role_ids": role_ids })),
    )
    .await
    {
        tracing::error!(tenant, user_id, "Audit log write failed for ACCEPT_INVITE: {e}");
    }

    if is_new {
        let s = open_session(&st, user_id, Some(&tenant), &headers, "invite").await?;
        return Ok(session_response(&st, StatusCode::OK, s));
    }
    // Existing user: move their current session into the new workspace.
    if let Some(sid) = caller.and_then(|c| c.session_id) {
        let rows = st
            .db
            .query(
                "UPDATE user_sessions SET tenant_id = ? WHERE session_id = ? RETURNING token_hash",
                &[DbValue::from(tenant.as_str()), DbValue::from(sid)],
            )
            .await?;
        if let Some(h) = rows.first().and_then(|r| get_str(r, "token_hash")) {
            st.db.cache_del(&format!("sess:{h}")).await;
        }
    }
    Ok(Json(json!({ "message": "Invite accepted", "type": "success", "tenant_id": tenant })).into_response())
}

// ---------------------------------------------------------------------------
// Magic code / link and OAuth (passwordless; may provision a new account)
// ---------------------------------------------------------------------------

async fn find_or_provision(st: &AuthState, email: &str) -> ApiResult<RowMap> {
    if let Some(u) = user_by_email(&st.db, email).await? {
        if get_str(&u, "email_verified_at").is_none() {
            let uid = get_i64(&u, "user_id").unwrap_or_default();
            // Clear any attacker-set password, MFA factors, passkeys, sessions, and API keys
            // created before email ownership was proven.
            scrub_unverified_account(st, uid, true).await?;
            st.db
                .query(
                    &format!("UPDATE users SET email_verified_at = {} WHERE user_id = ?", st.db.ts()),
                    &[DbValue::from(ts(now())), DbValue::from(uid)],
                )
                .await?;
            invalidate_user_session_cache(&st.db, uid).await?;
            return user_by_id(&st.db, uid).await;
        }
        return Ok(u);
    }
    if !idp::is_self_registration_allowed(&st.db).await? {
        return Err(forbidden("Workspace self-registration is disabled by the administrator."));
    }
    let user_id = insert_user(st, &st.db, email, &random_token(32), true).await?;
    let name = format!("{}'s Workspace", email.split('@').next().unwrap_or("My"));
    let tenant = provision_tenant(&st.db, &name, user_id).await?;
    audit(st, Some(&tenant), user_id, "REGISTER", json!({ "email": email, "method": "passwordless" })).await;
    user_by_id(&st.db, user_id).await
}

async fn request_magic(
    State(st): State<AuthState>,
    Json(body): Json<EmailPayload>,
) -> ApiResult<impl IntoResponse> {
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(bad_request("Valid email address is required."));
    }
    let code = queue_magic_sign_in(&st, &email).await?;
    Ok(Json(json!({
        "message": "Sign-in code and magic link sent to your email.",
        "type": "success",
        "dev_code": st.is_development.then_some(code),
    })))
}

async fn queue_magic_sign_in(st: &AuthState, email: &str) -> ApiResult<String> {
    if tokens::recent_count(&st.db, tokens::MAGIC_CODE, email).await? >= tokens::MAX_LIVE_PER_EMAIL {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Too many sign-in codes requested. Try again in a few minutes."));
    }
    tokens::revoke_all(&st.db, tokens::MAGIC_CODE, email).await?;
    tokens::revoke_all(&st.db, tokens::MAGIC_LINK, email).await?;
    let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000));
    let link_token = random_token(32);
    let ttl = Duration::minutes(15);
    tokens::issue(&st.db, tokens::MAGIC_CODE, None, Some(email), None, ttl, &code).await?;
    tokens::issue(&st.db, tokens::MAGIC_LINK, None, Some(email), None, ttl, &link_token).await?;
    let link = format!("{}/api/auth/email/verify?token={link_token}", st.providers.public_base_url);
    outbox::queue(&st.db, None, email, "magic_code", &[("code", &code), ("link", &link)]).await?;
    Ok(code)
}

#[derive(Deserialize)]
struct MagicCodePayload {
    email: String,
    code: String,
}

async fn verify_magic_code(
    State(st): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<MagicCodePayload>,
) -> ApiResult<Response> {
    let email = normalize_email(&body.email);
    let hit = tokens::attempt(&st.db, tokens::MAGIC_CODE, "email = ?", vec![DbValue::from(email.as_str())], body.code.trim()).await?;
    if hit.is_none() {
        return Err(unauthorized("Invalid, expired, or locked sign-in code."));
    }
    let user = find_or_provision(&st, &email).await?;
    let o = complete_login(&st, &user, None, &headers, "magic_code").await?;
    Ok(login_json(&st, o))
}

#[derive(Deserialize)]
struct MagicTokenQuery {
    token: String,
}

async fn verify_magic_link(
    State(st): State<AuthState>,
    headers: HeaderMap,
    AxumQuery(q): AxumQuery<MagicTokenQuery>,
) -> ApiResult<Response> {
    let t = tokens::consume(&st.db, tokens::MAGIC_LINK, q.token.trim())
        .await?
        .ok_or_else(|| unauthorized("Invalid or expired magic link."))?;
    let email = get_str(&t, "email").unwrap_or_default();
    let user = find_or_provision(&st, &email).await?;
    let o = complete_login(&st, &user, None, &headers, "magic_link").await?;
    Ok(login_redirect(&st, o))
}

#[derive(Deserialize)]
struct OAuthStartQuery {
    mode: Option<String>,
}

#[derive(Deserialize)]
struct OAuthCallbackParams {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    #[serde(rename = "SAMLResponse")]
    saml_response: Option<String>,
    #[serde(rename = "RelayState")]
    relay_state: Option<String>,
}

fn sso_cookie_name(st: &AuthState) -> &str {
    if st.providers.public_base_url.starts_with("https://") { "__Host-sprr_sso" } else { "sprr_sso" }
}

async fn oauth_start(
    State(st): State<AuthState>,
    Path(provider): Path<String>,
    AxumQuery(q): AxumQuery<OAuthStartQuery>,
) -> ApiResult<Response> {
    let provider = provider.to_lowercase();
    let state = random_token(24);
    let browser_proof = random_token(32);
    let mut data = json!({ "provider": provider, "browser": sha256_hex(&browser_proof) });
    let secure = st.providers.public_base_url.starts_with("https://");
    let url = match sso_provider(&st, &provider).await? {
        idp::DbProvider::OAuth(cfg) => {
            if cfg.response_mode_form_post && !secure {
                return Err(bad_request("This sign-in provider requires an HTTPS public URL."));
            }
            build_oauth_authorize_url(&cfg, &state)
        }
        idp::DbProvider::Saml(cfg) => {
            if !secure {
                return Err(bad_request("SAML sign-in requires an HTTPS public URL."));
            }
            let callback = sso_callback_url(&st, &provider);
            let (url, request_id) = saml::start(&cfg, &callback, &state)
                .map_err(|_| bad_request("The SAML provider configuration is invalid."))?;
            data["saml_request"] = json!(request_id);
            url
        }
    };
    tokens::issue(&st.db, tokens::OAUTH_STATE, None, None, Some(data), Duration::minutes(10), &state).await?;
    let mut response = if q.mode.as_deref() == Some("json") {
        Json(json!({ "url": url })).into_response()
    } else {
        Redirect::temporary(&url).into_response()
    };
    let policy = if secure { "Path=/; SameSite=None; Secure" } else { "Path=/api/auth/oauth/; SameSite=Lax" };
    let browser_cookie = format!("{}={browser_proof}; Max-Age=600; HttpOnly; {policy}", sso_cookie_name(&st));
    response.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&browser_cookie)
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Could not start sign-in."))?);
    Ok(response)
}

fn sso_callback_url(st: &AuthState, provider: &str) -> String {
    format!("{}/api/auth/oauth/{provider}/callback", st.providers.public_base_url)
}

async fn sso_provider(st: &AuthState, provider: &str) -> ApiResult<idp::DbProvider> {
    if let Some(cfg) = st.providers.oauth.get(provider) {
        return Ok(idp::DbProvider::OAuth(cfg.clone()));
    }
    idp::find_db_provider(st, provider).await?
        .ok_or_else(|| not_found("Sign-in provider is not enabled."))
}

async fn oauth_callback_get(
    State(st): State<AuthState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    AxumQuery(params): AxumQuery<OAuthCallbackParams>,
) -> ApiResult<Response> {
    if params.saml_response.is_some() || params.relay_state.is_some() {
        return Err(bad_request("SAML responses require HTTP POST."));
    }
    finish_oauth(&st, &provider, &headers, params).await
}

async fn oauth_callback_post(
    State(st): State<AuthState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    Form(params): Form<OAuthCallbackParams>,
) -> ApiResult<Response> {
    finish_oauth(&st, &provider, &headers, params).await
}

async fn finish_oauth(
    st: &AuthState,
    provider: &str,
    headers: &HeaderMap,
    params: OAuthCallbackParams,
) -> ApiResult<Response> {
    let provider = provider.to_lowercase();
    let cfg = sso_provider(st, &provider).await?;
    let state = match &cfg {
        idp::DbProvider::OAuth(_) => params.state,
        idp::DbProvider::Saml(_) => params.relay_state,
    }.ok_or_else(|| bad_request("Missing sign-in state."))?;
    let browser = cookie(headers, sso_cookie_name(st))
        .ok_or_else(|| unauthorized("Sign-in must finish in the browser that started it."))?;
    let t = tokens::consume(&st.db, tokens::OAUTH_STATE, &state)
        .await?
        .ok_or_else(|| unauthorized("Invalid or expired sign-in state."))?;
    let data = tokens::data(&t);
    if data["provider"].as_str() != Some(provider.as_str())
        || !data["browser"].as_str().is_some_and(|hash| ct_eq(hash, &sha256_hex(&browser))) {
        return Err(unauthorized("Invalid or expired sign-in state."));
    }
    let (email, method) = match cfg {
        idp::DbProvider::OAuth(cfg) => {
            if params.error.is_some() || data["saml_request"].is_string() {
                return Err(bad_request("OAuth sign-in did not complete."));
            }
            let code = params.code.ok_or_else(|| bad_request("Missing OAuth code."))?;
            let email = exchange_oauth_code_for_email(&cfg, &code).await
                .map_err(|e| err(StatusCode::BAD_GATEWAY, e))?;
            match email {
                OAuthEmail::Verified(email) => (email, format!("oauth_{provider}")),
                OAuthEmail::RequiresEmailProof(email) => {
                    queue_magic_sign_in(st, &normalize_email(&email)).await?;
                    return Ok(Redirect::to("/login?verify_email=1").into_response());
                }
            }
        }
        idp::DbProvider::Saml(cfg) => {
            let request_id = data["saml_request"].as_str()
                .ok_or_else(|| unauthorized("Invalid SAML sign-in state."))?;
            let response = params.saml_response.ok_or_else(|| bad_request("Missing SAML response."))?;
            let email = saml::verify(&cfg, &sso_callback_url(st, &provider), &state, request_id, response)
                .map_err(|_| unauthorized("SAML response could not be verified."))?
                .ok_or_else(|| unauthorized("The SAML response must contain an email address NameID."))?;
            (email, format!("saml_{provider}"))
        }
    };
    let user = find_or_provision(st, &normalize_email(&email)).await?;
    let o = complete_login(st, &user, None, headers, &method).await?;
    Ok(login_redirect(st, o))
}
