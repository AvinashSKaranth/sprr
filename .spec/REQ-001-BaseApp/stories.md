# REQ-001 Base App stories and acceptance criteria

These scenarios describe the built capabilities in the [BRD](brd.md). The [brief](brief.md) links the implementation. Browser paths, API routes, and worker or tooling entry points identify where to verify each story. The numbering preserves references for authentication and workspaces. The earlier Items example is outside this baseline.

## US-001 · Register, sign in, and regain account access

As a guest or returning user, I want to prove my identity and open a workspace session. **Traceability:** FR-001, FLOW-001, ADR-003, ADR-005.

- **G-AC-001-01.** Given self-registration is enabled, when a guest registers with a valid email and password, then the API returns `201`, provisions the workspace, grants its creator Tenant Admin, starts a session, and records registration.
- **G-AC-001-02.** Given an eligible account and an enabled sign-in method, when the user submits a correct password or valid email sign-in code or link, then the service opens a session or proceeds to an enrolled second factor. Session verification returns the user's current identity and grants. Sign-out revokes the session.
- **G-AC-001-03.** Given a pending verification or recovery email, when the user follows a valid link, then verification marks the email verified or reset replaces the password and revokes existing sessions.
- **B-AC-001-01.** Given a duplicate email, malformed email, password shorter than eight characters, invalid credentials, or an expired or consumed token, when the user attempts the relevant flow, then the action is rejected. Failed sign-in and code attempts are bounded.
- **D-AC-001-01.** Given registration omits the workspace name, when the account is created, then the workspace is named `Default Workspace`. A new session expires after seven days. Password recovery responds generically to avoid exposing account existence.

## US-003 · Manage and switch workspaces

As a workspace member or administrator, I want to select my work context and manage workspaces I control. **Traceability:** FR-003, FLOW-003, ADR-003.

- **G-AC-003-01.** Given a signed-in member with multiple workspaces, when they open the header picker or Workspaces, then they can search their memberships and select an eligible workspace. The header reflects the selection, and subsequent data loads use the selected workspace's scope.
- **G-AC-003-02.** Given permission to create a workspace or manage its settings, when the user creates, renames, edits billing, locks, archives, or restores it, then the saved workspace reflects the new details or status. Creation grants the creator Tenant Admin for the new workspace.
- **B-AC-003-01.** Given an unauthorized membership, an archived switch target, or an attempt to archive the current workspace, when the user requests the change, then it is rejected. Writes to gated resources are rejected while the workspace is locked.
- **D-AC-003-01.** Given a new workspace or an unfiltered membership query, when the API responds, then the workspace defaults to active and results use bounded pagination.

## US-004 · Manage people and invitations

As a workspace administrator, I want to onboard people and maintain their memberships. **Traceability:** FR-004, FLOW-004, ADR-003, ADR-007.

- **G-AC-004-01.** Given tenant-scoped user management permission, when an administrator lists members, assigns roles, or removes a membership, then the workspace shows the updated membership and roles. An administrator can also create a new account through the members API. Creation without a password queues a set-password email.
- **G-AC-004-02.** Given an authorized invitation, when an administrator sends it and the recipient completes `/accept-invite`, then the recipient joins with the assigned roles. The administrator can list and revoke pending invites.
- **B-AC-004-01.** Given an existing account, revoked invite, foreign role, or signed-in identity that does not match the invite, when an administrator attempts direct creation or a recipient attempts acceptance, then the invalid action is rejected. Removing the last Tenant Admin is blocked.
- **D-AC-004-01.** Given role IDs are omitted, when a member or invite is created, then no roles are implicitly granted. Raw setup and invitation tokens are omitted from production management responses.

## US-005 · Configure roles, permissions, and scopes

As a role administrator, I want to manage delegated access by module and action. **Traceability:** FR-005, FLOW-005, ADR-003, NFR-001.

- **G-AC-005-01.** Given role management permission, when an administrator creates a custom role, saves its description and module permissions, or deletes an eligible role, then Team & Roles reflects the stored result.
- **G-AC-005-02.** Given a member with multiple roles, when they access a module, then grants are combined. Read, write, update, delete, and approve permissions and own, tenant, or global scope are evaluated for the action where the module supports them.
- **B-AC-005-01.** Given a foreign role, an attempt to grant more authority than the actor holds, or an attempt to alter fixed Tenant Admin permissions, when the actor saves, then the API rejects the change. An unauthenticated caller receives `401`, an insufficient grant receives `403`, and a scoped record can return `404` outside its visibility.
- **D-AC-005-01.** Given no permission is present for a module action, when it is requested, then the backend denies it regardless of frontend navigation.

