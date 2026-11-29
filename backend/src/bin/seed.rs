//! `npm run seed`: demo workspace with one user per system role and a few items.
//! Idempotent (re-running skips existing users). Refuses to run with
//! NODE_ENV=production unless SEED_ALLOW_PRODUCTION=1.
use dbmr::DbValue;
use sprr_backend::config::Config;
use sprr_backend::db::{init_db, Db};
use sprr_backend::modules::auth::password::hash_password;
use sprr_backend::modules::rbac::{add_membership, provision_tenant, role_id_by_name};
use sprr_backend::util::{get_i64, get_str, now, ts};

type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const PASSWORD: &str = "Password123!";
const USERS: [(&str, &str); 4] = [
    ("admin@example.com", "Admin"),
    ("manager@example.com", "Manager"),
    ("member@example.com", "Member"),
    ("viewer@example.com", "Viewer"),
];

async fn user_id(db: &Db, email: &str) -> R<Option<i64>> {
    let rows = db.query("SELECT user_id FROM users WHERE email = ?", &[email.into()]).await?;
    Ok(rows.first().and_then(|r| get_i64(r, "user_id")))
}

async fn create_user(db: &Db, email: &str, superadmin: bool) -> R<i64> {
    let sql = format!(
        "INSERT INTO users (email, password_hash, is_superadmin, email_verified_at) VALUES (?, ?, ?, {}) RETURNING user_id",
        db.ts()
    );
    let rows = db
        .query(&sql, &[email.into(), hash_password(PASSWORD)?.into(), DbValue::Bool(superadmin), ts(now()).into()])
        .await?;
    Ok(rows.first().and_then(|r| get_i64(r, "user_id")).ok_or("user insert returned no id")?)
}

#[tokio::main]
async fn main() -> R<()> {
    let config = Config::from_env()?;
    if !config.is_development && std::env::var("SEED_ALLOW_PRODUCTION").as_deref() != Ok("1") {
        return Err("Refusing to seed a production database (set SEED_ALLOW_PRODUCTION=1 to override).".into());
    }
    let db = init_db(&config).await?;

    let (admin_email, _) = USERS[0];
    if user_id(&db, admin_email).await?.is_some() {
        println!("✔ Seed data already present ({admin_email}). Nothing to do.");
        return Ok(());
    }
    let admin = create_user(&db, admin_email, true).await?;
    let tenant = provision_tenant(&db, "Acme Demo", admin).await?;
    for (email, role) in &USERS[1..] {
        let id = create_user(&db, email, false).await?;
        let role_id = role_id_by_name(&db, &tenant, role).await?.ok_or("system role missing")?;
        add_membership(&db, id, &tenant, &[role_id]).await?;
    }
    for (title, status) in [("Draft the launch plan", "todo"), ("Review supplier contract", "in_progress"), ("Close Q3 audit", "done")] {
        db.query(
            "INSERT INTO items (tenant_id, title, status, created_by, updated_by) VALUES (?, ?, ?, ?, ?)",
            &[tenant.as_str().into(), title.into(), status.into(), admin.to_string().into(), admin.to_string().into()],
        )
        .await?;
    }
    let name = db.query("SELECT name FROM tenants WHERE tenant_id = ?", &[tenant.as_str().into()]).await?;
    println!(
        "✔ Seeded workspace '{}' ({tenant}).\n  Users (password {PASSWORD}): {}\n  admin@example.com is a platform super-admin.",
        name.first().and_then(|r| get_str(r, "name")).unwrap_or_default(),
        USERS.iter().map(|(e, r)| format!("{e} [{r}]")).collect::<Vec<_>>().join(", ")
    );
    Ok(())
}
