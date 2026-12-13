use std::sync::Arc;
use dbmr::adapters::PostgresAdapter;
use dbmr::{DatabaseAdapter, DbValue, RowMap};
use crate::cache::RedisCache;
use crate::config::Config;

pub mod migrations;

/// Adapter plus dialect, for the few queries dbmr models cannot express
/// (joins, atomic claims, `attempts = attempts + 1`).
///
/// Write SQL with `?` placeholders; they become `$1..$n` on Postgres.
/// Use [`Db::ts`] where a parameter is compared with a TIMESTAMPTZ column.
#[derive(Clone)]
pub struct Db {
    pub adapter: Arc<dyn DatabaseAdapter>,
    pub cache: Option<RedisCache>,
}

impl Db {
    pub fn new(adapter: Arc<dyn DatabaseAdapter>) -> Self {
        Self { adapter, cache: None }
    }

    pub fn with_cache(mut self, cache: RedisCache) -> Self {
        self.cache = Some(cache);
        self
    }

    pub async fn cache_del(&self, key: &str) {
        if let Some(c) = &self.cache {
            c.del(&[key.to_string()]).await;
        }
    }

    pub async fn cache_del_many(&self, keys: &[String]) {
        if let Some(c) = &self.cache {
            c.del(keys).await;
        }
    }

    pub async fn cache_incr(&self, key: &str) {
        if let Some(c) = &self.cache {
            c.incr(key).await;
        }
    }

    pub async fn cache_publish(&self, channel: &str, msg: &str) {
        if let Some(c) = &self.cache {
            c.publish(channel, msg).await;
        }
    }

    pub async fn query(&self, sql: &str, params: &[DbValue]) -> Result<Vec<RowMap>, dbmr::AppError> {
        self.adapter.query(&number_placeholders(sql), params).await
    }

    /// Begin a transaction; run queries on the returned `Db`, then `tx.commit()`.
    /// Dropping both without commit rolls back.
    pub async fn begin(&self) -> Result<(dbmr::Transaction, Db), dbmr::AppError> {
        let tx = dbmr::Transaction::begin(self.adapter.as_ref()).await?;
        let mut db = Db::new(tx.adapter());
        db.cache = self.cache.clone();
        Ok((tx, db))
    }

    /// Row-claim suffix for `SELECT` subqueries: concurrent workers skip each other's rows.
    pub fn skip_locked(&self) -> &'static str {
        " FOR UPDATE SKIP LOCKED"
    }

    /// Placeholder for a timestamp parameter (RFC 3339 text).
    pub fn ts(&self) -> &'static str {
        "CAST(? AS TIMESTAMPTZ)"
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
    tracing::info!("Connecting to PostgreSQL database: {}", redact_url(&config.database_url));
    let adapter = PostgresAdapter::connect(&config.database_url).await?;
    migrations::run_migrations(adapter.as_ref()).await?;
    Ok(Db::new(adapter))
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
