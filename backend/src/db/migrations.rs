use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use dbmr::{DatabaseAdapter, DbValue};

const EMBEDDED_INITIAL_UP: &str = include_str!("../../../migrations/up/20261121000000_create_initial_schema.sql");
const EMBEDDED_INITIAL_NAME: &str = "20261121000000_create_initial_schema.sql";

/// Locate the migrations directory by checking standard relative paths
pub fn resolve_migrations_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("MIGRATIONS_DIR") {
        let p = PathBuf::from(dir);
        if p.exists() {
            return Some(p);
        }
    }

    let candidates = [
        PathBuf::from("migrations"),
        PathBuf::from("../migrations"),
        PathBuf::from("../../migrations"),
    ];

    for c in &candidates {
        if c.exists() && c.join("up").exists() {
            return Some(c.clone());
        }
    }

    None
}

/// Filter dialect-tagged blocks (`-- @postgres`, `-- @sqlite`, `-- @all`)
pub fn filter_sql_for_dialect(sql: &str, is_postgres: bool) -> String {
    let mut out = String::new();
    let mut include = true;

    for line in sql.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("-- @postgres") {
            include = is_postgres;
            continue;
        } else if trimmed.eq_ignore_ascii_case("-- @sqlite") {
            include = !is_postgres;
            continue;
        } else if trimmed.eq_ignore_ascii_case("-- @all") {
            include = true;
            continue;
        }
        if include {
            out.push_str(line);
            out.push('\n');
        }
    }

    out
}

/// Adapt PostgreSQL-style DDL statements to run cleanly on SQLite
pub fn adapt_sql_for_sqlite(sql: &str) -> String {
    filter_sql_for_dialect(sql, false)
        .replace("SERIAL PRIMARY KEY", "INTEGER PRIMARY KEY AUTOINCREMENT")
        .replace("BIGSERIAL PRIMARY KEY", "INTEGER PRIMARY KEY AUTOINCREMENT")
        .replace("TIMESTAMPTZ", "TEXT")
        .replace("JSONB", "TEXT")
        .replace("NOW()", "datetime('now', 'utc')")
}

/// Split an SQL script by semicolon while ignoring comments, string literals,
/// `$$ ... $$` dollar-quoted blocks, and `BEGIN ... END;` trigger bodies.
pub fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current_stmt = String::new();
    let mut chars = sql.chars().peekable();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut in_dollar_quote = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while let Some(ch) = chars.next() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
                current_stmt.push('\n');
            }
        } else if in_block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block_comment = false;
            }
        } else if in_dollar_quote {
            current_stmt.push(ch);
            if ch == '$' && chars.peek() == Some(&'$') {
                current_stmt.push(chars.next().unwrap());
                in_dollar_quote = false;
            }
        } else if in_single_quote {
            current_stmt.push(ch);
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    current_stmt.push(chars.next().unwrap());
                } else {
                    in_single_quote = false;
                }
            }
        } else if in_double_quote {
            current_stmt.push(ch);
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current_stmt.push(chars.next().unwrap());
                } else {
                    in_double_quote = false;
                }
            }
        } else {
            if ch == '-' && chars.peek() == Some(&'-') {
                chars.next();
                in_line_comment = true;
            } else if ch == '/' && chars.peek() == Some(&'*') {
                chars.next();
                in_block_comment = true;
            } else if ch == '$' && chars.peek() == Some(&'$') {
                current_stmt.push(ch);
                current_stmt.push(chars.next().unwrap());
                in_dollar_quote = true;
            } else if ch == ';' {
                let upper = current_stmt.to_ascii_uppercase();
                let is_open_trigger = upper.contains("CREATE TRIGGER")
                    && (upper.contains(" BEGIN") || upper.contains("\nBEGIN") || upper.contains("\rBEGIN"))
                    && !upper.trim_end().ends_with("END");
                if is_open_trigger {
                    current_stmt.push(ch);
                } else {
                    let trimmed = current_stmt.trim();
                    if !trimmed.is_empty() {
                        statements.push(trimmed.to_string());
                    }
                    current_stmt.clear();
                }
            } else {
                if ch == '\'' {
                    in_single_quote = true;
                } else if ch == '"' {
                    in_double_quote = true;
                }
                current_stmt.push(ch);
            }
        }
    }

    let trimmed = current_stmt.trim();
    if !trimmed.is_empty() {
        statements.push(trimmed.to_string());
    }

    statements
}

