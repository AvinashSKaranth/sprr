use std::sync::Arc;
use axum::{
    body::Body,
    extract::Extension,
    http::{header, Request, StatusCode},
    middleware::{from_fn, from_fn_with_state},
    Router,
};
use dbmr::adapters::SqliteAdapter;
use dbmr::DatabaseAdapter;
use dbmr::http::{health_router, openapi, openapi_route, RouterOptions};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

#[path = "../src/config.rs"]
pub mod config;
#[path = "../src/db/migrations.rs"]
pub mod migrations;
#[path = "../src/middleware/mod.rs"]
pub mod middleware;
#[path = "../src/session/mod.rs"]
pub mod session;
#[path = "../src/modules/mod.rs"]
pub mod modules;

use middleware::{
    rate_limit_middleware, security_headers_middleware, RateLimitConfig, RateLimiter,
    SecurityHeadersConfig,
};
use modules::{
    audit::{audit_router, build_audit_model},
    auth::{auth_router, build_user_model, providers::AuthProvidersConfig, AuthState},
    health::{health_api_router, metrics_middleware, HealthState, MetricsRegistry},
    items::{build_item_model_with_jobs, items_router},
    jobs::{build_job_model, jobs_router, process_due_jobs_once},
    tenants::{
        build_invite_model, build_membership_model, build_tenant_model, tenants_router,
        TenantModuleState,
    },
};
use session::{
    auth_middleware,
    cookie::CookieSessionStore,
    markers::{AuthMarkerStore, MemoryMarkerStore},
    SessionStore,
};

async fn setup_test_app() -> Router {
    setup_test_app_with_limiter(RateLimiter::new(100, 60)).await
}

async fn setup_test_app_with_limiter(rate_limiter: RateLimiter) -> Router {
    let db: Arc<dyn dbmr::DatabaseAdapter> = if std::env::var("DATABASE_TYPE").as_deref() == Ok("postgres") {
        let db_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://postgres:postgrespassword@localhost:5433/sprr_test".to_string());
        let adapter = dbmr::adapters::PostgresAdapter::connect(&db_url)
            .await
            .expect("Failed to connect to test Postgres db on tmpfs");
        migrations::run_postgres_migrations(adapter.as_ref())
            .await
            .expect("Failed to run postgres migrations");
        adapter
    } else {
        let adapter = SqliteAdapter::connect("sqlite::memory:")
            .await
            .expect("Failed to create in-memory sqlite db");
        adapter.query("PRAGMA foreign_keys = ON;", &[]).await.expect("fk pragma");
        migrations::run_sqlite_migrations(adapter.as_ref())
            .await
            .expect("Failed to run sqlite migrations");
        adapter
    };

    // Use iron-session-style encrypted cookie store & separate marker store
    let session_store: Arc<dyn SessionStore> = Arc::new(CookieSessionStore::new(
        "test-cookie-secret-at-least-32-bytes-long",
    ));
    let marker_store: Arc<dyn AuthMarkerStore> = Arc::new(MemoryMarkerStore::new());

    // Models
    let users = build_user_model(db.clone()).expect("users model");
    let tenants = build_tenant_model(db.clone()).expect("tenants model");
    let memberships = build_membership_model(db.clone()).expect("memberships model");
    let invites = build_invite_model(db.clone()).expect("invites model");
    let audit = build_audit_model(db.clone()).expect("audit model");
    let jobs = build_job_model(db.clone()).expect("jobs model");
    let items = build_item_model_with_jobs(db.clone(), Some(jobs.clone())).expect("items model");

    // OpenAPI spec
    let opts = RouterOptions::default();
    let audit_opts = RouterOptions::read_only();
    let spec = openapi(
        "Test API",
        "1.0.0",
        &[
            ("/api/items", &items, &opts),
            ("/api/tenants", &tenants, &opts),
            ("/api/jobs", &jobs, &audit_opts),
            ("/api/audit", &audit, &audit_opts),
        ],
    );

    // Routers
    let auth_state = AuthState {
        users: users.clone(),
        tenants: tenants.clone(),
        memberships: memberships.clone(),
        invites: invites.clone(),
        audit: audit.clone(),
        session_store: session_store.clone(),
        marker_store,
        providers: AuthProvidersConfig::from_env(),
        is_development: false,
    };

    let items_rt = items_router(items);
    let tenants_rt = tenants_router(TenantModuleState {
        tenants,
        users: users.clone(),
        memberships,
        invites,
        audit: audit.clone(),
        session_store: session_store.clone(),
        is_development: false,
    });
    let jobs_rt = jobs_router(jobs.clone(), audit.clone());
    let audit_rt = audit_router(audit);

    let metrics = MetricsRegistry::new();
    let health_state = HealthState {
        jobs,
        metrics: metrics.clone(),
        database_type: if std::env::var("DATABASE_TYPE").as_deref() == Ok("postgres") {
            "postgres".to_string()
        } else {
            "sqlite".to_string()
        },
        session_store_type: "cookie".to_string(),
    };

    Router::new()
        .nest("/health", health_router(db.clone()))
        .nest("/api/health", health_api_router(health_state))
        .nest("/openapi.json", openapi_route(spec))
        .nest("/api/auth", auth_router(auth_state))
        .nest("/api/items", items_rt)
        .nest("/api/tenants", tenants_rt)
        .nest("/api/jobs", jobs_rt)
        .nest("/api/audit", audit_rt)
        .layer(from_fn(auth_middleware))
        .layer(Extension(users))
        .layer(Extension(session_store))
        .layer(from_fn_with_state(
            RateLimitConfig {
                limiter: rate_limiter,
                trusted_proxy: false,
            },
            rate_limit_middleware,
        ))
        .layer(from_fn_with_state(metrics, metrics_middleware))
        .layer(from_fn_with_state(
            SecurityHeadersConfig {
                is_development: false,
            },
            security_headers_middleware,
        ))
}

