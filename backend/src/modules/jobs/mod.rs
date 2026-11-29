use std::sync::Arc;
use std::time::Duration;
use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration as ChronoDuration, Utc};
use dbmr::core::types::{row, row_to_json};
use dbmr::http::{create_model_router_with, RouterOptions};
use dbmr::{Context, DatabaseAdapter, DbValue, Model, Query};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::modules::audit::log_audit_event;
use crate::authz::{request_ctx, Principal};
use dbmr::{CurrentUser, Scope};

#[derive(Clone)]
pub struct JobState {
    pub jobs: Model,
    pub audit: Model,
}

#[derive(Deserialize)]
pub struct EnqueueJobPayload {
    pub job_type: String,
    #[serde(default = "default_payload")]
    pub payload: Value,
    pub max_attempts: Option<i64>,
    pub delay_secs: Option<i64>,
}

fn default_payload() -> Value {
    json!({})
}

/// Outcome returned by a job handler.
pub enum JobOutcome {
    /// Job completed successfully with an optional JSON result.
    Completed(Value),
    /// Job (or a sub-step) failed; save `step_state` so the next retry resumes cleanly.
    Retry {
        error: String,
        step_state: Value,
        delay_secs: Option<i64>,
    },
    /// Job is waiting for an external condition/event; defer without consuming a failure attempt.
    Wait {
        reason: String,
        step_state: Value,
        wait_secs: i64,
    },
}

pub fn build_job_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "jobs")
        .primary_key("job_id")
        .column("job_id", "integer")
        .column("tenant_id", "required|string")
        .column("job_type", "required|string|maxLength:100")
        .column("payload", "string")
        .column("status", "string")
        .column("attempts", "integer")
        .column("max_attempts", "integer")
        .column("run_at", "string")
        .column("locked_at", "string|nullable")
        .column("locked_by", "string|nullable")
        .column("last_error", "string|nullable")
        .column("step_state", "string")
        .column("result", "string|nullable")
        .column("created_by", "string|nullable")
        .column("created_at", "string|nullable")
        .column("modified_at", "string|nullable")
        .created_at("created_at")
        .modified_at("modified_at")
        .require_scope(["tenant_id"])
        .search_columns(["job_type", "status", "last_error"])
        .build()
}

pub async fn enqueue_job(
    jobs: &Model,
    tenant_id: &str,
    job_type: &str,
    payload: Value,
    max_attempts: i64,
    delay_secs: i64,
    created_by: Option<&str>,
) -> Result<Value, String> {
    let run_at = (Utc::now() + ChronoDuration::seconds(delay_secs.max(0))).to_rfc3339();
    let payload_str = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());

    let mut map = row([
        ("tenant_id", DbValue::from(tenant_id.to_string())),
        ("job_type", DbValue::from(job_type.to_string())),
        ("payload", DbValue::from(payload_str)),
        ("status", DbValue::from("pending".to_string())),
        ("attempts", DbValue::from(0_i64)),
        ("max_attempts", DbValue::from(max_attempts.max(1))),
        ("run_at", DbValue::from(run_at)),
        ("step_state", DbValue::from("{}".to_string())),
    ]);
    if let Some(uid) = created_by {
        map.insert("created_by".into(), DbValue::from(uid.to_string()));
    }

    let created = jobs
        .insert(map, &Context::system())
        .await
        .map_err(|e| e.message().to_string())?
        .ok_or_else(|| "Failed to retrieve created job".to_string())?;

    Ok(row_to_json(&created))
}

pub fn jobs_router(jobs: Model, audit: Model, db: crate::db::Db) -> Router {
    let state = JobState {
        jobs: jobs.clone(),
        audit,
    };

    let read_opts = RouterOptions {
        list: true,
        get: false,
        create: false,
        bulk_create: false,
        update: false,
        bulk_update: false,
        patch: false,
        delete: false,
        bulk_delete: false,
        export: true,
    };

    Router::new()
        .route("/", post(enqueue_job_handler))
        .route("/{id}", get(get_job_handler))
        .route("/{id}/retry", post(retry_job_handler))
        .route("/{id}/resume", post(resume_job_handler))
        .with_state(state)
        .fallback_service(create_model_router_with(jobs, read_opts))
        .layer(axum::middleware::from_fn_with_state(
            crate::authz::Guard::new(db, "jobs", Some("created_by")),
            crate::authz::authorize,
        ))
}

