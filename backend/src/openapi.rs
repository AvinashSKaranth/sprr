//! OpenAPI for the hand-written endpoints (auth, RBAC, API keys, workspaces, job/file
//! extras). dbmr generates the model CRUD paths; [`extend`] merges these in so
//! `/openapi.json` describes the whole API and the frontend client can be generated
//! from it (`npm run gen:api`). Keep this in sync when adding a route; the
//! `openapi_snapshot` test fails if the checked-in spec drifts.
use serde_json::{json, Map, Value};

fn s() -> Value {
    json!({ "type": "string" })
}
fn ns() -> Value {
    json!({ "type": ["string", "null"] })
}
fn i() -> Value {
    json!({ "type": "integer" })
}
fn ni() -> Value {
    json!({ "type": ["integer", "null"] })
}
fn b() -> Value {
    json!({ "type": "boolean" })
}
fn r(name: &str) -> Value {
    json!({ "$ref": format!("#/components/schemas/{name}") })
}
fn arr(v: Value) -> Value {
    json!({ "type": "array", "items": v })
}
fn map(v: Value) -> Value {
    json!({ "type": "object", "additionalProperties": v })
}
fn any() -> Value {
    json!({})
}

/// Object whose `req` properties are required and `opt` ones optional.
fn obj2(req: &[(&str, Value)], opt: &[(&str, Value)]) -> Value {
    let mut props = Map::new();
    for (k, v) in req.iter().chain(opt) {
        props.insert((*k).into(), v.clone());
    }
    let required: Vec<&str> = req.iter().map(|(k, _)| *k).collect();
    json!({ "type": "object", "properties": props, "required": required })
}
/// Object with every property required (response shapes).
fn obj(req: &[(&str, Value)]) -> Value {
    obj2(req, &[])
}
fn list(item: Value) -> Value {
    obj(&[("data", arr(item)), ("count", i())])
}

fn op(tag: &str, summary: &str, body: Option<Value>, status: u16, resp: Value) -> Value {
    let mut o = json!({
        "tags": [tag],
        "summary": summary,
        "responses": {
            status.to_string(): { "description": "OK", "content": { "application/json": { "schema": resp } } },
            "default": { "description": "Error", "content": { "application/json": { "schema": r("Error") } } },
        },
    });
    if let Some(b) = body {
        o["requestBody"] = json!({ "required": true, "content": { "application/json": { "schema": b } } });
    }
    o
}

