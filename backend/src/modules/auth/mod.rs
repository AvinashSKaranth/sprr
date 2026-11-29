use std::sync::Arc;
use axum::{
    extract::{Extension, Path, Query as AxumQuery, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Json, Router,
};
use chrono::Utc;
use dbmr::core::types::{row, row_to_json};
use dbmr::{Context, DatabaseAdapter, DbValue, Model, Query};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub mod password;
pub mod providers;
use self::password::{hash_password, verify_password};
use self::providers::{
    build_oauth_authorize_url, exchange_oauth_code_for_email, send_magic_email,
    AuthProvidersConfig,
};
use crate::modules::audit::log_audit_event;
use crate::modules::tenants::hash_invite_token;
use crate::session::markers::AuthMarkerStore;
use crate::session::{extract_token, SessionData, SessionStore};

pub fn build_user_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "users")
        .primary_key("user_id")
        .column("user_id", "integer")
        .column("email", "required|email")
        .column("password_hash", "string")
        .column("session_version", "integer")
        .column("created_at", "string|nullable")
        .column("modified_at", "string|nullable")
        .created_at("created_at")
        .modified_at("modified_at")
        .hidden(["password_hash"])
        .unique(["email"])
        .search_columns(["email"])
        .build()
}

#[derive(Clone)]
pub struct AuthState {
    pub users: Model,
    pub tenants: Model,
    pub memberships: Model,
    pub invites: Model,
    pub audit: Model,
    pub session_store: Arc<dyn SessionStore>,
    pub marker_store: Arc<dyn AuthMarkerStore>,
    pub providers: AuthProvidersConfig,
    pub is_development: bool,
}

#[derive(Deserialize)]
pub struct RegisterPayload {
    pub email: String,
    pub password: String,
    pub tenant_name: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginPayload {
    pub email: String,
    pub password: String,
    pub tenant_id: Option<String>,
}

#[derive(Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub user: serde_json::Value,
}

#[derive(Deserialize)]
pub struct ChangePasswordPayload {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Deserialize)]
pub struct AcceptInvitePayload {
    pub token: String,
    pub password: Option<String>,
}

#[derive(Deserialize)]
pub struct MagicLinkRequestPayload {
    pub email: String,
}

#[derive(Deserialize)]
pub struct MagicCodeVerifyPayload {
    pub email: String,
    pub code: String,
}

#[derive(Deserialize)]
pub struct MagicTokenQuery {
    pub token: String,
}

#[derive(Deserialize)]
pub struct OAuthStartQuery {
    pub mode: Option<String>,
}

