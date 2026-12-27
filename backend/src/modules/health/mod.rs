use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use axum::{
    extract::{Extension, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::json;

use crate::authz::Principal;
use crate::util::{ct_eq, forbidden, unauthorized};

#[derive(Clone)]
pub struct MetricsRegistry {
    started_at: Instant,
    requests_total: Arc<AtomicU64>,
    requests_2xx: Arc<AtomicU64>,
    requests_4xx: Arc<AtomicU64>,
    requests_5xx: Arc<AtomicU64>,
}

impl Default for MetricsRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsRegistry {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            requests_total: Arc::new(AtomicU64::new(0)),
            requests_2xx: Arc::new(AtomicU64::new(0)),
            requests_4xx: Arc::new(AtomicU64::new(0)),
            requests_5xx: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn record_status(&self, status: u16) {
        self.requests_total.fetch_add(1, Ordering::Relaxed);
        match status {
            200..=299 => {
                self.requests_2xx.fetch_add(1, Ordering::Relaxed);
            }
            400..=499 => {
                self.requests_4xx.fetch_add(1, Ordering::Relaxed);
            }
            500..=599 => {
                self.requests_5xx.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    pub fn uptime_seconds(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn snapshot(&self) -> (u64, u64, u64, u64, u64) {
        (
            self.uptime_seconds(),
            self.requests_total.load(Ordering::Relaxed),
            self.requests_2xx.load(Ordering::Relaxed),
            self.requests_4xx.load(Ordering::Relaxed),
            self.requests_5xx.load(Ordering::Relaxed),
        )
    }
}

pub async fn metrics_middleware(
    State(metrics): State<MetricsRegistry>,
    req: Request,
    next: Next,
) -> Response {
    let res = next.run(req).await;
    metrics.record_status(res.status().as_u16());
    res
}

#[derive(Clone)]
pub struct HealthState {
    pub db: crate::db::Db,
    pub metrics: MetricsRegistry,
    pub database_type: String,
    pub session_store_type: String,
    pub is_development: bool,
    pub metrics_token: Option<String>,
}

fn require_metrics_access(
    state: &HealthState,
    headers: &HeaderMap,
    p: Option<&Principal>,
) -> crate::util::ApiResult<()> {
    if let Some(expected) = state.metrics_token.as_deref() {
        let supplied = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, tok)| tok.trim());
        if supplied.is_some_and(|tok| ct_eq(tok, expected)) {
            return Ok(());
        }
    }
    if let Some(user) = p {
        if user.is_superadmin {
            return Ok(());
        }
        if !state.is_development || state.metrics_token.is_some() {
            return Err(forbidden("Super-admin access or metrics token required."));
        }
    }
    if state.is_development && state.metrics_token.is_none() {
        return Ok(());
    }
    Err(unauthorized("Authentication required."))
}

pub fn health_api_router(state: HealthState) -> Router {
    Router::new()
        .route("/", get(api_health_handler))
        .route("/metrics", get(prometheus_metrics_handler))
        .with_state(state)
}

#[derive(Default)]
struct JobCounts {
    total: u64,
    pending: u64,
    processing: u64,
    waiting: u64,
    completed: u64,
    dead: u64,
}

async fn collect_db_and_jobs(db: &crate::db::Db) -> (bool, f64, JobCounts) {
    let start = Instant::now();
    let res = db.query("SELECT status, COUNT(*) AS n FROM jobs GROUP BY status", &[]).await;
    let latency_ms = (start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let Ok(rows) = res else {
        return (false, latency_ms, JobCounts::default());
    };
    let mut c = JobCounts::default();
    for r in &rows {
        let n = crate::util::get_i64(r, "n").unwrap_or(0) as u64;
        c.total += n;
        match crate::util::get_str(r, "status").as_deref() {
            Some("pending") => c.pending += n,
            Some("processing") => c.processing += n,
            Some("waiting") => c.waiting += n,
            Some("completed") => c.completed += n,
            Some("dead") => c.dead += n,
            _ => {}
        }
    }
    (true, latency_ms, c)
}

fn format_prometheus(
    state: &HealthState,
    db_up: bool,
    db_latency_ms: f64,
    jobs: &JobCounts,
) -> String {
    let (uptime, total, r2xx, r4xx, r5xx) = state.metrics.snapshot();
    let db_val = if db_up { 1 } else { 0 };
    format!(
        "# HELP sprr_uptime_seconds Backend process uptime in seconds\n\
# TYPE sprr_uptime_seconds counter\n\
sprr_uptime_seconds {uptime}\n\
# HELP sprr_database_up Whether the configured database is reachable (1=up, 0=down)\n\
# TYPE sprr_database_up gauge\n\
sprr_database_up{{type=\"{db_type}\"}} {db_val}\n\
# HELP sprr_database_latency_ms Database probe latency in milliseconds\n\
# TYPE sprr_database_latency_ms gauge\n\
sprr_database_latency_ms {db_latency_ms}\n\
# HELP sprr_http_requests_total Total HTTP requests handled\n\
# TYPE sprr_http_requests_total counter\n\
sprr_http_requests_total {total}\n\
# HELP sprr_http_responses_total HTTP responses by status class\n\
# TYPE sprr_http_responses_total counter\n\
sprr_http_responses_total{{class=\"2xx\"}} {r2xx}\n\
sprr_http_responses_total{{class=\"4xx\"}} {r4xx}\n\
sprr_http_responses_total{{class=\"5xx\"}} {r5xx}\n\
# HELP sprr_jobs_count Current jobs in queue by status\n\
# TYPE sprr_jobs_count gauge\n\
sprr_jobs_count{{status=\"pending\"}} {pending}\n\
sprr_jobs_count{{status=\"processing\"}} {processing}\n\
sprr_jobs_count{{status=\"waiting\"}} {waiting}\n\
sprr_jobs_count{{status=\"completed\"}} {completed}\n\
sprr_jobs_count{{status=\"dead\"}} {dead}\n",
        db_type = state.database_type,
        pending = jobs.pending,
        processing = jobs.processing,
        waiting = jobs.waiting,
        completed = jobs.completed,
        dead = jobs.dead,
    )
}

async fn api_health_handler(
    State(state): State<HealthState>,
    headers: HeaderMap,
    p: Option<Extension<Principal>>,
) -> crate::util::ApiResult<impl IntoResponse> {
    require_metrics_access(&state, &headers, p.as_ref().map(|e| &e.0))?;
    let (db_up, db_latency_ms, jobs) = collect_db_and_jobs(&state.db).await;
    let (uptime, total, r2xx, r4xx, r5xx) = state.metrics.snapshot();
    let prom_text = format_prometheus(&state, db_up, db_latency_ms, &jobs);
    let overall_status = if db_up { "ok" } else { "degraded" };
    let code = if db_up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    Ok((
        code,
        Json(json!({
            "status": overall_status,
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_seconds": uptime,
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "apis": {
                "auth": "up",
                "items": "up",
                "tenants": "up",
                "jobs": "up",
                "audit": "up",
                "openapi": "up",
                "docs": "up"
            },
            "database": {
                "type": state.database_type,
                "status": if db_up { "up" } else { "down" },
                "latency_ms": db_latency_ms
            },
            "session_store": {
                "type": state.session_store_type,
                "status": "up"
            },
            "jobs": {
                "total": jobs.total,
                "pending": jobs.pending,
                "processing": jobs.processing,
                "waiting": jobs.waiting,
                "completed": jobs.completed,
                "dead": jobs.dead
            },
            "prometheus": {
                "requests_total": total,
                "requests_2xx": r2xx,
                "requests_4xx": r4xx,
                "requests_5xx": r5xx,
                "raw": prom_text
            }
        })),
    ))
}

pub async fn prometheus_metrics_handler(
    State(state): State<HealthState>,
    headers: HeaderMap,
    p: Option<Extension<Principal>>,
) -> crate::util::ApiResult<impl IntoResponse> {
    require_metrics_access(&state, &headers, p.as_ref().map(|e| &e.0))?;
    let (db_up, db_latency_ms, jobs) = collect_db_and_jobs(&state.db).await;
    let body = format_prometheus(&state, db_up, db_latency_ms, &jobs);
    Ok((
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    ))
}
