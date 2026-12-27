use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use dbmr::{DatabaseAdapter, DbValue, Transaction};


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

/// Filter dialect-tagged blocks (`-- @postgres`, `-- @all`).
pub fn filter_sql_for_postgres(sql: &str) -> String {
    let mut out = String::new();
    let mut include = true;

    for line in sql.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("-- @postgres") || trimmed.eq_ignore_ascii_case("-- @all") {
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
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let ddl = "CREATE TABLE IF NOT EXISTS _migrations (
        id SERIAL PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )";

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
) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db).await?;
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
                let Some(filename) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                    tracing::warn!("Skipping migration with non-UTF-8 filename: {}", path.display());
                    continue;
                };
                if applied_set.contains(&filename) {
                    continue;
                }

                tracing::info!("Applying migration: {}", filename);
                let raw_sql = fs::read_to_string(&path)?;
                let sql = filter_sql_for_postgres(&raw_sql);

                let stmts = split_sql_statements(&sql);
                if stmts.is_empty() {
                    tracing::warn!("Skipping empty migration: {}", filename);
                    continue;
                }

                // One transaction per file: a failing statement leaves no partial schema.
                let tx = Transaction::begin(db).await?;
                {
                    let txdb = tx.adapter();
                    for stmt in stmts {
                        txdb.query(&stmt, &[]).await.map_err(|e| {
                            format!("Migration {filename} failed: {} -- statement: {stmt}", e.message())
                        })?;
                    }
                    txdb.query(
                        "INSERT INTO _migrations (name) VALUES ($1)",
                        &[DbValue::Text(filename.clone())],
                    )
                    .await?;
                }
                tx.commit().await?;

                newly_applied.push(filename);
            }

            return Ok(newly_applied);
        }
    }

    Err("migrations/ directory not found; set MIGRATIONS_DIR".into())
}

/// Rollback the most recently applied migration using the corresponding migrations/down/ file
#[allow(dead_code)]
pub async fn rollback_latest_migration(
    db: &dyn DatabaseAdapter,
) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db).await?;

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
    let sql = filter_sql_for_postgres(&raw_sql);

    let tx = Transaction::begin(db).await?;
    {
        let txdb = tx.adapter();
        for stmt in split_sql_statements(&sql) {
            txdb.query(&stmt, &[]).await?;
        }
        txdb.query(
            "DELETE FROM _migrations WHERE name = $1",
            &[DbValue::Text(latest_name.clone())],
        )
        .await?;
    }
    tx.commit().await?;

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
) -> Result<Vec<MigrationStatus>, Box<dyn std::error::Error + Send + Sync>> {
    ensure_migrations_table(db).await?;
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
                let Some(filename) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                    tracing::warn!("Skipping migration with non-UTF-8 filename: {}", path.display());
                    continue;
                };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_sql_statements_handles_comments_with_semicolons() {
        let sql = r#"
        -- Note: Use standard PostgreSQL DDL.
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
