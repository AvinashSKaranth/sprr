use std::net::SocketAddr;
use std::sync::Arc;
use axum::{
    extract::Extension,
    http::HeaderValue,
    middleware::{from_fn, from_fn_with_state},
    response::Html,
    routing::get,
    Router,
};
use dbmr::http::{health_router, openapi, openapi_route, RouterOptions};
use tokio::sync::watch;
use tower_http::cors::{self, AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod config;
mod db;
mod middleware;
pub mod modules;
mod session;

use config::{Config, DatabaseKind, SessionKind};
use db::init_db;
use middleware::{
    rate_limit_middleware, security_headers_middleware, RateLimitConfig, RateLimiter,
    SecurityHeadersConfig,
};
use modules::{
    audit::{audit_router, build_audit_model},
    auth::{auth_router, build_user_model, providers::AuthProvidersConfig, AuthState},
    health::{
        health_api_router, metrics_middleware, prometheus_metrics_handler, HealthState,
        MetricsRegistry,
    },
    items::{build_item_model_with_jobs, items_router},
    jobs::{build_job_model, jobs_router, spawn_job_worker},
    tenants::{
        build_invite_model, build_membership_model, build_tenant_model, tenants_router,
        TenantModuleState,
    },
};
use session::{
    auth_middleware,
    cookie::CookieSessionStore,
    markers::{AuthMarkerStore, MemoryMarkerStore, RedisMarkerStore},
    memory::MemorySessionStore,
    redis::RedisSessionStore,
    SessionStore,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "sprr_backend=debug,tower_http=info,dbmr=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::from_env();
    tracing::info!("Starting SPRR Full Stack Webapp backend...");
    tracing::info!("Configuration: {:?}", config);

    // 1. Initialize Database Adapter & Migrations
    let db = init_db(&config).await?;

    // 2. Initialize Session Store & Auth Marker Store
    let (session_store, marker_store, effective_session_type): (
        Arc<dyn SessionStore>,
        Arc<dyn AuthMarkerStore>,
        String,
    ) = match config.session_kind {
        SessionKind::Redis => {
            tracing::info!("Initializing Redis Session Store...");
            match (
                RedisSessionStore::connect(&config.redis_url).await,
                RedisMarkerStore::connect(&config.redis_url).await,
            ) {
                (Ok(sess), Ok(markers)) => {
                    (Arc::new(sess), Arc::new(markers), "redis".to_string())
                }
                (Err(e), _) | (_, Err(e)) => {
                    if !config.is_development {
                        return Err(format!(
                            "Refusing to start in production: Redis session store unavailable ({e})"
                        )
                        .into());
                    }
                    tracing::warn!(
                        "Failed to connect to Redis in development ({e}); falling back to encrypted cookie sessions."
                    );
                    (
                        Arc::new(CookieSessionStore::new(&config.session_secret)),
                        Arc::new(MemoryMarkerStore::new()),
                        "cookie".to_string(),
                    )
                }
            }
        }
        SessionKind::Cookie => {
            tracing::info!("Initializing Encrypted Cookie Session Store (iron-session style)");
            (
                Arc::new(CookieSessionStore::new(&config.session_secret)),
                Arc::new(MemoryMarkerStore::new()),
                "cookie".to_string(),
            )
        }
        SessionKind::Memory => {
            tracing::info!("Initializing In-Memory Session Store");
            (
                Arc::new(MemorySessionStore::new()),
                Arc::new(MemoryMarkerStore::new()),
                "memory".to_string(),
            )
        }
    };

    // 3. Build dbmr Models via modules
    let users = build_user_model(db.clone())?;
    let tenants = build_tenant_model(db.clone())?;
    let memberships = build_membership_model(db.clone())?;
    let invites = build_invite_model(db.clone())?;
    let audit = build_audit_model(db.clone())?;
    let jobs = build_job_model(db.clone())?;
    let items = build_item_model_with_jobs(db.clone(), Some(jobs.clone()))?;

    // 4. Generate OpenAPI Specification
    let router_opts = RouterOptions::default();
    let audit_opts = RouterOptions::read_only();
    let openapi_spec = openapi(
        "SPRR API",
        "1.0.0",
        &[
            ("/api/items", &items, &router_opts),
            ("/api/tenants", &tenants, &router_opts),
            ("/api/jobs", &jobs, &audit_opts),
            ("/api/audit", &audit, &audit_opts),
        ],
    );

    // 5. Build Routers & Background Worker
    let auth_state = AuthState {
        users: users.clone(),
        tenants: tenants.clone(),
        memberships: memberships.clone(),
        invites: invites.clone(),
        audit: audit.clone(),
        session_store: session_store.clone(),
        marker_store,
        providers: AuthProvidersConfig::from_env(),
        is_development: config.is_development,
    };

    let items_rt = items_router(items.clone());
    let tenants_rt = tenants_router(TenantModuleState {
        tenants: tenants.clone(),
        users: users.clone(),
        memberships,
        invites,
        audit: audit.clone(),
        session_store: session_store.clone(),
        is_development: config.is_development,
    });
    let jobs_rt = jobs_router(jobs.clone(), audit.clone());
    let audit_rt = audit_router(audit.clone());

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let worker_handle = spawn_job_worker(
        db.clone(),
        matches!(config.database_kind, DatabaseKind::Postgres),
        jobs.clone(),
        items.clone(),
        audit.clone(),
        shutdown_rx,
    );

    let metrics = MetricsRegistry::new();
    let health_state = HealthState {
        jobs: jobs.clone(),
        metrics: metrics.clone(),
        database_type: match config.database_kind {
            DatabaseKind::Postgres => "postgres".to_string(),
            DatabaseKind::Sqlite => "sqlite".to_string(),
        },
        session_store_type: effective_session_type,
    };

    let rate_limiter = match config.session_kind {
        SessionKind::Redis => RateLimiter::new_redis(&config.redis_url, 100, 60).await,
        SessionKind::Cookie | SessionKind::Memory => RateLimiter::new(100, 60),
    };
    let auth_rate_limiter = match config.session_kind {
        SessionKind::Redis => RateLimiter::new_redis(&config.redis_url, 20, 60).await,
        SessionKind::Cookie | SessionKind::Memory => RateLimiter::new(20, 60),
    };

    let cors_layer = if config.cors_allowed_origins.is_empty() {
        CorsLayer::new()
            .allow_origin(cors::Any)
            .allow_methods(cors::Any)
            .allow_headers(cors::Any)
    } else {
        let origins: Vec<HeaderValue> = config
            .cors_allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods(cors::Any)
            .allow_headers(cors::Any)
    };

    let strict_auth_router = auth_router(auth_state).layer(from_fn_with_state(
        RateLimitConfig {
            limiter: auth_rate_limiter,
            trusted_proxy: config.trusted_proxy,
        },
        rate_limit_middleware,
    ));

    let app = Router::new()
        .nest("/health", health_router(db.clone()))
        .nest("/api/health", health_api_router(health_state.clone()))
        .route("/metrics", get(prometheus_metrics_handler).with_state(health_state))
        .nest("/openapi.json", openapi_route(openapi_spec))
        .route("/docs", get(api_docs_handler))
        .nest("/api/auth", strict_auth_router)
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
                trusted_proxy: config.trusted_proxy,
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
        .layer(TraceLayer::new_for_http());

    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    tracing::info!("SPRR Backend listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(shutdown_tx))
    .await?;

    let _ = worker_handle.await;
    Ok(())
}

async fn shutdown_signal(shutdown_tx: watch::Sender<bool>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received; draining requests and stopping worker...");
    let _ = shutdown_tx.send(true);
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
