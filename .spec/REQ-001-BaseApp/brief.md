# REQ-001 Base App Brief

SPRR is a reusable workspace application. The platform ships identity, membership and permission administration, workspaces, API keys, job execution, audit, API-based uploads and schedules, and operational tooling. See the [BRD](brd.md), [stories](stories.md), and [QMS qualification records](../../qms/OQs/).

## ADR-001 · Application stack and UI

Rust, Axum 0.8, Tokio, and dbmr 0.0.5 power the backend. The Svelte 5 client uses Vite, file-based SPA routing, a permission-aware shared shell, and `svelte-multistyle-ui` components. The shell defaults to Material styling, the blue default theme, and light mode. It includes active workspace, language, account, and API status. CRUD views cover workspaces and audit, and Team & Roles uses Members, Invites, and Roles tabs with a separate role editor. OpenAPI 3.1 feeds the generated TypeScript client. The Health screen uses a dedicated diagnostics endpoint outside that snapshot. [Application router](../../backend/src/lib.rs) · [Frontend shell](../../frontend/src/routes/+layout.svelte) · [Frontend package](../../frontend/package.json) · [Cargo manifest](../../backend/Cargo.toml)

## ADR-002 · Persistence, deployment, and recovery

`DATABASE_TYPE` defaults to PostgreSQL for local development with in-memory rate limiting. SQLite is available as a local option. PostgreSQL and Redis support the container deployment, where Redis supplies distributed rate-limit counters via `CACHE_STORE`. Sessions are database records in both modes. Startup applies versioned migrations before constructing models. Matching up/down migrations, PostgreSQL backup and restore scripts, and environment validation support operations. [Configuration](../../backend/src/config.rs) · [Compose](../../docker-compose.yml) · [Migrations](../../backend/src/db/migrations.rs) · [Backup and restore](../../scripts/db-backup.mjs)

## ADR-003 · Principal, tenant, and role scopes

Requests resolve a user session or API key to a principal. Authorization checks actions and scope per module. Membership roles are unioned. Actor and tenant context feed dbmr `Guard` and `Scope` on model routes. Custom handlers enforce equivalent constraints for their operations. Self-registration grants the first member the built-in Tenant Admin role. Superadmin authority is a separate user flag. Configured role grants govern read-only or own-record access. [Authorization](../../backend/src/authz.rs) · [RBAC](../../backend/src/modules/rbac/mod.rs)

## ADR-004 · Audit and actor attribution

Tenant events are stored as read-only audit records, linked by per-tenant SHA-256 hashes. Database triggers reject updates and deletes. The audit UI supports filtering and details. Provider configuration and platform auth settings also record platform audit events. Audit hash-chain appends use an in-process mutex, so coordination across multiple app processes needs separate validation for deployments requiring a single chain. [Tenant audit](../../backend/src/modules/audit/mod.rs) · [Schema](../../migrations/up/20261121000000_create_initial_schema.sql) · [Provider administration](../../backend/src/modules/auth/idp.rs)

## ADR-005 · Authentication and API security

Passwords use Argon2. Browser sessions use an HttpOnly session cookie and CSRF protection for unsafe requests. Logout, password changes or resets, and session management affect persisted sessions. Authentication supports password, optional email code or link, configurable external OAuth/OIDC and SAML, and TOTP or passkey second factor. Secrets used by identity providers are protected by server-side configuration. Apply CSP, production HSTS, request IDs, configured CORS, and separate global and auth-write rate limits. [Authentication](../../backend/src/modules/auth/mod.rs) · [Rate limiting](../../backend/src/middleware/rate_limit.rs)

## ADR-006 · API keys and background work

Keys bind to one workspace and one role. The backend stores a hash, returns the raw secret once, checks revocation and expiry on use, and suppresses global grants for key principals. Jobs use a registered type and typed validation before enqueue. The database retains attempts, timestamps, results, and checkpoint state. Workers claim due jobs, recover expired leases, and process enabled cron schedules. Job handlers can run again after an interrupted attempt, so external actions should be idempotent. [Keys](../../backend/src/modules/api_keys/mod.rs) · [Job runner](../../backend/src/modules/jobs/runner.rs)

## ADR-007 · Files and email

File metadata lives in the database. Content lives on local disk or S3-compatible storage and downloads go through authorization. The worker also drains a durable mail outbox for sign-in, verification, password recovery, and invitations. Mail delivery uses configured SMTP when enabled, and delivered messages have their bodies scrubbed. [File API](../../backend/src/modules/files/mod.rs) · [Email outbox](../../backend/src/modules/outbox/mod.rs)

## ADR-008 · Toolchain and coverage

Maintain the OpenAPI snapshot and the generated frontend client together. Use Rust tests with SQLite and PostgreSQL, Svelte diagnostics and frontend tests, Playwright for browser journeys, and the repo's audit, scan, and QMS gates. The documented coverage threshold is a release criterion and requires measured evidence. Health routes and Prometheus metrics expose application, database, and queue signals. OpenTelemetry export is configurable. [Test and release entrypoints](../../package.json) · [CI](../../.github/workflows/ci.yml) · [QMS testing and coverage](../../qms/rules/testing-coverage.md) · [Health and metrics](../../backend/src/modules/health/mod.rs)

## Wireframe coverage

Use the BRD's route and role inventory as the baseline for the next prototype pass. Keep API-only flows visible in the specs and verification plan.

For workspace switching, label the signed-in header control **Switch workspace** and show the active workspace beside the label. Open a searchable list of the user's memberships, mark the current workspace, and show archived memberships without a switch action. From the welcome page, **Preview workspace switching** opens the picker with a sample account that belongs to multiple workspaces. This shortcut is specific to the prototype.

## Qualification references

Some existing [QMS OQs](../../qms/OQs/) refer to the earlier Items example or legacy test names. For this baseline, use the current [integration test suite](../../backend/tests/integration_tests.rs) for auth, scope, roles, keys, jobs, schedules, uploads, and health, and the [browser smoke test](../../frontend/e2e/app.spec.ts) for workspace and administration navigation. These references describe available evidence. They do not claim every scenario has been executed.