/// Ensure the schema migrations tracking table exists
pub async fn ensure_migrations_table(
    db: &dyn DatabaseAdapter,
    is_postgres: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let ddl = if is_postgres {
        "CREATE TABLE IF NOT EXISTS _migrations (
            id SERIAL PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )"
    } else {
        "CREATE TABLE IF NOT EXISTS _migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            applied_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
        )"
    };

    db.query(ddl, &[]).await?;
    Ok(())
}

/// Retrieve all migration names that have already been applied
pub async fn get_applied_migrations(
    db: &dyn DatabaseAdapter,
) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
    let rows = db
        .query("SELECT name FROM _migrations ORDER BY id ASC", &[])
        .await?;

    let mut names = Vec::new();
    for row in rows {
        if let Some(DbValue::Text(name)) = row.get("name") {
            names.push(name.clone());
        }
    }

    Ok(names)
}

/// Run all unapplied migrations found in migrations/up/ in ascending filename order
pub async fn run_migrations(
    db: &dyn DatabaseAdapter,
    is_postgres: bool,
) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db, is_postgres).await?;
    let applied = get_applied_migrations(db).await?;
    let applied_set: HashSet<String> = applied.into_iter().collect();

    let mut newly_applied = Vec::new();

    if let Some(migrations_dir) = resolve_migrations_dir() {
        let up_dir = migrations_dir.join("up");
        if up_dir.exists() {
            let mut entries: Vec<PathBuf> = fs::read_dir(&up_dir)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|ext| ext.to_str()) == Some("sql"))
                .collect();

            // Sort alphabetically (matching <timestamp>_<name>.sql ordering)
            entries.sort();

            for path in entries {
                let filename = path.file_name().unwrap().to_str().unwrap().to_string();
                if applied_set.contains(&filename) {
                    continue;
                }

                tracing::info!("Applying migration: {}", filename);
                let raw_sql = fs::read_to_string(&path)?;
                let sql = if is_postgres {
                    filter_sql_for_dialect(&raw_sql, true)
                } else {
                    adapt_sql_for_sqlite(&raw_sql)
                };

                let statements = split_sql_statements(&sql);
                for stmt in statements {
                    db.query(&stmt, &[]).await?;
                }

                let escaped_name = filename.replace('\'', "''");
                let insert_sql = format!(
                    "INSERT INTO _migrations (name) VALUES ('{}')",
                    escaped_name
                );
                db.query(&insert_sql, &[]).await?;

                newly_applied.push(filename);
            }

            return Ok(newly_applied);
        }
    }

    // Fallback if migrations/ directory is not on disk (e.g. bare binary container)
    if !applied_set.contains(EMBEDDED_INITIAL_NAME) {
        tracing::info!("Applying embedded baseline migration: {}", EMBEDDED_INITIAL_NAME);
        let sql = if is_postgres {
            filter_sql_for_dialect(EMBEDDED_INITIAL_UP, true)
        } else {
            adapt_sql_for_sqlite(EMBEDDED_INITIAL_UP)
        };

        for stmt in split_sql_statements(&sql) {
            db.query(&stmt, &[]).await?;
        }

        let insert_sql = format!(
            "INSERT INTO _migrations (name) VALUES ('{}')",
            EMBEDDED_INITIAL_NAME
        );
        db.query(&insert_sql, &[]).await?;
        newly_applied.push(EMBEDDED_INITIAL_NAME.to_string());
    }

    Ok(newly_applied)
}

