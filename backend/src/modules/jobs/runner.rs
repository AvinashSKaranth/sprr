//! Job execution: a typed handler registry, atomic batch claiming, N worker loops,
//! cron schedules, and the email outbox drain.
use std::collections::HashMap;
use std::future::Future;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration as StdDuration;

use chrono::{Duration, Utc};
use croner::Cron;
use dbmr::{DbValue, Model, RowMap};
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::modules::auth::providers::AuthProvidersConfig;
use crate::modules::outbox;
use crate::util::{get_bool, get_i64, get_str, now, ts, ApiResult};

/// What a handler tells the runner to do next.
pub enum JobOutcome {
    /// Done; `Value` is stored in `result`.
    Completed(Value),
    /// Transient failure: retry with backoff (or `delay_secs`), keeping `step_state` so the
    /// next attempt resumes after the last checkpoint. Dead after `max_attempts`.
    Retry { error: String, step_state: Value, delay_secs: Option<i64> },
    /// Waiting on something external; does not use up an attempt.
    Wait { reason: String, step_state: Value, wait_secs: i64 },
    /// Permanent failure (bad input, unknown type): straight to the dead-letter queue.
    Fail(String),
}

/// Everything a handler gets besides its typed payload.
pub struct JobCtx {
    pub job_id: i64,
    pub tenant_id: String,
    /// Attempts already used (0 on the first run).
    pub attempts: i64,
    /// Checkpoint saved by a previous `Retry`/`Wait` (`{}` on the first run).
    pub step_state: Value,
    pub db: Db,
}

type RunFn = Arc<dyn Fn(Value, JobCtx) -> BoxFuture<'static, JobOutcome> + Send + Sync>;
type CheckFn = Arc<dyn Fn(&Value) -> Result<(), String> + Send + Sync>;

/// Job types by name. Add one with [`JobRegistry::register`]; the payload type `P` is
/// validated when the job is enqueued *and* deserialized before the handler runs.
#[derive(Clone, Default)]
pub struct JobRegistry {
    handlers: HashMap<String, (RunFn, CheckFn)>,
}

impl JobRegistry {
    pub fn register<P, F, Fut>(mut self, job_type: &str, f: F) -> Self
    where
        P: DeserializeOwned + Send + 'static,
        F: Fn(P, JobCtx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = JobOutcome> + Send + 'static,
    {
        let f = Arc::new(f);
        let run: RunFn = Arc::new(move |payload, ctx| {
            let f = f.clone();
            Box::pin(async move {
                match serde_json::from_value::<P>(payload) {
                    Ok(p) => f(p, ctx).await,
                    Err(e) => JobOutcome::Fail(format!("invalid payload: {e}")),
                }
            })
        });
        let check: CheckFn = Arc::new(|v| serde_json::from_value::<P>(v.clone()).map(|_| ()).map_err(|e| e.to_string()));
        self.handlers.insert(job_type.to_string(), (run, check));
        self
    }

    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.handlers.keys().cloned().collect();
        v.sort();
        v
    }

    /// `Err` if the type is unknown or the payload does not fit its handler.
    pub fn check(&self, job_type: &str, payload: &Value) -> Result<(), String> {
        let (_, check) = self.handlers.get(job_type).ok_or_else(|| format!("Unknown job_type '{job_type}'"))?;
        check(payload).map_err(|e| format!("Invalid payload for '{job_type}': {e}"))
    }
}

pub struct EnqueueOpts {
    pub max_attempts: i64,
    pub delay_secs: i64,
    pub created_by: Option<String>,
}

impl Default for EnqueueOpts {
    fn default() -> Self {
        Self { max_attempts: 5, delay_secs: 0, created_by: None }
    }
}

/// Inserts a pending job; returns its `job_id`. Does not check the registry; API callers
/// should call [`JobRegistry::check`] first.
pub async fn enqueue(db: &Db, tenant_id: &str, job_type: &str, payload: &Value, o: EnqueueOpts) -> ApiResult<i64> {
    let rows = db
        .query(
            &format!(
                "INSERT INTO jobs (tenant_id, job_type, payload, status, attempts, max_attempts, run_at, step_state, created_by, created_at) \
                 VALUES (?, ?, ?, 'pending', 0, ?, {ts}, '{{}}', ?, {ts}) RETURNING job_id",
                ts = db.ts()
            ),
            &[
                DbValue::from(tenant_id),
                DbValue::from(job_type),
                DbValue::from(payload.to_string()),
                DbValue::from(o.max_attempts.clamp(1, 100)),
                DbValue::from(ts(now() + Duration::seconds(o.delay_secs.clamp(0, 86_400)))),
                o.created_by.map_or(DbValue::Null, DbValue::from),
                DbValue::from(ts(now())),
            ],
        )
        .await?;
    let job_id = rows.first().and_then(|r| get_i64(r, "job_id")).unwrap_or_default();
    if o.delay_secs <= 0 {
        db.cache_publish("jobs:wake", "1").await;
    }
    Ok(job_id)
}

