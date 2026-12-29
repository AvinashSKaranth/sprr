//! Superadmin-managed external Identity Providers (Google, Microsoft, Apple, Okta, OIDC, OAuth2, SAML).
//! Stored in `auth_providers` (empty by default).
use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use dbmr::DbValue;
use serde::Deserialize;
use serde_json::{json, Value};

use super::providers::{OAuthProviderConfig, PublicProviderInfo};
use super::saml::SamlProvider;
use super::{session_principal, AuthState};
use crate::authz::Principal;
use crate::db::Db;
use crate::util::{bad_request, forbidden, get_bool, get_str, not_found, now, ts, ApiResult};

const ALLOWED_KINDS: [&str; 7] = ["google", "microsoft", "apple", "okta", "oidc", "oauth", "saml"];

pub(super) enum DbProvider {
    OAuth(OAuthProviderConfig),
    Saml(SamlProvider),
}

fn require_superadmin(p: Option<Extension<Principal>>) -> ApiResult<Principal> {
    let p = session_principal(p)?;
    if !p.is_superadmin {
        return Err(forbidden("Superadmin access required."));
    }
    Ok(p)
}

async fn platform_audit(db: &Db, actor: &Principal, action: &str, id: &str, details: Value) -> ApiResult<()> {
    db.query(
        "INSERT INTO platform_auth_audit (actor_user_id, action, resource_id, details) VALUES (?, ?, ?, ?)",
        &[DbValue::from(actor.user_id), DbValue::from(action), DbValue::from(id), DbValue::from(details.to_string())],
    ).await?;
    Ok(())
}

fn valid_provider_id(id: &str) -> ApiResult<String> {
    let id = id.trim().to_ascii_lowercase();
    let ok = !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !ok {
        return Err(bad_request("provider_id must be lowercase alphanumeric, '-' or '_' (max 40 chars)."));
    }
    Ok(id)
}

fn defaults_for_kind(kind: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match kind {
        "google" => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://openidconnect.googleapis.com/v1/userinfo",
            "openid email profile",
        ),
        "microsoft" => (
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            "https://graph.microsoft.com/oidc/userinfo",
            "openid email profile",
        ),
        "apple" => (
            "https://appleid.apple.com/auth/authorize",
            "https://appleid.apple.com/auth/token",
            "",
            "name email",
        ),
        _ => ("", "", "", "openid email profile"),
    }
}

pub async fn list_public_providers(st: &AuthState) -> ApiResult<Vec<PublicProviderInfo>> {
    let rows = st
        .db
        .query(
            "SELECT provider_id, name, kind FROM auth_providers WHERE enabled = ? ORDER BY name, provider_id",
            &[DbValue::Bool(true)],
        )
        .await?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            Some(PublicProviderInfo {
                id: get_str(r, "provider_id")?,
                name: get_str(r, "name")?,
                kind: if get_str(r, "kind").as_deref() == Some("saml") { "saml" } else { "oauth" }.to_string(),
            })
        })
        .collect())
}

pub(super) async fn find_db_provider(st: &AuthState, id: &str) -> ApiResult<Option<DbProvider>> {
    let rows = st
        .db
        .query(
            "SELECT provider_id, name, kind, client_id, client_secret_enc, auth_url, token_url, userinfo_url, scopes, saml_sso_url, saml_entity_id, saml_cert_pem \
             FROM auth_providers WHERE provider_id = ? AND enabled = ?",
            &[DbValue::from(id), DbValue::Bool(true)],
        )
        .await?;
    let Some(r) = rows.first() else {
        return Ok(None);
    };
    let kind = get_str(r, "kind").unwrap_or_else(|| "oauth".into());
    if kind == "saml" {
        return Ok(Some(DbProvider::Saml(SamlProvider {
            sso_url: get_str(r, "saml_sso_url").unwrap_or_default(),
            entity_id: get_str(r, "saml_entity_id").unwrap_or_default(),
            certificate: get_str(r, "saml_cert_pem").unwrap_or_default(),
        })));
    }
    let client_id = get_str(r, "client_id").unwrap_or_default();
    let secret_enc = get_str(r, "client_secret_enc").unwrap_or_default();
    let client_secret = if secret_enc.is_empty() {
        String::new()
    } else {
        st.secrets.open(&secret_enc, "auth_providers.client_secret_enc").unwrap_or_default()
    };
    let pid = get_str(r, "provider_id").unwrap_or_default();
    let redirect_uri = format!("{}/api/auth/oauth/{}/callback", st.providers.public_base_url, pid);
    Ok(Some(DbProvider::OAuth(OAuthProviderConfig {
            id: pid,
            display_name: get_str(r, "name").unwrap_or_default(),
            client_id,
            client_secret,
            auth_url: get_str(r, "auth_url").unwrap_or_default(),
            token_url: get_str(r, "token_url").unwrap_or_default(),
            userinfo_url: get_str(r, "userinfo_url").unwrap_or_default(),
            scopes: get_str(r, "scopes").unwrap_or_else(|| "openid email profile".into()),
            redirect_uri,
            response_mode_form_post: kind == "apple",
    })))
}

