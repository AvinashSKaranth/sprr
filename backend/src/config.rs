//! Environment configuration. [`Config::from_env`] parses *and* validates, so a bad
//! production deploy fails at startup with every problem listed, not on first request.
use std::env;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatabaseKind {
    Sqlite,
    Postgres,
}

/// Backing store for shared counters (rate limits). Sessions live in the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheKind {
    Memory,
    Redis,
}

pub const DEV_SECRET: &str = "sprr-dev-insecure-secret-change-in-production-32b";
pub const MIN_SECRET_LEN: usize = 32;

#[derive(Clone)]
pub struct Config {
    pub database_kind: DatabaseKind,
    pub database_url: String,
    /// `true` when DATABASE_URL was set explicitly (production must not use the default).
    pub database_url_set: bool,
    pub cache_kind: CacheKind,
    pub redis_url: Option<String>,
    pub port: u16,
    pub host: String,
    pub is_development: bool,
    pub trusted_proxy: bool,
    pub cors_allowed_origins: Vec<String>,
    /// Users with these emails are platform super-admins (may grant `global`).
    pub superadmin_emails: Vec<String>,
    /// Encrypts secrets at rest (TOTP). DATA_ENCRYPTION_KEY, else SESSION_SECRET.
    pub data_encryption_key: String,
    pub public_base_url: Option<String>,
    /// JSON log lines (default in production; LOG_FORMAT=json|pretty overrides).
    pub log_json: bool,
    /// Uploads go to S3 when S3_BUCKET is set (credentials/region/endpoint from the
    /// standard AWS_* env vars), else to STORAGE_DIR on local disk.
    pub s3_bucket: Option<String>,
    pub storage_dir: String,
    pub max_upload_mb: usize,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("database_kind", &self.database_kind)
            .field("cache_kind", &self.cache_kind)
            .field("port", &self.port)
            .field("host", &self.host)
            .field("is_development", &self.is_development)
            .field("trusted_proxy", &self.trusted_proxy)
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("superadmin_emails", &self.superadmin_emails)
            .field("public_base_url", &self.public_base_url)
            .field("log_json", &self.log_json)
            .field("s3_bucket", &self.s3_bucket)
            .field("storage_dir", &self.storage_dir)
            .finish_non_exhaustive()
    }
}

