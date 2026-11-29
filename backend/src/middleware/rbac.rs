use axum::{
    extract::Request,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use dbmr::CurrentUser;
use serde_json::json;

/// Ensures that the authenticated user possesses one of the required roles
pub fn require_role(allowed_roles: Vec<&'static str>) -> impl Fn(Request, Next) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response> + Send>> + Clone {
    move |req: Request, next: Next| {
        let allowed = allowed_roles.clone();
        Box::pin(async move {
            let role = req
                .extensions()
                .get::<CurrentUser>()
                .and_then(|u| u.0.get("role").and_then(|r| r.as_str()))
                .unwrap_or("anonymous");

            if allowed.contains(&role) {
                next.run(req).await
            } else {
                (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "message": format!("Access denied: role '{}' lacks required privileges", role),
                        "type": "danger"
                    })),
                )
                    .into_response()
            }
        })
    }
}

/// Prevents 'viewer' roles from executing write actions (POST, PUT, PATCH, DELETE)
pub async fn writers_only_middleware(req: Request, next: Next) -> Response {
    let method = req.method().as_str();
    let is_read = matches!(method, "GET" | "HEAD" | "OPTIONS");

    if is_read {
        return next.run(req).await;
    }

    let role = req
        .extensions()
        .get::<CurrentUser>()
        .and_then(|u| u.0.get("role").and_then(|r| r.as_str()))
        .unwrap_or("anonymous");

    if role == "viewer" {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "message": "Forbidden: Viewers have read-only access and cannot perform write operations.",
                "type": "danger"
            })),
        )
            .into_response();
    }

    next.run(req).await
}