async fn response_json(body: Body) -> Value {
    let bytes = body.collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn test_health_check() {
    let app = setup_test_app().await;

    let res = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = response_json(res.into_body()).await;
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn test_security_headers() {
    let app = setup_test_app().await;

    let res = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let headers = res.headers();
    assert!(headers.get("strict-transport-security").is_some());
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(headers.get("referrer-policy").unwrap(), "strict-origin-when-cross-origin");
    assert!(headers.get("content-security-policy").is_some());
    assert!(headers.get("permissions-policy").is_some());
}

#[tokio::test]
async fn test_openapi_spec() {
    let app = setup_test_app().await;

    let res = app
        .oneshot(
            Request::builder()
                .uri("/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = response_json(res.into_body()).await;
    assert_eq!(body["openapi"], "3.1.0");
    assert!(body["paths"]["/api/items"].is_object());
    assert!(body["paths"]["/api/tenants"].is_object());
    assert!(body["paths"]["/api/audit"].is_object());
}

#[tokio::test]
async fn test_rate_limiter() {
    // Configure rate limiter with small limit (5 requests per 60 seconds)
    let limiter = RateLimiter::new(5, 60);
    let app = setup_test_app_with_limiter(limiter).await;

    // Send 5 requests within limit
    for _ in 0..5 {
        let req = Request::builder()
            .uri("/health")
            .header(header::AUTHORIZATION, "Bearer test-limiter-token")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    // The 6th request must be rejected with 429 Too Many Requests
    let blocked_req = Request::builder()
        .uri("/health")
        .header(header::AUTHORIZATION, "Bearer test-limiter-token")
        .body(Body::empty())
        .unwrap();
    let blocked_res = app.clone().oneshot(blocked_req).await.unwrap();
    assert_eq!(blocked_res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked_res.headers().get(header::RETRY_AFTER).is_some());

    let body = response_json(blocked_res.into_body()).await;
    assert!(body["message"].as_str().unwrap().contains("Rate limit exceeded"));
}

#[tokio::test]
async fn test_tenant_management_and_switch() {
    let app = setup_test_app().await;

    // 1. Register Alice in Tenant A
    let reg_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "alice_switch@tenant-a.com",
                "password": "password123",
                "tenant_id": "tenant-a",
                "tenant_name": "Tenant Alpha",
                "role": "admin"
            })
            .to_string(),
        ))
        .unwrap();
    let reg_res = app.clone().oneshot(reg_req).await.unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let token = response_json(reg_res.into_body()).await["token"].as_str().unwrap().to_string();

    // 2. Create Tenant Charlie
    let create_t_req = Request::builder()
        .method("POST")
        .uri("/api/tenants")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token))
        .body(Body::from(
            json!({
                "tenant_id": "tenant-c",
                "name": "Tenant Charlie Workspace",
                "status": "active"
            })
            .to_string(),
        ))
        .unwrap();
    let create_t_res = app.clone().oneshot(create_t_req).await.unwrap();
    assert_eq!(create_t_res.status(), StatusCode::OK);
    let created_t = response_json(create_t_res.into_body()).await;
    assert_eq!(created_t["tenant_id"], "tenant-c");

    // 3. Switch active workspace to Tenant Charlie
    let switch_req = Request::builder()
        .method("POST")
        .uri("/api/tenants/switch")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token))
        .body(Body::from(json!({ "tenant_id": "tenant-c" }).to_string()))
        .unwrap();
    let switch_res = app.clone().oneshot(switch_req).await.unwrap();
    assert_eq!(switch_res.status(), StatusCode::OK);
    let switch_body = response_json(switch_res.into_body()).await;
    assert_eq!(switch_body["tenant_id"], "tenant-c");
    let switched_token = switch_body["token"].as_str().unwrap().to_string();

    // 4. Verify /api/auth/me now reflects tenant-c
    let me_req = Request::builder()
        .method("GET")
        .uri("/api/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {}", switched_token))
        .body(Body::empty())
        .unwrap();
    let me_res = app.clone().oneshot(me_req).await.unwrap();
    assert_eq!(me_res.status(), StatusCode::OK);
    let me_body = response_json(me_res.into_body()).await;
    assert_eq!(me_body["user"]["tenant_id"], "tenant-c");

    // 5. Bad Case: Switch to non-existent tenant returns 404
    let bad_switch = Request::builder()
        .method("POST")
        .uri("/api/tenants/switch")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", switched_token))
        .body(Body::from(json!({ "tenant_id": "non-existent-tenant" }).to_string()))
        .unwrap();
    let bad_switch_res = app.clone().oneshot(bad_switch).await.unwrap();
    assert_eq!(bad_switch_res.status(), StatusCode::NOT_FOUND);

    // 6. Security Check: Another user cannot switch into tenant-c without membership (403 Forbidden)
    let bob_reg = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "email": "bob_outsider@x.com", "password": "password123" }).to_string()))
        .unwrap();
    let bob_token = response_json(app.clone().oneshot(bob_reg).await.unwrap().into_body())
        .await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let unauth_switch = Request::builder()
        .method("POST")
        .uri("/api/tenants/switch")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", bob_token))
        .body(Body::from(json!({ "tenant_id": "tenant-c" }).to_string()))
        .unwrap();
    let unauth_switch_res = app.clone().oneshot(unauth_switch).await.unwrap();
    assert_eq!(unauth_switch_res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_auth_and_scoped_items_crud() {
    let app = setup_test_app().await;

    // 1. Register User in Tenant A
    let reg_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "alice@tenant-a.com",
                "password": "password123",
                "tenant_id": "tenant-a",
                "tenant_name": "Tenant Alpha",
                "role": "manager"
            })
            .to_string(),
        ))
        .unwrap();

    let reg_res = app.clone().oneshot(reg_req).await.unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let reg_body = response_json(reg_res.into_body()).await;
    let token_a = reg_body["token"].as_str().unwrap().to_string();
    let tenant_a_id = reg_body["user"]["tenant_id"].as_str().unwrap().to_string();
    assert!(!token_a.is_empty());
    // Client-supplied tenant_id/role on register are ignored; user gets own tenant + admin
    assert_ne!(tenant_a_id, "tenant-a");
    assert_eq!(reg_body["user"]["role"], "admin");

    // 2. Register User in Tenant B
    let reg_b_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "bob@tenant-b.com",
                "password": "password123",
                "tenant_name": "Tenant Beta"
            })
            .to_string(),
        ))
        .unwrap();

    let reg_b_res = app.clone().oneshot(reg_b_req).await.unwrap();
    assert_eq!(reg_b_res.status(), StatusCode::CREATED);
    let reg_b_body = response_json(reg_b_res.into_body()).await;
    let token_b = reg_b_body["token"].as_str().unwrap().to_string();

    // 3. Invite a Viewer into Tenant A and accept the invite
    let inv_v_req = Request::builder()
        .method("POST")
        .uri("/api/tenants/invite")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::from(json!({ "email": "viewer@tenant-a.com", "role": "viewer" }).to_string()))
        .unwrap();
    let inv_v_res = app.clone().oneshot(inv_v_req).await.unwrap();
    assert_eq!(inv_v_res.status(), StatusCode::CREATED);
    let invite_token = response_json(inv_v_res.into_body()).await["invite_token"]
        .as_str()
        .unwrap()
        .to_string();

    let acc_v_req = Request::builder()
        .method("POST")
        .uri("/api/auth/invites/accept")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "token": invite_token, "password": "password123" }).to_string()))
        .unwrap();
    let acc_v_res = app.clone().oneshot(acc_v_req).await.unwrap();
    assert_eq!(acc_v_res.status(), StatusCode::OK);
    let token_v = response_json(acc_v_res.into_body()).await["token"].as_str().unwrap().to_string();

    // 4. /api/auth/me check for Tenant A
    let me_req = Request::builder()
        .method("GET")
        .uri("/api/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::empty())
        .unwrap();
    let me_res = app.clone().oneshot(me_req).await.unwrap();
    assert_eq!(me_res.status(), StatusCode::OK);
    let me_body = response_json(me_res.into_body()).await;
    assert_eq!(me_body["user"]["tenant_id"], tenant_a_id);

    // 5. Create an item as Tenant A Admin (Good Case)
    let create_item_req = Request::builder()
        .method("POST")
        .uri("/api/items")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::from(
            json!({
                "title": "Item Alpha 1",
                "description": "First secret item for Tenant A",
                "status": "in_progress"
            })
            .to_string(),
        ))
        .unwrap();

    let create_res = app.clone().oneshot(create_item_req).await.unwrap();
    assert_eq!(create_res.status(), StatusCode::OK);
    let item_a = response_json(create_res.into_body()).await;
    let item_id = item_a["item_id"].as_i64().unwrap();
    assert_eq!(item_a["tenant_id"], tenant_a_id);
    assert_eq!(item_a["version"], 1);

    // 6. RBAC Check: Viewer role in Tenant A attempts to create item -> MUST BE 403 Forbidden
    let viewer_write_req = Request::builder()
        .method("POST")
        .uri("/api/items")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_v))
        .body(Body::from(json!({ "title": "Illegal viewer item" }).to_string()))
        .unwrap();
    let viewer_write_res = app.clone().oneshot(viewer_write_req).await.unwrap();
    assert_eq!(viewer_write_res.status(), StatusCode::FORBIDDEN);

    // 7. Tenant B queries /api/items -> MUST NOT SEE Tenant A's item (Row Scope Isolation)
    let list_b_req = Request::builder()
        .method("GET")
        .uri("/api/items")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_b))
        .body(Body::empty())
        .unwrap();
    let list_b_res = app.clone().oneshot(list_b_req).await.unwrap();
    assert_eq!(list_b_res.status(), StatusCode::OK);
    let list_b_body = response_json(list_b_res.into_body()).await;
    assert_eq!(list_b_body["count"], 0);

    // 8. Tenant B tries to get Tenant A's item by id -> MUST BE 404 Not Found
    let get_foreign_req = Request::builder()
        .method("GET")
        .uri(format!("/api/items/{}", item_id))
        .header(header::AUTHORIZATION, format!("Bearer {}", token_b))
        .body(Body::empty())
        .unwrap();
    let get_foreign_res = app.clone().oneshot(get_foreign_req).await.unwrap();
    assert_eq!(get_foreign_res.status(), StatusCode::NOT_FOUND);

    // 9. Tenant A gets their item -> gets ETag: "1"
    let get_item_req = Request::builder()
        .method("GET")
        .uri(format!("/api/items/{}", item_id))
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::empty())
        .unwrap();
    let get_res = app.clone().oneshot(get_item_req).await.unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let etag = get_res
        .headers()
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(etag, "\"1\"");

    // 10. Optimistic locking: update with If-Match: "1" succeeds, bumps version to 2
    let update_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/items/{}", item_id))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .header(header::IF_MATCH, "\"1\"")
        .body(Body::from(json!({ "title": "Updated Item Alpha" }).to_string()))
        .unwrap();
    let update_res = app.clone().oneshot(update_req).await.unwrap();
    assert_eq!(update_res.status(), StatusCode::OK);
    let updated_item = response_json(update_res.into_body()).await;
    assert_eq!(updated_item["version"], 2);

    // 11. Stale update with If-Match: "1" returns 409 Conflict (Bad Case)
    let stale_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/items/{}", item_id))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .header(header::IF_MATCH, "\"1\"")
        .body(Body::from(json!({ "title": "Conflicting edit" }).to_string()))
        .unwrap();
    let stale_res = app.clone().oneshot(stale_req).await.unwrap();
    assert_eq!(stale_res.status(), StatusCode::CONFLICT);

    // 12. Soft-delete item
    let delete_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/items/{}", item_id))
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::empty())
        .unwrap();
    let delete_res = app.clone().oneshot(delete_req).await.unwrap();
    assert_eq!(delete_res.status(), StatusCode::OK);

    // 13. Read after soft-delete returns 404
    let post_delete_req = Request::builder()
        .method("GET")
        .uri(format!("/api/items/{}", item_id))
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::empty())
        .unwrap();
    let post_delete_res = app.clone().oneshot(post_delete_req).await.unwrap();
    assert_eq!(post_delete_res.status(), StatusCode::NOT_FOUND);

    // 14. ALCOA+ Audit Trail: Manager A can query /api/audit
    let audit_req = Request::builder()
        .method("GET")
        .uri("/api/audit")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_a))
        .body(Body::empty())
        .unwrap();
    let audit_res = app.clone().oneshot(audit_req).await.unwrap();
    assert_eq!(audit_res.status(), StatusCode::OK);
    let audit_body = response_json(audit_res.into_body()).await;
    assert!(audit_body["count"].as_i64().unwrap() >= 2);

    // 15. Viewer attempts to access /api/audit -> 403 Forbidden (RBAC)
    let audit_v_req = Request::builder()
        .method("GET")
        .uri("/api/audit")
        .header(header::AUTHORIZATION, format!("Bearer {}", token_v))
        .body(Body::empty())
        .unwrap();
    let audit_v_res = app.clone().oneshot(audit_v_req).await.unwrap();
    assert_eq!(audit_v_res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_magic_code_marker_isolation_and_rate_limit_ignores_auth_header() {
    // 1. Verify changing Authorization header does NOT bypass rate limit
    let limiter = RateLimiter::new(3, 60);
    let app = setup_test_app_with_limiter(limiter).await;
    for i in 0..3 {
        let req = Request::builder()
            .uri("/health")
            .header(header::AUTHORIZATION, format!("Bearer random-token-{i}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(req).await.unwrap().status(), StatusCode::OK);
    }
    let blocked = Request::builder()
        .uri("/health")
        .header(header::AUTHORIZATION, "Bearer another-random-token")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(blocked).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    // 2. Verify magic:* marker string cannot be used as a Bearer session token
    let app2 = setup_test_app().await;
    let fake_magic = Request::builder()
        .uri("/api/auth/me")
        .header(header::AUTHORIZATION, "Bearer magic:victim@x.com:123456")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app2.oneshot(fake_magic).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn test_password_change_and_tenant_invite() {
    let app = setup_test_app().await;

    let reg_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "admin-sec@example.com",
                "password": "password123",
                "role": "admin",
                "tenant_name": "Sec Corp"
            })
            .to_string(),
        ))
        .unwrap();
    let reg_res = app.clone().oneshot(reg_req).await.unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let reg_body = response_json(reg_res.into_body()).await;
    let token = reg_body["token"].as_str().unwrap().to_string();

    // Change password
    let pw_req = Request::builder()
        .method("POST")
        .uri("/api/auth/password")
        .header(header::AUTHORIZATION, format!("Bearer {}", token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "current_password": "password123",
                "new_password": "newpassword456"
            })
            .to_string(),
        ))
        .unwrap();
    let pw_res = app.clone().oneshot(pw_req).await.unwrap();
    assert_eq!(pw_res.status(), StatusCode::OK);
    let pw_body = response_json(pw_res.into_body()).await;
    let new_token = pw_body["token"].as_str().unwrap().to_string();

    // Old session token must be invalidated by session_version bump
    let old_me_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/me")
                .header(header::AUTHORIZATION, format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(old_me_res.status(), StatusCode::UNAUTHORIZED);

    // Login with new password succeeds
    let login_req = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "admin-sec@example.com",
                "password": "newpassword456"
            })
            .to_string(),
        ))
        .unwrap();
    let login_res = app.clone().oneshot(login_req).await.unwrap();
    assert_eq!(login_res.status(), StatusCode::OK);

    // Invite member to tenant (token-based; admin does NOT set invitee password)
    let inv_req = Request::builder()
        .method("POST")
        .uri("/api/tenants/invite")
        .header(header::AUTHORIZATION, format!("Bearer {}", new_token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": "invited@example.com",
                "role": "user"
            })
            .to_string(),
        ))
        .unwrap();
    let inv_res = app.clone().oneshot(inv_req).await.unwrap();
    assert_eq!(inv_res.status(), StatusCode::CREATED);
    let invite_token = response_json(inv_res.into_body()).await["invite_token"]
        .as_str()
        .unwrap()
        .to_string();

    // Invitee accepts invite and sets their own password
    let accept_req = Request::builder()
        .method("POST")
        .uri("/api/auth/invites/accept")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "token": invite_token,
                "password": "memberpass123"
            })
            .to_string(),
        ))
        .unwrap();
    let accept_res = app.clone().oneshot(accept_req).await.unwrap();
    assert_eq!(accept_res.status(), StatusCode::OK);

    // List members returns both admin and invited user
    let mem_req = Request::builder()
        .method("GET")
        .uri("/api/tenants/members")
        .header(header::AUTHORIZATION, format!("Bearer {}", new_token))
        .body(Body::empty())
        .unwrap();
    let mem_res = app.clone().oneshot(mem_req).await.unwrap();
    assert_eq!(mem_res.status(), StatusCode::OK);
    let mem_body = response_json(mem_res.into_body()).await;
    assert_eq!(mem_body["count"].as_i64().unwrap(), 2);
}

