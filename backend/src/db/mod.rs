use std::sync::Arc;
use dbmr::adapters::{PostgresAdapter, SqliteAdapter};
use dbmr::{DatabaseAdapter, DbValue, RowMap};
use crate::config::{Config, DatabaseKind};

pub mod migrations;

/// Adapter plus dialect, for the few queries dbmr models cannot express
/// (joins, atomic claims, `attempts = attempts + 1`).
///
/// Write SQL with `?` placeholders; they become `$1..$n` on Postgres.
/// Use [`Db::ts`] where a parameter is compared with a TIMESTAMPTZ column.
#[derive(Clone)]
pub struct Db {
    pub adapter: Arc<dyn DatabaseAdapter>,
    pub pg: bool,
}

impl Db {
    pub fn new(adapter: Arc<dyn DatabaseAdapter>, pg: bool) -> Self {
        Self { adapter, pg }
    }

    pub async fn query(&self, sql: &str, params: &[DbValue]) -> Result<Vec<RowMap>, dbmr::AppError> {
        if self.pg {
            self.adapter.query(&number_placeholders(sql), params).await
        } else {
            self.adapter.query(sql, params).await
        }
    }

    /// Begin a transaction; run queries on the returned `Db`, then `tx.commit()`.
    /// Dropping both without commit rolls back.
    pub async fn begin(&self) -> Result<(dbmr::Transaction, Db), dbmr::AppError> {
        let tx = dbmr::Transaction::begin(self.adapter.as_ref()).await?;
        let db = Db::new(tx.adapter(), self.pg);
        Ok((tx, db))
    }

    /// Placeholder for a timestamp parameter (RFC 3339 text).
    /// Row-claim suffix for `SELECT` subqueries: concurrent workers skip each other's rows on
    /// Postgres; SQLite serialises writers, so the plain `UPDATE ... WHERE id IN (...)` is atomic.
    pub fn skip_locked(&self) -> &'static str {
        if self.pg {
            " FOR UPDATE SKIP LOCKED"
        } else {
            ""
        }
    }

    pub fn ts(&self) -> &'static str {
        if self.pg {
            "CAST(? AS TIMESTAMPTZ)"
        } else {
            "?"
        }
    }
}

/// `?` -> `$n` outside string literals.
fn number_placeholders(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 8);
    let mut n = 0;
    let mut in_str = false;
    for c in sql.chars() {
        match c {
            '\'' => {
                in_str = !in_str;
                out.push(c);
            }
            '?' if !in_str => {
                n += 1;
                out.push('$');
                out.push_str(&n.to_string());
            }
            _ => out.push(c),
        }
    }
    out
}

fn redact_url(url: &str) -> String {
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        if let Some(at_pos) = rest.find('@') {
            return format!("{}://***@{}", &url[..scheme_end], &rest[at_pos + 1..]);
        }
    }
    url.to_string()
}

pub async fn init_db(config: &Config) -> Result<Db, Box<dyn std::error::Error + Send + Sync>> {
    match config.database_kind {
        DatabaseKind::Sqlite => {
            tracing::info!("Connecting to SQLite database: {}", redact_url(&config.database_url));
            let adapter = SqliteAdapter::connect(&config.database_url).await?;
            adapter.query("PRAGMA foreign_keys = ON;", &[]).await?;
            migrations::run_sqlite_migrations(adapter.as_ref()).await?;
            Ok(Db::new(adapter, false))
        }
        DatabaseKind::Postgres => {
            tracing::info!("Connecting to PostgreSQL database: {}", redact_url(&config.database_url));
            let adapter = PostgresAdapter::connect(&config.database_url).await?;
            migrations::run_postgres_migrations(adapter.as_ref()).await?;
            Ok(Db::new(adapter, true))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::number_placeholders;

    #[test]
    fn numbers_placeholders_outside_strings() {
        assert_eq!(
            number_placeholders("SELECT '?' , a FROM t WHERE x = ? AND y = ?"),
            "SELECT '?' , a FROM t WHERE x = $1 AND y = $2"
        );
    }
}
