use std::sync::Arc;
use dbmr::adapters::{PostgresAdapter, SqliteAdapter};
use dbmr::DatabaseAdapter;
use crate::config::{Config, DatabaseKind};

pub mod migrations;

fn redact_url(url: &str) -> String {
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        if let Some(at_pos) = rest.find('@') {
            return format!("{}://***@{}", &url[..scheme_end], &rest[at_pos + 1..]);
        }
    }
    url.to_string()
}

pub async fn init_db(config: &Config) -> Result<Arc<dyn DatabaseAdapter>, Box<dyn std::error::Error + Send + Sync>> {
    match config.database_kind {
        DatabaseKind::Sqlite => {
            tracing::info!("Connecting to SQLite database: {}", redact_url(&config.database_url));
            let adapter = SqliteAdapter::connect(&config.database_url).await?;
            adapter.query("PRAGMA foreign_keys = ON;", &[]).await?;
            migrations::run_sqlite_migrations(adapter.as_ref()).await?;
            Ok(adapter)
        }
        DatabaseKind::Postgres => {
            tracing::info!("Connecting to PostgreSQL database: {}", redact_url(&config.database_url));
            let adapter = PostgresAdapter::connect(&config.database_url).await?;
            migrations::run_postgres_migrations(adapter.as_ref()).await?;
            Ok(adapter)
        }
    }
}
