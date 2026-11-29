use std::sync::Arc;
use axum::{
    extract::Request,
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use dbmr::{Context, CurrentUser, DbValue, Model, Scope};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub mod cookie;
pub mod markers;
pub mod memory;
pub mod redis;

pub const VALID_ROLES: [&str; 4] = ["admin", "manager", "user", "viewer"];

pub fn is_valid_role(role: &str) -> bool {
    VALID_ROLES.contains(&role)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionData {
    pub user_id: i64,
    pub email: String,
    pub tenant_id: String,
    pub role: String,
    #[serde(default = "default_session_version")]
    pub session_version: i64,
}

fn default_session_version() -> i64 {
    1
}

#[async_trait::async_trait]
pub trait SessionStore: Send + Sync {
    async fn get(&self, token: &str) -> Result<Option<SessionData>, Box<dyn std::error::Error + Send + Sync>>;
    async fn set(&self, token: &str, data: &SessionData, ttl_secs: u64) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
    async fn destroy(&self, token: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;

    async fn create_session(
        &self,
        data: &SessionData,
        ttl_secs: u64,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let token = Uuid::new_v4().to_string();
        self.set(&token, data, ttl_secs).await?;
        Ok(token)
    }

    async fn update_session(
        &self,
        current_token: &str,
        data: &SessionData,
        ttl_secs: u64,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        self.set(current_token, data, ttl_secs).await?;
        Ok(current_token.to_string())
    }
}

pub fn extract_token_from_headers(headers: &header::HeaderMap) -> Option<String> {
    if let Some(auth_val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth_val.strip_prefix("Bearer ").or_else(|| auth_val.strip_prefix("bearer ")) {
            let t = token.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }

    if let Some(token) = headers.get("x-session-token").and_then(|v| v.to_str().ok()) {
        let t = token.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }

    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix("sprr_session=") {
                let token = val.trim();
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }

    None
}

pub fn extract_token(req: &Request) -> Option<String> {
    extract_token_from_headers(req.headers())
}

/// Middleware that verifies session credentials, checks role & session_version,
/// and injects CurrentUser and Scope.
pub async fn auth_middleware(
    mut req: Request,
    next: Next,
) -> Result<Response, Response> {
    let session_store = req.extensions().get::<Arc<dyn SessionStore>>().cloned();
    let users_model = req.extensions().get::<Model>().cloned();
    let token = extract_token(&req);

    if let (Some(store), Some(tok)) = (session_store, token) {
        match store.get(&tok).await {
            Ok(Some(session)) => {
                if session.user_id <= 0 || !is_valid_role(&session.role) {
                    return Ok(next.run(req).await);
                }

                // Verify session_version against DB to invalidate sessions after password change
                let mut version_valid = true;
                if let Some(users) = users_model {
                    let ctx = Context::system();
                    if let Ok(Some(user_row)) = users.by_id(session.user_id, &ctx).await {
                        let db_ver = match user_row.get("session_version") {
                            Some(DbValue::Int(v)) => *v as i64,
                            _ => 1,
                        };
                        if db_ver != session.session_version {
                            version_valid = false;
                        }
                    } else {
                        version_valid = false;
                    }
                }

                if version_valid {
                    req.extensions_mut().insert(session.clone());
                    req.extensions_mut().insert(CurrentUser(json!({
                        "id": session.user_id,
                        "user_id": session.user_id,
                        "email": session.email,
                        "tenant_id": session.tenant_id,
                        "role": session.role,
                    })));
                    req.extensions_mut().insert(Scope::new([
                        ("tenant_id", json!(session.tenant_id)),
                    ]));
                }
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!("Error reading session: {}", e);
            }
        }
    }

    Ok(next.run(req).await)
}

#[allow(dead_code)]
pub async fn require_auth_middleware(
    req: Request,
    next: Next,
) -> Response {
    if req.extensions().get::<SessionData>().is_none() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "message": "Authentication required. Provide a valid session.",
                "type": "danger"
            })),
        )
            .into_response();
    }
    next.run(req).await
}
