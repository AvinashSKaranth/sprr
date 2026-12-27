//! File uploads behind `object_store` (local disk or S3). Keys are
//! `tenants/<tenant_id>/<uuid>`, so a key can never cross workspaces and the user's
//! filename never reaches the storage path. Access goes through the `files` row, which
//! the `authorize` guard scopes like any other module (own / tenant / global).
use std::sync::Arc;

use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Extension, Multipart, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, get_service},
    Json, Router,
};
use dbmr::http::{create_model_router_with, RouterOptions};
use dbmr::{CurrentUser, DatabaseAdapter, DbValue, Model, Query, Scope};
use object_store::{path::Path as StorePath, ObjectStore, ObjectStoreExt, PutPayload};
use serde_json::json;

use crate::authz::{authorize, principal, request_ctx, Guard, Principal};
use crate::config::Config;
use crate::db::Db;
use crate::modules::audit::log_audit_event;
use crate::util::{bad_request, get_i64, get_str, not_found, ApiResult};

pub fn build_file_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "files")
        .primary_key("file_id")
        .column("file_id", "integer")
        .column("tenant_id", "required|string")
        .column("storage_key", "required|string")
        .column("filename", "required|string")
        .column("content_type", "string")
        .column("size_bytes", "integer")
        .column("sha256", "string")
        .column("created_by", "string|nullable")
        .column("created_at", "string|nullable")
        .created_at("created_at")
        .require_scope(["tenant_id"])
        .hidden(["storage_key"])
        .search_columns(["filename", "content_type"])
        .build()
}

pub fn build_store(config: &Config) -> Result<Arc<dyn ObjectStore>, String> {
    match &config.s3_bucket {
        Some(bucket) => object_store::aws::AmazonS3Builder::from_env()
            .with_bucket_name(bucket)
            .build()
            .map(|s| Arc::new(s) as Arc<dyn ObjectStore>)
            .map_err(|e| format!("S3 storage: {e}")),
        None => {
            std::fs::create_dir_all(&config.storage_dir).map_err(|e| format!("STORAGE_DIR {}: {e}", config.storage_dir))?;
            object_store::local::LocalFileSystem::new_with_prefix(&config.storage_dir)
                .map(|s| Arc::new(s) as Arc<dyn ObjectStore>)
                .map_err(|e| format!("STORAGE_DIR {}: {e}", config.storage_dir))
        }
    }
}

#[derive(Clone)]
pub struct FileApi {
    pub files: Model,
    pub db: Db,
    pub audit: Model,
    pub store: Arc<dyn ObjectStore>,
    pub max_bytes: usize,
}

pub fn files_router(st: FileApi) -> Router {
    let guard = Guard::new(st.db.clone(), "files", Some("created_by"));
    // GETs on "/" and "/{id}" go to dbmr's list/get; a route with only POST/DELETE would
    // answer GET with 405 instead of falling back.
    let model = create_model_router_with(st.files.clone(), RouterOptions { list: true, get: true, ..RouterOptions::read_only() });
    Router::new()
        .route("/", get_service(model.clone()).post(upload))
        .route("/{file_id}", get_service(model.clone()).delete(remove))
        .route("/{file_id}/content", get(download))
        .with_state(st.clone())
        .fallback_service(model)
        // Multipart framing overhead on top of the file itself.
        .layer(DefaultBodyLimit::max(st.max_bytes + 64 * 1024))
        .layer(axum::middleware::from_fn_with_state(guard, authorize))
}

/// Keeps a display name safe for Content-Disposition and logs.
fn clean_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | ';'))
        .take(200)
        .collect();
    if cleaned.trim().is_empty() { "file".into() } else { cleaned.trim().to_string() }
}

/// Allows safe MIME `type/subtype` strings; forces binary download for active/untrusted types.
fn clean_content_type(raw: &str) -> String {
    let base = raw.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let Some((ty, sub)) = base.split_once('/') else {
        return "application/octet-stream".into();
    };
    let ok_part = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+'))
    };
    if !ok_part(ty) || !ok_part(sub) {
        return "application/octet-stream".into();
    }
    if matches!(base.as_str(), "text/html" | "application/xhtml+xml" | "image/svg+xml" | "text/javascript" | "application/javascript") {
        return "application/octet-stream".into();
    }
    format!("{ty}/{sub}")
}

