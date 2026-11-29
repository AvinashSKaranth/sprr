use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use super::{SessionData, SessionStore};

struct CacheEntry {
    data: SessionData,
    expires_at: Instant,
}

#[derive(Clone)]
pub struct MemorySessionStore {
    sessions: Arc<RwLock<HashMap<String, CacheEntry>>>,
}

impl MemorySessionStore {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl Default for MemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl SessionStore for MemorySessionStore {
    async fn get(&self, token: &str) -> Result<Option<SessionData>, Box<dyn std::error::Error + Send + Sync>> {
        let now = Instant::now();
        let mut map = self.sessions.write().await;

        if let Some(entry) = map.get(token) {
            if entry.expires_at > now {
                return Ok(Some(entry.data.clone()));
            } else {
                map.remove(token);
            }
        }
        Ok(None)
    }

    async fn set(&self, token: &str, data: &SessionData, ttl_secs: u64) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let expires_at = Instant::now() + Duration::from_secs(ttl_secs);
        let mut map = self.sessions.write().await;
        map.insert(token.to_string(), CacheEntry {
            data: data.clone(),
            expires_at,
        });
        Ok(())
    }

    async fn destroy(&self, token: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut map = self.sessions.write().await;
        map.remove(token);
        Ok(())
    }
}
