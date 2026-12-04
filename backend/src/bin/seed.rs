//! `npm run seed`: demo workspace with Superadmin + Tenant Admin.
//! Idempotent (re-running skips existing users). Refuses to run with
//! NODE_ENV=production unless SEED_ALLOW_PRODUCTION=1.
use dbmr::DbValue;
use sprr_backend::config::Config;
use sprr_backend::db::{init_db, Db};
use sprr_backend::modules::auth::password::hash_password;
use sprr_backend::modules::rbac::provision_tenant;
use sprr_backend::util::{get_i64, now, ts};

type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const PASSWORD: &str = "Password123!";
const SUPERADMIN_EMAIL: &str = "admin@example.com";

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

    if user_id(&db, SUPERADMIN_EMAIL).await?.is_some() {
        println!("✔ Seed data already present ({SUPERADMIN_EMAIL}). Nothing to do.");
        return Ok(());
    }
    let admin = create_user(&db, SUPERADMIN_EMAIL, true).await?;
    let tenant = provision_tenant(&db, "Acme Demo", admin).await?;
    println!("✔ Seeded Superadmin & Tenant Admin ({SUPERADMIN_EMAIL} / {PASSWORD}) in '{tenant}'");
    Ok(())
}
