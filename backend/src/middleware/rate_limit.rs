use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use axum::{
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use redis::aio::ConnectionManager;
use serde_json::json;
use tokio::sync::Mutex;

#[derive(Clone)]
enum RateLimitBackend {
    Memory(Arc<Mutex<HashMap<String, Vec<Instant>>>>),
    Redis(Box<ConnectionManager>),
}

#[derive(Clone)]
pub struct RateLimiter {
    /// Key prefix so several limiters never share counters.
    name: &'static str,
    backend: RateLimitBackend,
    max_requests: usize,
    window_duration: Duration,
}

impl RateLimiter {
    pub fn new(name: &'static str, max_requests: usize, window_secs: u64) -> Self {
        Self {
            name,
            backend: RateLimitBackend::Memory(Arc::new(Mutex::new(HashMap::new()))),
            max_requests,
            window_duration: Duration::from_secs(window_secs),
        }
    }

    pub async fn new_redis(name: &'static str, redis_url: &str, max_requests: usize, window_secs: u64) -> Self {
        match redis::Client::open(redis_url) {
            Ok(client) => match ConnectionManager::new(client).await {
                Ok(conn) => {
                    tracing::info!("RateLimiter initialized with Redis backend");
                    return Self {
                        name,
                        backend: RateLimitBackend::Redis(Box::new(conn)),
                        max_requests,
                        window_duration: Duration::from_secs(window_secs),
                    };
                }
                Err(e) => tracing::warn!("RateLimiter Redis connect failed ({e}); falling back to Memory"),
            },
            Err(e) => tracing::warn!("RateLimiter Redis client error ({e}); falling back to Memory"),
        }
        Self::new(name, max_requests, window_secs)
    }

    async fn check_and_record(&self, key: &str) -> bool {
        let key = &format!("{}:{key}", self.name);
        match &self.backend {
            RateLimitBackend::Memory(state) => {
                let now = Instant::now();
                let mut map = state.lock().await;
                let entry = map.entry(key.to_string()).or_default();
                entry.retain(|&time| now.duration_since(time) < self.window_duration);
                if entry.len() >= self.max_requests {
                    return false;
                }
                entry.push(now);
                true
            }
            RateLimitBackend::Redis(conn) => {
                let mut conn = (**conn).clone();
                let window_secs = self.window_duration.as_secs().max(1);
                let bucket = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() / window_secs)
                    .unwrap_or(0);
                let redis_key = format!("ratelimit:{key}:{bucket}");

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
                        tracing::warn!("Redis rate limit check failed ({e}); failing open");
                        true
                    }
                }
            }
        }
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new("default", 100, 60)
    }
}

#[derive(Clone)]
pub struct RateLimitConfig {
    pub limiter: RateLimiter,
    pub trusted_proxy: bool,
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
    let client_key = extract_client_ip(&req, cfg.trusted_proxy);

    if !cfg.limiter.check_and_record(&client_key).await {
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