#[derive(Deserialize)]
pub struct OAuthCallbackParams {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub fn auth_router(state: AuthState) -> Router {
    Router::new()
        .route("/providers", get(providers_handler))
        .route("/register", post(register_handler))
        .route("/login", post(login_handler))
        .route("/me", get(me_handler))
        .route("/password", post(change_password_handler))
        .route("/logout", post(logout_handler))
        .route("/invites/accept", post(accept_invite_handler))
        .route("/email/magic-link", post(request_magic_link_handler))
        .route(
            "/email/verify",
            post(verify_magic_code_handler).get(verify_magic_token_handler),
        )
        .route("/oauth/{provider}", get(oauth_start_handler))
        .route(
            "/oauth/{provider}/callback",
            get(oauth_callback_get_handler).post(oauth_callback_post_handler),
        )
        .with_state(state)
}

fn make_cookie(token: &str, max_age: i64, is_development: bool) -> HeaderValue {
    let secure_attr = if is_development { "" } else { "; Secure" };
    let cookie = format!(
        "sprr_session={token}; Path=/; HttpOnly; SameSite=Lax{secure_attr}; Max-Age={max_age}"
    );
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn err_resp(status: StatusCode, msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(json!({ "message": msg, "type": "danger" })))
}

async fn register_handler(
    State(state): State<AuthState>,
    Json(payload): Json<RegisterPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let email = payload.email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') || payload.password.len() < 6 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Valid email and password (>= 6 characters) are required.",
        ));
    }

    // Always provision a new tenant on registration; never trust client tenant_id or role
    let tenant_id = format!("tenant-{}", &Uuid::new_v4().to_string()[..8]);
    let tenant_name = payload
        .tenant_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Default Workspace".to_string());
    let role = "admin".to_string();

    let ctx = Context::system();

    state
        .tenants
        .upsert(
            row([
                ("tenant_id", DbValue::Text(tenant_id.clone())),
                ("name", DbValue::Text(tenant_name.clone())),
                ("status", DbValue::Text("active".to_string())),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    let hashed = hash_password(&payload.password)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    let user_row = state
        .users
        .insert(
            row([
                ("email", DbValue::Text(email.clone())),
                ("password_hash", DbValue::Text(hashed)),
                ("session_version", DbValue::Int(1)),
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
            err_resp(status, e.message())
        })?
        .ok_or_else(|| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Failed to retrieve created user"))?;

    let user_id = match user_row.get("user_id") {
        Some(DbValue::Int(id)) => *id as i64,
        _ => 0,
    };

    state
        .memberships
        .insert(
            row([
                ("user_id", DbValue::from(user_id)),
                ("tenant_id", DbValue::Text(tenant_id.clone())),
                ("role", DbValue::Text(role.clone())),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    let _ = log_audit_event(
        &state.audit,
        &tenant_id,
        &user_id.to_string(),
        "REGISTER",
        "users",
        &user_id.to_string(),
        Some(json!({ "email": email, "role": role, "tenant_name": tenant_name })),
    )
    .await;

    let session_data = SessionData {
        user_id,
        email,
        tenant_id: tenant_id.clone(),
        role: role.clone(),
        session_version: 1,
    };

    let session_token = state
        .session_store
        .create_session(&session_data, 7 * 24 * 3600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    let mut user_json = row_to_json(&user_row);
    if let Some(map) = user_json.as_object_mut() {
        map.insert("tenant_id".to_string(), json!(tenant_id));
        map.insert("role".to_string(), json!(role));
    }

    Ok((
        StatusCode::CREATED,
        headers,
        Json(AuthResponse {
            token: session_token,
            user: user_json,
        }),
    ))
}

async fn login_handler(
    State(state): State<AuthState>,
    Json(payload): Json<LoginPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let ctx = Context::system();
    let email_clean = payload.email.trim().to_lowercase();

    let user = state
        .users
        .with_hidden()
        .find_one(Query::new().eq("email", email_clean.as_str()), &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Invalid email or password"))?;

    let stored_hash = match user.get("password_hash") {
        Some(DbValue::Text(h)) => h.clone(),
        _ => String::new(),
    };

    if !verify_password(&payload.password, &stored_hash) {
        return Err(err_resp(StatusCode::UNAUTHORIZED, "Invalid email or password"));
    }

    let user_id = match user.get("user_id") {
        Some(DbValue::Int(id)) => *id as i64,
        _ => 0,
    };
    let session_version = match user.get("session_version") {
        Some(DbValue::Int(v)) => *v as i64,
        _ => 1,
    };
    let email = match user.get("email") {
        Some(DbValue::Text(e)) => e.clone(),
        _ => email_clean,
    };

    let membership_query = match payload.tenant_id.as_deref() {
        Some(tid) if !tid.trim().is_empty() => {
            Query::new().eq("user_id", user_id).eq("tenant_id", tid.trim())
        }
        _ => Query::new().eq("user_id", user_id),
    };

    let membership = state
        .memberships
        .find_one(membership_query, &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
        .ok_or_else(|| err_resp(StatusCode::FORBIDDEN, "No active workspace membership found"))?;

    let tenant_id = match membership.get("tenant_id") {
        Some(DbValue::Text(t)) => t.clone(),
        _ => String::new(),
    };
    let role = match membership.get("role") {
        Some(DbValue::Text(r)) => r.clone(),
        _ => "user".to_string(),
    };

    let _ = log_audit_event(
        &state.audit,
        &tenant_id,
        &user_id.to_string(),
        "LOGIN",
        "auth",
        &user_id.to_string(),
        Some(json!({ "email": email, "role": role })),
    )
    .await;

    let session_data = SessionData {
        user_id,
        email,
        tenant_id: tenant_id.clone(),
        role: role.clone(),
        session_version,
    };

    let session_token = state
        .session_store
        .create_session(&session_data, 7 * 24 * 3600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    let mut safe_user = user;
    safe_user.shift_remove("password_hash");
    let mut user_json = row_to_json(&safe_user);
    if let Some(map) = user_json.as_object_mut() {
        map.insert("tenant_id".to_string(), json!(tenant_id));
        map.insert("role".to_string(), json!(role));
    }

    Ok((
        StatusCode::OK,
        headers,
        Json(AuthResponse {
            token: session_token,
            user: user_json,
        }),
    ))
}

async fn me_handler(
    session: Option<Extension<SessionData>>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    match session {
        Some(Extension(data)) => Ok(Json(json!({ "user": data }))),
        None => Err(err_resp(StatusCode::UNAUTHORIZED, "Not authenticated")),
    }
}

async fn change_password_handler(
    State(state): State<AuthState>,
    session: Option<Extension<SessionData>>,
    Json(payload): Json<ChangePasswordPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let Extension(sess) = session.ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Not authenticated"))?;

    if payload.new_password.len() < 6 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "New password must be at least 6 characters.",
        ));
    }

    let ctx = Context::system();
    let user = state
        .users
        .with_hidden()
        .find_one(Query::new().eq("user_id", sess.user_id), &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "User not found"))?;

    let stored_hash = match user.get("password_hash") {
        Some(DbValue::Text(h)) => h.clone(),
        _ => String::new(),
    };

    if !verify_password(&payload.current_password, &stored_hash) {
        return Err(err_resp(StatusCode::UNAUTHORIZED, "Current password is incorrect"));
    }

    let current_ver = match user.get("session_version") {
        Some(DbValue::Int(v)) => *v as i64,
        _ => 1,
    };
    let next_ver = current_ver + 1;

    let new_hash = hash_password(&payload.new_password)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    state
        .users
        .patch(
            row([
                ("user_id", DbValue::from(sess.user_id)),
                ("password_hash", DbValue::from(new_hash)),
                ("session_version", DbValue::from(next_ver)),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    let _ = log_audit_event(
        &state.audit,
        &sess.tenant_id,
        &sess.user_id.to_string(),
        "PASSWORD_CHANGE",
        "users",
        &sess.user_id.to_string(),
        None,
    )
    .await;

    // Issue a fresh session for this client with the bumped session_version;
    // all other sessions with the old session_version are now rejected by auth_middleware.
    let updated_sess = SessionData {
        session_version: next_ver,
        ..sess
    };
    let new_token = state
        .session_store
        .create_session(&updated_sess, 7 * 24 * 3600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&new_token, 7 * 24 * 3600, state.is_development),
    );

    Ok((
        StatusCode::OK,
        headers,
        Json(json!({
            "message": "Password updated successfully",
            "token": new_token,
            "type": "success"
        })),
    ))
}

async fn accept_invite_handler(
    State(state): State<AuthState>,
    Json(payload): Json<AcceptInvitePayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let raw_token = payload.token.trim();
    if raw_token.is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Invite token is required."));
    }

    let token_hash = hash_invite_token(raw_token);
    let ctx = Context::system();

    let invite = state
        .invites
        .with_hidden()
        .find_one(Query::new().eq("token_hash", token_hash.as_str()), &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Invalid or expired invite token."))?;

    if matches!(invite.get("accepted_at"), Some(DbValue::Text(s)) if !s.is_empty()) {
        return Err(err_resp(StatusCode::CONFLICT, "This invite has already been accepted."));
    }

    let expires_at = match invite.get("expires_at") {
        Some(DbValue::Text(s)) => s.clone(),
        _ => String::new(),
    };
    if expires_at < Utc::now().to_rfc3339() {
        return Err(err_resp(StatusCode::GONE, "This invite has expired."));
    }

    let invite_id = match invite.get("invite_id") {
        Some(DbValue::Int(id)) => *id as i64,
        _ => 0,
    };
    let email = match invite.get("email") {
        Some(DbValue::Text(e)) => e.trim().to_lowercase(),
        _ => String::new(),
    };
    let tenant_id = match invite.get("tenant_id") {
        Some(DbValue::Text(t)) => t.clone(),
        _ => String::new(),
    };
    let role = match invite.get("role") {
        Some(DbValue::Text(r)) => r.clone(),
        _ => "user".to_string(),
    };

    let existing_user = state
        .users
        .find_one(Query::new().eq("email", email.as_str()), &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    let (user_id, session_version, user_json) = if let Some(u) = existing_user {
        let uid = match u.get("user_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => 0,
        };
        let ver = match u.get("session_version") {
            Some(DbValue::Int(v)) => *v as i64,
            _ => 1,
        };
        (uid, ver, row_to_json(&u))
    } else {
        let pw = payload.password.unwrap_or_default();
        if pw.len() < 6 {
            return Err(err_resp(
                StatusCode::BAD_REQUEST,
                "Password (>= 6 characters) is required to activate your account.",
            ));
        }
        let pw_hash = hash_password(&pw)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
        let created = state
            .users
            .insert(
                row([
                    ("email", DbValue::from(email.clone())),
                    ("password_hash", DbValue::from(pw_hash)),
                    ("session_version", DbValue::Int(1)),
                ]),
                &ctx,
            )
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
            .ok_or_else(|| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create user"))?;

        let uid = match created.get("user_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => 0,
        };
        (uid, 1, row_to_json(&created))
    };

    // Add membership if not already present
    let existing_membership = state
        .memberships
        .find_one(
            Query::new()
                .eq("user_id", user_id)
                .eq("tenant_id", tenant_id.as_str()),
            &ctx,
        )
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    if existing_membership.is_none() {
        state
            .memberships
            .insert(
                row([
                    ("user_id", DbValue::from(user_id)),
                    ("tenant_id", DbValue::Text(tenant_id.clone())),
                    ("role", DbValue::Text(role.clone())),
                ]),
                &ctx,
            )
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;
    }

    let _ = state
        .invites
        .patch(
            row([
                ("invite_id", DbValue::from(invite_id)),
                ("accepted_at", DbValue::Text(Utc::now().to_rfc3339())),
            ]),
            &ctx,
        )
        .await;

    let _ = log_audit_event(
        &state.audit,
        &tenant_id,
        &user_id.to_string(),
        "ACCEPT_INVITE",
        "memberships",
        &email,
        Some(json!({ "role": role })),
    )
    .await;

    let session_data = SessionData {
        user_id,
        email,
        tenant_id: tenant_id.clone(),
        role: role.clone(),
        session_version,
    };

    let session_token = state
        .session_store
        .create_session(&session_data, 7 * 24 * 3600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    let mut ujson = user_json;
    if let Some(map) = ujson.as_object_mut() {
        map.insert("tenant_id".to_string(), json!(tenant_id));
        map.insert("role".to_string(), json!(role));
    }

    Ok((
        StatusCode::OK,
        headers,
        Json(AuthResponse {
            token: session_token,
            user: ujson,
        }),
    ))
}

async fn logout_handler(
    State(state): State<AuthState>,
    session: Option<Extension<SessionData>>,
    req: Request,
) -> impl IntoResponse {
    if let Some(Extension(data)) = session {
        let _ = log_audit_event(
            &state.audit,
            &data.tenant_id,
            &data.user_id.to_string(),
            "LOGOUT",
            "auth",
            &data.user_id.to_string(),
            None,
        )
        .await;
    }

    if let Some(token) = extract_token(&req) {
        let _ = state.session_store.destroy(&token).await;
    }

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie("", 0, state.is_development),
    );

    (
        StatusCode::OK,
        headers,
        Json(json!({"message": "Logged out successfully", "type": "success"})),
    )
}

async fn providers_handler(State(state): State<AuthState>) -> impl IntoResponse {
    Json(json!({
        "providers": state.providers.enabled_providers(),
    }))
}

async fn find_or_provision_user_session(
    state: &AuthState,
    email: &str,
    auth_method: &str,
) -> Result<(String, serde_json::Value), (StatusCode, Json<serde_json::Value>)> {
    let ctx = Context::system();
    let email_clean = email.trim().to_lowercase();

    let existing = state
        .users
        .find_one(Query::new().eq("email", email_clean.as_str()), &ctx)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

    let (user_id, tenant_id, role, session_version, mut user_json) = if let Some(u) = existing {
        let uid = match u.get("user_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => 0,
        };
        let ver = match u.get("session_version") {
            Some(DbValue::Int(v)) => *v as i64,
            _ => 1,
        };
        let membership = state
            .memberships
            .find_one(Query::new().eq("user_id", uid), &ctx)
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
            .ok_or_else(|| err_resp(StatusCode::FORBIDDEN, "No active workspace membership found"))?;
        let tid = match membership.get("tenant_id") {
            Some(DbValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let r = match membership.get("role") {
            Some(DbValue::Text(r)) => r.clone(),
            _ => "user".to_string(),
        };
        (uid, tid, r, ver, row_to_json(&u))
    } else {
        let tid = format!("tenant-{}", &Uuid::new_v4().to_string()[..8]);
        let tenant_name = format!(
            "{}'s Workspace",
            email_clean.split('@').next().unwrap_or("User")
        );

        state
            .tenants
            .upsert(
                row([
                    ("tenant_id", DbValue::from(tid.clone())),
                    ("name", DbValue::from(tenant_name)),
                    ("status", DbValue::from("active".to_string())),
                ]),
                &ctx,
            )
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

        let random_pw = Uuid::new_v4().to_string();
        let pw_hash = hash_password(&random_pw)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

        let role = "admin".to_string();
        let created = state
            .users
            .insert(
                row([
                    ("email", DbValue::from(email_clean.clone())),
                    ("password_hash", DbValue::from(pw_hash)),
                    ("session_version", DbValue::Int(1)),
                ]),
                &ctx,
            )
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?
            .ok_or_else(|| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Failed to provision user"))?;

        let uid = match created.get("user_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => 0,
        };

        state
            .memberships
            .insert(
                row([
                    ("user_id", DbValue::from(uid)),
                    ("tenant_id", DbValue::Text(tid.clone())),
                    ("role", DbValue::Text(role.clone())),
                ]),
                &ctx,
            )
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.message()))?;

        (uid, tid, role, 1, row_to_json(&created))
    };

    if let Some(map) = user_json.as_object_mut() {
        map.insert("tenant_id".to_string(), json!(tenant_id));
        map.insert("role".to_string(), json!(role));
    }

    let _ = log_audit_event(
        &state.audit,
        &tenant_id,
        &user_id.to_string(),
        auth_method,
        "auth",
        &user_id.to_string(),
        Some(json!({ "email": email_clean })),
    )
    .await;

    let session_data = SessionData {
        user_id,
        email: email_clean,
        tenant_id,
        role,
        session_version,
    };

    let session_token = state
        .session_store
        .create_session(&session_data, 7 * 24 * 3600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    Ok((session_token, user_json))
}

async fn request_magic_link_handler(
    State(state): State<AuthState>,
    Json(payload): Json<MagicLinkRequestPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let email = payload.email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Valid email address is required."));
    }

    let code: u32 = rand::thread_rng().gen_range(100_000..999_999);
    let code_str = code.to_string();
    let magic_token = Uuid::new_v4().to_string();

    state
        .marker_store
        .set_magic_code(&email, &code_str, 900)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    state
        .marker_store
        .set_magic_token(&magic_token, &email, 900)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    send_magic_email(&state.providers.email_transport, &email, &code_str, &magic_token)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, &e))?;

    Ok(Json(json!({
        "message": "Sign-in code and magic link sent to your email.",
        "type": "success"
    })))
}

async fn verify_magic_code_handler(
    State(state): State<AuthState>,
    Json(payload): Json<MagicCodeVerifyPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let email = payload.email.trim().to_lowercase();
    let code = payload.code.trim();

    let valid = state
        .marker_store
        .verify_magic_code(&email, code)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    if !valid {
        return Err(err_resp(
            StatusCode::UNAUTHORIZED,
            "Invalid, expired, or locked sign-in code.",
        ));
    }

    let (session_token, user_json) =
        find_or_provision_user_session(&state, &email, "MAGIC_CODE_LOGIN").await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    Ok((
        StatusCode::OK,
        headers,
        Json(AuthResponse {
            token: session_token,
            user: user_json,
        }),
    ))
}

async fn verify_magic_token_handler(
    State(state): State<AuthState>,
    AxumQuery(query): AxumQuery<MagicTokenQuery>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let email = state
        .marker_store
        .take_magic_token(query.token.trim())
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Invalid or expired magic link."))?;

    let (session_token, _) =
        find_or_provision_user_session(&state, &email, "MAGIC_LINK_LOGIN").await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    Ok((headers, Redirect::to("/")))
}

async fn oauth_start_handler(
    State(state): State<AuthState>,
    Path(provider): Path<String>,
    AxumQuery(query): AxumQuery<OAuthStartQuery>,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let provider_lower = provider.to_lowercase();
    let cfg = state
        .providers
        .oauth
        .get(&provider_lower)
        .ok_or_else(|| {
            err_resp(
                StatusCode::NOT_FOUND,
                &format!("OAuth provider '{}' is not enabled in .env", provider),
            )
        })?;

    let csrf_state = Uuid::new_v4().to_string();
    state
        .marker_store
        .set_oauth_state(&csrf_state, &provider_lower, 600)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    let auth_url = build_oauth_authorize_url(cfg, &csrf_state);

    if query.mode.as_deref() == Some("json") {
        Ok(Json(json!({ "url": auth_url })).into_response())
    } else {
        Ok(Redirect::temporary(&auth_url).into_response())
    }
}

async fn oauth_callback_get_handler(
    State(state): State<AuthState>,
    Path(provider): Path<String>,
    AxumQuery(params): AxumQuery<OAuthCallbackParams>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    finish_oauth_callback(&state, &provider, params).await
}

async fn oauth_callback_post_handler(
    State(state): State<AuthState>,
    Path(provider): Path<String>,
    Form(params): Form<OAuthCallbackParams>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    finish_oauth_callback(&state, &provider, params).await
}

async fn finish_oauth_callback(
    state: &AuthState,
    provider: &str,
    params: OAuthCallbackParams,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    if let Some(err) = params.error {
        return Err(err_resp(StatusCode::BAD_REQUEST, &format!("OAuth error: {err}")));
    }

    let csrf_state = params.state.unwrap_or_default();
    let code = params.code.unwrap_or_default();
    if csrf_state.is_empty() || code.is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Missing OAuth code or state."));
    }

    let provider_lower = provider.to_lowercase();
    let valid_state = state
        .marker_store
        .take_oauth_state(&csrf_state, &provider_lower)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e))?;

    if !valid_state {
        return Err(err_resp(StatusCode::UNAUTHORIZED, "Invalid or expired OAuth state."));
    }

    let cfg = state
        .providers
        .oauth
        .get(&provider_lower)
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "OAuth provider is not enabled."))?;

    let (email, _name) = exchange_oauth_code_for_email(cfg, &code)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_GATEWAY, &e))?;

    let (session_token, _) = find_or_provision_user_session(
        state,
        &email,
        &format!("OAUTH_{}", provider.to_uppercase()),
    )
    .await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        make_cookie(&session_token, 7 * 24 * 3600, state.is_development),
    );

    Ok((headers, Redirect::to("/")))
}
