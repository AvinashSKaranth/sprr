//! Single-use, hashed, expiring tokens in `auth_tokens` (email verification, password
//! reset, magic links/codes, MFA challenges, OAuth state).
use chrono::Duration;
use dbmr::{DbValue, RowMap};
use serde_json::Value;

use crate::db::Db;
use crate::util::{ct_eq, get_i64, get_str, now, sha256_hex, ts, ApiResult};

pub const VERIFY_EMAIL: &str = "verify_email";
pub const PASSWORD_RESET: &str = "password_reset";
pub const MAGIC_LINK: &str = "magic_link";
pub const MAGIC_CODE: &str = "magic_code";
pub const MFA: &str = "mfa";
pub const OAUTH_STATE: &str = "oauth_state";

/// Guesses allowed against one code/challenge before it dies.
pub const MAX_ATTEMPTS: i64 = 5;
/// Live tokens of one purpose per email before requests are throttled.
pub const MAX_LIVE_PER_EMAIL: i64 = 3;

pub async fn issue(
    db: &Db,
    purpose: &str,
    user_id: Option<i64>,
    email: Option<&str>,
    data: Option<Value>,
    ttl: Duration,
    raw: &str,
) -> ApiResult<()> {
    db.query(
        &format!(
            "INSERT INTO auth_tokens (purpose, token_hash, user_id, email, data, expires_at) \
             VALUES (?, ?, CAST(? AS INTEGER), ?, ?, {})",
            db.ts()
        ),
        &[
            DbValue::from(purpose),
            DbValue::from(sha256_hex(raw)),
            user_id.map_or(DbValue::Null, DbValue::from),
            email.map_or(DbValue::Null, DbValue::from),
            data.map_or(DbValue::Null, |d| DbValue::from(d.to_string())),
            DbValue::from(ts(now() + ttl)),
        ],
    )
    .await?;
    Ok(())
}

/// Tokens of `purpose` issued to `email` that have not expired yet, used or not
/// (request throttling: "N per TTL window").
pub async fn recent_count(db: &Db, purpose: &str, email: &str) -> ApiResult<i64> {
    let rows = db
        .query(
            &format!(
                "SELECT COUNT(*) AS n FROM auth_tokens WHERE purpose = ? AND email = ? AND expires_at > {}",
                db.ts()
            ),
            &[DbValue::from(purpose), DbValue::from(email), DbValue::from(ts(now()))],
        )
        .await?;
    Ok(rows.first().and_then(|r| get_i64(r, "n")).unwrap_or(0))
}

/// Reads a live, unused token without consuming it.
pub async fn peek(db: &Db, purpose: &str, raw: &str) -> ApiResult<Option<RowMap>> {
    let rows = db
        .query(
            &format!(
                "SELECT auth_token_id, user_id, email, data FROM auth_tokens \
                 WHERE purpose = ? AND token_hash = ? AND used_at IS NULL AND expires_at > {} AND attempts < ?",
                db.ts()
            ),
            &[
                DbValue::from(purpose),
                DbValue::from(sha256_hex(raw)),
                DbValue::from(ts(now())),
                DbValue::from(MAX_ATTEMPTS),
            ],
        )
        .await?;
    Ok(rows.into_iter().next())
}

/// Atomically marks the token used; returns its row once, never twice.
pub async fn consume(db: &Db, purpose: &str, raw: &str) -> ApiResult<Option<RowMap>> {
    let t = ts(now());
    let rows = db
        .query(
            &format!(
                "UPDATE auth_tokens SET used_at = {ts} WHERE purpose = ? AND token_hash = ? \
                 AND used_at IS NULL AND expires_at > {ts} AND attempts < ? \
                 RETURNING auth_token_id, user_id, email, data",
                ts = db.ts()
            ),
            &[
                DbValue::from(t.as_str()),
                DbValue::from(purpose),
                DbValue::from(sha256_hex(raw)),
                DbValue::from(t.as_str()),
                DbValue::from(MAX_ATTEMPTS),
            ],
        )
        .await?;
    Ok(rows.into_iter().next())
}

/// Spend one attempt on every live challenge matching `filter_sql` and return them.
/// The attempt is counted *before* the caller compares anything, so parallel guessing
/// is bounded by `MAX_ATTEMPTS`.
pub async fn bump(db: &Db, purpose: &str, filter_sql: &str, filter_params: Vec<DbValue>) -> ApiResult<Vec<RowMap>> {
    let mut params = vec![DbValue::from(purpose), DbValue::from(ts(now())), DbValue::from(MAX_ATTEMPTS)];
    params.extend(filter_params);
    Ok(db
        .query(
            &format!(
                "UPDATE auth_tokens SET attempts = attempts + 1 WHERE purpose = ? AND used_at IS NULL                  AND expires_at > {} AND attempts < ? AND {filter_sql}                  RETURNING auth_token_id, token_hash, user_id, email, data",
                db.ts()
            ),
            &params,
        )
        .await?)
}

/// Marks a token used; `false` if someone else already did.
pub async fn mark_used(db: &Db, auth_token_id: i64) -> ApiResult<bool> {
    let won = db
        .query(
            &format!(
                "UPDATE auth_tokens SET used_at = {} WHERE auth_token_id = ? AND used_at IS NULL                  RETURNING auth_token_id",
                db.ts()
            ),
            &[DbValue::from(ts(now())), DbValue::from(auth_token_id)],
        )
        .await?;
    Ok(!won.is_empty())
}

/// Bump, then accept the challenge whose stored hash equals `sha256(secret)`.
pub async fn attempt(
    db: &Db,
    purpose: &str,
    filter_sql: &str,
    filter_params: Vec<DbValue>,
    secret: &str,
) -> ApiResult<Option<RowMap>> {
    let want = sha256_hex(secret);
    for r in bump(db, purpose, filter_sql, filter_params).await? {
        if get_str(&r, "token_hash").is_some_and(|h| ct_eq(&h, &want)) {
            let id = get_i64(&r, "auth_token_id").unwrap_or_default();
            return Ok(mark_used(db, id).await?.then_some(r));
        }
    }
    Ok(None)
}

/// Invalidate outstanding tokens (e.g. older magic codes when a new one is issued).
pub async fn revoke_all(db: &Db, purpose: &str, email: &str) -> ApiResult<()> {
    db.query(
        &format!(
            "UPDATE auth_tokens SET used_at = {} WHERE purpose = ? AND email = ? AND used_at IS NULL",
            db.ts()
        ),
        &[DbValue::from(ts(now())), DbValue::from(purpose), DbValue::from(email)],
    )
    .await?;
    Ok(())
}

pub fn data(r: &RowMap) -> Value {
    get_str(r, "data")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}
