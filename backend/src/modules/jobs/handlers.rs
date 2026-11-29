//! Job types. To add one: define a payload struct, write an `async fn(Payload, JobCtx)
//! -> JobOutcome`, and `.register("name", f)` it below. Nothing else needs editing.
use dbmr::DbValue;
use serde::Deserialize;
use serde_json::{json, Value};

use super::runner::{JobCtx, JobOutcome, JobRegistry};

pub fn registry() -> JobRegistry {
    JobRegistry::default()
        .register("process_item", process_item)
        .register("echo", |payload: Value, _| async move { JobOutcome::Completed(json!({ "echo": payload })) })
}

/// Example multi-step job with checkpoints. `wait_secs` / `fail_until_attempt` exist to
/// demo (and test) the wait and retry paths.
#[derive(Deserialize)]
pub struct ProcessItem {
    pub item_id: Option<i64>,
    pub title: Option<String>,
    pub wait_secs: Option<i64>,
    pub fail_until_attempt: Option<i64>,
}

fn done(state: &Value, step: &str) -> bool {
    state.get(step).and_then(Value::as_bool).unwrap_or(false)
}

async fn process_item(p: ProcessItem, ctx: JobCtx) -> JobOutcome {
    let mut state = ctx.step_state;
    if !done(&state, "validated") {
        if let Some(id) = p.item_id {
            let found = ctx
                .db
                .query(
                    "SELECT item_id FROM items WHERE item_id = ? AND tenant_id = ?",
                    &[DbValue::from(id), DbValue::from(ctx.tenant_id.as_str())],
                )
                .await;
            match found {
                Ok(rows) if rows.is_empty() => return JobOutcome::Fail(format!("Item {id} not found")),
                Err(e) => return JobOutcome::Retry { error: e.message().to_string(), step_state: state, delay_secs: None },
                Ok(_) => {}
            }
        }
        state["validated"] = json!(true);
    }
    if let Some(wait_secs) = p.wait_secs {
        if !done(&state, "waited") {
            state["waited"] = json!(true);
            return JobOutcome::Wait { reason: "Waiting for external readiness signal".into(), step_state: state, wait_secs };
        }
    }
    if !done(&state, "enriched") {
        if ctx.attempts < p.fail_until_attempt.unwrap_or(0) {
            return JobOutcome::Retry {
                error: format!("Transient failure at enrich step (attempt {})", ctx.attempts + 1),
                step_state: state,
                delay_secs: Some(0),
            };
        }
        state["enriched"] = json!(true);
    }
    JobOutcome::Completed(json!({ "status": "processed", "item_id": p.item_id, "title": p.title, "steps": state }))
}