async fn get_job_handler(
    State(state): State<JobState>,
    session: Option<Extension<Principal>>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "Not authenticated", "type": "danger"})),
        )
    })?;
    let _ = &sess;

    let ctx = request_ctx(user, scope);
    let job = state
        .jobs
        .find_one(
            Query::new()
                .eq("job_id", id),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": e.message(), "type": "danger"})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"message": "Job not found", "type": "danger"})),
            )
        })?;

    Ok(Json(row_to_json(&job)))
}

async fn enqueue_job_handler(
    State(state): State<JobState>,
    session: Option<Extension<Principal>>,
    Json(payload): Json<EnqueueJobPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "Not authenticated", "type": "danger"})),
        )
    })?;
    let sess_tenant = sess.tenant_id.clone().unwrap_or_default();

    if payload.job_type.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"message": "job_type is required", "type": "danger"})),
        ));
    }

    let created = enqueue_job(
        &state.jobs,
        &sess_tenant,
        payload.job_type.trim(),
        payload.payload,
        payload.max_attempts.unwrap_or(5),
        payload.delay_secs.unwrap_or(0),
        Some(&sess.user_id.to_string()),
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message": e, "type": "danger"})),
        )
    })?;

    let job_id = created
        .get("job_id")
        .and_then(|v| v.as_i64())
        .map(|id| id.to_string())
        .unwrap_or_default();

    let _ = log_audit_event(
        &state.audit,
        &sess_tenant,
        &sess.user_id.to_string(),
        "JOB_ENQUEUED",
        "jobs",
        &job_id,
        Some(json!({ "job_type": payload.job_type.trim() })),
    )
    .await;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn retry_job_handler(
    State(state): State<JobState>,
    session: Option<Extension<Principal>>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "Not authenticated", "type": "danger"})),
        )
    })?;
    let _ = &sess;

    let ctx = request_ctx(user, scope);
    let job = state
        .jobs
        .find_one(
            Query::new()
                .eq("job_id", id.as_str()),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": e.message(), "type": "danger"})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"message": "Job not found", "type": "danger"})),
            )
        })?;

    let status = match job.get("status") {
        Some(DbValue::Text(s)) => s.as_str(),
        _ => "",
    };
    if status == "processing" || status == "completed" {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"message": format!("Cannot retry job in '{}' status", status), "type": "danger"})),
        ));
    }

    let updated = state
        .jobs
        .patch(
            row([
                ("job_id", DbValue::from(id.parse::<i64>().unwrap_or(0))),
                ("status", DbValue::from("pending".to_string())),
                ("attempts", DbValue::from(0_i64)),
                ("run_at", DbValue::from(Utc::now().to_rfc3339())),
                ("locked_at", DbValue::Null),
                ("locked_by", DbValue::Null),
                ("last_error", DbValue::Null),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": e.message(), "type": "danger"})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"message": "Job not found", "type": "danger"})),
            )
        })?;

    Ok(Json(row_to_json(&updated)))
}

async fn resume_job_handler(
    State(state): State<JobState>,
    session: Option<Extension<Principal>>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let Extension(sess) = session.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "Not authenticated", "type": "danger"})),
        )
    })?;
    let _ = &sess;

    let ctx = request_ctx(user, scope);
    let job = state
        .jobs
        .find_one(
            Query::new()
                .eq("job_id", id.as_str()),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": e.message(), "type": "danger"})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"message": "Job not found", "type": "danger"})),
            )
        })?;

    let status = match job.get("status") {
        Some(DbValue::Text(s)) => s.as_str(),
        _ => "",
    };
    if status != "waiting" {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"message": "Only 'waiting' jobs can be resumed", "type": "danger"})),
        ));
    }

    let updated = state
        .jobs
        .patch(
            row([
                ("job_id", DbValue::from(id.parse::<i64>().unwrap_or(0))),
                ("status", DbValue::from("pending".to_string())),
                ("run_at", DbValue::from(Utc::now().to_rfc3339())),
            ]),
            &ctx,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": e.message(), "type": "danger"})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"message": "Job not found", "type": "danger"})),
            )
        })?;

    Ok(Json(row_to_json(&updated)))
}