fn path_params(path: &str) -> Vec<Value> {
    path
        .split('/')
        .filter_map(|seg| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
        .map(|name| {
            let schema = if name.ends_with("_id") && !matches!(name, "session_id" | "tenant_id" | "provider_id") { i() } else { s() };
            json!({ "name": name, "in": "path", "required": true, "schema": schema })
        })
        .collect()
}

fn msg() -> Value {
    obj2(&[("message", s())], &[("type", s())])
}

fn schemas() -> Map<String, Value> {
    let perm = obj2(
        &[],
        &[("read", b()), ("write", b()), ("update", b()), ("delete", b()), ("approve", b()), ("tenant", b()), ("global", b())],
    );
    let role_ref = obj(&[("role_id", i()), ("name", s())]);
    let user = obj(&[
        ("id", i()),
        ("user_id", i()),
        ("email", s()),
        ("tenant_id", ns()),
        ("is_superadmin", b()),
        ("mfa_enabled", b()),
        ("totp_name", ns()),
        ("email_verified", b()),
        ("roles", arr(r("RoleRef"))),
        ("permissions", map(r("Perm"))),
        ("session_id", ns()),
        ("api_key_id", ni()),
    ]);
    let mut m = Map::new();
    for (k, v) in [
        ("Perm", perm),
        ("RoleRef", role_ref),
        ("User", user),
        ("Message", msg()),
        ("Session", obj(&[("token", s()), ("csrf_token", s()), ("user", r("User"))])),
        (
            "LoginResult",
            obj2(&[], &[("token", s()), ("csrf_token", s()), ("user", r("User")), ("mfa_required", b()), ("mfa_token", s()), ("mfa_methods", arr(s()))]),
        ),
        ("Provider", obj(&[("id", s()), ("name", s()), ("kind", s())])),
        (
            "AuthProviderRecord",
            obj(&[
                ("provider_id", s()),
                ("name", s()),
                ("kind", s()),
                ("enabled", b()),
                ("client_id", ns()),
                ("has_secret", b()),
                ("auth_url", ns()),
                ("token_url", ns()),
                ("userinfo_url", ns()),
                ("scopes", ns()),
                ("saml_sso_url", ns()),
                ("saml_entity_id", ns()),
                ("created_at", ns()),
                ("updated_at", ns()),
            ]),
        ),
        (
            "PasskeyInfo",
            obj(&[("passkey_id", i()), ("name", s()), ("last_used_at", ns()), ("created_at", ns())]),
        ),
        (
            "SessionInfo",
            obj(&[
                ("session_id", s()),
                ("current", b()),
                ("tenant_id", ns()),
                ("user_agent", ns()),
                ("ip_address", ns()),
                ("created_at", ns()),
                ("last_seen_at", ns()),
                ("expires_at", ns()),
            ]),
        ),
        (
            "Role",
            obj(&[
                ("role_id", i()),
                ("name", s()),
                ("description", ns()),
                ("is_system", b()),
                ("member_count", i()),
                ("permissions", map(r("Perm"))),
            ]),
        ),
        (
            "Module",
            obj(&[("module_key", s()), ("name", s()), ("description", ns()), ("has_owner", b())]),
        ),
        (
            "Member",
            obj(&[
                ("user_id", i()),
                ("email", s()),
                ("email_verified", b()),
                ("mfa_enabled", b()),
                ("locked_until", ns()),
                ("joined_at", ns()),
                ("roles", arr(r("RoleRef"))),
            ]),
        ),
        (
            "Invite",
            obj(&[
                ("invite_id", i()),
                ("email", s()),
                ("role_ids", arr(i())),
                ("invited_by", ns()),
                ("expires_at", ns()),
                ("accepted_at", ns()),
                ("created_at", ns()),
            ]),
        ),
        (
            "Workspace",
            obj(&[
                ("tenant_id", s()),
                ("name", s()),
                ("status", ns()),
                ("billing_name", ns()),
                ("billing_email", ns()),
                ("billing_plan", ns()),
                ("billing_address", ns()),
                ("tax_id", ns()),
                ("ui_style", s()),
                ("ui_theme", s()),
                ("ui_font", s()),
                ("created_at", ns()),
                ("current", b()),
                ("can_admin", b()),
                ("roles", arr(s())),
            ]),
        ),
        (
            "ApiKey",
            obj(&[
                ("api_key_id", i()),
                ("name", s()),
                ("key_prefix", s()),
                ("role_id", i()),
                ("role_name", ns()),
                ("created_by", ns()),
                ("last_used_at", ns()),
                ("expires_at", ns()),
                ("revoked_at", ns()),
                ("created_at", ns()),
            ]),
        ),
        (
            "Schedule",
            obj(&[
                ("schedule_id", i()),
                ("name", s()),
                ("job_type", s()),
                ("payload", any()),
                ("cron", s()),
                ("enabled", b()),
                ("next_run_at", ns()),
                ("last_run_at", ns()),
                ("created_by", ns()),
                ("created_at", ns()),
            ]),
        ),
    ] {
        m.insert(k.into(), v);
    }
    m
}

/// (method, path, tag, summary, body, status, response)
type Route = (&'static str, &'static str, &'static str, &'static str, Option<Value>, u16, Value);

fn paths() -> Vec<Route> {
    vec![
        // --- auth
        ("get", "/api/auth/providers", "auth", "Enabled sign-in providers & registration setting", None, 200, obj2(&[("providers", arr(r("Provider")))], &[("allow_self_registration", b())])),
        ("get", "/api/auth/admin/settings", "auth", "Get platform auth settings (superadmin)", None, 200, obj(&[("allow_self_registration", b())])),
        ("patch", "/api/auth/admin/settings", "auth", "Update platform auth settings (superadmin)", Some(obj(&[("allow_self_registration", b())])), 200, obj(&[("allow_self_registration", b())])),
        ("get", "/api/auth/admin/providers", "auth", "List configured external identity providers (superadmin)", None, 200, list(r("AuthProviderRecord"))),
        ("post", "/api/auth/admin/providers", "auth", "Register or update an external identity provider (superadmin)", Some(obj2(&[("provider_id", s()), ("name", s()), ("kind", s())], &[("enabled", b()), ("client_id", s()), ("client_secret", s()), ("auth_url", s()), ("token_url", s()), ("userinfo_url", s()), ("scopes", s()), ("saml_sso_url", s()), ("saml_entity_id", s()), ("saml_cert_pem", s())])), 201, obj(&[("provider_id", s()), ("name", s()), ("kind", s()), ("enabled", b())])),
        ("patch", "/api/auth/admin/providers/{provider_id}", "auth", "Enable or disable an external identity provider (superadmin)", Some(obj(&[("enabled", b())])), 200, obj(&[("provider_id", s()), ("enabled", b())])),
        ("delete", "/api/auth/admin/providers/{provider_id}", "auth", "Delete an external identity provider (superadmin)", None, 200, r("Message")),
        ("post", "/api/auth/register", "auth", "Create an account and workspace", Some(obj2(&[("email", s()), ("password", s())], &[("tenant_name", s())])), 201, r("Session")),
        ("post", "/api/auth/login", "auth", "Sign in (may return an MFA challenge)", Some(obj2(&[("email", s()), ("password", s())], &[("tenant_id", s())])), 200, r("LoginResult")),
        ("post", "/api/auth/mfa/verify", "auth", "Complete an MFA challenge", Some(obj(&[("mfa_token", s()), ("code", s())])), 200, r("Session")),
        ("get", "/api/auth/me", "auth", "Current user", None, 200, obj(&[("user", r("User"))])),
        ("post", "/api/auth/logout", "auth", "Revoke this session", None, 200, r("Message")),
        ("post", "/api/auth/password", "auth", "Change password (revokes other sessions)", Some(obj(&[("current_password", s()), ("new_password", s())])), 200, r("Message")),
        ("post", "/api/auth/password/forgot", "auth", "Email a reset link", Some(obj(&[("email", s())])), 200, obj2(&[("message", s())], &[("dev_token", ns())])),
        ("post", "/api/auth/password/reset", "auth", "Reset with an emailed token", Some(obj(&[("token", s()), ("new_password", s())])), 200, r("Message")),
        ("post", "/api/auth/verify-email/request", "auth", "Email a verification link", None, 200, obj2(&[("message", s())], &[("dev_token", ns())])),
        ("post", "/api/auth/verify-email/confirm", "auth", "Confirm email with token", Some(obj(&[("token", s())])), 200, r("Message")),
        ("get", "/api/auth/sessions", "auth", "My active sessions", None, 200, list(r("SessionInfo"))),
        ("post", "/api/auth/sessions/revoke-others", "auth", "Sign out everywhere else", None, 200, r("Message")),
        ("delete", "/api/auth/sessions/{session_id}", "auth", "Revoke one session", None, 200, r("Message")),
        ("post", "/api/auth/mfa/setup", "auth", "Start TOTP enrolment", None, 200, obj(&[("secret", s()), ("otpauth_url", s())])),
        ("post", "/api/auth/mfa/enable", "auth", "Confirm TOTP enrolment", Some(obj2(&[("code", s())], &[("name", s())])), 200, obj(&[("message", s()), ("recovery_codes", arr(s()))])),
        ("post", "/api/auth/mfa/disable", "auth", "Turn off TOTP", Some(obj(&[("password", s()), ("code", s())])), 200, r("Message")),
        ("post", "/api/auth/mfa/recovery-codes", "auth", "Regenerate recovery codes", Some(obj(&[("code", s())])), 200, obj(&[("recovery_codes", arr(s()))])),
        ("get", "/api/auth/passkeys", "auth", "List my passkeys", None, 200, list(r("PasskeyInfo"))),
        ("delete", "/api/auth/passkeys/{passkey_id}", "auth", "Remove a passkey", None, 200, r("Message")),
        ("post", "/api/auth/passkeys/register/start", "auth", "Start WebAuthn passkey registration", None, 200, obj(&[("challenge_token", s()), ("publicKey", any())])),
        ("post", "/api/auth/passkeys/register/finish", "auth", "Finish WebAuthn passkey registration", Some(obj2(&[("challenge_token", s()), ("credential", any())], &[("name", s())])), 201, obj(&[("passkey_id", i()), ("name", s()), ("created_at", ns())])),
        ("post", "/api/auth/mfa/passkey/start", "auth", "Start Passkey MFA verification", Some(obj(&[("mfa_token", s())])), 200, obj(&[("challenge_token", s()), ("publicKey", any())])),
        ("post", "/api/auth/mfa/passkey/finish", "auth", "Finish Passkey MFA verification", Some(obj(&[("mfa_token", s()), ("challenge_token", s()), ("credential", any())])), 200, r("Session")),
        ("post", "/api/auth/invites/accept", "auth", "Accept a workspace invite", Some(obj2(&[("token", s())], &[("password", s())])), 200, r("Session")),
        ("post", "/api/auth/email/magic-link", "auth", "Email a sign-in code", Some(obj(&[("email", s())])), 200, obj2(&[("message", s())], &[("dev_code", ns())])),
        ("post", "/api/auth/email/verify", "auth", "Sign in with an emailed code", Some(obj(&[("email", s()), ("code", s())])), 200, r("Session")),
        // --- workspaces
        ("get", "/api/tenants", "tenants", "Workspaces I belong to", None, 200, obj2(&[("data", arr(r("Workspace"))), ("count", i())], &[("total", i())])),
        ("post", "/api/tenants", "tenants", "Create a workspace", Some(obj(&[("name", s())])), 201, obj(&[("tenant_id", s()), ("name", s())])),
        ("post", "/api/tenants/switch", "tenants", "Switch this session's workspace", Some(obj(&[("tenant_id", s())])), 200, obj2(&[("message", s()), ("tenant_id", s())], &[])),
        ("get", "/api/tenants/current", "tenants", "Current workspace", None, 200, obj(&[("tenant_id", s()), ("name", s()), ("status", ns()), ("billing_name", ns()), ("billing_email", ns()), ("billing_plan", ns()), ("billing_address", ns()), ("tax_id", ns()), ("ui_style", s()), ("ui_theme", s()), ("ui_font", s()), ("created_at", ns())])),
        ("patch", "/api/tenants/current", "tenants", "Rename current workspace", Some(obj(&[("name", s())])), 200, obj(&[("tenant_id", s()), ("name", s())])),
        ("patch", "/api/tenants/{tenant_id}", "tenants", "Update workspace name, billing & appearance", Some(obj2(&[], &[("name", s()), ("billing_name", s()), ("billing_email", s()), ("billing_plan", s()), ("billing_address", s()), ("tax_id", s()), ("ui_style", s()), ("ui_theme", s()), ("ui_font", s())])), 200, obj(&[("tenant_id", s()), ("name", s()), ("status", ns()), ("billing_name", ns()), ("billing_email", ns()), ("billing_plan", ns()), ("billing_address", ns()), ("tax_id", ns()), ("ui_style", s()), ("ui_theme", s()), ("ui_font", s()), ("created_at", ns())])),
        ("post", "/api/tenants/{tenant_id}/archive", "tenants", "Archive a workspace", None, 200, obj(&[("tenant_id", s()), ("status", s()), ("message", s())])),
        ("post", "/api/tenants/{tenant_id}/lock", "tenants", "Lock a workspace", None, 200, obj(&[("tenant_id", s()), ("status", s()), ("message", s())])),
        ("post", "/api/tenants/{tenant_id}/restore", "tenants", "Restore a workspace to active", None, 200, obj(&[("tenant_id", s()), ("status", s()), ("message", s())])),
        // --- rbac
        ("get", "/api/rbac/modules", "rbac", "Permission modules", None, 200, obj(&[("data", arr(r("Module")))])),
        ("get", "/api/rbac/roles", "rbac", "Roles in this workspace", None, 200, list(r("Role"))),
        ("post", "/api/rbac/roles", "rbac", "Create a role", Some(obj2(&[("name", s())], &[("description", s()), ("permissions", map(r("Perm")))])), 201, r("Role")),
        ("get", "/api/rbac/roles/{role_id}", "rbac", "Get a role", None, 200, r("Role")),
        ("patch", "/api/rbac/roles/{role_id}", "rbac", "Rename / describe a role", Some(obj2(&[], &[("name", s()), ("description", s())])), 200, r("Role")),
        ("delete", "/api/rbac/roles/{role_id}", "rbac", "Delete a custom role", None, 200, r("Message")),
        ("put", "/api/rbac/roles/{role_id}/permissions", "rbac", "Replace a role's permission matrix", Some(map(r("Perm"))), 200, r("Role")),
        ("get", "/api/rbac/members", "rbac", "Workspace members", None, 200, list(r("Member"))),
        ("post", "/api/rbac/members", "rbac", "Create a member account", Some(obj2(&[("email", s())], &[("role_ids", arr(i())), ("password", s())])), 201, obj2(&[("user_id", i()), ("email", s())], &[("dev_token", ns())])),
        ("delete", "/api/rbac/members/{user_id}", "rbac", "Remove a member", None, 200, r("Message")),
        ("put", "/api/rbac/members/{user_id}/roles", "rbac", "Set a member's roles", Some(obj(&[("role_ids", arr(i()))])), 200, r("Message")),
        ("get", "/api/rbac/invites", "rbac", "Pending invites", None, 200, list(r("Invite"))),
        ("post", "/api/rbac/invites", "rbac", "Invite by email", Some(obj2(&[("email", s())], &[("role_ids", arr(i()))])), 201, obj2(&[("invite_id", i()), ("email", s())], &[("token", ns()), ("expires_at", ns())])),
        ("delete", "/api/rbac/invites/{invite_id}", "rbac", "Revoke an invite", None, 200, r("Message")),
        // --- api keys
        ("get", "/api/api-keys", "api-keys", "API keys", None, 200, list(r("ApiKey"))),
        ("post", "/api/api-keys", "api-keys", "Create an API key (shown once)", Some(obj2(&[("name", s()), ("role_id", i())], &[("expires_in_days", i())])), 201, obj(&[("api_key_id", i()), ("name", s()), ("key_prefix", s()), ("role_id", i()), ("expires_at", ns()), ("key", s()), ("message", s())])),
        ("delete", "/api/api-keys/{api_key_id}", "api-keys", "Revoke an API key", None, 200, r("Message")),
        // --- jobs / files extras
        ("post", "/api/jobs", "jobs", "Enqueue a job", Some(obj2(&[("job_type", s())], &[("payload", any()), ("max_attempts", i()), ("delay_secs", i())])), 201, r("jobs")),
        ("get", "/api/jobs/types", "jobs", "Registered job types", None, 200, obj(&[("data", arr(s()))])),
        ("post", "/api/jobs/{id}/retry", "jobs", "Retry a dead/cancelled/waiting job", None, 200, r("jobs")),
        ("post", "/api/jobs/{id}/resume", "jobs", "Resume a waiting job", None, 200, r("jobs")),
        ("post", "/api/jobs/{id}/cancel", "jobs", "Cancel a job", None, 200, r("jobs")),
        ("get", "/api/jobs/schedules", "jobs", "Cron schedules", None, 200, list(r("Schedule"))),
        ("post", "/api/jobs/schedules", "jobs", "Create a cron schedule", Some(obj2(&[("name", s()), ("job_type", s()), ("cron", s())], &[("payload", any()), ("enabled", b())])), 201, r("Schedule")),
        ("patch", "/api/jobs/schedules/{schedule_id}", "jobs", "Update a schedule", Some(obj2(&[], &[("cron", s()), ("enabled", b()), ("payload", any())])), 200, r("Schedule")),
        ("delete", "/api/jobs/schedules/{schedule_id}", "jobs", "Delete a schedule", None, 200, r("Message")),
        ("delete", "/api/files/{id}", "files", "Delete a file", None, 200, r("Message")),
    ]
}

pub fn extend(spec: &mut Value) {
    if let Some(m) = spec.pointer_mut("/components/schemas").and_then(Value::as_object_mut) {
        m.extend(schemas());
    }
    let paths = spec["paths"].as_object_mut().expect("paths");
    for (method, path, tag, summary, body, status, resp) in self::paths() {
        let entry = paths.entry(path).or_insert_with(|| json!({}));
        entry[method] = op(tag, summary, body, status, resp);
        let params = path_params(path);
        if !params.is_empty() {
            entry[method]["parameters"] = json!(params);
        }
    }
    if let Some(get_tenants) = paths.get_mut("/api/tenants").and_then(|v| v.get_mut("get")) {
        get_tenants["parameters"] = json!([
            { "name": "q", "in": "query", "required": false, "schema": { "type": "string" } },
            { "name": "limit", "in": "query", "required": false, "schema": { "type": "integer" } },
            { "name": "offset", "in": "query", "required": false, "schema": { "type": "integer" } },
        ]);
    }
    let sso_start = "/api/auth/oauth/{provider}";
    let mut start_params = path_params(sso_start);
    start_params.push(json!({ "name": "mode", "in": "query", "schema": { "enum": ["json"] } }));
    paths.insert(sso_start.into(), json!({ "get": {
        "tags": ["auth"],
        "summary": "Start OAuth or SAML sign-in in the current browser",
        "parameters": start_params,
        "responses": {
            "200": { "description": "Provider URL when mode=json", "content": { "application/json": { "schema": obj(&[("url", s())]) } } },
            "307": { "description": "Redirect to the provider" },
        },
    }}));
    let sso_callback = "/api/auth/oauth/{provider}/callback";
    let mut callback_params = path_params(sso_callback);
    callback_params.extend(["code", "state", "error"].map(|name| json!({
        "name": name, "in": "query", "schema": s()
    })));
    let callback_responses = json!({
        "303": { "description": "Redirect after successful sign-in or to MFA" },
        "400": { "description": "Invalid callback input" },
        "401": { "description": "Sign-in could not be verified" },
        "403": { "description": "Account creation is disabled" },
    });
    paths.insert(sso_callback.into(), json!({
        "get": {
            "tags": ["auth"],
            "summary": "Complete OAuth sign-in",
            "parameters": callback_params,
            "responses": callback_responses,
        },
        "post": {
            "tags": ["auth"],
            "summary": "Complete OAuth form-post or SAML sign-in",
            "parameters": path_params(sso_callback),
            "requestBody": { "required": true, "content": { "application/x-www-form-urlencoded": { "schema": {
                "oneOf": [obj2(&[], &[("code", s()), ("state", s()), ("error", s())]), obj(&[("SAMLResponse", s()), ("RelayState", s())])]
            } } } },
            "responses": callback_responses,
        },
    }));
    // Multipart upload and binary download don't fit the JSON helper.
    paths.entry("/api/files").or_insert_with(|| json!({}))["post"] = json!({
        "tags": ["files"],
        "summary": "Upload a file (multipart field `file`)",
        "requestBody": { "required": true, "content": { "multipart/form-data": { "schema": {
            "type": "object", "properties": { "file": { "type": "string", "format": "binary" } }, "required": ["file"] } } } },
        "responses": { "201": { "description": "Stored", "content": { "application/json": { "schema": obj(&[
            ("file_id", i()), ("filename", s()), ("content_type", s()), ("size_bytes", i()), ("sha256", s())]) } } } },
    });
    paths.insert("/api/files/{file_id}/content".into(), json!({ "get": {
        "tags": ["files"],
        "summary": "Download file content",
        "parameters": path_params("/api/files/{file_id}/content"),
        "responses": { "200": { "description": "File bytes", "content": { "application/octet-stream": { "schema": { "type": "string", "format": "binary" } } } } },
    }}));
}
