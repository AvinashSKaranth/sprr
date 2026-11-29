use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use super::{SessionData, SessionStore};

#[derive(Clone)]
#[allow(dead_code)]
pub struct RedisSessionStore {
    client: ConnectionManager,
    prefix: String,
}

#[allow(dead_code)]
impl RedisSessionStore {
    pub async fn connect(url: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let client = redis::Client::open(url)?;
        let manager = ConnectionManager::new(client).await?;
        Ok(Self {
            client: manager,
            prefix: "sprr:session:".to_string(),
        })
    }
}

#[async_trait::async_trait]
impl SessionStore for RedisSessionStore {
    async fn get(&self, token: &str) -> Result<Option<SessionData>, Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.client.clone();
        let key = format!("{}{}", self.prefix, token);
        let val: Option<String> = conn.get(key).await?;

        match val {
            Some(json_str) => {
                let data: SessionData = serde_json::from_str(&json_str)?;
                Ok(Some(data))
            }
            None => Ok(None),
        }
    }

    async fn set(&self, token: &str, data: &SessionData, ttl_secs: u64) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.client.clone();
        let key = format!("{}{}", self.prefix, token);
        let json_str = serde_json::to_string(data)?;
        conn.set_ex::<_, _, ()>(key, json_str, ttl_secs).await?;
        Ok(())
    }

    async fn destroy(&self, token: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.client.clone();
        let key = format!("{}{}", self.prefix, token);
        conn.del::<_, ()>(key).await?;
        Ok(())
    }
}
