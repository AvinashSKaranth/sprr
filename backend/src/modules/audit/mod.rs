use std::sync::Arc;
use axum::{middleware::from_fn_with_state, Router};
use dbmr::{DatabaseAdapter, DbValue, Model, Transaction};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::authz::{authorize, Guard};
use dbmr::http::{create_model_router_with, RouterOptions};

use crate::db::Db;

pub fn build_audit_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "audit_logs")
        .primary_key("audit_log_id")
        .column("audit_log_id", "integer")
        .column("tenant_id", "required|string")
        .column("user_id", "required|string")
        .column("action", "required|string")
        .column("resource", "required|string")
        .column("resource_id", "required|string")
        .column("details", "string|nullable")
        .column("prev_hash", "string|nullable")
        .column("entry_hash", "string|nullable")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .require_scope(["tenant_id"])
        .search_columns(["action", "resource", "resource_id"])
        .build()
}

/// Audit write for handlers: who did what to which record. Every module calls this; do not write a private wrapper.
/// Best effort: a failed audit write never fails the request.
pub async fn record(audit: &Model, p: &crate::authz::Principal, tenant: &str, action: &str, resource: &str, id: &str, details: Value) {
    if let Err(e) = log_audit_event(audit, tenant, &p.user_id.to_string(), action, resource, id, Some(details)).await {
        tracing::error!(tenant, action, resource, resource_id = id, "Audit log write failed: {e}");
    }
}

pub async fn log_audit_event(
    audit_model: &Model,
    tenant_id: &str,
    user_id: &str,
    action: &str,
    resource: &str,
    resource_id: &str,
    details: Option<Value>,
) -> Result<(), dbmr::AppError> {
    let details_str = details.as_ref().map(|d| d.to_string()).unwrap_or_default();
    let details_db = match details {
        Some(d) => DbValue::Json(d),
        None => DbValue::Null,
    };
    let tx = Transaction::begin(audit_model.adapter().as_ref()).await?;
    {
        let txdb = tx.adapter();
        // Per-tenant Postgres transaction advisory lock keeps the hash chain linear across replicas.
        txdb.query(
            "SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtext('audit:' || $1))",
            &[DbValue::Text(tenant_id.to_string())],
        )
        .await?;

        let rows = txdb
            .query(
                "SELECT entry_hash FROM audit_logs WHERE tenant_id = $1 ORDER BY audit_log_id DESC LIMIT 1",
                &[DbValue::Text(tenant_id.to_string())],
            )
            .await?;
        let prev_hash = rows
            .first()
            .and_then(|r| match r.get("entry_hash") {
                Some(DbValue::Text(h)) => Some(h.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "GENESIS".to_string());

        let mut hasher = Sha256::new();
        hasher.update(prev_hash.as_bytes());
        hasher.update(b"|");
        hasher.update(tenant_id.as_bytes());
        hasher.update(b"|");
        hasher.update(user_id.as_bytes());
        hasher.update(b"|");
        hasher.update(action.as_bytes());
        hasher.update(b"|");
        hasher.update(resource.as_bytes());
        hasher.update(b"|");
        hasher.update(resource_id.as_bytes());
        hasher.update(b"|");
        hasher.update(details_str.as_bytes());
        let entry_hash = hex::encode(hasher.finalize());

        txdb.query(
            "INSERT INTO audit_logs (tenant_id, user_id, action, resource, resource_id, details, prev_hash, entry_hash) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                DbValue::Text(tenant_id.to_string()),
                DbValue::Text(user_id.to_string()),
                DbValue::Text(action.to_string()),
                DbValue::Text(resource.to_string()),
                DbValue::Text(resource_id.to_string()),
                details_db,
                DbValue::Text(prev_hash),
                DbValue::Text(entry_hash),
            ],
        )
        .await?;
    }
    tx.commit().await?;

    Ok(())
}

pub fn audit_router(audit: Model, db: Db) -> Router {
    create_model_router_with(audit, RouterOptions::read_only())
        .layer(from_fn_with_state(Guard::new(db, "audit", Some("user_id")), authorize))
}