/// Rollback the most recently applied migration using the corresponding migrations/down/ file
#[allow(dead_code)]
pub async fn rollback_latest_migration(
    db: &dyn DatabaseAdapter,
    is_postgres: bool,
) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db, is_postgres).await?;

    let rows = db
        .query("SELECT name FROM _migrations ORDER BY id DESC LIMIT 1", &[])
        .await?;

    let latest_name = match rows.first().and_then(|r| r.get("name")) {
        Some(DbValue::Text(name)) => name.clone(),
        _ => return Ok(None),
    };

    let migrations_dir = resolve_migrations_dir()
        .ok_or_else(|| "Could not locate migrations directory to execute rollback.".to_string())?;

    let down_file = migrations_dir.join("down").join(&latest_name);
    if !down_file.exists() {
        return Err(format!(
            "Rollback file not found: {}",
            down_file.display()
        )
        .into());
    }

    tracing::info!("Rolling back migration: {}", latest_name);
    let raw_sql = fs::read_to_string(&down_file)?;
    let sql = if is_postgres {
        filter_sql_for_dialect(&raw_sql, true)
    } else {
        adapt_sql_for_sqlite(&raw_sql)
    };

    for stmt in split_sql_statements(&sql) {
        db.query(&stmt, &[]).await?;
    }

    let escaped_name = latest_name.replace('\'', "''");
    let delete_sql = format!(
        "DELETE FROM _migrations WHERE name = '{}'",
        escaped_name
    );
    db.query(&delete_sql, &[]).await?;

    Ok(Some(latest_name))
}

#[allow(dead_code)]
pub struct MigrationStatus {
    pub name: String,
    pub applied: bool,
}

/// Get status of all migration files (applied vs pending)
#[allow(dead_code)]
pub async fn get_migration_status(
    db: &dyn DatabaseAdapter,
    is_postgres: bool,
) -> Result<Vec<MigrationStatus>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db, is_postgres).await?;
    let applied = get_applied_migrations(db).await?;
    let applied_set: HashSet<String> = applied.into_iter().collect();

    let mut result = Vec::new();

    if let Some(migrations_dir) = resolve_migrations_dir() {
        let up_dir = migrations_dir.join("up");
        if up_dir.exists() {
            let mut entries: Vec<PathBuf> = fs::read_dir(&up_dir)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|ext| ext.to_str()) == Some("sql"))
                .collect();

            entries.sort();

            for path in entries {
                let filename = path.file_name().unwrap().to_str().unwrap().to_string();
                let is_applied = applied_set.contains(&filename);
                result.push(MigrationStatus {
                    name: filename,
                    applied: is_applied,
                });
            }
        }
    }

    Ok(result)
}

#[allow(dead_code)]
pub async fn run_sqlite_migrations(db: &dyn DatabaseAdapter) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_migrations(db, false).await?;
    Ok(())
}

#[allow(dead_code)]
pub async fn run_postgres_migrations(db: &dyn DatabaseAdapter) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_migrations(db, true).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_sql_statements_handles_comments_with_semicolons() {
        let sql = r#"
        -- Note: Use standard SQL; runner adapts SERIAL -> INTEGER PRIMARY KEY AUTOINCREMENT
        -- and TIMESTAMPTZ/JSONB -> TEXT when running on SQLite.
        /* Block comment with ; inside */
        CREATE TABLE test (id INT);
        -- trailing comment;
        "#;
        let stmts = split_sql_statements(sql);
        assert_eq!(stmts.len(), 1);
        assert_eq!(stmts[0], "CREATE TABLE test (id INT)");
    }

    #[test]
    fn test_split_sql_statements_handles_strings_with_semicolons() {
        let sql = "INSERT INTO test (val) VALUES ('hello;world'); SELECT 1;";
        let stmts = split_sql_statements(sql);
        assert_eq!(stmts.len(), 2);
        assert_eq!(stmts[0], "INSERT INTO test (val) VALUES ('hello;world')");
        assert_eq!(stmts[1], "SELECT 1");
    }

    #[test]
    fn test_split_sql_statements_empty_or_only_comments() {
        let sql = "-- Just a comment; with a semicolon\n-- Another line;";
        let stmts = split_sql_statements(sql);
        assert!(stmts.is_empty());
    }
}