#[tokio::test]
async fn test_async_jobs_retry_wait_and_completion() {
    let db: Arc<dyn dbmr::DatabaseAdapter> = if std::env::var("DATABASE_TYPE").as_deref() == Ok("postgres") {
        let db_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://postgres:postgrespassword@localhost:5433/sprr_test".to_string());
        let adapter = dbmr::adapters::PostgresAdapter::connect(&db_url)
            .await
            .expect("postgres connect");
        migrations::run_postgres_migrations(adapter.as_ref()).await.expect("migrations");
        adapter
    } else {
        let adapter = SqliteAdapter::connect("sqlite::memory:").await.expect("sqlite");
        migrations::run_sqlite_migrations(adapter.as_ref()).await.expect("migrations");
        adapter
    };

    let session_store: Arc<dyn SessionStore> = Arc::new(CookieSessionStore::new(
        "test-cookie-secret-at-least-32-bytes-long",
    ));
    let marker_store: Arc<dyn AuthMarkerStore> = Arc::new(MemoryMarkerStore::new());
    let users = build_user_model(db.clone()).unwrap();
    let tenants = build_tenant_model(db.clone()).unwrap();
    let memberships = build_membership_model(db.clone()).unwrap();
    let invites = build_invite_model(db.clone()).unwrap();
    let audit = build_audit_model(db.clone()).unwrap();
    let jobs = build_job_model(db.clone()).unwrap();
    let items = build_item_model_with_jobs(db.clone(), Some(jobs.clone())).unwrap();

    let auth_state = AuthState {
        users: users.clone(),
        tenants: tenants.clone(),
        memberships,
        invites,
        audit: audit.clone(),
        session_store: session_store.clone(),
        marker_store,
        providers: AuthProvidersConfig::from_env(),
        is_development: false,
    };

    let app = Router::new()
        .nest("/api/auth", auth_router(auth_state))
        .nest("/api/jobs", jobs_router(jobs.clone(), audit.clone()))
        .layer(from_fn(auth_middleware))
        .layer(Extension(users))
        .layer(Extension(session_store));

    // Register user
    let reg_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"email": "jobuser@example.com", "password": "password123", "tenant_name": "Jobs Corp"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let token = response_json(reg_res.into_body()).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // 1. Enqueue a job that waits once AND fails on attempt 0 before succeeding on attempt 1
    let enq_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/jobs")
                .header(header::AUTHORIZATION, format!("Bearer {}", token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "job_type": "process_item",
                        "payload": { "wait_secs": 30, "fail_until_attempt": 1 },
                        "max_attempts": 3
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(enq_res.status(), StatusCode::CREATED);
    let job_id = response_json(enq_res.into_body()).await["job_id"].as_i64().unwrap();

    // Tick 1: Transitions to "waiting" with step_1_validated checkpointed
    process_due_jobs_once(&jobs, &items, &audit).await.unwrap();
    let get1 = response_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/jobs/{}", job_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .into_body(),
    )
    .await;
    assert_eq!(get1["status"], "waiting");
    assert_eq!(get1["attempts"], 0);

    // Resume waiting job immediately
    let res_wake = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/jobs/{}/resume", job_id))
                .header(header::AUTHORIZATION, format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_wake.status(), StatusCode::OK);

    // Tick 2: Fails at step 2 -> schedules retry (attempts = 1, status = "pending", step_1 preserved)
    process_due_jobs_once(&jobs, &items, &audit).await.unwrap();
    let get2 = response_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/jobs/{}", job_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .into_body(),
    )
    .await;
    assert_eq!(get2["status"], "pending");
    assert_eq!(get2["attempts"], 1);

    // Tick 3: Succeeds on retry (attempts == 1 >= fail_until_attempt) -> "completed"
    process_due_jobs_once(&jobs, &items, &audit).await.unwrap();
    let get3 = response_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/jobs/{}", job_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .into_body(),
    )
    .await;
    assert_eq!(get3["status"], "completed");
}