fn var(k: &str) -> Option<String> {
    env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn list(k: &str, lower: bool) -> Vec<String> {
    var(k)
        .unwrap_or_default()
        .split(',')
        .map(|s| if lower { s.trim().to_lowercase() } else { s.trim().to_string() })
        .filter(|s| !s.is_empty())
        .collect()
}

impl Config {
    /// Reads the environment (and `.env`), then [`Config::validate`]s it.
    pub fn from_env() -> Result<Self, String> {
        dotenvy::dotenv().ok();
        let mut errors = Vec::new();

        let is_development = var("NODE_ENV").as_deref() != Some("production");
        let database_kind = match var("DATABASE_TYPE").unwrap_or_else(|| "postgres".into()).to_lowercase().as_str() {
            "sqlite" => DatabaseKind::Sqlite,
            "postgres" | "postgresql" => DatabaseKind::Postgres,
            other => {
                errors.push(format!("DATABASE_TYPE='{other}' is not one of sqlite|postgres"));
                DatabaseKind::Sqlite
            }
        };
        let database_url_set = var("DATABASE_URL").is_some();
        let database_url = var("DATABASE_URL").unwrap_or_else(|| match database_kind {
            DatabaseKind::Postgres => "postgres://postgres:postgrespassword@127.0.0.1:5432/sprr_db".into(),
            DatabaseKind::Sqlite => "sqlite://./app.db".into(),
        });
        // SESSION_STORE is the pre-v2 name of CACHE_STORE.
        let cache_kind = match var("CACHE_STORE").or_else(|| var("SESSION_STORE")).unwrap_or_else(|| "memory".into()).to_lowercase().as_str() {
            "redis" => CacheKind::Redis,
            "memory" | "cookie" => CacheKind::Memory,
            other => {
                errors.push(format!("CACHE_STORE='{other}' is not one of memory|redis"));
                CacheKind::Memory
            }
        };
        let port = match var("PORT") {
            None => 3000,
            Some(p) => p.parse().unwrap_or_else(|_| {
                errors.push(format!("PORT='{p}' is not a valid port"));
                0
            }),
        };
        let log_json = match var("LOG_FORMAT").as_deref() {
            Some("json") => true,
            Some("pretty") | Some("text") => false,
            _ => !is_development,
        };
        let secret = var("SESSION_SECRET");
        let config = Self {
            database_kind,
            database_url,
            database_url_set,
            cache_kind,
            redis_url: var("REDIS_URL").or_else(|| is_development.then(|| "redis://127.0.0.1:6379".into())),
            port,
            host: var("HOST").unwrap_or_else(|| "0.0.0.0".into()),
            is_development,
            trusted_proxy: var("TRUSTED_PROXY").is_some_and(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes")),
            cors_allowed_origins: list("CORS_ALLOWED_ORIGINS", false),
            superadmin_emails: list("SUPERADMIN_EMAILS", true),
            data_encryption_key: var("DATA_ENCRYPTION_KEY").or(secret).unwrap_or_else(|| DEV_SECRET.into()),
            public_base_url: var("PUBLIC_BASE_URL"),
            log_json,
            s3_bucket: var("S3_BUCKET"),
            storage_dir: var("STORAGE_DIR").unwrap_or_else(|| "./data/uploads".into()),
            max_upload_mb: var("MAX_UPLOAD_MB").and_then(|v| v.parse().ok()).unwrap_or(25),
        };
        errors.extend(config.problems());
        if errors.is_empty() {
            Ok(config)
        } else {
            Err(format!("Invalid configuration:\n  - {}", errors.join("\n  - ")))
        }
    }

    /// Everything wrong with this config. Production is strict; development only
    /// rejects what can't work at all.
    pub fn problems(&self) -> Vec<String> {
        let mut e = Vec::new();
        if self.cache_kind == CacheKind::Redis && self.redis_url.is_none() {
            e.push("CACHE_STORE=redis needs REDIS_URL".into());
        }
        if self.is_development {
            return e;
        }
        if self.data_encryption_key == DEV_SECRET {
            e.push("SESSION_SECRET (or DATA_ENCRYPTION_KEY) must be set in production".into());
        } else if self.data_encryption_key.len() < MIN_SECRET_LEN {
            e.push(format!("SESSION_SECRET / DATA_ENCRYPTION_KEY must be at least {MIN_SECRET_LEN} characters"));
        } else if self.data_encryption_key.to_lowercase().contains("change-me")
            || self.data_encryption_key.to_lowercase().contains("insecure")
        {
            e.push("SESSION_SECRET / DATA_ENCRYPTION_KEY still holds a placeholder value".into());
        }
        match self.public_base_url.as_deref() {
            None => e.push("PUBLIC_BASE_URL must be set in production (used in emailed links and OAuth callbacks)".into()),
            Some(u) if !u.starts_with("https://") && !u.starts_with("http://") => {
                e.push(format!("PUBLIC_BASE_URL='{u}' must start with https://"))
            }
            _ => {}
        }
        if self.database_kind == DatabaseKind::Postgres {
            if !self.database_url_set {
                e.push("DATABASE_URL must be set when DATABASE_TYPE=postgres in production".into());
            }
            if self.cache_kind == CacheKind::Memory {
                e.push(
                    "CACHE_STORE=memory with Postgres: rate limits would be per-replica. Set CACHE_STORE=redis and REDIS_URL"
                        .into(),
                );
            }
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prod() -> Config {
        Config {
            database_kind: DatabaseKind::Postgres,
            database_url: "postgres://x".into(),
            database_url_set: true,
            cache_kind: CacheKind::Redis,
            redis_url: Some("redis://r".into()),
            port: 3000,
            host: "0.0.0.0".into(),
            is_development: false,
            trusted_proxy: true,
            cors_allowed_origins: vec![],
            superadmin_emails: vec![],
            data_encryption_key: "k".repeat(40),
            public_base_url: Some("https://app.example.com".into()),
            log_json: true,
            s3_bucket: None,
            storage_dir: "./data/uploads".into(),
            max_upload_mb: 25,
        }
    }

    #[test]
    fn production_rules() {
        assert!(prod().problems().is_empty());
        let mut c = prod();
        c.data_encryption_key = DEV_SECRET.into();
        c.public_base_url = None;
        c.cache_kind = CacheKind::Memory;
        c.database_url_set = false;
        assert_eq!(c.problems().len(), 4, "{:?}", c.problems());
        let mut c = prod();
        c.data_encryption_key = "change-me-in-production-min-32-chars-secret".into();
        assert_eq!(c.problems().len(), 1);
        let mut c = prod();
        c.redis_url = None;
        assert_eq!(c.problems().len(), 1);
        // Development tolerates defaults.
        let mut c = prod();
        c.is_development = true;
        c.data_encryption_key = DEV_SECRET.into();
        c.public_base_url = None;
        c.cache_kind = CacheKind::Memory;
        assert!(c.problems().is_empty());
    }
}
