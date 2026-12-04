//! Durable job queue API. Execution lives in [`runner`], job types in [`handlers`].
//!
//! Statuses: pending → processing → completed | pending (retry) | waiting | dead.
//! `dead` is the dead-letter queue: list with `?status=dead`, then retry or cancel.
pub mod handlers;
pub mod runner;

use std::sync::Arc;

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, get_service, patch, post},
    Json, Router,
};
use chrono::Utc;
use dbmr::core::types::row_to_json;
use dbmr::http::{create_model_router_with, RouterOptions};
use dbmr::{CurrentUser, DatabaseAdapter, DbValue, Model, Query, Scope};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::authz::{authorize, principal, request_ctx, Action, Guard, Level, Principal};
use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::util::{bad_request, conflict, get_str, not_found, now, ts, ApiResult};
use runner::{enqueue, next_cron, schedule_json, EnqueueOpts, JobRegistry};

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

#[derive(Clone)]
pub struct JobApi {
    pub jobs: Model,
    pub audit: Model,
    pub db: Db,
    pub registry: Arc<JobRegistry>,
}

pub fn jobs_router(st: JobApi) -> Router {
    let model = create_model_router_with(st.jobs.clone(), RouterOptions { list: true, export: true, ..RouterOptions::read_only() });
    let guard = Guard::new(st.db.clone(), "jobs", Some("created_by"));
    Router::new()
        .route("/", get_service(model.clone()).post(enqueue_handler))
        .route("/types", get(types))
        .route("/schedules", get(list_schedules).post(create_schedule))
        .route("/schedules/{schedule_id}", patch(update_schedule).delete(delete_schedule))
        .route("/{id}", get(get_job))
        .route("/{id}/retry", post(retry))
        .route("/{id}/resume", post(resume))
        .route("/{id}/cancel", post(cancel))
        .with_state(st.clone())
        .fallback_service(model)
        .layer(axum::middleware::from_fn_with_state(guard, authorize))
}

#[derive(Deserialize)]
struct EnqueuePayload {
    job_type: String,
    #[serde(default)]
    payload: Value,
    max_attempts: Option<i64>,
    delay_secs: Option<i64>,
}

async fn enqueue_handler(
    State(st): State<JobApi>,
    p: Option<Extension<Principal>>,
    Json(body): Json<EnqueuePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tenant = p.tenant()?.to_string();
    let job_type = body.job_type.trim();
    let payload = if body.payload.is_null() { json!({}) } else { body.payload };
    st.registry.check(job_type, &payload).map_err(bad_request)?;
    let opts = EnqueueOpts {
        max_attempts: body.max_attempts.unwrap_or(5),
        delay_secs: body.delay_secs.unwrap_or(0),
        created_by: Some(p.user_id.to_string()),
    };
    let id = enqueue(&st.db, &tenant, job_type, &payload, opts).await?;
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "JOB_ENQUEUED", "jobs", &id.to_string(), Some(json!({ "job_type": job_type }))).await;
    let job = st.jobs.find_one(Query::new().eq("job_id", id), &dbmr::Context::system()).await?;
    Ok((StatusCode::CREATED, Json(job.map(|j| row_to_json(&j)).unwrap_or(json!({ "job_id": id })))))
}

async fn types(State(st): State<JobApi>) -> Json<Value> {
    Json(json!({ "data": st.registry.names() }))
}

async fn get_job(
    State(st): State<JobApi>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let job = st
        .jobs
        .find_one(Query::new().eq("job_id", id), &request_ctx(user, scope))
        .await?
        .ok_or_else(|| not_found("Job not found"))?;
    Ok(Json(row_to_json(&job)))
}