#[tokio::test]
async fn test_api_health_and_prometheus_metrics() {
    let app = setup_test_app().await;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = response_json(res.into_body()).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["database"]["status"], "up");
    assert_eq!(body["apis"]["jobs"], "up");
    assert!(body["jobs"]["total"].is_number());
    assert!(body["prometheus"]["raw"]
        .as_str()
        .unwrap()
        .contains("sprr_database_up"));

    let prom_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/health/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prom_res.status(), StatusCode::OK);
    let prom_bytes = prom_res.into_body().collect().await.unwrap().to_bytes();
    let prom_text = String::from_utf8(prom_bytes.to_vec()).unwrap();
    assert!(prom_text.contains("sprr_http_requests_total"));
    assert!(prom_text.contains("sprr_jobs_count"));
}

#[tokio::test]
async fn test_auth_providers_discovery_and_oauth_url() {
    let db = SqliteAdapter::connect("sqlite::memory:").await.unwrap();
    migrations::run_sqlite_migrations(db.as_ref()).await.unwrap();
    let session_store: Arc<dyn SessionStore> = Arc::new(CookieSessionStore::new(
        "test-cookie-secret-at-least-32-bytes-long",
    ));
    let marker_store: Arc<dyn AuthMarkerStore> = Arc::new(MemoryMarkerStore::new());
    let users = build_user_model(db.clone()).unwrap();
    let tenants = build_tenant_model(db.clone()).unwrap();
    let memberships = build_membership_model(db.clone()).unwrap();
    let invites = build_invite_model(db.clone()).unwrap();
    let audit = build_audit_model(db.clone()).unwrap();

    let mut providers = AuthProvidersConfig::from_env();
    providers.oauth.insert(
        "github".to_string(),
        modules::auth::providers::OAuthProviderConfig {
            id: "github",
            display_name: "GitHub",
            client_id: "gh-client-123".to_string(),
            client_secret: "gh-secret-456".to_string(),
            auth_url: "https://github.com/login/oauth/authorize".to_string(),
            token_url: "https://github.com/login/oauth/access_token".to_string(),
            userinfo_url: "https://api.github.com/user".to_string(),
            scopes: "read:user user:email",
            redirect_uri: "http://localhost:5173/api/auth/oauth/github/callback".to_string(),
            response_mode_form_post: false,
        },
    );

    let app = Router::new()
        .nest(
            "/api/auth",
            auth_router(AuthState {
                users,
                tenants,
                memberships,
                invites,
                audit,
                session_store,
                marker_store,
                providers,
                is_development: false,
            }),
        );

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/providers")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = response_json(res.into_body()).await;
    let ids: Vec<&str> = body["providers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"email_password"));
    assert!(ids.contains(&"github"));
    assert!(!ids.contains(&"google"));

    // OAuth URL generation for enabled provider
    let oauth_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/oauth/github?mode=json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oauth_res.status(), StatusCode::OK);
    let oauth_body = response_json(oauth_res.into_body()).await;
    let auth_url = oauth_body["url"].as_str().unwrap();
    assert!(auth_url.starts_with("https://github.com/login/oauth/authorize?client_id=gh-client-123"));

    // Disabled provider returns 404
    let disabled_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/oauth/google")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disabled_res.status(), StatusCode::NOT_FOUND);
}
