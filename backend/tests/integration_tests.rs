//! End-to-end API tests through the real router (`build_app`), on Postgres
//! (`DATABASE_URL=...`). Use `node scripts/test.mjs`.
use axum::{
    body::Body,
    http::{header, HeaderMap, Method, Request, StatusCode},
    Router,
};
use dbmr::adapters::PostgresAdapter;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sprr_backend::{
    build_app,
    config::{CacheKind, Config},
    db::{migrations, Db},
    modules::{
        auth::providers::AuthProvidersConfig,
        jobs::{
            handlers,
            runner::{JobOutcome, JobRegistry},
        },
    },
    App, AppOptions,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use tower::ServiceExt;

/// job_id -> times run, across every test (Postgres tests share one database, so any
/// test's runner may execute any test's job; they all get this same registry).
static RUNS: LazyLock<Mutex<HashMap<i64, usize>>> = LazyLock::new(Default::default);

fn registry() -> JobRegistry {
    handlers::registry().register("count", |_: serde_json::Value, ctx| async move {
        *RUNS.lock().unwrap().entry(ctx.job_id).or_default() += 1;
        tokio::task::yield_now().await;
        JobOutcome::Completed(serde_json::json!({}))
    })
}

fn uniq(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", &uuid::Uuid::new_v4().simple().to_string()[..10])
}

struct Opts {
    dev: bool,
    superadmins: Vec<String>,
    limits: (usize, usize),
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            dev: true,
            superadmins: vec![],
            limits: (10_000, 10_000),
        }
    }
}

static MIGRATIONS_INIT: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
static SELF_REG_LOCK: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

async fn test_db() -> Db {
    let url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgrespassword@localhost:5433/sprr_test".into());
    let a = PostgresAdapter::connect(&url).await.expect("postgres");
    MIGRATIONS_INIT
        .get_or_init(|| async {
            migrations::run_migrations(a.as_ref()).await.expect("migrations");
        })
        .await;
    Db::new(a)
}

async fn setup(o: Opts) -> T {
    let redis_url = std::env::var("REDIS_URL")
        .unwrap_or_else(|_| "redis://127.0.0.1:6380".into());
    let base_prefix = std::env::var("REDIS_KEY_PREFIX").unwrap_or_default();
    let redis_key_prefix = format!("{base_prefix}t:{}:", uuid::Uuid::new_v4().simple());
    let config = Config {
        database_url: String::new(),
        database_url_set: true,
        cache_kind: CacheKind::Redis,
        cache_ttl_secs: 60,
        redis_url: Some(redis_url),
        redis_key_prefix,
        port: 0,
        host: "127.0.0.1".into(),
        is_development: o.dev,
        trusted_proxy: false,
        cors_allowed_origins: vec![],
        superadmin_emails: o.superadmins,
        data_encryption_key: "test-data-key-at-least-32-characters".into(),
        public_base_url: None,
        log_json: false,
        s3_bucket: None,
        storage_dir: std::env::temp_dir().join("sprr-test-uploads").to_string_lossy().into(),
        max_upload_mb: 1,
        metrics_token: None,
    };
    let mut providers = AuthProvidersConfig::from_env();
    providers.email_password_enabled = true;
    let app = build_app(
        &config,
        test_db().await,
        AppOptions {
            job_workers: 0,
            job_registry: registry(),
            rate_limits: o.limits,
            providers,
        },
    )
    .await
    .expect("app");
    T {
        router: app.router.clone(),
        app,
    }
}

struct T {
    router: Router,
    app: App,
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl T {
    async fn send(&self, req: Request<Body>) -> Res {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
        Res { status, headers, body }
    }

    async fn call(&self, method: Method, uri: &str, token: Option<&str>, body: Option<Value>) -> Res {
        let mut b = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let req = match body {
            Some(v) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(v.to_string())),
            None => b.body(Body::empty()),
        };
        self.send(req.unwrap()).await
    }

    async fn get(&self, uri: &str, t: &str) -> Res {
        self.call(Method::GET, uri, Some(t), None).await
    }
    async fn post(&self, uri: &str, t: Option<&str>, body: Value) -> Res {
        self.call(Method::POST, uri, t, Some(body)).await
    }

    /// Registers a new account + workspace; returns (token, tenant_id, email).
    async fn register(&self, prefix: &str) -> (String, String, String) {
        let _guard = SELF_REG_LOCK.read().await;
        let email = uniq(prefix);
        let r = self
            .post("/api/auth/register", None, json!({ "email": email, "password": "password123", "tenant_name": prefix }))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        (
            r.body["token"].as_str().unwrap().to_string(),
            r.body["user"]["tenant_id"].as_str().unwrap().to_string(),
            email,
        )
    }

    async fn login(&self, email: &str, password: &str) -> Res {
        self.post("/api/auth/login", None, json!({ "email": email, "password": password })).await
    }