/// Spawns the background Tokio worker loop that polls and processes due jobs,
/// stopping cleanly when `shutdown` is signaled.
pub fn spawn_job_worker(
    db: Arc<dyn DatabaseAdapter>,
    is_postgres: bool,
    jobs: Model,
    items: Model,
    audit: Model,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    let worker_id = format!("sprr-worker-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                _ = interval.tick() => {
                    if *shutdown.borrow() {
                        break;
                    }
                    if let Err(e) = process_due_jobs_once_with_worker(Some((db.as_ref(), is_postgres)), &jobs, &items, &audit, &worker_id).await {
                        tracing::warn!("Job worker tick error: {}", e);
                    }
                }
                res = shutdown.changed() => {
                    if res.is_err() || *shutdown.borrow() {
                        tracing::info!("Job worker {} shutting down gracefully", worker_id);
                        break;
                    }
                }
            }
        }
    })
}

/// Processes due (`pending` or `waiting` with `run_at <= now`) jobs once (up to 25 per tick).
/// Exposed as `pub` so integration tests can drive worker ticks deterministically.
pub async fn process_due_jobs_once(
    jobs: &Model,
    items: &Model,
    audit: &Model,
) -> Result<usize, String> {
    process_due_jobs_once_with_worker(None, jobs, items, audit, "sprr-worker-test").await
}

async fn recover_stale_processing_jobs(jobs: &Model, ctx: &Context) {
    let stale_cutoff = (Utc::now() - ChronoDuration::minutes(5)).to_rfc3339();
    if let Ok(found) = jobs
        .find(Query::new().eq("status", "processing").limit(25), ctx)
        .await
    {
        for job in found.data {
            let locked_at = match job.get("locked_at") {
                Some(DbValue::Text(s)) => s.clone(),
                _ => continue,
            };
            if locked_at < stale_cutoff {
                if let Some(DbValue::Int(jid)) = job.get("job_id") {
                    let _ = jobs
                        .patch(
                            row([
                                ("job_id", DbValue::from(*jid as i64)),
                                ("status", DbValue::from("pending".to_string())),
                                ("locked_at", DbValue::Null),
                                ("locked_by", DbValue::Null),
                            ]),
                            ctx,
                        )
                        .await;
                }
            }
        }
    }
}

async fn try_claim_job(
    db: Option<(&dyn DatabaseAdapter, bool)>,
    jobs: &Model,
    job_id_num: i64,
    now_str: &str,
    worker_id: &str,
) -> bool {
    if let Some((adapter, is_postgres)) = db {
        let sql = if is_postgres {
            "UPDATE jobs SET status = 'processing', locked_at = $1::timestamptz, locked_by = $2 WHERE job_id = $3 AND status IN ('pending', 'waiting') RETURNING job_id"
        } else {
            "UPDATE jobs SET status = 'processing', locked_at = ?, locked_by = ? WHERE job_id = ? AND status IN ('pending', 'waiting') RETURNING job_id"
        };
        let params = [
            DbValue::Text(now_str.to_string()),
            DbValue::Text(worker_id.to_string()),
            DbValue::from(job_id_num),
        ];
        return match adapter.query(sql, &params).await {
            Ok(rows) => !rows.is_empty(),
            Err(e) => {
                tracing::warn!("Atomic job claim failed for job_id={}: {}", job_id_num, e.message());
                false
            }
        };
    }

    // Fallback for test callers that didn't pass DatabaseAdapter
    jobs.patch(
        row([
            ("job_id", DbValue::from(job_id_num)),
            ("status", DbValue::from("processing".to_string())),
            ("locked_at", DbValue::from(now_str.to_string())),
            ("locked_by", DbValue::from(worker_id.to_string())),
        ]),
        &Context::system(),
    )
    .await
    .is_ok()
}