## US-006 · Issue and revoke API keys

As an authorized workspace user, I want to provide a narrowly scoped machine credential. **Traceability:** FR-006, FLOW-006, ADR-006.

- **G-AC-006-01.** Given a permitted user session and an eligible workspace role, when the user creates a named API key with optional expiration, then the API returns the secret once. A subsequent list shows safe metadata such as prefix, role, expiry, last use, and revocation status.
- **G-AC-006-02.** Given a live key, when an integration sends it as a Bearer credential, then allowed actions resolve within its role and workspace. Revocation invalidates the key.
- **B-AC-006-01.** Given a foreign or overprivileged role, an expired or revoked key, or a request to mint a key using another key, when the service handles the request, then it rejects it.
- **D-AC-006-01.** Given no positive duration, when a key is created, then it has no expiry. Given a role with a global flag, when a key authenticates, then the flag is suppressed on its principal.

## US-007 · Run and recover background jobs

As a workspace operator, I want to enqueue work and inspect its progress and failures. **Traceability:** FR-007, FLOW-007, ADR-006.

- **G-AC-007-01.** Given job write access and a registered type, when the operator enqueues a valid payload, then the service returns `201`, audits the enqueue, and the UI lists the scoped job with its status and attempts. `echo` and `process_item` are built-in types.
- **G-AC-007-02.** Given a job with persisted progress, when a worker defers or retries it, then a later run starts from the stored checkpoint. An expired processing lease can be reclaimed. Attempts are bounded and exhausted work reaches dead letter.
- **G-AC-007-03.** Given an eligible status and the appropriate permission, when an operator retries, resumes, or cancels work, then the state changes and the action is audited. The Jobs screen includes All Jobs and Dead Letter views.
- **B-AC-007-01.** Given an unknown type, malformed payload, foreign record, or stale transition, when the request is submitted, then the API rejects it. An invalid state transition returns `409`.
- **D-AC-007-01.** Given an enqueue without options, when the job is saved, then it starts pending with empty checkpoint state and five allowed attempts. Waiting can defer progress without consuming an attempt.

## US-008 · Schedule recurring work

As an authorized API caller, I want to schedule jobs on a workspace cron expression. **Traceability:** FR-008, FLOW-008, ADR-006.

- **G-AC-008-01.** Given an allowed job type and valid cron expression, when the caller creates a schedule, then the API returns its next run time and the worker enqueues one job for the due slot.
- **G-AC-008-02.** Given an accessible schedule, when the caller lists, edits its cron or payload, toggles it, or deletes it, then the next read and worker behavior reflect the change.
- **B-AC-008-01.** Given an invalid cron expression, duplicate name, or inaccessible schedule, when the caller writes or reads it, then the service rejects the request.
- **D-AC-008-01.** Given an omitted enabled flag and payload, when a schedule is created, then it is enabled with an empty payload object. A disabled schedule produces no job.

## US-009 · Store and retrieve scoped files

As an authorized API caller, I want to manage attachments inside my workspace. **Traceability:** FR-009, FLOW-009, ADR-003, ADR-007.

- **G-AC-009-01.** Given file write permission and a valid multipart upload, when the caller uploads a file, then the API stores its metadata and checksum and puts its bytes in configured storage. Authorized callers can list, inspect, download, and delete it.
- **B-AC-009-01.** Given a missing or empty file, oversize payload, deleted file, or foreign owner or workspace outside scope, when the caller attempts the action, then the service rejects the upload or hides the inaccessible record.
- **D-AC-009-01.** Given no S3 bucket and no upload-size override, when the backend starts, then it uses local storage and the default 25 MB upload limit.

## US-010 · Review the immutable audit trail

As a permitted auditor, I want to inspect attributed changes without editing evidence. **Traceability:** FR-010, FLOW-010, ADR-004, NFR-002.

- **G-AC-010-01.** Given audit read access and an audited action, when a user opens or filters the Audit Trail, then matching records show action, resource, actor, UTC time, and available details.
- **B-AC-010-01.** Given a caller without audit read permission or a request to update or delete an audit entry, when it is submitted, then the service rejects it. The database protects audit rows from mutation.
- **D-AC-010-01.** Given no matching events, when the user filters, then the table shows an empty result. The list remains confined to permitted scope.

## US-011 · Manage personal credentials and sessions

As a signed-in user, I want to manage password, MFA, and active sessions. **Traceability:** FR-011, FLOW-011, ADR-005.

