use std::sync::Arc;
use dbmr::adapters::{PostgresAdapter, SqliteAdapter};
use dbmr::DatabaseAdapter;

#[path = "../config.rs"]
mod config;
#[path = "../db/migrations.rs"]
mod migrations;

use config::{Config, DatabaseKind};
use migrations::{get_migration_status, rollback_latest_migration, run_migrations};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let config = Config::from_env();
    let is_postgres = matches!(config.database_kind, DatabaseKind::Postgres);

    let db: Arc<dyn DatabaseAdapter> = match config.database_kind {
        DatabaseKind::Sqlite => {
            println!("🔌 Connecting to SQLite database at: {}", config.database_url);
            SqliteAdapter::connect(&config.database_url).await?
        }
        DatabaseKind::Postgres => {
            println!("🔌 Connecting to PostgreSQL database at: {}", config.database_url);
            PostgresAdapter::connect(&config.database_url).await?
        }
    };

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str()).unwrap_or("up");

    match command {
        "up" => {
            println!("🚀 Running pending schema migrations (migrations/up/)...");
            let applied = run_migrations(db.as_ref(), is_postgres).await?;
            if applied.is_empty() {
                println!("✔ Database schema is already up to date. (0 pending migrations)");
            } else {
                println!("✔ Successfully applied {} migration(s):", applied.len());
                for name in applied {
                    println!("   ▲ {}", name);
                }
            }
        }
        "down" => {
            println!("⚠️  Executing rollback on most recent migration (migrations/down/)...");
            match rollback_latest_migration(db.as_ref(), is_postgres).await? {
                Some(name) => {
                    println!("✔ Successfully rolled back migration: {}", name);
                }
                None => {
                    println!("ℹ️  No applied migrations found to rollback.");
                }
            }
        }
        "status" => {
            println!("📋 Migration Status:");
            let status_list = get_migration_status(db.as_ref(), is_postgres).await?;
            if status_list.is_empty() {
                println!("   (No migration files found in migrations/up/)");
            } else {
                for item in status_list {
                    if item.applied {
                        println!("   [APPLIED]  {}", item.name);
                    } else {
                        println!("   [PENDING]  {}", item.name);
                    }
                }
            }
        }
        other => {
            eprintln!("❌ Unknown command: '{}'", other);
            eprintln!("Usage: cargo run --bin migrate -- [up | down | status]");
            std::process::exit(1);
        }
    }

    Ok(())
}