/// `multipart/form-data` with one `file` field. Returns the stored row.
async fn upload(
    State(st): State<FileApi>,
    p: Option<Extension<Principal>>,
    mut form: Multipart,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let tenant = p.tenant()?.to_string();
    let field = loop {
        match form.next_field().await.map_err(|e| bad_request(format!("Invalid upload: {e}")))? {
            Some(f) if f.name() == Some("file") => break f,
            Some(_) => continue,
            None => return Err(bad_request("Missing 'file' field.")),
        }
    };
    let filename = clean_filename(field.file_name().unwrap_or("file"));
    let content_type = clean_content_type(field.content_type().unwrap_or("application/octet-stream"));
    // ponytail: buffered in memory (bounded by MAX_UPLOAD_MB); switch to put_multipart
    // streaming if uploads get large.
    let bytes = field.bytes().await.map_err(|e| bad_request(format!("Upload failed (max {} bytes?): {e}", st.max_bytes)))?;
    if bytes.is_empty() {
        return Err(bad_request("File is empty."));
    }
    if bytes.len() > st.max_bytes {
        return Err(crate::util::err(StatusCode::PAYLOAD_TOO_LARGE, format!("File exceeds {} bytes.", st.max_bytes)));
    }
    let key = format!("tenants/{tenant}/{}", uuid::Uuid::new_v4().simple());
    let sha = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(&bytes))
    };
    let size = bytes.len() as i64;
    st.store
        .put(&StorePath::from(key.as_str()), PutPayload::from_bytes(bytes))
        .await
        .map_err(|e| format!("Storage write failed: {e}"))?;
    let rows = st
        .db
        .query(
            "INSERT INTO files (tenant_id, storage_key, filename, content_type, size_bytes, sha256, created_by) \
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING file_id",
            &[
                DbValue::from(tenant.as_str()),
                DbValue::from(key.as_str()),
                DbValue::from(filename.as_str()),
                DbValue::from(content_type.as_str()),
                DbValue::from(size),
                DbValue::from(sha.as_str()),
                DbValue::from(p.user_id.to_string()),
            ],
        )
        .await;
    let id = match rows {
        Ok(r) => r.first().and_then(|r| get_i64(r, "file_id")).unwrap_or_default(),
        Err(e) => {
            let _ = st.store.delete(&StorePath::from(key.as_str())).await;
            return Err(e.into());
        }
    };
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "FILE_UPLOAD", "files", &id.to_string(), Some(json!({ "filename": filename, "size_bytes": size }))).await;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "file_id": id, "filename": filename, "content_type": content_type, "size_bytes": size, "sha256": sha })),
    ))
}

/// Finds the row through the caller's scope; `None` → 404 (also for other tenants' files).
async fn scoped_row(
    st: &FileApi,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    id: i64,
) -> ApiResult<dbmr::RowMap> {
    let ctx = request_ctx(user, scope);
    let found = st.files.find_one(Query::new().eq("file_id", id), &ctx).await?;
    found.ok_or_else(|| not_found("File not found."))?;
    // The model hides storage_key from API output, so read it directly once access is proven.
    let rows = st.db.query("SELECT * FROM files WHERE file_id = ?", &[DbValue::from(id)]).await?;
    rows.into_iter().next().ok_or_else(|| not_found("File not found."))
}

async fn download(
    State(st): State<FileApi>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let row = scoped_row(&st, user, scope, id).await?;
    let key = get_str(&row, "storage_key").unwrap_or_default();
    let obj = st.store.get(&StorePath::from(key.as_str())).await.map_err(|e| match e {
        object_store::Error::NotFound { .. } => not_found("File content is missing."),
        e => format!("Storage read failed: {e}").into(),
    })?;
    let filename = get_str(&row, "filename").unwrap_or_else(|| "file".into());
    Ok((
        [
            (header::CONTENT_TYPE, clean_content_type(&get_str(&row, "content_type").unwrap_or_else(|| "application/octet-stream".into()))),
            // Always a download: user-supplied HTML/SVG must never render on our origin.
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"; filename*=UTF-8''{}", urlencoding::encode(&filename))),
            (header::CONTENT_LENGTH, get_i64(&row, "size_bytes").unwrap_or_default().to_string()),
        ],
        Body::from_stream(obj.into_stream()),
    )
        .into_response())
}

async fn remove(
    State(st): State<FileApi>,
    p: Option<Extension<Principal>>,
    user: Option<Extension<CurrentUser>>,
    scope: Option<Extension<Scope>>,
    Path(id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = principal(p)?;
    let row = scoped_row(&st, user, scope, id).await?;
    st.db.query("DELETE FROM files WHERE file_id = ?", &[DbValue::from(id)]).await?;
    let key = get_str(&row, "storage_key").unwrap_or_default();
    if let Err(e) = st.store.delete(&StorePath::from(key.as_str())).await {
        // ponytail: orphaned object left behind; a periodic sweep job can reconcile.
        tracing::warn!(file_id = id, "object delete failed: {e}");
    }
    let tenant = get_str(&row, "tenant_id").unwrap_or_default();
    let _ = log_audit_event(&st.audit, &tenant, &p.user_id.to_string(), "FILE_DELETE", "files", &id.to_string(), None).await;
    Ok(Json(json!({ "message": "File deleted", "type": "success" })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn filenames_are_sanitised() {
        assert_eq!(super::clean_filename("../../etc/passwd"), "passwd");
        assert_eq!(super::clean_filename("C:\\x\\a\"b;c.txt"), "abc.txt");
        assert_eq!(super::clean_filename("  "), "file");
    }

    #[test]
    fn content_types_are_sanitised() {
        assert_eq!(super::clean_content_type("application/pdf"), "application/pdf");
        assert_eq!(super::clean_content_type("image/png; charset=utf-8"), "image/png");
        assert_eq!(super::clean_content_type("text/html"), "application/octet-stream");
        assert_eq!(super::clean_content_type("image/svg+xml"), "application/octet-stream");
        assert_eq!(super::clean_content_type("bad\r\nheader"), "application/octet-stream");
    }
}