- **G-AC-011-01.** Given a current session, when the user changes their password with valid proof or revokes a listed session or all other sessions, then the affected sessions are revoked. The password-change flow keeps the current session.
- **G-AC-011-02.** Given a current session, when the user enrolls or removes an authenticator app, regenerates recovery codes, or manages a passkey, then Profile reflects the saved method. A subsequent sign-in can complete its MFA challenge with an eligible authenticator, recovery code, or enrolled passkey.
- **B-AC-011-01.** Given a wrong current password, invalid second factor, used recovery code, or another user's session identifier, when the user attempts that action, then the action is rejected.
- **D-AC-011-01.** Given MFA is enrolled, when first-factor sign-in succeeds, then the app requires the second factor before granting the session. Session lists expose metadata for the signed-in user's active sessions.

## US-012 · Configure and use external identity

As a Superadmin, I want to control available identity providers and workspace self-registration. **Traceability:** FR-012, FLOW-012, ADR-004, ADR-005.

- **G-AC-012-01.** Given a platform Superadmin session, when the operator configures, toggles, or removes an OAuth/OIDC or SAML provider or updates self-registration settings, then the login surface reflects the enabled settings and changes are recorded in platform auth audit.
- **G-AC-012-02.** Given a configured provider and a verified identity, when the user completes sign-in, then the app resolves the account and continues through session creation or configured MFA. If provider email verification is unavailable, the email proof flow must complete first.
- **B-AC-012-01.** Given a non-Superadmin, disabled provider, invalid callback, or forbidden self-registration, when the action is attempted, then it is rejected.
- **D-AC-012-01.** Given a provider is disabled, when a guest loads sign-in, then its sign-in action is absent. Provider secrets are excluded from the readable configuration.

## US-013 · Navigate using context and permissions

As a user, I want navigation and status to reflect my identity and workspace. **Traceability:** FR-013, FLOW-013, ADR-001, ADR-003.

- **G-AC-013-01.** Given a guest or an authenticated member, when they open the root page, then the guest sees the public landing page and the member sees the workspace dashboard. The shell shows account and workspace context when signed in and offers language selection.
- **B-AC-013-01.** Given a protected, forbidden, or unknown route, when a user opens it directly, then the shell shows authentication, permission, or not-found feedback as applicable.
- **D-AC-013-01.** Given a missing translation, when a UI string is requested, then the dictionary falls back to English. Available sidebar destinations depend on effective permissions.

## US-014 · Inspect health and API contracts

As an operator or integrator, I want to see service diagnostics and the current API contract. **Traceability:** FR-014, FLOW-014, ADR-008.

- **G-AC-014-01.** Given a ready deployment, when an operator checks liveness, readiness, or Health, then the endpoints report configured health status, database health, and queue metrics where applicable. Prometheus can scrape the metrics endpoint.
- **G-AC-014-02.** Given a running application, when an integrator opens `/docs` or `/openapi.json`, then they can inspect the generated OpenAPI contract that feeds the typed client.
- **B-AC-014-01.** Given database failure, when a caller checks readiness or detailed API health, then the endpoint returns `503`. A missing API route returns a JSON `404`.
- **D-AC-014-01.** Given no current job activity, when detailed health is queried, then zero counts are valid diagnostics.

## US-015 · Deploy and verify the app

As a maintainer, I want reproducible deployment, versioned schema operations, and verification evidence. **Traceability:** FR-015, FLOW-015, ADR-002, ADR-008, NFR-005.

- **G-AC-015-01.** Given a local or container configuration, when the maintainer boots or migrates the app, then pending migrations run in order and recorded migrations are skipped. CLI commands report status, roll back the latest migration, and back up and restore PostgreSQL.
- **G-AC-015-02.** Given an extension resource or API change, when the maintainer runs the relevant generators and verification commands, then migration pairs and client artifacts can be produced or refreshed and checks report their results.
- **B-AC-015-01.** Given invalid production configuration, a failed migration, or a stale OpenAPI snapshot, when startup or the relevant verification runs, then it fails visibly.
- **D-AC-015-01.** Given the local defaults, when the app starts, then it uses SQLite, in-memory rate limiting, and local upload storage. Docker Compose supplies the scalable database and cache profile.

## US-016 · Deliver account and invitation mail

As an account owner or invitee, I want to receive actionable account messages. **Traceability:** FR-016, FLOW-016, ADR-007.

- **G-AC-016-01.** Given an authentication or invitation workflow that generates a message, when the worker drains the outbox using configured SMTP, then it delivers the message and clears its stored body after successful delivery.
- **B-AC-016-01.** Given a mail delivery failure, when processing fails, then the worker records the error and retries with a delay until the configured attempt limit is reached.
- **D-AC-016-01.** Given development mode with no mail transport, when the worker handles a message, then the development log can show it. Production responses omit development-only tokens.
