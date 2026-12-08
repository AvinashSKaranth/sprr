//! Small shared helpers: API errors, row accessors, timestamps, tokens.
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, NaiveDateTime, Utc};
use dbmr::{DbValue, RowMap};
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// JSON error in the dbmr shape: `{"message": "...", "type": "danger"}`.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.status, self.message)
    }
}
impl std::error::Error for ApiError {}

pub type ApiResult<T> = Result<T, ApiError>;

pub fn err(status: StatusCode, message: impl Into<String>) -> ApiError {
    ApiError {
        status,
        message: message.into(),
    }
}

pub fn bad_request(message: impl Into<String>) -> ApiError {
    err(StatusCode::BAD_REQUEST, message)
}
pub fn unauthorized(message: impl Into<String>) -> ApiError {
    err(StatusCode::UNAUTHORIZED, message)
}
pub fn forbidden(message: impl Into<String>) -> ApiError {
    err(StatusCode::FORBIDDEN, message)
}
pub fn not_found(message: impl Into<String>) -> ApiError {
    err(StatusCode::NOT_FOUND, message)
}
pub fn conflict(message: impl Into<String>) -> ApiError {
    err(StatusCode::CONFLICT, message)
}
/// 422 for a business rule or guard that rejects otherwise well-formed input.
pub fn unprocessable(message: impl Into<String>) -> ApiError {
    err(StatusCode::UNPROCESSABLE_ENTITY, message)
}

/// List paging for hand-written list handlers: `limit` clamped to 1..=500 (default 50), `offset` never negative.
pub fn page_window(limit: Option<i64>, offset: Option<i64>) -> (i64, i64) {
    (limit.unwrap_or(50).clamp(1, 500), offset.unwrap_or(0).max(0))
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.status.is_server_error() {
            tracing::error!(status = %self.status, "{}", self.message);
        }
        (
            self.status,
            Json(json!({ "message": self.message, "type": "danger" })),
        )
            .into_response()
    }
}

impl From<dbmr::AppError> for ApiError {
    fn from(e: dbmr::AppError) -> Self {
        err(
            StatusCode::from_u16(e.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            e.message(),
        )
    }
}

impl From<String> for ApiError {
    fn from(e: String) -> Self {
        err(StatusCode::INTERNAL_SERVER_ERROR, e)
    }
}

// ---------------------------------------------------------------------------
// Row accessors
// ---------------------------------------------------------------------------

pub fn get_str(r: &RowMap, k: &str) -> Option<String> {
    match r.get(k)? {
        DbValue::Text(s) => Some(s.clone()),
        DbValue::Null => None,
        other => Some(other.to_string()),
    }
}

pub fn get_i64(r: &RowMap, k: &str) -> Option<i64> {
    match r.get(k)? {
        DbValue::Int(i) => Some(*i as i64),
        DbValue::Text(s) => s.parse().ok(),
        DbValue::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

pub fn get_bool(r: &RowMap, k: &str) -> bool {
    match r.get(k) {
        Some(DbValue::Bool(b)) => *b,
        Some(DbValue::Int(i)) => *i != 0,
        Some(DbValue::Text(s)) => matches!(s.as_str(), "true" | "t" | "1"),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

/// Fixed-width RFC 3339 (`2026-11-29T10:00:00.000000Z`).
/// orders the same as time.
pub fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}

/// Parses RFC 3339 (what the app writes) and `CURRENT_TIMESTAMP` text.
pub fn parse_ts(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|n| n.and_utc())
        })
}

pub fn get_ts(r: &RowMap, k: &str) -> Option<DateTime<Utc>> {
    get_str(r, k).as_deref().and_then(parse_ts)
}

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

/// URL-safe random token with `bytes` bytes of entropy.
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn ct_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn normalize_email(e: &str) -> String {
    e.trim().to_lowercase()
}

pub fn valid_email(e: &str) -> bool {
    let Some((local, domain)) = e.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !e.contains(char::is_whitespace)
}

pub const MIN_PASSWORD_LEN: usize = 8;

pub fn check_password_policy(p: &str) -> ApiResult<()> {
    if p.chars().count() < MIN_PASSWORD_LEN {
        return Err(bad_request(format!(
            "Password must be at least {MIN_PASSWORD_LEN} characters."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_timestamp_formats() {
        assert!(parse_ts("2026-11-29T10:00:00+00:00").is_some());
        assert!(parse_ts("2026-11-29T10:00:00.123Z").is_some());
        assert!(parse_ts("2026-11-29 10:00:00").is_some());
        assert!(parse_ts("nope").is_none());
    }

    #[test]
    fn email_validation() {
        assert!(valid_email("a@b.co"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("@b.co"));
        assert!(!valid_email("a b@c.co"));
    }
}
