# REQ-001 Base App BRD

SPRR provides a multi-tenant application foundation. A team can create a workspace, onboard members, control access, run background work, and review activity. Operators can deploy the same app with SQLite for local development or PostgreSQL for production. This baseline describes the registered routes and shipped tools in the repository.

## People and access

| Actor | Access and responsibilities |
| --- | --- |
| Guest | Public landing page, configured sign-in and registration, email links, and public health information. |
| Workspace member | Own profile and sessions, workspace memberships, and the modules granted by assigned roles. |
| Tenant Admin | Built-in role for workspace management and tenant-scoped control of modules, members, roles, invites, and keys. A new workspace's creator receives this role. |
| Custom role holder | Grants combine across assigned roles. A read-only viewer or own-record operator is defined by permissions on individual modules. |
| Platform Superadmin | Platform authority and external identity provider configuration, with cross-workspace access where supported. The workspace membership list still reflects memberships. |
| Integration and operator | A role-bound API key can automate allowed workspace actions. Operators manage deployment, workers, database operations, and diagnostics. |

## Functional scope

| Requirement | Built capability | Surface | Story |
| --- | --- | --- | --- |
| FR-001 | Register, sign in, verify email, request password reset, use configured email-code or link sign-in, and sign out. | `/login`, `/verify-email`, `/reset-password`, `/api/auth` | US-001 |
| FR-003 | Show the active workspace in the signed-in header and offer a searchable picker for switching between eligible memberships. Support workspace creation, metadata and billing edits, lock, archive, and restore. | `/tenants`, header workspace picker, `/api/tenants` | US-003 |
| FR-004 | List and manage memberships, create new accounts through the API, send or revoke invitations, and accept an invitation. | `/admin` Members and Invites, `/accept-invite`, `/api/rbac` | US-004 |
| FR-005 | List module permissions, manage custom roles, assign per-module grants and scopes, and enforce delegable authority. | `/admin` Roles, `/admin/roles/[id]`, `/api/rbac` | US-005 |
| FR-006 | List, create, copy once, and revoke role-bound API keys with optional expiration. | `/api-keys`, `/api/api-keys` | US-006 |
| FR-007 | Enqueue registered job types, monitor job status and attempts, and retry, resume, or cancel eligible work. Run workers with persisted checkpoints and recover abandoned claims. | `/jobs`, `/api/jobs`, worker | US-007 |
| FR-008 | Create, list, update, enable or disable, and delete recurring cron schedules. | `/api/jobs/schedules`, worker | US-008 |
| FR-009 | Upload, list, inspect metadata, download, and delete scoped files using local or S3-compatible storage. | `/api/files` | US-009 |
| FR-010 | Search, filter, and inspect read-only audit records with actor, resource, action, UTC timestamp, and event details. | `/audit`, `/api/audit` | US-010 |
| FR-011 | Change password, manage sessions, and manage authenticator MFA, recovery codes, and passkeys. | `/profile`, `/login`, `/api/auth` | US-011 |
| FR-012 | Configure external sign-in providers and self-registration policy. Authenticate through enabled OAuth/OIDC or SAML providers. | `/admin/providers`, `/login`, `/api/auth/admin`, provider callbacks | US-012 |
| FR-013 | Navigate from a public landing page to authenticated tools through a shared shell with language selection, workspace context, and permission-aware navigation. | `/`, shared shell, error and access screens | US-013 |
| FR-014 | Inspect app and database health, job counts, metrics, and API documentation. | `/health` UI, `/api/health`, `/livez`, `/readyz`, `/metrics`, `/docs`, `/openapi.json` | US-014 |
| FR-015 | Apply, inspect, and roll back schema migrations, back up and restore PostgreSQL, deploy both persistence modes, generate extension resources and the typed client, and run verification. | Repository scripts, Docker Compose, CI, QMS reports | US-015 |
| FR-016 | Queue and deliver account and membership notifications through the durable email outbox. | Worker, configured mail transport, auth and membership workflows | US-016 |

## Journeys and destinations

