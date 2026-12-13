//! Fail-open Redis cache & pub/sub helper sharing `REDIS_KEY_PREFIX` with rate limiting.
use redis::aio::ConnectionManager;
use serde::{de::DeserializeOwned, Serialize};

#[derive(Clone)]
pub struct RedisCache {
    conn: ConnectionManager,
    key_prefix: String,
    redis_url: String,
    ttl_secs: u64,
}

impl RedisCache {
    pub async fn connect(redis_url: &str) -> Result<Self, redis::RedisError> {
        let key_prefix = std::env::var("REDIS_KEY_PREFIX").unwrap_or_default();
        Self::connect_with_prefix(redis_url, key_prefix).await
    }

    pub async fn connect_with_prefix(redis_url: &str, key_prefix: String) -> Result<Self, redis::RedisError> {
        let conn = ConnectionManager::new(redis::Client::open(redis_url)?).await?;
        Ok(Self {
            conn,
            key_prefix,
            redis_url: redis_url.to_string(),
            ttl_secs: 60,
        })
    }

    pub fn with_ttl(mut self, ttl_secs: u64) -> Self {
        self.ttl_secs = ttl_secs.max(1);
        self
    }

    pub fn ttl_secs(&self) -> u64 {
        self.ttl_secs
    }

    pub fn redis_url(&self) -> &str {
        &self.redis_url
    }

    pub fn prefixed(&self, key: &str) -> String {
        format!("{}{}", self.key_prefix, key)
    }

    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let mut conn = self.conn.clone();
        let full = self.prefixed(key);
        let raw: Option<String> = redis::cmd("GET")
            .arg(&full)
            .query_async(&mut conn)
            .await
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    /// Fetch two keys in one `MGET` round-trip.
    pub async fn mget2(&self, k1: &str, k2: &str) -> (Option<String>, Option<String>) {
        let mut conn = self.conn.clone();
        let res: Result<Vec<Option<String>>, _> = redis::cmd("MGET")
            .arg(self.prefixed(k1))
            .arg(self.prefixed(k2))
            .query_async(&mut conn)
            .await;
        match res {
            Ok(mut v) if v.len() == 2 => (v.remove(0), v.remove(0)),
            _ => (None, None),
        }
    }

    pub async fn set_json_ex<T: Serialize>(&self, key: &str, val: &T, ttl_secs: u64) {
        let Ok(raw) = serde_json::to_string(val) else {
            return;
        };
        let mut conn = self.conn.clone();
        let _: Result<(), _> = redis::cmd("SET")
            .arg(self.prefixed(key))
            .arg(&raw)
            .arg("EX")
            .arg(ttl_secs)
            .query_async(&mut conn)
            .await;
    }

    pub async fn del(&self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        let mut conn = self.conn.clone();
        let mut cmd = redis::cmd("DEL");
        for k in keys {
            cmd.arg(self.prefixed(k));
        }
        let _: Result<(), _> = cmd.query_async(&mut conn).await;
    }

    pub async fn incr(&self, key: &str) {
        let mut conn = self.conn.clone();
        let _: Result<i64, _> = redis::cmd("INCR")
            .arg(self.prefixed(key))
            .query_async(&mut conn)
            .await;
    }

    pub async fn publish(&self, channel: &str, msg: &str) {
        let mut conn = self.conn.clone();
        let _: Result<i64, _> = redis::cmd("PUBLISH")
            .arg(self.prefixed(channel))
            .arg(msg)
            .query_async(&mut conn)
            .await;
    }
}