/// Next fire time strictly after `after`, or an error for a bad expression.
pub fn next_cron(expr: &str, after: chrono::DateTime<Utc>) -> Result<chrono::DateTime<Utc>, String> {
    Cron::from_str(expr)
        .and_then(|c| c.find_next_occurrence(&after, false))
        .map_err(|e| format!("Invalid cron expression '{expr}': {e}"))
}

#[derive(Clone)]
pub struct JobRunner {
    pub db: Db,
    pub registry: Arc<JobRegistry>,
    pub audit: Model,
    pub providers: AuthProvidersConfig,
    pub is_development: bool,
    pub worker_id: String,
    /// Jobs claimed per tick per worker.
    pub batch: i64,
    /// A `processing` job older than this is assumed orphaned and re-queued.
    pub lease: Duration,
}

impl JobRunner {
    pub fn new(db: Db, registry: JobRegistry, audit: Model, providers: AuthProvidersConfig, is_development: bool) -> Self {
        Self {
            db,
            registry: Arc::new(registry),
            audit,
            providers,
            is_development,
            worker_id: format!("w-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
            batch: 5,
            // ponytail: fixed lease, no heartbeat; handlers running longer than this get
            // re-run by another worker. Add a heartbeat UPDATE if you have long jobs.
            lease: Duration::minutes(5),
        }
    }

    /// One pass: re-queue orphans, fire due schedules, run a batch of jobs, send mail.
    /// Returns the number of jobs executed. Tests call this directly.
    pub async fn tick(&self) -> ApiResult<usize> {
        self.recover_orphans().await?;
        self.fire_schedules().await?;
        let jobs = self.claim().await?;
        for j in &jobs {
            self.run(j).await?;
        }
        outbox::drain(&self.db, &self.providers, self.is_development, 10).await?;
        Ok(jobs.len())
    }

    /// `workers` independent loops polling every `poll` (or woken early via Redis Pub/Sub) until `shutdown` flips.
    pub fn spawn(self, workers: usize, poll: StdDuration, shutdown: watch::Receiver<bool>) -> JoinHandle<()> {
        let wake = Arc::new(tokio::sync::Notify::new());
        let pubsub_task = self.db.cache.as_ref().map(|cache| {
            let url = cache.redis_url().to_string();
            let channel = cache.prefixed("jobs:wake");
            let wake_tx = wake.clone();
            let mut stop = shutdown.clone();
            tokio::spawn(async move {
                use futures::StreamExt;
                let Ok(client) = redis::Client::open(url.as_str()) else { return };
                let Ok(mut pubsub) = client.get_async_pubsub().await else { return };
                if pubsub.subscribe(&channel).await.is_err() {
                    return;
                }
                let mut stream = pubsub.on_message();
                loop {
                    tokio::select! {
                        msg = stream.next() => {
                            if msg.is_none() { break; }
                            wake_tx.notify_one();
                        }
                        r = stop.changed() => if r.is_err() || *stop.borrow() { break },
                    }
                }
            })
        });

        let loops: Vec<JoinHandle<()>> = (0..workers.max(1))
            .map(|i| {
                let mut me = self.clone();
                me.worker_id = format!("{}-{i}", self.worker_id);
                let mut stop = shutdown.clone();
                let wake_rx = wake.clone();
                tokio::spawn(async move {
                    let mut every = tokio::time::interval(poll);
                    loop {
                        tokio::select! {
                            _ = every.tick() => {
                                if let Err(e) = me.tick().await {
                                    tracing::warn!(worker = %me.worker_id, "job tick failed: {}", e.message);
                                }
                            }
                            _ = wake_rx.notified() => {
                                if let Err(e) = me.tick().await {
                                    tracing::warn!(worker = %me.worker_id, "job wake tick failed: {}", e.message);
                                }
                            }
                            r = stop.changed() => if r.is_err() || *stop.borrow() { break },
                        }
                    }
                    tracing::info!(worker = %me.worker_id, "job worker stopped");
                })
            })
            .collect();
        tokio::spawn(async move {
            for l in loops {
                let _ = l.await;
            }
            if let Some(t) = pubsub_task {
                let _ = t.await;
            }
        })
    }

    async fn recover_orphans(&self) -> ApiResult<()> {
        let db = &self.db;
        db.query(
            &format!(
                "UPDATE jobs SET status = 'pending', locked_at = NULL, locked_by = NULL \
                 WHERE status = 'processing' AND locked_at < {}",
                db.ts()
            ),
            &[DbValue::from(ts(now() - self.lease))],
        )
        .await?;
        Ok(())
    }

    /// Claims up to `batch` due jobs in one statement; concurrent workers never get the
    /// same row (`FOR UPDATE SKIP LOCKED`).
    async fn claim(&self) -> ApiResult<Vec<RowMap>> {
        let db = &self.db;
        let t = ts(now());
        Ok(db
            .query(
                &format!(
                    "UPDATE jobs SET status = 'processing', locked_at = {ts}, locked_by = ? \
                     WHERE job_id IN (SELECT job_id FROM jobs WHERE status IN ('pending', 'waiting') AND run_at <= {ts} \
                     ORDER BY run_at LIMIT ?{skip}) \
                     RETURNING job_id, tenant_id, job_type, payload, attempts, max_attempts, step_state",
                    ts = db.ts(),
                    skip = db.skip_locked()
                ),
                &[
                    DbValue::from(t.as_str()),
                    DbValue::from(self.worker_id.as_str()),
                    DbValue::from(t.as_str()),
                    DbValue::from(self.batch),
                ],
            )
            .await?)
    }

    async fn run(&self, j: &RowMap) -> ApiResult<()> {
        let job_id = get_i64(j, "job_id").unwrap_or_default();
        let tenant_id = get_str(j, "tenant_id").unwrap_or_default();
        let job_type = get_str(j, "job_type").unwrap_or_default();
        let attempts = get_i64(j, "attempts").unwrap_or_default();
        let max_attempts = get_i64(j, "max_attempts").unwrap_or(5);
        let parse = |k| get_str(j, k).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
        let ctx = JobCtx { job_id, tenant_id: tenant_id.clone(), attempts, step_state: parse("step_state"), db: self.db.clone() };

        let outcome = match self.registry.handlers.get(&job_type) {
            Some((run, _)) => run(parse("payload"), ctx).await,
            None => JobOutcome::Fail(format!("No handler registered for job_type '{job_type}'")),
        };

        let db = &self.db;
        let (status, set, params, event): (&str, String, Vec<DbValue>, Option<Value>) = match outcome {
            JobOutcome::Completed(result) => (
                "completed",
                "result = ?, last_error = NULL".into(),
                vec![DbValue::from(result.to_string())],
                Some(json!({ "job_type": job_type })),
            ),
            JobOutcome::Retry { error, step_state, delay_secs } if attempts + 1 < max_attempts => {
                let backoff = delay_secs.unwrap_or(2 << (attempts + 1).min(10));
                (
                    "pending",
                    format!("attempts = ?, last_error = ?, step_state = ?, run_at = {}", db.ts()),
                    vec![
                        DbValue::from(attempts + 1),
                        DbValue::from(error),
                        DbValue::from(step_state.to_string()),
                        DbValue::from(ts(now() + Duration::seconds(backoff.max(0)))),
                    ],
                    None,
                )
            }
            JobOutcome::Retry { error, step_state, .. } => (
                "dead",
                "attempts = ?, last_error = ?, step_state = ?".into(),
                vec![DbValue::from(attempts + 1), DbValue::from(error.as_str()), DbValue::from(step_state.to_string())],
                Some(json!({ "job_type": job_type, "error": error, "attempts": attempts + 1 })),
            ),
            JobOutcome::Wait { reason, step_state, wait_secs } => (
                "waiting",
                format!("last_error = ?, step_state = ?, run_at = {}", db.ts()),
                vec![
                    DbValue::from(reason),
                    DbValue::from(step_state.to_string()),
                    DbValue::from(ts(now() + Duration::seconds(wait_secs.clamp(1, 86_400)))),
                ],
                None,
            ),
            JobOutcome::Fail(error) => (
                "dead",
                "last_error = ?".into(),
                vec![DbValue::from(error.as_str())],
                Some(json!({ "job_type": job_type, "error": error })),
            ),
        };
        let mut all = vec![DbValue::from(status)];
        all.extend(params);
        all.extend([DbValue::from(ts(now())), DbValue::from(job_id), DbValue::from(self.worker_id.as_str())]);
        // `locked_by = me`: if the lease expired and someone else re-ran the job, their
        // result wins and ours is dropped.
        db.query(
            &format!(
                "UPDATE jobs SET status = ?, {set}, locked_at = NULL, locked_by = NULL, modified_at = {} \
                 WHERE job_id = ? AND locked_by = ?",
                db.ts()
            ),
            &all,
        )
        .await?;
        if let Some(details) = event {
            let action = if status == "completed" { "JOB_COMPLETED" } else { "JOB_DEAD" };
            if let Err(e) = log_audit_event(&self.audit, &tenant_id, "system-worker", action, "jobs", &job_id.to_string(), Some(details)).await {
                tracing::error!(tenant_id, action, job_id, "Audit log write failed: {e}");
            }
        }
        Ok(())
    }

    /// Enqueues a job for every enabled schedule that is due, then moves its `next_run_at`
    /// forward. The guarded UPDATE makes each firing happen once across workers; runs
    /// missed while the app was down collapse into one.
    async fn fire_schedules(&self) -> ApiResult<()> {
        let db = &self.db;
        let t = ts(now());
        let due = db
            .query(
                &format!(
                    "SELECT schedule_id, tenant_id, job_type, payload, cron, created_by FROM job_schedules \
                     WHERE enabled = ? AND next_run_at <= {} ORDER BY next_run_at LIMIT 50",
                    db.ts()
                ),
                &[DbValue::Bool(true), DbValue::from(t.as_str())],
            )
            .await?;
        for s in due {
            let id = get_i64(&s, "schedule_id").unwrap_or_default();
            let expr = get_str(&s, "cron").unwrap_or_default();
            let next = match next_cron(&expr, Utc::now()) {
                Ok(n) => n,
                Err(e) => {
                    tracing::warn!(schedule_id = id, "{e}; disabling schedule");
                    db.query("UPDATE job_schedules SET enabled = ? WHERE schedule_id = ?", &[DbValue::Bool(false), DbValue::from(id)]).await?;
                    continue;
                }
            };
            let won = db
                .query(
                    &format!(
                        "UPDATE job_schedules SET next_run_at = {ts}, last_run_at = {ts} \
                         WHERE schedule_id = ? AND next_run_at <= {ts} RETURNING schedule_id",
                        ts = db.ts()
                    ),
                    &[DbValue::from(ts(next)), DbValue::from(t.as_str()), DbValue::from(id), DbValue::from(t.as_str())],
                )
                .await?;
            if won.is_empty() {
                continue;
            }
            let payload: Value = get_str(&s, "payload").and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_else(|| json!({}));
            let job_type = get_str(&s, "job_type").unwrap_or_default();
            let tenant = get_str(&s, "tenant_id").unwrap_or_default();
            enqueue(db, &tenant, &job_type, &payload, EnqueueOpts { created_by: get_str(&s, "created_by"), ..Default::default() }).await?;
        }
        Ok(())
    }
}

/// Schedule JSON representation for schedule listings.
pub fn schedule_json(r: &RowMap) -> Value {
    json!({
        "schedule_id": get_i64(r, "schedule_id"),
        "name": get_str(r, "name"),
        "job_type": get_str(r, "job_type"),
        "payload": get_str(r, "payload").and_then(|p| serde_json::from_str::<Value>(&p).ok()),
        "cron": get_str(r, "cron"),
        "enabled": get_bool(r, "enabled"),
        "next_run_at": get_str(r, "next_run_at"),
        "last_run_at": get_str(r, "last_run_at"),
        "created_by": get_str(r, "created_by"),
        "created_at": get_str(r, "created_at"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_next_and_registry_checks() {
        let t = chrono::DateTime::parse_from_rfc3339("2026-01-01T10:07:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(next_cron("*/15 * * * *", t).unwrap().to_rfc3339(), "2026-01-01T10:15:00+00:00");
        assert!(next_cron("not cron", t).is_err());

        #[derive(serde::Deserialize)]
        struct P {
            #[allow(dead_code)]
            n: i64,
        }
        let r = JobRegistry::default().register("x", |_: P, _| async { JobOutcome::Completed(json!({})) });
        assert!(r.check("x", &json!({ "n": 1 })).is_ok());
        assert!(r.check("x", &json!({ "n": "nope" })).is_err());
        assert!(r.check("y", &json!({})).is_err());
    }
}