pub async fn admin_list_providers(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    require_superadmin(p)?;
    let rows = st
        .db
        .query(
            "SELECT provider_id, name, kind, enabled, client_id, client_secret_enc, \
             auth_url, token_url, userinfo_url, scopes, saml_sso_url, saml_entity_id, created_at, updated_at \
             FROM auth_providers ORDER BY name, provider_id",
            &[],
        )
        .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|r| {
            let has_secret = get_str(r, "client_secret_enc").is_some_and(|s| !s.is_empty());
            json!({
                "provider_id": get_str(r, "provider_id").unwrap_or_default(),
                "name": get_str(r, "name").unwrap_or_default(),
                "kind": get_str(r, "kind").unwrap_or_default(),
                "enabled": get_bool(r, "enabled"),
                "client_id": get_str(r, "client_id"),
                "has_secret": has_secret,
                "auth_url": get_str(r, "auth_url"),
                "token_url": get_str(r, "token_url"),
                "userinfo_url": get_str(r, "userinfo_url"),
                "scopes": get_str(r, "scopes"),
                "saml_sso_url": get_str(r, "saml_sso_url"),
                "saml_entity_id": get_str(r, "saml_entity_id"),
                "created_at": get_str(r, "created_at"),
                "updated_at": get_str(r, "updated_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
pub struct UpsertProviderPayload {
    pub provider_id: String,
    pub name: String,
    pub kind: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub auth_url: Option<String>,
    pub token_url: Option<String>,
    pub userinfo_url: Option<String>,
    pub scopes: Option<String>,
    pub saml_sso_url: Option<String>,
    pub saml_entity_id: Option<String>,
    pub saml_cert_pem: Option<String>,
}

fn default_true() -> bool {
    true
}

pub async fn admin_upsert_provider(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<UpsertProviderPayload>,
) -> ApiResult<impl IntoResponse> {
    let actor = require_superadmin(p)?;
    let pid = valid_provider_id(&body.provider_id)?;
    let name = body.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(bad_request("Provider display name is required (max 80 chars)."));
    }
    let kind = body.kind.trim().to_ascii_lowercase();
    if !ALLOWED_KINDS.contains(&kind.as_str()) {
        return Err(bad_request("Unsupported provider kind."));
    }

    let (def_auth, def_tok, def_ui, def_scopes) = defaults_for_kind(&kind);
    let opt = |v: Option<String>, fallback: &str| -> Option<String> {
        let s = v.unwrap_or_default().trim().to_string();
        if !s.is_empty() {
            Some(s)
        } else if !fallback.is_empty() {
            Some(fallback.to_string())
        } else {
            None
        }
    };

    let client_id = opt(body.client_id, "");
    let auth_url = opt(body.auth_url, def_auth);
    let token_url = opt(body.token_url, def_tok);
    let userinfo_url = opt(body.userinfo_url, def_ui);
    let scopes = opt(body.scopes, def_scopes);
    let saml_sso_url = opt(body.saml_sso_url, "");
    let saml_entity_id = opt(body.saml_entity_id, "");
    let (tx, db) = st.db.begin().await?;
    let existing = db
        .query("SELECT client_id, auth_url, token_url, userinfo_url, client_secret_enc, saml_cert_pem FROM auth_providers WHERE provider_id = ?", &[DbValue::from(pid.as_str())])
        .await?;
    let saml_cert_pem = opt(body.saml_cert_pem, "").or_else(|| {
        existing.first().and_then(|r| get_str(r, "saml_cert_pem"))
    });

    if kind == "saml" {
        let (Some(url), Some(id), Some(cert)) = (&saml_sso_url, &saml_entity_id, &saml_cert_pem) else {
            return Err(bad_request("SAML SSO URL, IdP entity ID, and signing certificate are required."));
        };
        require_https(url)?;
        SamlProvider { sso_url: url.clone(), entity_id: id.clone(), certificate: cert.clone() }
            .descriptor().map_err(|_| bad_request("The SAML provider configuration is invalid."))?;
    } else if client_id.is_none() || auth_url.is_none() || token_url.is_none() {
        return Err(bad_request("client_id, auth_url, and token_url are required."));
    } else {
        for url in [&auth_url, &token_url, &userinfo_url].into_iter().flatten() {
            require_https(url)?;
        }
    }
    let secret_enc = match body.client_secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(st.secrets.seal(raw, "auth_providers.client_secret_enc")?),
        None => match existing.first() {
            Some(row) => {
                // Never carry a stored secret over to a changed client_id or endpoint URL.
                let endpoint_changed = get_str(row, "client_id") != client_id
                    || get_str(row, "auth_url") != auth_url
                    || get_str(row, "token_url") != token_url
                    || get_str(row, "userinfo_url") != userinfo_url;
                if endpoint_changed && kind != "saml" && get_str(row, "client_secret_enc").is_some_and(|s| !s.is_empty()) {
                    return Err(bad_request("Re-enter client_secret when changing client_id or provider URLs."));
                }
                get_str(row, "client_secret_enc")
            }
            None => None,
        },
    };

    let now_ts = ts(now());
    if existing.is_empty() {
        db
            .query(
                &format!(
                    "INSERT INTO auth_providers \
                     (provider_id, name, kind, enabled, client_id, client_secret_enc, auth_url, token_url, userinfo_url, scopes, saml_sso_url, saml_entity_id, saml_cert_pem, created_at, updated_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, {ts}, {ts})",
                    ts = st.db.ts()
                ),
                &[
                    DbValue::from(pid.as_str()),
                    DbValue::from(name),
                    DbValue::from(kind.as_str()),
                    DbValue::Bool(body.enabled),
                    client_id.map_or(DbValue::Null, DbValue::from),
                    secret_enc.map_or(DbValue::Null, DbValue::from),
                    auth_url.map_or(DbValue::Null, DbValue::from),
                    token_url.map_or(DbValue::Null, DbValue::from),
                    userinfo_url.map_or(DbValue::Null, DbValue::from),
                    scopes.map_or(DbValue::Null, DbValue::from),
                    saml_sso_url.map_or(DbValue::Null, DbValue::from),
                    saml_entity_id.map_or(DbValue::Null, DbValue::from),
                    saml_cert_pem.map_or(DbValue::Null, DbValue::from),
                    DbValue::from(now_ts.as_str()),
                    DbValue::from(now_ts.as_str()),
                ],
            )
            .await?;
    } else {
        let updated = db
            .query(
                &format!(
                    "UPDATE auth_providers SET name = ?, kind = ?, enabled = ?, client_id = ?, client_secret_enc = ?, \
                     auth_url = ?, token_url = ?, userinfo_url = ?, scopes = ?, saml_sso_url = ?, saml_entity_id = ?, saml_cert_pem = ?, updated_at = {} \
                     WHERE provider_id = ? RETURNING provider_id",
                    st.db.ts()
                ),
                &[
                    DbValue::from(name),
                    DbValue::from(kind.as_str()),
                    DbValue::Bool(body.enabled),
                    client_id.map_or(DbValue::Null, DbValue::from),
                    secret_enc.map_or(DbValue::Null, DbValue::from),
                    auth_url.map_or(DbValue::Null, DbValue::from),
                    token_url.map_or(DbValue::Null, DbValue::from),
                    userinfo_url.map_or(DbValue::Null, DbValue::from),
                    scopes.map_or(DbValue::Null, DbValue::from),
                    saml_sso_url.map_or(DbValue::Null, DbValue::from),
                    saml_entity_id.map_or(DbValue::Null, DbValue::from),
                    saml_cert_pem.map_or(DbValue::Null, DbValue::from),
                    DbValue::from(now_ts.as_str()),
                    DbValue::from(pid.as_str()),
                ],
            )
            .await?;
        if updated.is_empty() {
            return Err(not_found("Identity provider not found."));
        }
    }

    let action = if existing.is_empty() { "AUTH_PROVIDER_CREATE" } else { "AUTH_PROVIDER_UPDATE" };
    platform_audit(&db, &actor, action, &pid, json!({ "kind": kind, "enabled": body.enabled })).await?;
    tx.commit().await?;
    Ok((
        if existing.is_empty() { StatusCode::CREATED } else { StatusCode::OK },
        Json(json!({ "provider_id": pid, "name": name, "kind": kind, "enabled": body.enabled })),
    ))
}

fn require_https(value: &str) -> ApiResult<()> {
    let url = reqwest::Url::parse(value).map_err(|_| bad_request("Invalid provider URL."))?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(bad_request("Provider endpoints must be HTTPS URLs without credentials or fragments."));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct ToggleProviderPayload {
    pub enabled: bool,
}

pub async fn admin_toggle_provider(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Path(provider_id): Path<String>,
    Json(body): Json<ToggleProviderPayload>,
) -> ApiResult<impl IntoResponse> {
    let actor = require_superadmin(p)?;
    let (tx, db) = st.db.begin().await?;
    let rows = db
        .query(
            &format!("UPDATE auth_providers SET enabled = ?, updated_at = {} WHERE provider_id = ? RETURNING provider_id", st.db.ts()),
            &[DbValue::Bool(body.enabled), DbValue::from(ts(now())), DbValue::from(provider_id.trim())],
        )
        .await?;
    if rows.is_empty() {
        return Err(not_found("Identity provider not found."));
    }
    platform_audit(&db, &actor, "AUTH_PROVIDER_TOGGLE", provider_id.trim(), json!({ "enabled": body.enabled })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "provider_id": provider_id, "enabled": body.enabled })))
}

pub async fn admin_delete_provider(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Path(provider_id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let actor = require_superadmin(p)?;
    let (tx, db) = st.db.begin().await?;
    let rows = db
        .query(
            "DELETE FROM auth_providers WHERE provider_id = ? RETURNING provider_id",
            &[DbValue::from(provider_id.trim())],
        )
        .await?;
    if rows.is_empty() {
        return Err(not_found("Identity provider not found."));
    }
    platform_audit(&db, &actor, "AUTH_PROVIDER_DELETE", provider_id.trim(), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": "Identity provider deleted", "type": "success" })))
}

pub async fn is_self_registration_allowed(db: &crate::db::Db) -> ApiResult<bool> {
    let rows = db
        .query(
            "SELECT setting_value FROM app_settings WHERE setting_key = 'allow_self_registration'",
            &[],
        )
        .await?;
    Ok(rows
        .first()
        .and_then(|r| get_str(r, "setting_value"))
        .map(|v| matches!(v.as_str(), "true" | "1"))
        .unwrap_or(false))
}

pub async fn admin_get_settings(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    require_superadmin(p)?;
    let allow = is_self_registration_allowed(&st.db).await?;
    Ok(Json(json!({ "allow_self_registration": allow })))
}

#[derive(Deserialize)]
pub struct UpdateSettingsPayload {
    pub allow_self_registration: bool,
}

pub async fn admin_update_settings(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<UpdateSettingsPayload>,
) -> ApiResult<impl IntoResponse> {
    let actor = require_superadmin(p)?;
    let val = if body.allow_self_registration { "true" } else { "false" };
    let now_ts = ts(now());
    let (tx, db) = st.db.begin().await?;
    db.query(
        &format!(
            "INSERT INTO app_settings (setting_key, setting_value, updated_at) VALUES ('allow_self_registration', ?, {}) \
             ON CONFLICT (setting_key) DO UPDATE SET setting_value = excluded.setting_value, updated_at = excluded.updated_at",
            db.ts()
        ),
        &[DbValue::from(val), DbValue::from(now_ts.as_str())],
    ).await?;
    platform_audit(&db, &actor, "AUTH_SETTING_UPDATE", "allow_self_registration", json!({ "enabled": body.allow_self_registration })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "allow_self_registration": body.allow_self_registration })))
}