/// Scope-checked status change: the job must be visible to the caller *and* be in one of
/// `from`; the guarded UPDATE keeps it atomic against the worker.
async fn transition(
    st: &JobApi,
    p: &Principal,
    ctx: dbmr::Context,
    id: i64,
    from: &[&str],
    set: &str,
    action: &str,
) -> ApiResult<Json<Value>> {
    let job = st.jobs.find_one(Query::new().eq("job_id", id), &ctx).await?.ok_or_else(|| not_found("Job not found"))?;
    let list = from.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ");
    let changed = st
        .db
        .query(
            &format!(
                "UPDATE jobs SET {set}, modified_at = {ts} WHERE job_id = ? AND status IN ({list}) RETURNING job_id",
                ts = st.db.ts()
            ),
            &{
                let mut v = vec![DbValue::from(ts(now())); set.matches('?').count() + 1];
                v.push(DbValue::from(id));
                v
            },
        )
        .await?;
    if changed.is_empty() {
        let status = get_str(&job, "status").unwrap_or_default();
        return Err(conflict(format!("Job is '{status}'; this needs one of: {}", from.join(", "))));
    }
    let tenant = get_str(&job, "tenant_id").unwrap_or_default();
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), action, "jobs", &id.to_string(), None).await;
    let job = st.jobs.find_one(Query::new().eq("job_id", id), &ctx).await?.ok_or_else(|| not_found("Job not found"))?;
    Ok(Json(row_to_json(&job)))
}

macro_rules! transition_handler {
    ($name:ident, $from:expr, $set:expr, $action:expr) => {
        async fn $name(
            State(st): State<JobApi>,
            p: Option<Extension<Principal>>,
            user: Option<Extension<CurrentUser>>,
            scope: Option<Extension<Scope>>,
            Path(id): Path<i64>,
        ) -> ApiResult<Json<Value>> {
            let p = principal(p)?;
            transition(&st, &p, request_ctx(user, scope), id, $from, &$set(&st.db), $action).await
        }
    };
}

// Every `?` in `set` is bound to `now`.
transition_handler!(retry, &["dead", "cancelled", "waiting"], |db: &Db| format!(
    "status = 'pending', attempts = 0, last_error = NULL, run_at = {}", db.ts()
), "JOB_RETRY");
transition_handler!(resume, &["waiting"], |db: &Db| format!("status = 'pending', run_at = {}", db.ts()), "JOB_RESUME");
transition_handler!(cancel, &["pending", "waiting", "dead"], |_: &Db| "status = 'cancelled'".to_string(), "JOB_CANCEL");

// ---------------------------------------------------------------------------
// Cron schedules (per workspace)
// ---------------------------------------------------------------------------

/// Own-level callers only see and change schedules they created.
fn own_filter(p: &Principal, action: Action) -> ApiResult<Option<String>> {
    Ok((p.require("jobs", action, Level::Own)? == Level::Own).then(|| p.user_id.to_string()))
}

async fn list_schedules(State(st): State<JobApi>, p: Option<Extension<Principal>>) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let mut sql = "SELECT * FROM job_schedules WHERE tenant_id = ?".to_string();
    let mut params = vec![DbValue::from(p.tenant()?)];
    if let Some(me) = own_filter(&p, Action::Read)? {
        sql.push_str(" AND created_by = ?");
        params.push(DbValue::from(me));
    }
    sql.push_str(" ORDER BY name");
    let rows = st.db.query(&sql, &params).await?;
    let data: Vec<Value> = rows.iter().map(schedule_json).collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

#[derive(Deserialize)]
struct SchedulePayload {
    name: String,
    job_type: String,
    #[serde(default)]
    payload: Value,
    cron: String,
    enabled: Option<bool>,
}

