//! SPRR backend as a library: `main.rs`, the `migrate` binary and integration tests all
//! build the same app through [`build_app`].
use std::sync::Arc;

use axum::{
    extract::State,
    http::{header, HeaderName, HeaderValue, Method, Request, StatusCode},
    middleware::from_fn_with_state,
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use dbmr::http::{health_router, openapi as dbmr_openapi, openapi_route, RouterOptions};
use dbmr::DbValue;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tower_http::cors::{self, AllowOrigin, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnResponse, TraceLayer};

pub mod authz;
pub mod cache;
pub mod config;
pub mod db;
pub mod middleware;
pub mod openapi;
pub mod telemetry;
pub mod modules;
pub mod util;

use authz::{principal_middleware, AuthzState};
use config::Config;
use db::Db;
use middleware::{
    rate_limit_middleware, security_headers_middleware, RateLimitConfig, RateLimiter,
    SecurityHeadersConfig,
};
use modules::{
    api_keys::{api_keys_router, ApiKeyState},
    audit::{audit_router, build_audit_model},
    files::{build_file_model, build_store, files_router, FileApi},
    auth::{auth_router, mfa::SecretBox, providers::AuthProvidersConfig, AuthState},
    health::{health_api_router, metrics_middleware, prometheus_metrics_handler, HealthState, MetricsRegistry},
    jobs::{build_job_model, handlers, jobs_router, runner::{JobRegistry, JobRunner}, JobApi},
    rbac::{rbac_router, RbacState},
    tenants::{tenants_router, TenantModuleState},
};
// gen:crud use

pub struct App {
    pub router: Router,
    pub db: Db,
    /// Drive with `runner.tick()` in tests (no background workers there).
    pub runner: JobRunner,
    pub shutdown: watch::Sender<bool>,
    pub worker: Option<JoinHandle<()>>,
}

pub struct AppOptions {
    /// Background job worker loops (0 = none). Env JOB_WORKERS, default 2.
    pub job_workers: usize,
    pub job_registry: JobRegistry,
    /// Requests per minute per client: (all routes, /api/auth).
    pub rate_limits: (usize, usize),
    pub providers: AuthProvidersConfig,
}

impl AppOptions {
    pub fn from_env() -> Self {
        Self {
            job_workers: std::env::var("JOB_WORKERS").ok().and_then(|v| v.parse().ok()).unwrap_or(2),
            job_registry: handlers::registry(),
            // Per client per minute. Raise RATE_LIMIT_GLOBAL / RATE_LIMIT_AUTH where one address
            // legitimately sends everything (the E2E run, a trusted gateway).
            rate_limits: (
                std::env::var("RATE_LIMIT_GLOBAL").ok().and_then(|v| v.parse().ok()).unwrap_or(100),
                std::env::var("RATE_LIMIT_AUTH").ok().and_then(|v| v.parse().ok()).unwrap_or(20),
            ),
            providers: AuthProvidersConfig::from_env(),
        }
    }
}

pub async fn build_app(
    config: &Config,
    mut db: Db,
    opts: AppOptions,
) -> Result<App, Box<dyn std::error::Error + Send + Sync>> {
    if let Some(url) = config.redis_url.as_deref() {
        let cache = cache::RedisCache::connect_with_prefix(url, config.redis_key_prefix.clone())
            .await
            .map_err(|e| format!("CACHE_STORE=redis but Redis is unreachable: {e}"))?
            .with_ttl(config.cache_ttl_secs);
        db = db.with_cache(cache);
    }
    if config.superadmin_emails.is_empty() {
        if !config.is_development {
            db.query(
                "UPDATE users SET is_superadmin = FALSE WHERE is_superadmin = TRUE",
                &[],
            )
            .await?;
        }
    } else {
        let ph = modules::rbac::placeholders(config.superadmin_emails.len());
        // Demote removed emails in production; skip in dev so parallel test setups
        // sharing one DB with disjoint SUPERADMIN_EMAILS don't demote each other.
        if !config.is_development {
            let mut demote_params: Vec<DbValue> = Vec::with_capacity(config.superadmin_emails.len());
            demote_params.extend(config.superadmin_emails.iter().map(|e| DbValue::from(e.as_str())));
            db.query(
                &format!("UPDATE users SET is_superadmin = FALSE WHERE is_superadmin = TRUE AND email NOT IN ({ph})"),
                &demote_params,
            )
            .await?;
        }
        let mut promote_params: Vec<DbValue> = vec![DbValue::Bool(true)];
        promote_params.extend(config.superadmin_emails.iter().map(|e| DbValue::from(e.as_str())));
        db.query(
            &format!(
                "UPDATE users SET is_superadmin = ? WHERE email IN ({ph}) AND email_verified_at IS NOT NULL"
            ),
            &promote_params,
        )
        .await?;
    }

    let adapter = db.adapter.clone();
    let audit = build_audit_model(adapter.clone())?;
    let jobs = build_job_model(adapter.clone())?;
    let files = build_file_model(adapter.clone())?;
    let store = build_store(config)?;
    // gen:crud model

    let read_opts = RouterOptions::read_only();
    let mut spec = dbmr_openapi(
        "SPRR API",
        "1.0.0",
        &[
            ("/api/files", &files, &read_opts),
            ("/api/jobs", &jobs, &read_opts),
            ("/api/audit", &audit, &read_opts),
            // gen:crud spec
        ],
    );
    crate::openapi::extend(&mut spec);

    let auth_state = AuthState {
        db: db.clone(),
        audit: audit.clone(),
        providers: opts.providers.clone(),
        is_development: config.is_development,
        secrets: SecretBox::from_secret(&config.data_encryption_key),
        superadmins: Arc::new(config.superadmin_emails.clone()),
    };
    let rbac_state = RbacState {
        db: db.clone(),
        audit: audit.clone(),
        providers: opts.providers.clone(),
        is_development: config.is_development,
        superadmins: Arc::new(config.superadmin_emails.clone()),
    };

    let (shutdown, shutdown_rx) = watch::channel(false);
    let ready = ReadyState { db: db.clone(), shutdown: shutdown_rx.clone() };
    let runner = JobRunner::new(db.clone(), opts.job_registry, audit.clone(), opts.providers.clone(), config.is_development);
    let worker = (opts.job_workers > 0)
        .then(|| runner.clone().spawn(opts.job_workers, std::time::Duration::from_secs(1), shutdown_rx));

    let metrics = MetricsRegistry::new();
    let health_state = HealthState {
        db: db.clone(),
        metrics: metrics.clone(),
        database_type: "postgres".into(),
        session_store_type: "database".into(),
        is_development: config.is_development,
        metrics_token: config.metrics_token.clone(),
    };

    let limiter = |name, n| async move {
        let url = config
            .redis_url
            .as_deref()
            .ok_or_else(|| "CACHE_STORE=redis needs REDIS_URL".to_string())?;
        RateLimiter::new_redis_with_prefix(name, url, n, 60, config.redis_key_prefix.clone())
            .await
            .map_err(|e| format!("CACHE_STORE=redis but Redis is unreachable: {e}"))
    };
    let global_limiter = limiter("global", opts.rate_limits.0).await?;
    let auth_limiter = limiter("auth", opts.rate_limits.1).await?;

    let allowed_methods = [
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
    ];
    let allowed_headers = [
        header::AUTHORIZATION,
        header::CONTENT_TYPE,
        header::IF_MATCH,
        HeaderName::from_static("x-csrf-token"),
        HeaderName::from_static("x-request-id"),
    ];
    let cors_layer = if !config.cors_allowed_origins.is_empty() {
        let origins: Vec<HeaderValue> = config
            .cors_allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods(allowed_methods)
            .allow_headers(allowed_headers)
    } else if !config.is_development {
        let origins: Vec<HeaderValue> = config
            .public_base_url
            .iter()
            .filter_map(|o| HeaderValue::from_str(o.trim_end_matches('/')).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods(allowed_methods)
            .allow_headers(allowed_headers)
    } else {
        CorsLayer::new()
            .allow_origin(cors::Any)
            .allow_methods(allowed_methods)
            .allow_headers(allowed_headers)
    };

    let auth_rt = auth_router(auth_state).layer(from_fn_with_state(
        RateLimitConfig {
            limiter: auth_limiter,
            trusted_proxy: config.trusted_proxy,
            writes_only: true,
            fail_closed: true,
        },
        rate_limit_middleware,
    ));

    let router = Router::new()
        .nest("/health", health_router(adapter.clone()))
        .route("/livez", get(|| async { axum::Json(serde_json::json!({ "status": "ok" })) }))
        .route("/readyz", get(readyz).with_state(ready))
        .nest("/api/health", health_api_router(health_state.clone()))
        .route("/metrics", get(prometheus_metrics_handler).with_state(health_state))
        .nest("/openapi.json", openapi_route(spec))
        .route("/docs", get(api_docs_handler))
        .nest("/api/auth", auth_rt)
        .nest(
            "/api/files",
            files_router(FileApi { files, db: db.clone(), audit: audit.clone(), store, max_bytes: config.max_upload_mb * 1024 * 1024 }),
        )
        .nest("/api/tenants", tenants_router(TenantModuleState { db: db.clone(), audit: audit.clone() }))
        .nest("/api/rbac", rbac_router(rbac_state))
        .nest("/api/api-keys", api_keys_router(ApiKeyState { db: db.clone(), audit: audit.clone() }))
        .nest(
            "/api/jobs",
            jobs_router(JobApi { jobs: jobs.clone(), audit: audit.clone(), db: db.clone(), registry: runner.registry.clone() }),
        )
        .nest("/api/audit", audit_router(audit.clone(), db.clone()))
        // gen:crud route
        .fallback(not_found_handler)
        .layer(from_fn_with_state(AuthzState { db: db.clone() }, principal_middleware))
        .layer(from_fn_with_state(
            RateLimitConfig {
                limiter: global_limiter,
                trusted_proxy: config.trusted_proxy,
                writes_only: false,
                fail_closed: false,
            },
            rate_limit_middleware,
        ))
        .layer(from_fn_with_state(metrics, metrics_middleware))
        .layer(from_fn_with_state(
            SecurityHeadersConfig {
                is_development: config.is_development,
            },
            security_headers_middleware,
        ))
        .layer(cors_layer)
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http().make_span_with(|req: &Request<_>| {
            let id = req.headers().get("x-request-id").and_then(|v| v.to_str().ok()).unwrap_or("");
            tracing::info_span!("http", method = %req.method(), path = %req.uri().path(), request_id = %id)
        }).on_response(DefaultOnResponse::new().level(tracing::Level::INFO)))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid));

    Ok(App {
        router,
        db,
        runner,
        shutdown,
        worker,
    })
}

#[derive(Clone)]
struct ReadyState {
    db: Db,
    shutdown: watch::Receiver<bool>,
}

/// Readiness: database reachable and not draining. Liveness (`/livez`) checks nothing,
/// so a slow database never gets the pod killed, only taken out of rotation.
async fn readyz(State(st): State<ReadyState>) -> impl IntoResponse {
    let db_up = st.db.adapter.ping().await.is_ok();
    let draining = *st.shutdown.borrow();
    let ok = db_up && !draining;
    (
        if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE },
        axum::Json(serde_json::json!({
            "status": if ok { "ok" } else { "unavailable" },
            "database": if db_up { "up" } else { "down" },
            "draining": draining,
        })),
    )
}

async fn api_docs_handler() -> Html<&'static str> {
    Html(
        r#"<!doctype html>
<html>
  <head>
    <title>SPRR API Reference</title>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
  </head>
  <body>
    <script id="api-reference" data-url="/openapi.json"></script>
    <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.25.0"></script>
  </body>
</html>"#,
    )
}

async fn not_found_handler(uri: axum::http::Uri) -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "message": "Not Found",
            "type": "danger",
            "path": uri.path(),
        })),
    )
}