async fn process_due_jobs_once_with_worker(
    db: Option<(&dyn DatabaseAdapter, bool)>,
    jobs: &Model,
    items: &Model,
    audit: &Model,
    worker_id: &str,
) -> Result<usize, String> {
    let ctx = Context::system();
    recover_stale_processing_jobs(jobs, &ctx).await;

    let now_str = Utc::now().to_rfc3339();
    let mut due_jobs = Vec::new();
    for target_status in ["pending", "waiting"] {
        let found = jobs
            .find(
                Query::new()
                    .eq("status", target_status)
                    .sort("run_at")
                    .limit(25),
                &ctx,
            )
            .await
            .map_err(|e| e.message().to_string())?;
        for job in found.data {
            let is_due = match job.get("run_at") {
                Some(DbValue::Text(r)) => r.as_str() <= now_str.as_str(),
                _ => true,
            };
            if is_due {
                due_jobs.push(job);
            }
        }
    }

    let mut processed = 0;
    for job in due_jobs {
        let job_id_num = match job.get("job_id") {
            Some(DbValue::Int(id)) => *id as i64,
            _ => continue,
        };
        let job_id = job_id_num.to_string();
        let tenant_id = match job.get("tenant_id") {
            Some(DbValue::Text(t)) => t.clone(),
            _ => continue,
        };
        let job_type = match job.get("job_type") {
            Some(DbValue::Text(jt)) => jt.clone(),
            _ => "noop".to_string(),
        };
        let attempts = match job.get("attempts") {
            Some(DbValue::Int(a)) => *a as i64,
            _ => 0,
        };
        let max_attempts = match job.get("max_attempts") {
            Some(DbValue::Int(m)) => *m as i64,
            _ => 5,
        };
        let payload_val: Value = match job.get("payload") {
            Some(DbValue::Text(s)) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
            _ => json!({}),
        };
        let step_state_val: Value = match job.get("step_state") {
            Some(DbValue::Text(s)) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
            _ => json!({}),
        };

        // Atomically claim job so multiple replicas cannot execute the same job
        if !try_claim_job(db, jobs, job_id_num, &Utc::now().to_rfc3339(), worker_id).await {
            continue;
        }

        let outcome = execute_job(&job_type, &tenant_id, &payload_val, step_state_val, attempts, items).await;

        match outcome {
            JobOutcome::Completed(res) => {
                let res_str = serde_json::to_string(&res).unwrap_or_else(|_| "{}".to_string());
                let _ = jobs
                    .patch(
                        row([
                            ("job_id", DbValue::from(job_id_num)),
                            ("status", DbValue::from("completed".to_string())),
                            ("result", DbValue::from(res_str)),
                            ("locked_at", DbValue::Null),
                            ("locked_by", DbValue::Null),
                            ("last_error", DbValue::Null),
                        ]),
                        &ctx,
                    )
                    .await;
                let _ = log_audit_event(
                    audit,
                    &tenant_id,
                    "system-worker",
                    "JOB_COMPLETED",
                    "jobs",
                    &job_id,
                    Some(json!({ "job_type": job_type })),
                )
                .await;
            }
            JobOutcome::Retry {
                error,
                step_state,
                delay_secs,
            } => {
                let next_attempt = attempts + 1;
                let step_str = serde_json::to_string(&step_state).unwrap_or_else(|_| "{}".to_string());
                if next_attempt >= max_attempts {
                    let _ = jobs
                        .patch(
                            row([
                                ("job_id", DbValue::from(job_id_num)),
                                ("status", DbValue::from("dead".to_string())),
                                ("attempts", DbValue::from(next_attempt)),
                                ("last_error", DbValue::from(error.clone())),
                                ("step_state", DbValue::from(step_str)),
                                ("locked_at", DbValue::Null),
                                ("locked_by", DbValue::Null),
                            ]),
                            &ctx,
                        )
                        .await;
                    let _ = log_audit_event(
                        audit,
                        &tenant_id,
                        "system-worker",
                        "JOB_DEAD",
                        "jobs",
                        &job_id,
                        Some(json!({ "job_type": job_type, "error": error, "attempts": next_attempt })),
                    )
                    .await;
                } else {
                    let backoff = delay_secs.unwrap_or_else(|| (1_i64 << next_attempt.min(6)) * 2);
                    let next_run = (Utc::now() + ChronoDuration::seconds(backoff)).to_rfc3339();
                    let _ = jobs
                        .patch(
                            row([
                                ("job_id", DbValue::from(job_id_num)),
                                ("status", DbValue::from("pending".to_string())),
                                ("attempts", DbValue::from(next_attempt)),
                                ("run_at", DbValue::from(next_run)),
                                ("last_error", DbValue::from(error)),
                                ("step_state", DbValue::from(step_str)),
                                ("locked_at", DbValue::Null),
                                ("locked_by", DbValue::Null),
                            ]),
                            &ctx,
                        )
                        .await;
                }
            }
            JobOutcome::Wait {
                reason,
                step_state,
                wait_secs,
            } => {
                let step_str = serde_json::to_string(&step_state).unwrap_or_else(|_| "{}".to_string());
                let next_run = (Utc::now() + ChronoDuration::seconds(wait_secs.max(1))).to_rfc3339();
                let _ = jobs
                    .patch(
                        row([
                            ("job_id", DbValue::from(job_id_num)),
                            ("status", DbValue::from("waiting".to_string())),
                            ("run_at", DbValue::from(next_run)),
                            ("last_error", DbValue::from(reason)),
                            ("step_state", DbValue::from(step_str)),
                            ("locked_at", DbValue::Null),
                            ("locked_by", DbValue::Null),
                        ]),
                        &ctx,
                    )
                    .await;
            }
        }

        processed += 1;
    }

    Ok(processed)
}

