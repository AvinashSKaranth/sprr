use std::sync::Arc;
use axum::{middleware::from_fn_with_state, Router};
use dbmr::core::types::row;
use dbmr::http::{create_model_router_with, RouterOptions};
use dbmr::{Context, DatabaseAdapter, DbValue, Model, Query};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::authz::{authorize, Guard};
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
    let details_str = details.map(|d| d.to_string()).unwrap_or_default();
    let ctx = Context::system();
    // Serialise read-prev-hash + insert so concurrent events cannot fork the chain.
    // ponytail: in-process lock; with several app instances use a Postgres advisory lock.
    static CHAIN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = CHAIN.lock().await;

    // Compute ALCOA+ hash chain linked to the latest entry for this tenant
    let prev_hash = match audit_model
        .find(
            Query::new()
                .eq("tenant_id", tenant_id)
                .sort("-audit_log_id")
                .limit(1),
            &ctx,
        )
        .await
    {
        Ok(res) => res
            .data
            .first()
            .and_then(|r| match r.get("entry_hash") {
                Some(DbValue::Text(h)) => Some(h.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "GENESIS".to_string()),
        Err(_) => "GENESIS".to_string(),
    };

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

    audit_model
        .insert(
            row([
                ("tenant_id", DbValue::Text(tenant_id.to_string())),
                ("user_id", DbValue::Text(user_id.to_string())),
                ("action", DbValue::Text(action.to_string())),
                ("resource", DbValue::Text(resource.to_string())),
                ("resource_id", DbValue::Text(resource_id.to_string())),
                ("details", DbValue::Text(details_str)),
                ("prev_hash", DbValue::Text(prev_hash)),
                ("entry_hash", DbValue::Text(entry_hash)),
            ]),
            &ctx,
        )
        .await?;

    Ok(())
}

pub fn audit_router(audit: Model, db: Db) -> Router {
    create_model_router_with(audit, RouterOptions::read_only())
        .layer(from_fn_with_state(Guard::new(db, "audit", Some("user_id")), authorize))
}