async fn create_schedule(
    State(st): State<JobApi>,
    p: Option<Extension<Principal>>,
    Json(b): Json<SchedulePayload>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tenant = p.tenant()?.to_string();
    let name = b.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(bad_request("Schedule name is required (max 100 characters)."));
    }
    let payload = if b.payload.is_null() { json!({}) } else { b.payload };
    st.registry.check(b.job_type.trim(), &payload).map_err(bad_request)?;
    let next = next_cron(b.cron.trim(), Utc::now()).map_err(bad_request)?;
    let dup = st
        .db
        .query("SELECT 1 AS x FROM job_schedules WHERE tenant_id = ? AND name = ?", &[DbValue::from(tenant.as_str()), DbValue::from(name)])
        .await?;
    if !dup.is_empty() {
        return Err(conflict("A schedule with that name already exists."));
    }
    let rows = st
        .db
        .query(
            &format!(
                "INSERT INTO job_schedules (tenant_id, name, job_type, payload, cron, enabled, next_run_at, created_by) \
                 VALUES (?, ?, ?, ?, ?, ?, {}, ?) RETURNING *",
                st.db.ts()
            ),
            &[
                DbValue::from(tenant.as_str()),
                DbValue::from(name),
                DbValue::from(b.job_type.trim()),
                DbValue::from(payload.to_string()),
                DbValue::from(b.cron.trim()),
                DbValue::Bool(b.enabled.unwrap_or(true)),
                DbValue::from(ts(next)),
                DbValue::from(p.user_id.to_string()),
            ],
        )
        .await?;
    let s = rows.first().map(schedule_json).unwrap_or(Value::Null);
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "SCHEDULE_CREATE", "jobs", &s["schedule_id"].to_string(), Some(json!({ "name": name, "cron": b.cron }))).await;
    Ok((StatusCode::CREATED, Json(s)))
}

#[derive(Deserialize)]
struct ScheduleUpdate {
    cron: Option<String>,
    enabled: Option<bool>,
    payload: Option<Value>,
}

async fn update_schedule(
    State(st): State<JobApi>,
    p: Option<Extension<Principal>>,
    Path(id): Path<i64>,
    Json(b): Json<ScheduleUpdate>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tenant = p.tenant()?.to_string();
    let own = own_filter(&p, Action::Update)?;
    let mut where_sql = "schedule_id = ? AND tenant_id = ?".to_string();
    let mut where_params = vec![DbValue::from(id), DbValue::from(tenant.as_str())];
    if let Some(me) = &own {
        where_sql.push_str(" AND created_by = ?");
        where_params.push(DbValue::from(me.as_str()));
    }
    let rows = st.db.query(&format!("SELECT * FROM job_schedules WHERE {where_sql}"), &where_params).await?;
    let cur = rows.first().ok_or_else(|| not_found("Schedule not found."))?;
    let job_type = get_str(cur, "job_type").unwrap_or_default();
    let cron = b.cron.as_deref().map(str::trim).map(String::from).or_else(|| get_str(cur, "cron")).unwrap_or_default();

    let mut sets = vec![format!("next_run_at = {}", st.db.ts())];
    let mut params = vec![DbValue::from(ts(next_cron(&cron, Utc::now()).map_err(bad_request)?))];
    sets.push("cron = ?".into());
    params.push(DbValue::from(cron.as_str()));
    if let Some(e) = b.enabled {
        sets.push("enabled = ?".into());
        params.push(DbValue::Bool(e));
    }
    if let Some(pl) = b.payload {
        st.registry.check(&job_type, &pl).map_err(bad_request)?;
        sets.push("payload = ?".into());
        params.push(DbValue::from(pl.to_string()));
    }
    params.extend(where_params);
    let rows = st
        .db
        .query(&format!("UPDATE job_schedules SET {} WHERE {where_sql} RETURNING *", sets.join(", ")), &params)
        .await?;
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "SCHEDULE_UPDATE", "jobs", &id.to_string(), None).await;
    Ok(Json(rows.first().map(schedule_json).unwrap_or(Value::Null)))
}

async fn delete_schedule(
    State(st): State<JobApi>,
    p: Option<Extension<Principal>>,
    Path(id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tenant = p.tenant()?.to_string();
    let mut sql = "DELETE FROM job_schedules WHERE schedule_id = ? AND tenant_id = ?".to_string();
    let mut params = vec![DbValue::from(id), DbValue::from(tenant.as_str())];
    if let Some(me) = own_filter(&p, Action::Delete)? {
        sql.push_str(" AND created_by = ?");
        params.push(DbValue::from(me));
    }
    sql.push_str(" RETURNING schedule_id");
    if st.db.query(&sql, &params).await?.is_empty() {
        return Err(not_found("Schedule not found."));
    }
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "SCHEDULE_DELETE", "jobs", &id.to_string(), None).await;
    Ok(Json(json!({ "message": "Schedule deleted", "type": "success" })))
}
