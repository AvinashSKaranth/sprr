use std::sync::Arc;
use axum::{
    extract::{Extension, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::from_fn_with_state,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use dbmr::core::types::{json_to_row, row_to_json};
use dbmr::http::{create_model_router_with, RouterOptions};
use dbmr::{CurrentUser, DatabaseAdapter, DbValue, Model, ModelHooks, Scope};
use serde_json::{json, Value};

use crate::authz::{authorize, request_ctx, Action, Guard};
use crate::db::Db;
use crate::modules::jobs::enqueue_job;

pub fn build_item_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    build_item_model_with_jobs(db, None)
}

pub fn build_item_model_with_jobs(
    db: Arc<dyn DatabaseAdapter>,
    jobs: Option<Model>,
) -> Result<Model, dbmr::AppError> {
    let mut hooks = ModelHooks::new()
        .before_create(|mut r, ctx| async move {
            if let Some(user_id) = ctx.user.get("user_id").or_else(|| ctx.user.get("id")) {
                r.insert("created_by".into(), user_id.to_string().into());
            }
            Ok(r)
        })
        .before_save(|mut r, ctx| async move {
            if let Some(user_id) = ctx.user.get("user_id").or_else(|| ctx.user.get("id")) {
                r.insert("updated_by".into(), user_id.to_string().into());
            }
            Ok(r)
        });

    if let Some(jobs_model) = jobs {
        hooks = hooks.after_create(move |created, _ctx| {
            let jobs_model = jobs_model.clone();
            async move {
                let tenant_id = match created.get("tenant_id") {
                    Some(DbValue::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let item_id = match created.get("item_id") {
                    Some(DbValue::Int(id)) => Some(*id as i64),
                    _ => None,
                };
                let title = match created.get("title") {
                    Some(DbValue::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                if !tenant_id.is_empty() {
                    tokio::spawn(async move {
                        let _ = enqueue_job(
                            &jobs_model,
                            &tenant_id,
                            "process_item",
                            json!({ "item_id": item_id, "title": title }),
                            5,
                            0,
                            None,
                        )
                        .await;
                    });
                }
                Ok(created)
            }
        });
    }

    Model::builder(db, "items")
        .primary_key("item_id")
        .column("item_id", "integer")
        .column("tenant_id", "required|string")
        .column("title", "required|string|maxLength:150")
        .column("description", "string|nullable")
        .column("status", "string")
        .column("version", "integer")
        .column("is_deleted", "boolean")
        .column("created_by", "string|nullable")
        .column("updated_by", "string|nullable")
        .column("approved_by", "string|nullable")
        .column("approved_at", "string|nullable")
        .column("created_at", "string|nullable")
        .column("modified_at", "string|nullable")
        .created_at("created_at")
        .modified_at("modified_at")
        .safe_delete("is_deleted")
        .version_column("version")
        .require_scope(["tenant_id"])
        .search_columns(["title", "description"])
        .hooks(hooks)
        .build()
}

fn item_etag(v: &Value) -> Option<HeaderValue> {
    v.get("version")
        .and_then(|ver| ver.as_i64())
        .and_then(|ver| HeaderValue::from_str(&format!("\"{ver}\"")).ok())
}

async fn get_item_handler(
    State(items): State<Model>,
    Path(id): Path<i64>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let ctx = request_ctx(user, scope);
    let rec = items
        .by_id(id, &ctx)
        .await
        .map_err(|e| {
            let status = StatusCode::from_u16(e.status_code())
                .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            (status, Json(json!({ "message": e.message(), "type": "danger" })))
        })?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found", "type": "danger" }))))?;

    let v = row_to_json(&rec);
    let mut headers = HeaderMap::new();
    if let Some(etag) = item_etag(&v) {
        headers.insert(header::ETAG, etag);
    }
    Ok((StatusCode::OK, headers, Json(v)))
}

async fn patch_item_handler(
    State(items): State<Model>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Json(mut body): Json<Value>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let ctx = request_ctx(user, scope);
    if let Some(obj) = body.as_object_mut() {
        obj.insert("item_id".to_string(), json!(id));
        if obj.get("version").is_none_or(Value::is_null) {
            if let Some(if_match) = headers
                .get(header::IF_MATCH)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim().trim_start_matches("W/").trim_matches('"'))
                .and_then(|v| v.parse::<i64>().ok())
            {
                obj.insert("version".to_string(), json!(if_match));
            }
        }
    }

    let updated = items
        .patch(json_to_row(&body), &ctx)
        .await
        .map_err(|e| {
            let status = StatusCode::from_u16(e.status_code())
                .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            (status, Json(json!({ "message": e.message(), "type": "danger" })))
        })?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found", "type": "danger" }))))?;

    let v = row_to_json(&updated);
    let mut resp_headers = HeaderMap::new();
    if let Some(etag) = item_etag(&v) {
        resp_headers.insert(header::ETAG, etag);
    }
    Ok((StatusCode::OK, resp_headers, Json(v)))
}

async fn delete_item_handler(
    State(items): State<Model>,
    Path(id): Path<i64>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let ctx = request_ctx(user, scope);
    let summary = items
        .remove(json!({ "item_id": id }), &ctx)
        .await
        .map_err(|e| {
            let status = StatusCode::from_u16(e.status_code())
                .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            (status, Json(json!({ "message": e.message(), "type": "danger" })))
        })?;
    if summary.rows == 0 {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found", "type": "danger" }))));
    }
    Ok(Json(json!({ "rows": summary.rows, "message": "Deleted", "type": "success" })))
}

/// Approve: requires `items.approve`; the record must be inside the caller's scope.
async fn approve_item_handler(
    State(items): State<Model>,
    Path(id): Path<i64>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    let ctx = request_ctx(user, scope);
    let fail = |e: dbmr::AppError| {
        let status = StatusCode::from_u16(e.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, Json(json!({ "message": e.message(), "type": "danger" })))
    };
    let not_found = || (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found", "type": "danger" })));
    let rec = items.by_id(id, &ctx).await.map_err(fail)?.ok_or_else(not_found)?;
    let approver = ctx.user.get("user_id").map(|v| v.to_string()).unwrap_or_default();
    let mut patch = json!({
        "item_id": id,
        "approved_by": approver,
        "approved_at": crate::util::ts(crate::util::now()),
    });
    patch["version"] = json!(crate::util::get_i64(&rec, "version").unwrap_or(1));
    let updated = items
        .patch(json_to_row(&patch), &ctx)
        .await
        .map_err(fail)?
        .ok_or_else(not_found)?;
    Ok(Json(row_to_json(&updated)))
}

pub fn items_router(items: Model, db: Db) -> Router {
    let collection_opts = RouterOptions {
        get: false,
        patch: false,
        delete: false,
        ..RouterOptions::default()
    };
    let guard = Guard::new(db, "items", Some("created_by"));

    let approve = Router::new()
        .route("/{id}/approve", post(approve_item_handler))
        .with_state(items.clone())
        .route_layer(from_fn_with_state(guard.clone().action(Action::Approve), authorize));

    let main = Router::new()
        .route(
            "/{id}",
            get(get_item_handler)
                .patch(patch_item_handler)
                .delete(delete_item_handler),
        )
        .with_state(items.clone())
        .fallback_service(create_model_router_with(items, collection_opts))
        .layer(from_fn_with_state(guard, authorize));

    approve.merge(main)
}