async fn execute_job(
    job_type: &str,
    tenant_id: &str,
    payload: &Value,
    mut step_state: Value,
    attempts: i64,
    items: &Model,
) -> JobOutcome {
    match job_type {
        "process_item" => {
            // Step 1: Validate item reference
            if !step_state.get("step_1_validated").and_then(|v| v.as_bool()).unwrap_or(false) {
                if let Some(item_id) = payload.get("item_id").and_then(|v| v.as_i64()) {
                    let found = items
                        .find_one(
                            Query::new()
                                .eq("item_id", item_id)
                                .eq("tenant_id", tenant_id),
                            &Context::system(),
                        )
                        .await;
                    if matches!(found, Ok(None)) {
                        return JobOutcome::Retry {
                            error: format!("Item {} not yet visible; retrying", item_id),
                            step_state,
                            delay_secs: Some(1),
                        };
                    }
                }
                step_state["step_1_validated"] = json!(true);
            }

            // Optional wait simulation / external dependency check:
            // Waits once before completing step 2 unless already waited.
            if let Some(wait_secs) = payload.get("wait_secs").and_then(|v| v.as_i64()) {
                if !step_state.get("waited_once").and_then(|v| v.as_bool()).unwrap_or(false) {
                    step_state["waited_once"] = json!(true);
                    return JobOutcome::Wait {
                        reason: "Waiting for external readiness signal".to_string(),
                        step_state,
                        wait_secs,
                    };
                }
            }

            // Step 2: Enrich / Transform (supports simulated transient failure for testing retries)
            if !step_state.get("step_2_enriched").and_then(|v| v.as_bool()).unwrap_or(false) {
                let fail_until = payload
                    .get("fail_until_attempt")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if attempts < fail_until {
                    return JobOutcome::Retry {
                        error: format!(
                            "Transient failure at step 2 (attempt {}/{}); step 1 checkpoint preserved",
                            attempts + 1,
                            fail_until
                        ),
                        step_state,
                        delay_secs: Some(0),
                    };
                }
                step_state["step_2_enriched"] = json!(true);
            }

            // Step 3: Finalize
            step_state["step_3_finalized"] = json!(true);
            JobOutcome::Completed(json!({
                "status": "processed",
                "steps": step_state,
                "item_id": payload.get("item_id")
            }))
        }
        _ => JobOutcome::Completed(json!({
            "status": "ok",
            "job_type": job_type,
            "echo": payload
        })),
    }
}
