use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};

pub const MAX_MAGIC_ATTEMPTS: u32 = 5;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MagicCodeEntry {
    pub email: String,
    pub code: String,
    pub attempts: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OAuthStateEntry {
    pub provider: String,
}

#[async_trait::async_trait]
pub trait AuthMarkerStore: Send + Sync {
    async fn set_magic_code(&self, email: &str, code: &str, ttl_secs: u64) -> Result<(), String>;
    async fn verify_magic_code(&self, email: &str, code: &str) -> Result<bool, String>;

    async fn set_magic_token(&self, token: &str, email: &str, ttl_secs: u64) -> Result<(), String>;
    async fn take_magic_token(&self, token: &str) -> Result<Option<String>, String>;

    async fn set_oauth_state(&self, state: &str, provider: &str, ttl_secs: u64) -> Result<(), String>;
    async fn take_oauth_state(&self, state: &str, expected_provider: &str) -> Result<bool, String>;
}

struct MemItem {
    payload: String,
    expires_at: Instant,
}

#[derive(Clone, Default)]
pub struct MemoryMarkerStore {
    entries: Arc<RwLock<HashMap<String, MemItem>>>,
}

impl MemoryMarkerStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait::async_trait]
impl AuthMarkerStore for MemoryMarkerStore {
    async fn set_magic_code(&self, email: &str, code: &str, ttl_secs: u64) -> Result<(), String> {
        let entry = MagicCodeEntry {
            email: email.to_string(),
            code: code.to_string(),
            attempts: 0,
        };
        let payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        let mut map = self.entries.write().await;
        map.insert(
            format!("magic_code:{email}"),
            MemItem {
                payload,
                expires_at: Instant::now() + Duration::from_secs(ttl_secs),
            },
        );
        Ok(())
    }

    async fn verify_magic_code(&self, email: &str, code: &str) -> Result<bool, String> {
        let key = format!("magic_code:{email}");
        let mut map = self.entries.write().await;
        let now = Instant::now();
        let Some(item) = map.get_mut(&key) else {
            return Ok(false);
        };
        if item.expires_at <= now {
            map.remove(&key);
            return Ok(false);
        }
        let mut entry: MagicCodeEntry =
            serde_json::from_str(&item.payload).map_err(|e| e.to_string())?;
        if entry.code == code {
            map.remove(&key);
            return Ok(true);
        }
        entry.attempts += 1;
        if entry.attempts >= MAX_MAGIC_ATTEMPTS {
            map.remove(&key);
        } else {
            item.payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        }
        Ok(false)
    }

    async fn set_magic_token(&self, token: &str, email: &str, ttl_secs: u64) -> Result<(), String> {
        let mut map = self.entries.write().await;
        map.insert(
            format!("magic_tok:{token}"),
            MemItem {
                payload: email.to_string(),
                expires_at: Instant::now() + Duration::from_secs(ttl_secs),
            },
        );
        Ok(())
    }

    async fn take_magic_token(&self, token: &str) -> Result<Option<String>, String> {
        let key = format!("magic_tok:{token}");
        let mut map = self.entries.write().await;
        let Some(item) = map.remove(&key) else {
            return Ok(None);
        };
        if item.expires_at <= Instant::now() {
            return Ok(None);
        }
        Ok(Some(item.payload))
    }

    async fn set_oauth_state(&self, state: &str, provider: &str, ttl_secs: u64) -> Result<(), String> {
        let entry = OAuthStateEntry {
            provider: provider.to_string(),
        };
        let payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        let mut map = self.entries.write().await;
        map.insert(
            format!("oauth_state:{state}"),
            MemItem {
                payload,
                expires_at: Instant::now() + Duration::from_secs(ttl_secs),
            },
        );
        Ok(())
    }