    async fn role_id(&self, admin: &str, name: &str) -> i64 {
        let r = self.get("/api/rbac/roles", admin).await;
        if let Some(found) = r.body["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["name"] == name)
        {
            return found["role_id"].as_i64().unwrap();
        }
        let perms = match name {
            "Member" => json!({
                "jobs": { "read": true, "write": true },
                "files": { "read": true, "write": true, "delete": true }
            }),
            "Viewer" => json!({
                "jobs": { "read": true, "tenant": true },
                "files": { "read": true, "tenant": true }
            }),
            _ => json!({}),
        };
        let created = self
            .post("/api/rbac/roles", Some(admin), json!({ "name": name, "permissions": perms }))
            .await;
        assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
        created.body["role_id"].as_i64().unwrap()
    }

    /// Marks a user verified in the test DB (and promotes if in `superadmin_emails`).
    async fn promote_verified_superadmin(&self, email: &str) {
        self.app
            .db
            .query(
                "UPDATE users SET email_verified_at = NOW(), is_superadmin = TRUE WHERE email = ?",
                &[dbmr::DbValue::from(email)],
            )
            .await
            .unwrap();
    }

    async fn verify_email(&self, email: &str) {
        self.app
            .db
            .query(
                "UPDATE users SET email_verified_at = NOW() WHERE email = ?",
                &[dbmr::DbValue::from(email)],
            )
            .await
            .unwrap();
    }

    /// Adds a brand-new member with `role` to admin's workspace; sets password via the
    /// issued reset token (create_member never accepts a caller-chosen password).
    async fn add_member(&self, admin: &str, prefix: &str, role: &str) -> (String, String) {
        let email = uniq(prefix);
        let rid = self.role_id(admin, role).await;
        let r = self
            .post("/api/rbac/members", Some(admin), json!({ "email": email, "role_ids": [rid] }))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        let reset = r.body["reset_token"].as_str().expect("dev reset_token");
        let set_pw = self
            .post("/api/auth/password/reset", None, json!({ "token": reset, "new_password": "password123" }))
            .await;
        assert_eq!(set_pw.status, StatusCode::OK, "{:?}", set_pw.body);
        let l = self.login(&email, "password123").await;
        assert_eq!(l.status, StatusCode::OK, "{:?}", l.body);
        (l.body["token"].as_str().unwrap().to_string(), email)
    }
}

fn set_cookies(h: &HeaderMap) -> Vec<String> {
    h.get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// Platform
// ---------------------------------------------------------------------------

#[tokio::test]
async fn health_headers_openapi() {
    let sa_email = uniq("health-sa");
    let t = setup(Opts { dev: false, superadmins: vec![sa_email.clone()], ..Default::default() }).await;
    let r = t.call(Method::GET, "/health", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "ok");
    assert!(r.headers.get("strict-transport-security").is_some());
    assert_eq!(r.headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(r.headers.get("x-frame-options").unwrap(), "DENY");
    assert!(r.headers.get("content-security-policy").is_some());

    let spec = t.call(Method::GET, "/openapi.json", None, None).await;
    assert_eq!(spec.body["openapi"], "3.1.0");
    assert!(spec.body["paths"]["/api/jobs"].is_object());
    assert!(spec.body["paths"]["/api/audit"].is_object());

    // Request IDs: generated when absent, echoed when supplied.
    assert!(!r.headers.get("x-request-id").unwrap().is_empty());
    let req = Request::builder().uri("/livez").header("x-request-id", "abc-123").body(Body::empty()).unwrap();
    let live = t.send(req).await;
    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.headers.get("x-request-id").unwrap(), "abc-123");
    let ready = t.call(Method::GET, "/readyz", None, None).await;
    assert_eq!(ready.status, StatusCode::OK);
    assert_eq!(ready.body["database"], "up");
    // Draining: readiness flips to 503 once shutdown starts; liveness stays up.
    t.app.shutdown.send(true).unwrap();
    assert_eq!(t.call(Method::GET, "/readyz", None, None).await.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(t.call(Method::GET, "/livez", None, None).await.status, StatusCode::OK);

    // Production metrics & detailed health require super-admin or METRICS_TOKEN.
    assert_eq!(t.call(Method::GET, "/api/health", None, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.call(Method::GET, "/api/health/metrics", None, None).await.status, StatusCode::UNAUTHORIZED);
    let sa_reg = t.post("/api/auth/register", None, json!({ "email": sa_email, "password": "password123" })).await;
    let sa = sa_reg.body["token"].as_str().unwrap().to_string();
    // Unverified registration must NOT grant superadmin.
    assert_eq!(t.call(Method::GET, "/api/health", Some(&sa), None).await.status, StatusCode::FORBIDDEN);
    t.promote_verified_superadmin(&sa_email).await;
    let h = t.call(Method::GET, "/api/health", Some(&sa), None).await;
    assert_eq!(h.status, StatusCode::OK);
    assert_eq!(h.body["database"]["status"], "up");
    let m = t.call(Method::GET, "/api/health/metrics", Some(&sa), None).await;
    assert_eq!(m.status, StatusCode::OK);
    assert!(m.body.as_str().unwrap().contains("sprr_http_requests_total"));
}

/// The frontend client is generated from `frontend/openapi.json`. This keeps it in sync:
/// fails on drift, `UPDATE_OPENAPI=1 cargo test openapi_snapshot` rewrites it.
#[tokio::test]
async fn openapi_snapshot() {
    let t = setup(Opts::default()).await;
    let spec = t.call(Method::GET, "/openapi.json", None, None).await.body;
    // Every $ref resolves.
    let text = serde_json::to_string(&spec).unwrap();
    for part in text.split("\"$ref\":\"#/components/schemas/").skip(1) {
        let name = &part[..part.find('"').unwrap()];
        assert!(spec["components"]["schemas"][name].is_object(), "dangling $ref {name}");
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../frontend/openapi.json");
    let pretty = serde_json::to_string_pretty(&spec).unwrap() + "\n";
    if std::env::var("UPDATE_OPENAPI").is_ok() {
        std::fs::write(path, &pretty).unwrap();
    } else {
        let current = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert!(current == pretty, "frontend/openapi.json is stale: run `node scripts/gen-api.mjs`");
    }
}

#[tokio::test]
async fn rate_limiters_do_not_share_counters() {
    let t = setup(Opts { limits: (100, 2), ..Default::default() }).await;
    // Session reads (GET /me, /providers) never count against the auth limit.
    for _ in 0..5 {
        let r = t.call(Method::GET, "/api/auth/providers", None, None).await;
        assert_eq!(r.status, StatusCode::OK);
    }
    let bad = json!({ "email": "nobody@example.com", "password": "wrong-password" });
    for _ in 0..2 {
        let r = t.call(Method::POST, "/api/auth/login", None, Some(bad.clone())).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let blocked = t.call(Method::POST, "/api/auth/login", None, Some(bad)).await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.headers.get(header::RETRY_AFTER).is_some());
    // The global limiter has its own counter, so non-auth routes still pass.
    assert_eq!(t.call(Method::GET, "/health", None, None).await.status, StatusCode::OK);
}

// ---------------------------------------------------------------------------
// Sessions, lockout, CSRF
// ---------------------------------------------------------------------------

#[tokio::test]
async fn session_lifecycle_and_revocation() {
    let t = setup(Opts::default()).await;
    let (tok1, tenant, email) = t.register("sess").await;
    let me = t.get("/api/auth/me", &tok1).await;
    assert_eq!(me.body["user"]["email"], email.as_str());
    assert_eq!(me.body["user"]["tenant_id"], tenant.as_str());
    assert_eq!(me.body["user"]["roles"][0]["name"], "Tenant Admin");

    let tok2 = t.login(&email, "password123").await.body["token"].as_str().unwrap().to_string();
    let list = t.get("/api/auth/sessions", &tok2).await;
    assert_eq!(list.body["count"], 2);

    // Revoke the other session from session 2; session 1 dies.
    let r = t.post("/api/auth/sessions/revoke-others", Some(&tok2), json!({})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(t.get("/api/auth/me", &tok1).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.get("/api/auth/me", &tok2).await.status, StatusCode::OK);

    // Logout revokes server-side, not just the cookie.
    t.post("/api/auth/logout", Some(&tok2), json!({})).await;
    assert_eq!(t.get("/api/auth/me", &tok2).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn account_locks_after_repeated_failures() {
    let t = setup(Opts::default()).await;
    let (_, _, email) = t.register("lock").await;
    for _ in 0..5 {
        assert_eq!(t.login(&email, "wrong-password").await.status, StatusCode::UNAUTHORIZED);
    }
    let r = t.login(&email, "password123").await;
    assert_eq!(r.status, StatusCode::LOCKED, "{:?}", r.body);
}

#[tokio::test]
async fn cookie_auth_requires_csrf_header() {
    let t = setup(Opts::default()).await;
    let (_, _, email) = t.register("csrf").await;
    let l = t.login(&email, "password123").await;
    let cookies = set_cookies(&l.headers).join("; ");
    let csrf = l.body["csrf_token"].as_str().unwrap();

    let make = |with_csrf: bool| {
        let mut b = Request::builder()
            .method(Method::POST)
            .uri("/api/jobs")
            .header(header::COOKIE, &cookies)
            .header(header::CONTENT_TYPE, "application/json");
        if with_csrf {
            b = b.header("x-csrf-token", csrf);
        }
        b.body(Body::from(json!({ "job_type": "echo", "payload": { "msg": "via cookie" } }).to_string())).unwrap()
    };
    assert_eq!(t.send(make(false)).await.status, StatusCode::FORBIDDEN);
    let ok = t.send(make(true)).await;
    assert_eq!(ok.status, StatusCode::CREATED, "{:?}", ok.body);

    // Safe methods need no token.
    let g = Request::builder().uri("/api/jobs").header(header::COOKIE, &cookies).body(Body::empty()).unwrap();
    assert_eq!(t.send(g).await.status, StatusCode::OK);
}

// ---------------------------------------------------------------------------
// RBAC scopes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn own_tenant_and_viewer_scopes() {
    let t = setup(Opts::default()).await;
    let (admin, _, _) = t.register("scope").await;
    let (member, _) = t.add_member(&admin, "member", "Member").await;
    let (viewer, _) = t.add_member(&admin, "viewer", "Viewer").await;

    let a_job = t.post("/api/jobs", Some(&admin), json!({ "job_type": "echo", "payload": { "by": "admin" } })).await;
    assert_eq!(a_job.status, StatusCode::CREATED);
    let m_job = t.post("/api/jobs", Some(&member), json!({ "job_type": "echo", "payload": { "by": "member" } })).await;
    assert_eq!(m_job.status, StatusCode::CREATED);
    let a_id = a_job.body["job_id"].as_i64().unwrap();
    let m_id = m_job.body["job_id"].as_i64().unwrap();

    // Member (own scope) sees only their record.
    let ml = t.get("/api/jobs", &member).await;
    let ids: Vec<i64> = ml.body["data"].as_array().unwrap().iter().map(|i| i["job_id"].as_i64().unwrap()).collect();
    assert_eq!(ids, vec![m_id]);
    assert_eq!(t.get(&format!("/api/jobs/{a_id}"), &member).await.status, StatusCode::NOT_FOUND);

    // Tenant Admin (tenant scope) sees both; viewer reads tenant-wide but cannot write.
    assert_eq!(t.get("/api/jobs", &admin).await.body["data"].as_array().unwrap().len(), 2);
    assert_eq!(t.get("/api/jobs", &viewer).await.body["data"].as_array().unwrap().len(), 2);
    assert_eq!(t.post("/api/jobs", Some(&viewer), json!({ "job_type": "echo", "payload": {} })).await.status, StatusCode::FORBIDDEN);

    // Member cannot manage roles or members.
    assert_eq!(t.get("/api/rbac/roles", &member).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.get("/api/audit", &member).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn custom_roles_and_global_grants() {
    let sa_email = uniq("superadmin");
    let t = setup(Opts { superadmins: vec![sa_email.clone()], ..Default::default() }).await;
    let (admin, _, _) = t.register("roles").await;

    let role = t
        .post("/api/rbac/roles", Some(&admin), json!({ "name": "Auditor", "permissions": { "audit": { "read": true, "tenant": true } } }))
        .await;
    assert_eq!(role.status, StatusCode::CREATED, "{:?}", role.body);
    let rid = role.body["role_id"].as_i64().unwrap();

    // Tenant admins cannot grant global.
    let g = t
        .call(Method::PUT, &format!("/api/rbac/roles/{rid}/permissions"), Some(&admin), Some(json!({ "jobs": { "read": true, "global": true } })))
        .await;
    assert_eq!(g.status, StatusCode::FORBIDDEN);

    // Tenant Admin role permissions are fixed; system roles can't be deleted.
    let admin_rid = t.role_id(&admin, "Tenant Admin").await;
    assert_eq!(
        t.call(Method::PUT, &format!("/api/rbac/roles/{admin_rid}/permissions"), Some(&admin), Some(json!({}))).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(t.call(Method::DELETE, &format!("/api/rbac/roles/{admin_rid}"), Some(&admin), None).await.status, StatusCode::BAD_REQUEST);

    // Unverified self-registration must NOT grant superadmin; once verified & synced, it does.
    let r = t.post("/api/auth/register", None, json!({ "email": sa_email, "password": "password123" })).await;
    let sa = r.body["token"].as_str().unwrap().to_string();
    assert_eq!(t.get("/api/auth/me", &sa).await.body["user"]["is_superadmin"], false);
    t.promote_verified_superadmin(&sa_email).await;
    assert_eq!(t.get("/api/auth/me", &sa).await.body["user"]["is_superadmin"], true);
    t.post("/api/jobs", Some(&admin), json!({ "job_type": "echo", "payload": { "tag": "in-tenant-a" } })).await;
    let sa_jobs = t.get("/api/jobs", &sa).await;
    assert!(sa_jobs.body["data"].as_array().unwrap().iter().any(|i| i["payload"].to_string().contains("in-tenant-a")));
    let viewer_rid = t.role_id(&sa, "Viewer").await;
    let sg = t
        .call(Method::PUT, &format!("/api/rbac/roles/{viewer_rid}/permissions"), Some(&sa), Some(json!({ "jobs": { "read": true, "global": true } })))
        .await;
    assert_eq!(sg.status, StatusCode::OK, "{:?}", sg.body);
}

#[tokio::test]
async fn last_admin_cannot_be_removed() {
    let t = setup(Opts::default()).await;
    let (admin, _, _) = t.register("lastadmin").await;
    let me = t.get("/api/auth/me", &admin).await;
    let uid = me.body["user"]["user_id"].as_i64().unwrap();
    let r = t.call(Method::PUT, &format!("/api/rbac/members/{uid}/roles"), Some(&admin), Some(json!({ "role_ids": [] }))).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let d = t.call(Method::DELETE, &format!("/api/rbac/members/{uid}"), Some(&admin), None).await;
    assert_eq!(d.status, StatusCode::CONFLICT);
}

// ---------------------------------------------------------------------------
// Invites
// ---------------------------------------------------------------------------

#[tokio::test]
async fn invite_cannot_take_over_existing_account() {
    let t = setup(Opts::default()).await;
    let (admin, tenant, _) = t.register("inviter").await;
    let (victim_tok, _, victim) = t.register("victim").await;
    let (other_tok, _, _) = t.register("other").await;

    let inv = t.post("/api/rbac/invites", Some(&admin), json!({ "email": victim })).await;
    assert_eq!(inv.status, StatusCode::CREATED, "{:?}", inv.body);
    let token = inv.body["token"].as_str().unwrap().to_string();

    // Anonymous accept with a password of the attacker's choosing: rejected.
    let anon = t.post("/api/auth/invites/accept", None, json!({ "token": token, "password": "attacker-pass" })).await;
    assert_eq!(anon.status, StatusCode::UNAUTHORIZED);
    // Signed in as someone else: rejected.
    assert_eq!(t.post("/api/auth/invites/accept", Some(&other_tok), json!({ "token": token })).await.status, StatusCode::UNAUTHORIZED);
    // The invited account itself: accepted, and can switch into the workspace.
    let ok = t.post("/api/auth/invites/accept", Some(&victim_tok), json!({ "token": token })).await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert_eq!(t.get("/api/auth/me", &victim_tok).await.body["user"]["tenant_id"], tenant.as_str());
    // Single use.
    assert_eq!(t.post("/api/auth/invites/accept", Some(&victim_tok), json!({ "token": token })).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn invite_new_user_and_tokens_hidden_in_production() {
    let t = setup(Opts::default()).await;
    let (admin, tenant, _) = t.register("inv2").await;
    let email = uniq("newbie");
    let inv = t.post("/api/rbac/invites", Some(&admin), json!({ "email": email })).await;
    let token = inv.body["token"].as_str().unwrap();
    let acc = t.post("/api/auth/invites/accept", None, json!({ "token": token, "password": "password123" })).await;
    assert_eq!(acc.status, StatusCode::OK, "{:?}", acc.body);
    assert_eq!(acc.body["user"]["tenant_id"], tenant.as_str());
    assert_eq!(acc.body["user"]["email_verified"], true);

    let prod = setup(Opts { dev: false, ..Default::default() }).await;
    let (padmin, _, _) = prod.register("prodinv").await;
    let pinv = prod.post("/api/rbac/invites", Some(&padmin), json!({ "email": uniq("p") })).await;
    assert_eq!(pinv.status, StatusCode::CREATED);
    assert!(pinv.body["token"].is_null());
}

// ---------------------------------------------------------------------------
// Passwordless, reset, verification, MFA
// ---------------------------------------------------------------------------

#[tokio::test]
async fn magic_code_attempts_are_bounded() {
    let t = setup(Opts::default()).await;
    let email = uniq("magic");
    let r = t.post("/api/auth/email/magic-link", None, json!({ "email": email })).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let code = r.body["dev_code"].as_str().unwrap().to_string();
    let wrong = if code == "000000" { "000001" } else { "000000" };

    let guesses = futures_join(&t, &email, wrong, 8).await;
    assert!(guesses.iter().all(|s| *s == StatusCode::UNAUTHORIZED));
    // Five attempts burned the code: even the right one now fails.
    let late = t.post("/api/auth/email/verify", None, json!({ "email": email, "code": code })).await;
    assert_eq!(late.status, StatusCode::UNAUTHORIZED);

    let r2 = t.post("/api/auth/email/magic-link", None, json!({ "email": email })).await;
    let code2 = r2.body["dev_code"].as_str().unwrap();
    let ok = t.post("/api/auth/email/verify", None, json!({ "email": email, "code": code2 })).await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert!(ok.body["user"]["tenant_id"].is_string());
}

async fn futures_join(t: &T, email: &str, code: &str, n: usize) -> Vec<StatusCode> {
    let mut handles = Vec::new();
    for _ in 0..n {
        let router = t.router.clone();
        let body = json!({ "email": email, "code": code }).to_string();
        handles.push(tokio::spawn(async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri("/api/auth/email/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap();
            router.oneshot(req).await.unwrap().status()
        }));
    }
    let mut out = Vec::new();
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

#[tokio::test]
async fn password_reset_revokes_sessions() {
    let t = setup(Opts::default()).await;
    let (tok, _, email) = t.register("reset").await;
    let f = t.post("/api/auth/password/forgot", None, json!({ "email": email })).await;
    let reset = f.body["dev_token"].as_str().unwrap().to_string();
    // Unknown emails get the same answer.
    let unknown = t.post("/api/auth/password/forgot", None, json!({ "email": uniq("nobody") })).await;
    assert_eq!(unknown.status, StatusCode::OK);
    assert!(unknown.body["dev_token"].is_null());

    let r = t.post("/api/auth/password/reset", None, json!({ "token": reset, "new_password": "brand-new-pass" })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(t.get("/api/auth/me", &tok).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.login(&email, "password123").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.login(&email, "brand-new-pass").await.status, StatusCode::OK);
    // Token is single-use.
    let again = t.post("/api/auth/password/reset", None, json!({ "token": reset, "new_password": "another-pass" })).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn email_verification() {
    let t = setup(Opts::default()).await;
    let (tok, _, email) = t.register("verify").await;
    assert_eq!(t.get("/api/auth/me", &tok).await.body["user"]["email_verified"], false);
    let r = t.post("/api/auth/verify-email/request", Some(&tok), json!({})).await;
    let vt = r.body["dev_token"].as_str().unwrap();
    let c = t.post("/api/auth/verify-email/confirm", None, json!({ "token": vt })).await;
    assert_eq!(c.status, StatusCode::OK);
    // Pre-verification session is revoked on verification (prevents pre-hijack).
    assert_eq!(t.get("/api/auth/me", &tok).await.status, StatusCode::UNAUTHORIZED);
    let fresh = t.login(&email, "password123").await.body["token"].as_str().unwrap().to_string();
    assert_eq!(t.get("/api/auth/me", &fresh).await.body["user"]["email_verified"], true);
}

fn totp_now(secret: &str, email: &str) -> String {
    use totp_rs::{Algorithm, Secret, TOTP};
    let bytes = Secret::Encoded(secret.into()).to_bytes().unwrap();
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, Some("SPRR".into()), email.into())
        .unwrap()
        .generate_current()
        .unwrap()
}

#[tokio::test]
async fn totp_mfa_flow() {
    let t = setup(Opts::default()).await;
    let (tok, _, email) = t.register("mfa").await;
    t.verify_email(&email).await;
    let s = t.post("/api/auth/mfa/setup", Some(&tok), json!({})).await;
    let secret = s.body["secret"].as_str().unwrap().to_string();
    assert!(s.body["otpauth_url"].as_str().unwrap().starts_with("otpauth://totp/"));
    assert_eq!(t.post("/api/auth/mfa/enable", Some(&tok), json!({ "code": "000000x" })).await.status, StatusCode::BAD_REQUEST);
    let en = t.post("/api/auth/mfa/enable", Some(&tok), json!({ "code": totp_now(&secret, &email) })).await;
    assert_eq!(en.status, StatusCode::OK, "{:?}", en.body);
    let recovery = en.body["recovery_codes"][0].as_str().unwrap().to_string();

    // Password alone now yields a challenge, not a session.
    let l = t.login(&email, "password123").await;
    assert_eq!(l.body["mfa_required"], true);
    assert!(l.body["token"].is_null());
    let ch = l.body["mfa_token"].as_str().unwrap().to_string();
    assert_eq!(t.post("/api/auth/mfa/verify", None, json!({ "mfa_token": ch, "code": "123456x" })).await.status, StatusCode::UNAUTHORIZED);
    let ok = t.post("/api/auth/mfa/verify", None, json!({ "mfa_token": ch, "code": totp_now(&secret, &email) })).await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert_eq!(ok.body["user"]["mfa_enabled"], true);

    // Recovery code works exactly once.
    let ch2 = t.login(&email, "password123").await.body["mfa_token"].as_str().unwrap().to_string();
    assert_eq!(t.post("/api/auth/mfa/verify", None, json!({ "mfa_token": ch2, "code": recovery })).await.status, StatusCode::OK);
    let ch3 = t.login(&email, "password123").await.body["mfa_token"].as_str().unwrap().to_string();
    assert_eq!(t.post("/api/auth/mfa/verify", None, json!({ "mfa_token": ch3, "code": recovery })).await.status, StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// API keys, workspaces, jobs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn api_keys_are_role_bound_and_revocable() {
    let t = setup(Opts::default()).await;
    let (admin, tenant_id, admin_email) = t.register("keys").await;
    t.verify_email(&admin_email).await;
    let viewer = t.role_id(&admin, "Viewer").await;
    let k = t.post("/api/api-keys", Some(&admin), json!({ "name": "ci", "role_id": viewer })).await;
    assert_eq!(k.status, StatusCode::CREATED, "{:?}", k.body);
    let key = k.body["key"].as_str().unwrap().to_string();
    assert!(key.starts_with("sprr_"));
    let id = k.body["api_key_id"].as_i64().unwrap();

    assert_eq!(t.get("/api/jobs", &key).await.status, StatusCode::OK);
    assert_eq!(t.get("/api/tenants", &key).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.get("/api/auth/passkeys", &key).await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        t.call(Method::PATCH, &format!("/api/tenants/{tenant_id}"), Some(&key), Some(json!({ "name": "Denied" })))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(t.post("/api/jobs", Some(&key), json!({ "job_type": "echo", "payload": {} })).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.post("/api/api-keys", Some(&key), json!({ "name": "x", "role_id": viewer })).await.status, StatusCode::FORBIDDEN);
    let listed = t.get("/api/api-keys", &admin).await;
    assert!(listed.body["data"][0]["key_hash"].is_null());

    // A member cannot mint a key with more power than they hold.
    let (member, _) = t.add_member(&admin, "keymember", "Member").await;
    let admin_role = t.role_id(&admin, "Tenant Admin").await;
    assert_eq!(t.post("/api/api-keys", Some(&member), json!({ "name": "x", "role_id": admin_role })).await.status, StatusCode::FORBIDDEN);

    t.call(Method::DELETE, &format!("/api/api-keys/{id}"), Some(&admin), None).await;
    assert_eq!(t.get("/api/jobs", &key).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn workspaces_create_and_switch() {
    let t = setup(Opts::default()).await;
    let (tok, first, _) = t.register("ws").await;
    let (other, other_tenant, _) = t.register("ws-other").await;
    let c = t.post("/api/tenants", Some(&tok), json!({ "name": "Second" })).await;
    assert_eq!(c.status, StatusCode::CREATED);
    let second = c.body["tenant_id"].as_str().unwrap().to_string();
    assert_eq!(t.get("/api/tenants", &tok).await.body["count"], 2);
    let q_res = t.get("/api/tenants?q=sec", &tok).await;
    assert_eq!(q_res.body["count"], 1);
    assert_eq!(q_res.body["total"], 1);
    assert_eq!(q_res.body["data"][0]["name"], "Second");
    let lim_res = t.get("/api/tenants?limit=1", &tok).await;
    assert_eq!(lim_res.body["count"], 1);
    assert_eq!(lim_res.body["total"], 2);

    let s = t.post("/api/tenants/switch", Some(&tok), json!({ "tenant_id": second })).await;
    assert_eq!(s.status, StatusCode::OK);
    assert_eq!(t.get("/api/auth/me", &tok).await.body["user"]["tenant_id"], second.as_str());
    assert_ne!(first, second);
    assert_eq!(t.post("/api/tenants/switch", Some(&tok), json!({ "tenant_id": other_tenant })).await.status, StatusCode::FORBIDDEN);
    let _ = other;
}

#[tokio::test]
async fn workspace_billing_lock_and_archive() {
    let sa_email = uniq("wsbill-sa");
    let t = setup(Opts { superadmins: vec![sa_email.clone()], ..Default::default() }).await;
    let (tok, first, _) = t.register("wsbill").await;
    let sa = t.post("/api/auth/register", None, json!({ "email": sa_email, "password": "password123" })).await.body["token"].as_str().unwrap().to_string();
    t.promote_verified_superadmin(&sa_email).await;
    let (member, _) = t.add_member(&tok, "wsbill-member", "Member").await;
    let c = t.post("/api/tenants", Some(&tok), json!({ "name": "Second WS" })).await;
    assert_eq!(c.status, StatusCode::CREATED);
    let second = c.body["tenant_id"].as_str().unwrap().to_string();

    // Non-super-admin cannot self-upgrade billing_plan
    assert_eq!(
        t.call(
            Method::PATCH,
            &format!("/api/tenants/{second}"),
            Some(&tok),
            Some(json!({ "billing_plan": "pro" })),
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Admin updates billing details and UI settings on `second`
    let upd = t
        .call(
            Method::PATCH,
            &format!("/api/tenants/{second}"),
            Some(&tok),
            Some(json!({
                "name": "Second Updated",
                "billing_name": "Acme Billing LLC",
                "billing_email": "billing@acme.test",
                "billing_address": "100 Main St",
                "tax_id": "US-99-12345",
                "ui_style": "fluent",
                "ui_theme": "ocean",
                "ui_font": "'Inter', system-ui, sans-serif"
            })),
        )
        .await;
    assert_eq!(upd.status, StatusCode::OK);
    assert_eq!(upd.body["billing_email"], "billing@acme.test");
    assert_eq!(upd.body["ui_style"], "fluent");
    assert_eq!(upd.body["ui_theme"], "ocean");
    assert_eq!(upd.body["ui_font"], "'Inter', system-ui, sans-serif");

    // Super-admin can change billing_plan
    let plan_upd = t
        .call(
            Method::PATCH,
            &format!("/api/tenants/{second}"),
            Some(&sa),
            Some(json!({ "billing_plan": "pro" })),
        )
        .await;
    assert_eq!(plan_upd.status, StatusCode::OK);
    assert_eq!(plan_upd.body["billing_plan"], "pro");

    // Invalid style is rejected
    assert_eq!(
        t.call(
            Method::PATCH,
            &format!("/api/tenants/{second}"),
            Some(&tok),
            Some(json!({ "ui_style": "not-a-style" })),
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );

    // Non-admin member cannot update or lock `first`
    assert_eq!(
        t.call(
            Method::PATCH,
            &format!("/api/tenants/{first}"),
            Some(&member),
            Some(json!({ "billing_plan": "enterprise" })),
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(t.post(&format!("/api/tenants/{first}/lock"), Some(&member), json!({})).await.status, StatusCode::FORBIDDEN);

    // Locking active workspace blocks writes on jobs until restored
    assert_eq!(t.post(&format!("/api/tenants/{first}/lock"), Some(&tok), json!({})).await.status, StatusCode::OK);
    assert_eq!(t.post("/api/jobs", Some(&tok), json!({ "job_type": "echo", "payload": {} })).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.post(&format!("/api/tenants/{first}/restore"), Some(&tok), json!({})).await.status, StatusCode::OK);
    assert_eq!(t.post("/api/jobs", Some(&tok), json!({ "job_type": "echo", "payload": {} })).await.status, StatusCode::CREATED);

    // Cannot archive currently active workspace; can archive inactive `second` and cannot switch to it
    assert_eq!(t.post(&format!("/api/tenants/{first}/archive"), Some(&tok), json!({})).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.post(&format!("/api/tenants/{second}/archive"), Some(&tok), json!({})).await.status, StatusCode::OK);
    assert_eq!(t.post("/api/tenants/switch", Some(&tok), json!({ "tenant_id": second })).await.status, StatusCode::FORBIDDEN);
}

async fn job(t: &T, tok: &str, id: i64) -> Value {
    t.get(&format!("/api/jobs/{id}"), tok).await.body
}

/// Ticks the runner until `done(job)` holds (other tests' jobs may be queued too).
async fn tick_until(t: &T, tok: &str, id: i64, done: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..50 {
        t.app.runner.tick().await.unwrap();
        let j = job(t, tok, id).await;
        if done(&j) {
            return j;
        }
    }
    panic!("job {id} never reached the expected state: {:?}", job(t, tok, id).await);
}

async fn race_ticks(t: &T, n: usize) {
    let ticks: Vec<_> = (0..n)
        .map(|_| {
            let r = t.app.runner.clone();
            tokio::spawn(async move { r.tick().await })
        })
        .collect();
    for h in ticks {
        h.await.unwrap().unwrap();
    }
}

fn col(r: &dbmr::RowMap, k: &str) -> Option<String> {
    sprr_backend::util::get_str(r, k)
}

#[tokio::test]
async fn jobs_retry_wait_and_completion() {
    let t = setup(Opts::default()).await;
    let (tok, _, _) = t.register("jobs").await;
    assert_eq!(t.post("/api/jobs", Some(&tok), json!({ "job_type": "nope" })).await.status, StatusCode::BAD_REQUEST);
    let bad = t.post("/api/jobs", Some(&tok), json!({ "job_type": "process_item", "payload": { "wait_secs": "x" } })).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert!(t.get("/api/jobs/types", &tok).await.body["data"].as_array().unwrap().iter().any(|v| v == "process_item"));

    let enq = t
        .post("/api/jobs", Some(&tok), json!({ "job_type": "process_item", "payload": { "wait_secs": 30, "fail_until_attempt": 1 }, "max_attempts": 3 }))
        .await;
    assert_eq!(enq.status, StatusCode::CREATED, "{:?}", enq.body);
    let id = enq.body["job_id"].as_i64().unwrap();

    tick_until(&t, &tok, id, |j| j["status"] == "waiting").await;
    assert_eq!(t.post(&format!("/api/jobs/{id}/resume"), Some(&tok), json!({})).await.status, StatusCode::OK);
    let j = tick_until(&t, &tok, id, |j| j["status"] == "completed").await;
    assert_eq!(j["attempts"], 1, "one transient failure, then success: {j:?}");
    assert_eq!(t.post(&format!("/api/jobs/{id}/resume"), Some(&tok), json!({})).await.status, StatusCode::CONFLICT);
    let list = t.get("/api/jobs", &tok).await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert!(list.body["data"].as_array().unwrap().iter().any(|j| j["job_id"] == id));
}

#[tokio::test]
async fn dead_letter_retry_and_cancel() {
    let t = setup(Opts::default()).await;
    let (tok, _, _) = t.register("dlq").await;
    let r = t.post("/api/jobs", Some(&tok), json!({ "job_type": "process_item", "payload": { "title": "fail" } })).await;
    let id = r.body["job_id"].as_i64().unwrap();
    let j = tick_until(&t, &tok, id, |j| j["status"] == "dead").await;
    assert!(j["last_error"].as_str().unwrap().contains("Rejected"));
    let r = t.post(&format!("/api/jobs/{id}/retry"), Some(&tok), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["status"], "pending");
    let c = t.post(&format!("/api/jobs/{id}/cancel"), Some(&tok), json!({})).await;
    assert_eq!(c.body["status"], "cancelled");
}

#[tokio::test]
async fn concurrent_workers_run_each_job_once() {
    let t = setup(Opts::default()).await;
    let (tok, _, _) = t.register("claim").await;
    let mut ids = Vec::new();
    for _ in 0..20 {
        ids.push(t.post("/api/jobs", Some(&tok), json!({ "job_type": "count" })).await.body["job_id"].as_i64().unwrap());
    }
    for _ in 0..10 {
        race_ticks(&t, 4).await;
    }
    let runs = RUNS.lock().unwrap().clone();
    for id in &ids {
        assert_eq!(runs.get(id), Some(&1), "job {id} ran {:?} times", runs.get(id));
    }
}

#[tokio::test]
async fn cron_schedule_fires_once_per_slot() {
    let t = setup(Opts::default()).await;
    let (tok, tenant, _) = t.register("cron").await;
    let bad = t.post("/api/jobs/schedules", Some(&tok), json!({ "name": "x", "job_type": "echo", "cron": "every minute" })).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let s = t
        .post("/api/jobs/schedules", Some(&tok), json!({ "name": "nightly", "job_type": "echo", "cron": "0 3 * * *", "payload": { "hi": 1 } }))
        .await;
    assert_eq!(s.status, StatusCode::CREATED, "{:?}", s.body);
    let sid = s.body["schedule_id"].as_i64().unwrap();

    // Pretend the slot is due, then let four workers race for it.
    let db = &t.app.db;
    db.query(
        &format!("UPDATE job_schedules SET next_run_at = {} WHERE schedule_id = ?", db.ts()),
        &["2020-01-01T00:00:00.000000Z".into(), sid.into()],
    )
    .await
    .unwrap();
    race_ticks(&t, 4).await;
    let n = db
        .query("SELECT COUNT(*) AS n FROM jobs WHERE tenant_id = ? AND job_type = 'echo'", &[tenant.as_str().into()])
        .await
        .unwrap();
    assert_eq!(sprr_backend::util::get_i64(&n[0], "n"), Some(1));
    let list = t.get("/api/jobs/schedules", &tok).await;
    assert!(list.body["data"][0]["last_run_at"].is_string(), "{:?}", list.body);
    assert!(!list.body["data"][0]["next_run_at"].as_str().unwrap().starts_with("2020"));

    let off = t.call(Method::PATCH, &format!("/api/jobs/schedules/{sid}"), Some(&tok), Some(json!({ "enabled": false }))).await;
    assert_eq!(off.body["enabled"], false, "{:?}", off.body);
    assert_eq!(t.call(Method::DELETE, &format!("/api/jobs/schedules/{sid}"), Some(&tok), None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn outbox_delivers_and_scrubs_body() {
    let t = setup(Opts::default()).await;
    let (_, _, email) = t.register("outbox").await;
    t.post("/api/auth/password/forgot", None, json!({ "email": email })).await;
    let db = &t.app.db;
    let sql = "SELECT status, body_text FROM email_outbox WHERE to_email = ? AND template = 'password_reset'";
    let rows = db.query(sql, &[email.as_str().into()]).await.unwrap();
    assert!(col(&rows[0], "body_text").unwrap().contains("token="));
    for _ in 0..50 {
        t.app.runner.tick().await.unwrap();
        if col(&db.query(sql, &[email.as_str().into()]).await.unwrap()[0], "status").as_deref() == Some("sent") {
            break;
        }
    }
    let rows = db.query(sql, &[email.as_str().into()]).await.unwrap();
    assert_eq!(col(&rows[0], "status").as_deref(), Some("sent"));
    assert_eq!(col(&rows[0], "body_text").as_deref(), Some(""));
}

fn multipart(token: &str, filename: &str, bytes: &[u8]) -> Request<Body> {
    let b = "XBOUNDARYX";
    let mut body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: text/html\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    Request::builder()
        .method(Method::POST)
        .uri("/api/files")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn uploads_are_tenant_and_owner_scoped() {
    let t = setup(Opts::default()).await;
    let (admin, _, _) = t.register("files").await;
    let (member, _) = t.add_member(&admin, "fmember", "Member").await;
    let (viewer, _) = t.add_member(&admin, "fviewer", "Viewer").await;
    let (outsider, _, _) = t.register("foutsider").await;

    let up = t.send(multipart(&member, "../../evil.html", b"<script>alert(1)</script>")).await;
    assert_eq!(up.status, StatusCode::CREATED, "{:?}", up.body);
    assert_eq!(up.body["filename"], "evil.html");
    let id = up.body["file_id"].as_i64().unwrap();

    let res = t.router.clone().oneshot(Request::builder().uri(format!("/api/files/{id}/content")).header(header::AUTHORIZATION, format!("Bearer {member}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment;"));
    assert_eq!(&res.into_body().collect().await.unwrap().to_bytes()[..], b"<script>alert(1)</script>");

    // Listing never exposes the storage key.
    let list = t.get("/api/files", &admin).await;
    assert_eq!(list.body["data"][0]["file_id"], id, "{} {:?}", list.status, list.body);
    assert!(list.body["data"][0]["storage_key"].is_null());

    // Tenant admin + viewer can read it; another workspace cannot; viewer cannot upload.
    assert_eq!(t.get(&format!("/api/files/{id}/content"), &admin).await.status, StatusCode::OK);
    assert_eq!(t.get(&format!("/api/files/{id}/content"), &viewer).await.status, StatusCode::OK);
    assert_eq!(t.get(&format!("/api/files/{id}/content"), &outsider).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.send(multipart(&viewer, "a.txt", b"x")).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.call(Method::DELETE, &format!("/api/files/{id}"), Some(&outsider), None).await.status, StatusCode::NOT_FOUND);

    // Size limit (1 MB in tests).
    let big = vec![b'a'; 1024 * 1024 + 10];
    let r = t.send(multipart(&member, "big.bin", &big)).await;
    assert!(r.status == StatusCode::PAYLOAD_TOO_LARGE || r.status == StatusCode::BAD_REQUEST, "{}", r.status);

    assert_eq!(t.call(Method::DELETE, &format!("/api/files/{id}"), Some(&member), None).await.status, StatusCode::OK);
    assert_eq!(t.get(&format!("/api/files/{id}/content"), &member).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn dbmr_discover_and_query_stay_tenant_scoped() {
    let t = setup(Opts::default()).await;
    let (a, _, _) = t.register("disc-a").await;
    let (b, _, _) = t.register("disc-b").await;
    let r = t.post("/api/jobs", Some(&a), json!({ "job_type": "echo", "payload": {} })).await;
    assert!(r.status.is_success(), "{:?}", r.body);

    let discover = Method::from_bytes(b"DISCOVER").unwrap();
    let query = Method::from_bytes(b"QUERY").unwrap();

    // Column list is available to a reader.
    let cols = t.call(discover.clone(), "/api/audit", Some(&b), None).await;
    assert_eq!(cols.status, StatusCode::OK, "{:?}", cols.body);
    assert!(cols.body["columns"].as_array().is_some_and(|c| !c.is_empty()));

    // Distinct values never include another tenant's rows.
    let vals = t.call(discover, "/api/audit?column=action&q=JOB_", Some(&b), None).await;
    assert_eq!(vals.status, StatusCode::OK, "{:?}", vals.body);
    assert!(!vals.body.to_string().contains("JOB_ENQUEUE"), "{:?}", vals.body);

    // QUERY (filter body) is scoped the same way as GET.
    let q = t.call(query, "/api/audit", Some(&b), Some(json!({}))).await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    assert_eq!(q.body["data"].as_array().unwrap().len(), 2);

    // dbmr 0.0.4: POST + X-HTTP-Method-Override: DISCOVER (for proxies that reject custom
    // methods, e.g. the Vite dev server) is the same scoped call.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/audit?column=action&q=JOB_")
        .header(header::AUTHORIZATION, format!("Bearer {b}"))
        .header("x-http-method-override", "DISCOVER")
        .body(Body::empty())
        .unwrap();
    let o = t.send(req).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    assert_eq!(o.body["column"], "action");
    assert!(!o.body.to_string().contains("JOB_ENQUEUE"), "{:?}", o.body);

    // Unauthenticated discovery is refused.
    let anon = t.call(Method::from_bytes(b"DISCOVER").unwrap(), "/api/audit", None, None).await;
    assert_eq!(anon.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn api_404_returns_json() {
    let t = setup(Opts::default()).await;
    let api_404 = t.call(Method::GET, "/api/does-not-exist", None, None).await;
    assert_eq!(api_404.status, StatusCode::NOT_FOUND);
    assert_eq!(api_404.body["message"], "Not Found");
    assert_eq!(api_404.body["path"], "/api/does-not-exist");
}

#[tokio::test]
async fn superadmin_registers_external_providers() {
    let root_email = uniq("root");
    let t = setup(Opts {
        superadmins: vec![root_email.clone()],
        ..Default::default()
    })
    .await;

    // By default, no external OAuth/SAML providers are enabled.
    let pub_initial = t.call(Method::GET, "/api/auth/providers", None, None).await;
    assert_eq!(pub_initial.status, StatusCode::OK);
    let ids: Vec<&str> = pub_initial.body["providers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(ids, vec!["email_password"]);

    let (regular, _, _) = t.register("regular-idp").await;
    assert_eq!(t.get("/api/auth/admin/providers", &regular).await.status, StatusCode::FORBIDDEN);

    let r = t
        .post(
            "/api/auth/register",
            None,
            json!({ "email": root_email, "password": "correct-horse-battery", "tenant_name": "Root" }),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let root_tok = r.body["token"].as_str().unwrap().to_string();
    t.promote_verified_superadmin(&root_email).await;

    // Superadmin registers Okta OIDC.
    let okta = t
        .post(
            "/api/auth/admin/providers",
            Some(&root_tok),
            json!({
                "provider_id": "okta-prod",
                "name": "Okta SSO",
                "kind": "okta",
                "enabled": true,
                "client_id": "cid-123",
                "client_secret": "sec-456",
                "auth_url": "https://acme.okta.com/oauth2/v1/authorize",
                "token_url": "https://acme.okta.com/oauth2/v1/token"
            }),
        )
        .await;
    assert_eq!(okta.status, StatusCode::CREATED, "{:?}", okta.body);

    let pub_after = t.call(Method::GET, "/api/auth/providers", None, None).await;
    assert!(pub_after.body["providers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == "okta-prod" && p["name"] == "Okta SSO"));

    let callback = t.router.clone().oneshot(
        Request::post("/api/auth/oauth/okta-prod/callback")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::COOKIE, format!("sprr_session={root_tok}"))
            .body(Body::from("code=unused&state=missing-browser-proof")).unwrap(),
    ).await.unwrap();
    assert_eq!(callback.status(), StatusCode::UNAUTHORIZED);

    // Disabling hides it from /api/auth/providers
    assert_eq!(
        t.call(Method::PATCH, "/api/auth/admin/providers/okta-prod", Some(&root_tok), Some(json!({ "enabled": false })))
            .await
            .status,
        StatusCode::OK
    );
    let pub_disabled = t.call(Method::GET, "/api/auth/providers", None, None).await;
    assert!(!pub_disabled.body["providers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == "okta-prod"));

    assert_eq!(
        t.call(Method::DELETE, "/api/auth/admin/providers/okta-prod", Some(&root_tok), None)
            .await
            .status,
        StatusCode::OK
    );

    // Superadmin disables self-registration (serialize against parallel register() calls).
    {
        let _self_reg_guard = SELF_REG_LOCK.write().await;
        assert_eq!(
            t.call(Method::PATCH, "/api/auth/admin/settings", Some(&root_tok), Some(json!({ "allow_self_registration": false })))
                .await
                .status,
            StatusCode::OK
        );
        assert_eq!(t.call(Method::GET, "/api/auth/providers", None, None).await.body["allow_self_registration"], false);
        assert_eq!(
            t.post("/api/auth/register", None, json!({ "email": "blocked@example.com", "password": "correct-horse-battery" }))
                .await
                .status,
            StatusCode::FORBIDDEN
        );
        let magic = t.post("/api/auth/email/magic-link", None, json!({ "email": "blocked@example.com" })).await;
        assert_eq!(
            t.post("/api/auth/email/verify", None, json!({ "email": "blocked@example.com", "code": magic.body["dev_code"] })).await.status,
            StatusCode::FORBIDDEN,
        );
        assert_eq!(
            t.call(Method::PATCH, "/api/auth/admin/settings", Some(&root_tok), Some(json!({ "allow_self_registration": true })))
                .await
                .status,
            StatusCode::OK
        );
    }
    let audit = t.app.db.query(
        "SELECT action, details FROM platform_auth_audit WHERE resource_id = ? ORDER BY platform_auth_audit_id",
        &[dbmr::DbValue::from("okta-prod")],
    ).await.unwrap();
    let audit = audit.iter().map(dbmr::core::types::row_to_json).collect::<Vec<_>>();
    assert_eq!(audit[0]["action"], "AUTH_PROVIDER_CREATE");
    assert_eq!(audit[1]["action"], "AUTH_PROVIDER_TOGGLE");
    assert_eq!(audit[2]["action"], "AUTH_PROVIDER_DELETE");
    assert!(!audit.iter().any(|event| event.to_string().contains("sec-456")));
}
