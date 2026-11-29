use std::env;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DatabaseKind {
    Sqlite,
    Postgres,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SessionKind {
    Cookie,
    Memory,
    Redis,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct Config {
    pub database_kind: DatabaseKind,
    pub database_url: String,
    pub session_kind: SessionKind,
    pub session_secret: String,
    pub redis_url: String,
    pub port: u16,
    pub host: String,
    pub is_development: bool,
    pub trusted_proxy: bool,
    pub cors_allowed_origins: Vec<String>,
    /// Users with these emails are platform super-admins (may grant `global`).
    pub superadmin_emails: Vec<String>,
    /// Encrypts secrets at rest (TOTP); falls back to SESSION_SECRET.
    pub data_encryption_key: String,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("database_kind", &self.database_kind)
            .field("database_url", &"[REDACTED]")
            .field("session_kind", &self.session_kind)
            .field("session_secret", &"[REDACTED]")
            .field("redis_url", &"[REDACTED]")
            .field("port", &self.port)
            .field("host", &self.host)
            .field("is_development", &self.is_development)
            .field("trusted_proxy", &self.trusted_proxy)
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("superadmin_emails", &self.superadmin_emails)
            .finish()
    }
}

#[allow(dead_code)]
impl Config {
    pub fn from_env() -> Self {
        dotenvy::dotenv().ok();

        let db_type_str = env::var("DATABASE_TYPE").unwrap_or_else(|_| "sqlite".to_string());
        let db_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
            if db_type_str == "postgres" {
                "postgres://postgres:postgres@localhost:5432/sprr_db".to_string()
            } else {
                "sqlite://./app.db".to_string()
            }
        });

        let database_kind = match db_type_str.to_lowercase().as_str() {
            "postgres" | "postgresql" => DatabaseKind::Postgres,
            _ => DatabaseKind::Sqlite,
        };

        let env_mode = env::var("NODE_ENV").unwrap_or_else(|_| "development".to_string());
        let is_development = env_mode != "production";

        let session_str = env::var("SESSION_STORE").unwrap_or_else(|_| "cookie".to_string());
        let session_kind = match session_str.to_lowercase().as_str() {
            "redis" => SessionKind::Redis,
            "memory" => SessionKind::Memory,
            _ => SessionKind::Cookie,
        };

        let session_secret = env::var("SESSION_SECRET").unwrap_or_else(|_| {
            if !is_development {
                panic!("SESSION_SECRET must be set in production");
            }
            "sprr-dev-insecure-cookie-secret-change-in-prod-32bytes".to_string()
        });

        let redis_url = env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(3000);
        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let trusted_proxy = env::var("TRUSTED_PROXY")
            .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let cors_allowed_origins = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let superadmin_emails = env::var("SUPERADMIN_EMAILS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let data_encryption_key =
            env::var("DATA_ENCRYPTION_KEY").unwrap_or_else(|_| session_secret.clone());

        Self {
            superadmin_emails,
            data_encryption_key,
            database_kind,
            database_url: db_url,
            session_kind,
            session_secret,
            redis_url,
            port,
            host,
            is_development,
            trusted_proxy,
            cors_allowed_origins,
        }
    }
}
