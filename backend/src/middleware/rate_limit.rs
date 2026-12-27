use std::net::SocketAddr;
use std::time::Duration;
use axum::{
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use redis::aio::ConnectionManager;
use serde_json::json;

#[derive(Clone)]
pub struct RateLimiter {
    /// Key prefix so several limiters never share counters.
    name: &'static str,
    /// Optional global namespace prefix (e.g. `REDIS_KEY_PREFIX` in parallel tests).
    key_prefix: String,
    conn: Box<ConnectionManager>,
    max_requests: usize,
    window_duration: Duration,
}

impl RateLimiter {
    pub async fn new_redis(name: &'static str, redis_url: &str, max_requests: usize, window_secs: u64) -> Result<Self, redis::RedisError> {
        let key_prefix = std::env::var("REDIS_KEY_PREFIX").unwrap_or_default();
        Self::new_redis_with_prefix(name, redis_url, max_requests, window_secs, key_prefix).await
    }

    pub async fn new_redis_with_prefix(
        name: &'static str,
        redis_url: &str,
        max_requests: usize,
        window_secs: u64,
        key_prefix: String,
    ) -> Result<Self, redis::RedisError> {
        let conn = ConnectionManager::new(redis::Client::open(redis_url)?).await?;
        Ok(Self {
            name,
            key_prefix,
            conn: Box::new(conn),
            max_requests,
            window_duration: Duration::from_secs(window_secs),
        })
    }

    async fn check_and_record(&self, key: &str, fail_closed: bool) -> bool {
        let key = &format!("{}:{key}", self.name);
        let mut conn = (*self.conn).clone();
        let window_secs = self.window_duration.as_secs().max(1);
        let bucket = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / window_secs)
            .unwrap_or(0);
        let redis_key = format!("{}ratelimit:{key}:{bucket}", self.key_prefix);

        let count_res: Result<usize, _> = redis::cmd("INCR")
            .arg(&redis_key)
            .query_async(&mut conn)
            .await;

        match count_res {
            Ok(count) => {
                if count == 1 {
                    let _: Result<(), _> = redis::cmd("EXPIRE")
                        .arg(&redis_key)
                        .arg(window_secs as i64)
                        .query_async(&mut conn)
                        .await;
                }
                count <= self.max_requests
            }
            Err(e) => {
                if fail_closed {
                    tracing::error!("Redis rate limit check failed ({e}); failing closed");
                    false
                } else {
                    tracing::warn!("Redis rate limit check failed ({e}); failing open");
                    true
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct RateLimitConfig {
    pub limiter: RateLimiter,
    pub trusted_proxy: bool,
    /// Only count non-GET requests (credential attempts), so session reads like
    /// `/api/auth/me` on every page load never lock a user out.
    pub writes_only: bool,
    /// Block requests when Redis is unreachable (recommended for auth endpoints).
    pub fail_closed: bool,
}

fn extract_client_ip(req: &Request, trusted_proxy: bool) -> String {
    // Behind a trusted proxy use what *it* observed: X-Real-IP, else the last
    // X-Forwarded-For hop (earlier entries are client-controlled).
    if trusted_proxy {
        let h = |n: &str| req.headers().get(n).and_then(|v| v.to_str().ok());
        if let Some(ip) = h("x-real-ip").map(str::trim).filter(|s| !s.is_empty()) {
            return ip.to_string();
        }
        if let Some(last) = h("x-forwarded-for")
            .and_then(|x| x.rsplit(',').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return last.to_string();
        }
    }
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub async fn rate_limit_middleware(
    axum::extract::State(cfg): axum::extract::State<RateLimitConfig>,
    req: Request,
    next: Next,
) -> Response {
    if cfg.writes_only && req.method() == axum::http::Method::GET {
        return next.run(req).await;
    }
    let client_key = extract_client_ip(&req, cfg.trusted_proxy);

    if !cfg.limiter.check_and_record(&client_key, cfg.fail_closed).await {
        let retry_after = cfg.limiter.window_duration.as_secs().to_string();
        let mut res = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "message": format!("Rate limit exceeded. Maximum {} requests per minute allowed.", cfg.limiter.max_requests),
                "type": "danger"
            })),
        )
            .into_response();

        res.headers_mut().insert(
            header::RETRY_AFTER,
            header::HeaderValue::from_str(&retry_after).unwrap_or(header::HeaderValue::from_static("60")),
        );
        return res;
    }

    next.run(req).await
}