    async fn take_oauth_state(&self, state: &str, expected_provider: &str) -> Result<bool, String> {
        let key = format!("oauth_state:{state}");
        let mut map = self.entries.write().await;
        let Some(item) = map.remove(&key) else {
            return Ok(false);
        };
        if item.expires_at <= Instant::now() {
            return Ok(false);
        }
        let entry: OAuthStateEntry =
            serde_json::from_str(&item.payload).map_err(|e| e.to_string())?;
        Ok(entry.provider == expected_provider)
    }
}

#[derive(Clone)]
pub struct RedisMarkerStore {
    client: ConnectionManager,
    prefix: String,
}

impl RedisMarkerStore {
    pub async fn connect(url: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let client = redis::Client::open(url)?;
        let manager = ConnectionManager::new(client).await?;
        Ok(Self {
            client: manager,
            prefix: "sprr:marker:".to_string(),
        })
    }
}

#[async_trait::async_trait]
impl AuthMarkerStore for RedisMarkerStore {
    async fn set_magic_code(&self, email: &str, code: &str, ttl_secs: u64) -> Result<(), String> {
        let mut conn = self.client.clone();
        let key = format!("{}magic_code:{}", self.prefix, email);
        let entry = MagicCodeEntry {
            email: email.to_string(),
            code: code.to_string(),
            attempts: 0,
        };
        let payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        conn.set_ex::<_, _, ()>(key, payload, ttl_secs)
            .await
            .map_err(|e| e.to_string())
    }

    async fn verify_magic_code(&self, email: &str, code: &str) -> Result<bool, String> {
        let mut conn = self.client.clone();
        let key = format!("{}magic_code:{}", self.prefix, email);
        let raw: Option<String> = conn.get(&key).await.map_err(|e| e.to_string())?;
        let Some(json_str) = raw else {
            return Ok(false);
        };
        let mut entry: MagicCodeEntry =
            serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
        if entry.code == code {
            let _: () = conn.del(&key).await.map_err(|e| e.to_string())?;
            return Ok(true);
        }
        entry.attempts += 1;
        if entry.attempts >= MAX_MAGIC_ATTEMPTS {
            let _: () = conn.del(&key).await.map_err(|e| e.to_string())?;
        } else {
            let ttl: i64 = conn.ttl(&key).await.unwrap_or(900).max(1);
            let payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
            let _: () = conn
                .set_ex(&key, payload, ttl as u64)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(false)
    }

    async fn set_magic_token(&self, token: &str, email: &str, ttl_secs: u64) -> Result<(), String> {
        let mut conn = self.client.clone();
        let key = format!("{}magic_tok:{}", self.prefix, token);
        conn.set_ex::<_, _, ()>(key, email, ttl_secs)
            .await
            .map_err(|e| e.to_string())
    }

    async fn take_magic_token(&self, token: &str) -> Result<Option<String>, String> {
        let mut conn = self.client.clone();
        let key = format!("{}magic_tok:{}", self.prefix, token);
        let val: Option<String> = conn.get(&key).await.map_err(|e| e.to_string())?;
        if val.is_some() {
            let _: () = conn.del(&key).await.map_err(|e| e.to_string())?;
        }
        Ok(val)
    }

    async fn set_oauth_state(&self, state: &str, provider: &str, ttl_secs: u64) -> Result<(), String> {
        let mut conn = self.client.clone();
        let key = format!("{}oauth_state:{}", self.prefix, state);
        let entry = OAuthStateEntry {
            provider: provider.to_string(),
        };
        let payload = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        conn.set_ex::<_, _, ()>(key, payload, ttl_secs)
            .await
            .map_err(|e| e.to_string())
    }

    async fn take_oauth_state(&self, state: &str, expected_provider: &str) -> Result<bool, String> {
        let mut conn = self.client.clone();
        let key = format!("{}oauth_state:{}", self.prefix, state);
        let raw: Option<String> = conn.get(&key).await.map_err(|e| e.to_string())?;
        if raw.is_some() {
            let _: () = conn.del(&key).await.map_err(|e| e.to_string())?;
        }
        let Some(json_str) = raw else {
            return Ok(false);
        };
        let entry: OAuthStateEntry =
            serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
        Ok(entry.provider == expected_provider)
    }
}