| Flow | Entry and actor | Success destination | Failure or empty state |
| --- | --- | --- | --- |
| FLOW-001 | Guest starts in sign-in or opens a protected route and submits registration or sign-in. | An authenticated session opens. Registration provisions the chosen or default workspace with Tenant Admin access. A protected-route gate can keep the user on the requested page. | Invalid credentials, verification challenges, unavailable sign-in methods, or duplicate account. |
| FLOW-003 | A signed-in member opens the header picker or Workspaces and selects another eligible workspace. A permitted manager edits settings or lifecycle. | The header shows the selected workspace and subsequent data loads use its scope. The workspace list shows saved settings. | No matching memberships, denied changes, or an archived switch target. |
| FLOW-004 | A member administrator opens Team & Roles to invite someone or creates a new account through the members API. | The list shows the new membership or pending invite. The invitee completes the link flow and joins the workspace. | Existing accounts require consent by invitation. Invalid or revoked links fail. |
| FLOW-005 | A role administrator creates a role, configures module permissions, and applies it to a member. | The role editor shows the saved grants and the member sees authorized resources. | Foreign roles, excess grants, and removal of the last Tenant Admin are rejected. |
| FLOW-006 | A permitted user opens API Keys, names a key, and selects a role and optional duration. | The create response reveals the secret once. The list exposes safe metadata and revoke controls. | Unauthorized role, revoked or expired credential, or no keys in scope. |
| FLOW-007 | A permitted operator opens Jobs and enqueues a registered type. | The job appears in the queue. The operator can inspect progress and use allowed recovery actions. | Invalid payload, empty queue, dead-letter job, or rejected state transition. |
| FLOW-008 | A permitted API caller configures a recurring schedule. | The scheduler enqueues due work and the queue reflects the new job. | Invalid cron expression, disabled schedule, or denied access. |
| FLOW-009 | A permitted API caller uploads a file and requests its content. | The file's metadata and content are available within authorized scope. | Empty, oversized, deleted, or out-of-scope upload or record. |
| FLOW-010 | An auditor with access opens Audit Trail and filters by event attributes. | The list and details show an attributable record with a UTC timestamp. | Empty results or access denied. |
| FLOW-011 | A signed-in user opens Profile and manages credentials or sessions. | Settings reflect the change. A later sign-in challenges for a second factor if configured. | Invalid challenge, wrong current password, or missing permission. |
| FLOW-012 | A Superadmin configures an identity provider. A guest selects it at sign-in. | The enabled provider appears on the login screen and verified login opens a session or an MFA challenge. | Disabled provider, unverified identity pending email proof, or invalid callback. |
| FLOW-013 | A visitor opens the landing page or an authenticated user opens the dashboard and changes language. | The shell shows the available navigation, workspace, and account context. | Protected, forbidden, or unknown routes have dedicated feedback. |
| FLOW-014 | An operator opens Health, checks readiness, or reads the generated API reference. | The operator sees current diagnostics, metrics, or the API contract. | Database degradation is visible and readiness can fail. |
| FLOW-015 | A maintainer provisions or upgrades a deployment and runs the repository tooling. | The target schema and generated artifacts are current, and verification produces evidence. | Invalid production configuration, failed migration, or failing verification exits visibly. |
| FLOW-016 | Account or invitation handling queues mail. | The worker delivers mail through the configured transport, and the recipient can act on the link or code. | Delivery failures retry or reach the outbox's terminal state. |

## Non-functional requirements

- **NFR-001 Security and isolation.** The server checks active session or API key, module action, ownership, and workspace scope. Cookie-authenticated mutations require CSRF validation. Security headers include CSP and production HSTS. Rate-limited traffic receives `429`.
- **NFR-002 Auditability.** Audit entries expose actor, tenant, action, resource, time, and available details. Tenant events use a hash chain and have read-only API routes. Provider administration records platform audit events. QMS provides ALCOA+ traceability and release criteria.
- **NFR-003 Reliability and operations.** Keep sessions and queued work in the database so they can be inspected or revoked across app processes. Recover expired worker claims and track scheduled occurrences. Use configured limits for inputs, uploads, pagination, and authentication attempts.
- **NFR-004 Compatibility and maintainability.** Support SQLite and PostgreSQL migration paths, the generated TypeScript API contract, Svelte 5, and accessible shared UI components.
- **NFR-005 Release evidence.** The [QMS coverage rule](../../qms/rules/testing-coverage.md) specifies greater than 95% line and branch coverage at release. Tests, scans, and review provide evidence through the repo's [verification entrypoint](../../scripts/run-full-suite.mjs).

## Baseline exclusions

The earlier Items example is outside the built scope. `/items` is absent from the router. The `process_item` job is a checkpoint example in Jobs. File management and cron schedule administration ship as APIs without dedicated screens. Generated CRUD patterns are available for extension resources.

[Architecture brief](brief.md) · [User stories and acceptance criteria](stories.md) · [QMS qualification records](../../qms/OQs/)
