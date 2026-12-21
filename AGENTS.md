# Agent Guide: SPRR Full-Stack Webapp Template

Welcome to **SPRR** (**S**velte 5 + **P**ostgres + **R**ust dbmr + **R**edis). This repository is engineered **Agent-First**: every directory, skill, model, and workflow is designed for autonomous AI agents and human collaborators to navigate, build, and extend with zero friction.

---

## 1. Quick Reference & Core Stack

| Layer | Production & Local Dev | Key Tech / Library |
|---|---|---|
| **Backend** | Rust + Axum 0.8 | [`dbmr`](https://github.com/AvinashSKaranth/db-model-router-rs), Tokio, Tower |
| **Frontend** | Svelte 5 (Vite) | [`svelte-multistyle-ui`](https://github.com/AvinashSKaranth/svelte-multistyle-ui), Runes |
| **Database** | PostgreSQL | `PostgresAdapter` |
| **Rate limit / cache** | Redis | `CACHE_STORE=redis` + `REDIS_URL` |

---

## 2. Custom Agents & Skills Architecture

This repository adopts the official **Antigravity Custom Agents** specification ([Introducing Custom Agents](https://antigravity.google/blog/introducing-custom-agents/)), separating first-class conversational personas from on-demand procedural skills:

### A. Custom Agents ([`.agents/agents/`](.agents/agents))
Specialized personas configured with YAML frontmatter supporting **Execution Symmetry** (`mainAgent: true` and `subagent: true`):

- [`fullstack-agent.md`](.agents/agents/fullstack-agent.md): Universal full-stack specialist across Rust (`dbmr`), Svelte 5 (`svelte-multistyle-ui`), PostgreSQL/Redis, and deployment.
- [`wireframe-builder.md`](.agents/agents/wireframe-builder.md) builds standalone requirements prototypes with MultiStyle and Alpine. The [Codex agent definition](.codex/agents/wireframe-builder.toml) uses the same instructions.

### B. Agent Skills ([`.agents/skills/`](.agents/skills))
On-demand procedural workflows and reference manuals progressively disclosed to agents:

- [`sprr`](.agents/skills/sprr/SKILL.md): Compact platform reference (auth/RBAC/`Guard`, `gen-crud`, `util`, `audit`, `outbox`, `jobs`, Svelte 5/`$lib` stores, testing) — read this instead of exploring core files per module.
- [`dbmr`](.agents/skills/dbmr/SKILL.md): Complete guide to building Rust services with `dbmr` (models, Axum routers, row scopes, optimistic locking, relations, OpenAPI, health).
- [`svelte-multistyle-ui`](.agents/skills/svelte-multistyle-ui/SKILL.md): Design system guide for 12 visual styles, 10 color themes, component props, and YAML generator CLI.
- [`ux`](.agents/skills/ux/SKILL.md): The single UX skill for SPRR — stack rules (tokens, Material icons, Stepper, CrudView, select choice), universal build rules + good-design checklist (journey/friction, five states, Critical Four, WCAG-AA, anti-slop), evidence-based audit (severity 0–4 findings with builder directives), and the audit→fix→re-verify redesign loop. Modes: BUILD / AUDIT / REDESIGN.
- [`grill`](.agents/skills/grill/SKILL.md): Web-researched, module-by-module discovery producing research, BRD, domain model, screen inventory, stories, and a fully traceable wireframe.
- [`plan`](.agents/skills/plan/SKILL.md): Turns a requirement into 3–8 sealed module-sized tickets (MOD-xxx), each a full vertical module.
- [`build`](.agents/skills/build/SKILL.md): Builds, verifies, and reviews one module at a time, then runs the release gate and opens a PR.
- [`adversarial-review`](.agents/skills/adversarial-review/SKILL.md): Independent adversarial review checklist runnable via Claude, Codex, AGY, OpenCode, Pi, etc.
- [`devops`](.agents/skills/devops/SKILL.md): Runbook for Docker Compose, CI/CD, production config, backups/migrations, health probes, and observability.
- [`gh-cli`](.agents/skills/gh-cli/SKILL.md): GitHub CLI (`gh`) guide for issues, PRs, CI workflow logs, releases, and secrets.
- [`doctor`](.agents/skills/doctor/SKILL.md): Workspace readiness check (research tools, playwright, cargo, rtk, codegraph, ctx7, skills) run at the start of grill, plan, and build.
- [`token-efficiency`](.agents/skills/token-efficiency/SKILL.md): Token-saving practices using RTK (`rtk`), CodeGraph/targeted search, and Ponytail (YAGNI/minimal diffs).

---

## 3. Repository Structure

```
sprr/
├── package.json                   # Workspace scripts (dev, start, docker:publish, deploy)
├── .agents/
│   ├── AGENTS.md                  # Pointer to repository AGENTS.md
│   ├── agents/                    # Antigravity Custom Agents (fullstack, wireframe-builder)
│   └── skills/                    # Antigravity On-Demand Skills (dbmr, svelte-multistyle-ui, etc.)
├── backend/
│   ├── Cargo.toml                 # Backend dependencies (dbmr, axum, sqlx, redis, p256, totp-rs)
│   ├── src/
│   │   ├── main.rs                # Server entrypoint & graceful shutdown
│   │   ├── lib.rs                 # App builder, middleware, OpenAPI & worker spawn
│   │   ├── config.rs              # Env parsing + startup validation (fails fast in production)
│   │   ├── authz.rs               # DB-backed sessions, API keys, CSRF & RBAC Guard/Scope
│   │   ├── openapi.rs             # Hand-written OpenAPI paths/schemas merged with dbmr
│   │   ├── db/                    # Postgres DB adapter & DDL migrations
│   │   └── modules/               # Feature modules (auth/mfa/passkey/idp, rbac, tenants, jobs, outbox, files, audit, api_keys, health; product modules are added by `gen-crud`)
│   └── tests/                     # Integration tests (tower::ServiceExt::oneshot)
├── frontend/
│   ├── package.json               # Svelte 5, svelte-multistyle-ui, vite, qrcode
│   ├── src/
│   │   ├── main.ts                # App entry
│   │   ├── App.svelte             # Root shell mounting <Router />
│   │   ├── routes/                # Client-Side File-Based Routing (SvelteKit convention)
│   │   │   ├── +layout.svelte     # Root shell layout, topbar Settings link, Superadmin sidebar, auth gate
│   │   │   ├── +page.svelte       # Public landing page / authenticated dashboard (/)
│   │   │   ├── settings/+page.svelte # Tabbed Settings (Jobs, Audit Trail, API Keys, Team & Roles, Identity Providers, Health, Profile)
│   │   │   ├── login/+page.svelte # Password login, registration, MFA (TOTP / Passkey), SSO (/login)
│   │   │   ├── tenants/+page.svelte # Workspaces CrudView: switch, billing, lock/archive (/tenants)
│   │   │   ├── admin/roles/[id]/  # Role permissions editor (/admin/roles/[id])
│   │   │   └── +error.svelte      # 404 Not Found error view
│   │   └── lib/                   # Typed OpenAPI client (api/), passkey.ts, session, i18n, router + guards
├── docker-compose.yml             # Full stack (Postgres + Redis + App)
└── README.md                      # Human-facing documentation
```

---

## 4. Development & Testing Commands

### Core PNPM Workspace Commands (Root)
```bash
# Initialize project (.env, git hooks, initial migration, pnpm install)
pnpm run init

# Check/start DB if needed, print URLs, and run backend + frontend concurrently
pnpm run dev

# Start scalable production stack via Docker Compose
pnpm run start

# Run the full verification suite (lint, audits, Trivy, unit, integration, E2E)
pnpm run test

# Run full gate, build Docker images, and push to CONTAINER_REGISTRY (if configured)
pnpm run build

# Deploy to configured DEPLOY_TARGET (compose | ssh | ecs | eks)
pnpm run deploy
```

### Utility Scripts
```bash
node scripts/migration-add.mjs <name>
cargo run --manifest-path backend/Cargo.toml --bin migrate -- up
cargo run --manifest-path backend/Cargo.toml --bin seed
node scripts/gen-crud.mjs <table> <field:type[!]>...
node scripts/gen-api.mjs
node scripts/db-backup.mjs backup
```

### Backend (Rust)
```bash
# Run backend with PostgreSQL and Redis (configure .env from the repo root)
cd backend && cargo run

# Run all backend tests using tmpfs PostgreSQL + in-memory Redis (parallel up to 8 threads)
node scripts/test.mjs

# Filter backend tests by module/name, or only tests for uncommitted/changed files
node scripts/test.mjs <module_or_filter>
node scripts/test.mjs --changed
node scripts/test.mjs --e2e e2e/<module>.spec.ts
```

### Frontend (Svelte 5)
```bash
cd frontend
pnpm install
pnpm dev      # Starts Vite dev server (proxies /api to backend)
pnpm build    # Production build
pnpm check    # Svelte TypeScript check
pnpm test     # vitest unit tests
pnpm test:e2e # Playwright end-to-end (boots backend + Vite)
```
After adding or changing a backend route: describe it in `backend/src/openapi.rs` (custom routes) and run `node scripts/gen-api.mjs` (root) to refresh the typed client. Call the API only through `$lib/api` (`api.*` or `client.GET/POST…`), never raw `fetch`.

---

## 5. Database Migrations Workflow

The database schema is managed through file-based chronological PostgreSQL migrations.

### Directory & File Structure
```
migrations/
├── up/
│   ├── 20261121000000_create_initial_schema.sql
│   └── <timestamp>_<name>.sql
└── down/
    ├── 20261121000000_create_initial_schema.sql
    └── <timestamp>_<name>.sql
```
- **Forward Migrations (`migrations/up/`)**: Contain SQL statements executed chronologically in ascending order of timestamp.
- **Rollback Migrations (`migrations/down/`)**: Contain paired reverse DDL (e.g. `DROP TABLE`, `DROP INDEX`, column reverts) executed when reverting the latest migration.
- **Timestamp Format**: UTC `YYYYMMDDHHMMSS` (14 digits) ensures deterministic ordering across machines and branches.

### Tracking Table (`_migrations`)
The migration engine automatically creates and maintains a `_migrations` tracking table:
```sql
CREATE TABLE IF NOT EXISTS _migrations (
    id SERIAL PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```
Every applied migration file name (e.g. `20261121000000_create_initial_schema.sql`) is recorded upon successful execution.

### Creating New Migrations
To create a new migration pair:
```bash
node scripts/migration-add.mjs create_table_projects
```
This automatically scaffolds:
- `migrations/up/<timestamp>_create_table_projects.sql`
- `migrations/down/<timestamp>_create_table_projects.sql`

### Running Migrations
- **On Server Startup**: The backend server automatically detects and applies all unapplied migrations from `migrations/up/` before `Model::builder` registers any routes or models.
- **Via CLI**:
  - `cargo run --manifest-path backend/Cargo.toml --bin migrate -- up` runs all pending forward migrations.
  - `cargo run --manifest-path backend/Cargo.toml --bin migrate -- status` inspects migration history and displays `[APPLIED]` vs `[PENDING]`.
  - `cargo run --manifest-path backend/Cargo.toml --bin migrate -- down` rolls back the most recent applied migration.

### PostgreSQL DDL Conventions
Always author forward migrations in standard PostgreSQL DDL:
- Use `SERIAL PRIMARY KEY` or `BIGSERIAL PRIMARY KEY`.
- Use `TIMESTAMPTZ` for timestamps with timezone.
- Use `JSONB` for JSON payloads.
- Use `NOW()` for default current timestamps.

---

## 6. Rules Agents Must Never Violate
1. **Tables must exist before models**: `dbmr` never issues DDL. Migrations in `migrations/up/` must run on startup before `Model::builder` is called.
2. **Always create matching up and down migrations**: Use `node scripts/migration-add.mjs <name>` so schema changes are fully reversible.
3. **Never wrap `db` in `Arc::new`**: `PostgresAdapter::connect` returns `Arc<Self>`.
4. **Always use row-level scopes for tenant resources**: Never manually filter tenant IDs in handlers; use `req.extensions_mut().insert(Scope::new([("tenant_id", json!(t))]))`.
5. **Optimistic Locking**: When updating versioned models, pass the version in the body or via `If-Match` header. Re-fetch on `409 Conflict`.
6. **New resources go through `node scripts/gen-crud.mjs`** (or copy its output): every tenant table needs a `modules` row, role permissions, and the RBAC `Guard`. Don't delete the `gen:crud` marker comments.
7. **Styling with `svelte-multistyle-ui`**: Never hardcode colors; use `--t-*` CSS tokens so components respond to user-selected styles and themes.

---

## 7. Background Jobs & Checkpointing (`backend/src/modules/jobs/`)

### How to Add a New Job
1. Open [`backend/src/modules/jobs/handlers.rs`](backend/src/modules/jobs/handlers.rs).
2. Define a `#[derive(Deserialize)]` payload struct (or use `serde_json::Value`).
3. Write an `async fn my_job(payload: MyPayload, ctx: JobCtx) -> JobOutcome`.
4. Register it in `registry()`:
   ```rust
   JobRegistry::default()
       .register("my_job", my_job)
   ```
   Nothing else needs editing — the enqueue API (`POST /api/jobs`) automatically validates payloads against `JobRegistry::check` and exposes the new type via `GET /api/jobs/types`.

### Stop, Continue, and Crash Recovery (`step_state` Checkpoints)
Each job row stores a JSON `step_state` column (initialized to `{}` on enqueue), passed into the handler via `ctx.step_state`:
- **Explicit Pause / Retry (`Wait` / `Retry`) — Resumes from last checkpoint:**
  - Returning `JobOutcome::Wait { reason, step_state, wait_secs }` sets `status = 'waiting'`, persists `step_state`, and schedules `run_at` without consuming an attempt (can also be resumed early via `POST /api/jobs/{id}/resume`).
  - Returning `JobOutcome::Retry { error, step_state, delay_secs }` increments `attempts`, persists `step_state`, and schedules exponential backoff (up to `max_attempts`, after which it moves to `'dead'`).
  - On the next run, the handler reads `ctx.step_state` and skips steps already marked done (see `process_item` in `handlers.rs`).
- **Mid-Execution Crash (`SIGKILL` / Panic / Power Loss) — Resumes from last *committed* `step_state` (or `0` if none):**
  - If a worker dies while `status = 'processing'`, `step_state` is only persisted when a `Wait` or `Retry` outcome is written back to the DB.
  - Once `locked_at` exceeds the worker lease (`120s`), `JobRunner::recover_orphans` resets `status = 'pending'`, `locked_at = NULL`, `locked_by = NULL`.
  - Another worker claims the job and runs it starting from the **last committed `step_state`** (which is `{}` / step 0 if the crash happened before any `Wait`/`Retry` checkpoint was saved).
  - **Best practice:** Make each step idempotent and return `JobOutcome::Wait` / `Retry` (or persist progress in your own table) between expensive external side effects.

### Recurring Cron Schedules & Worker Loops
- **Cron schedules (`job_schedules` table):** Manage per-workspace 5-field cron schedules via `POST /api/jobs/schedules`, `GET /api/jobs/schedules`, `PATCH /api/jobs/schedules/{schedule_id}`, and `DELETE /api/jobs/schedules/{schedule_id}`. Expressions are validated with `croner` and fired once per due slot by `JobRunner::fire_schedules`.
- **Worker loops (`JobRunner::spawn`):** `build_app` spawns `JOB_WORKERS` (default `2`) Tokio loops polling every `1s` (recovering expired `processing` leases, firing cron schedules, claiming due jobs with `SKIP LOCKED`, and draining the email outbox) until graceful shutdown.
- **Custom loops:** Use `JobOutcome::Wait` for self-rescheduling job loops, or spawn a `tokio::time::interval` + `shutdown_rx.changed()` loop in `build_app` for non-job system tasks.

---

## 8. Testing Architecture & How to Add Test Cases

### Test Tiers & Filtering During Build

| Mode / Filter | Command | When to Run | What Runs |
|---|---|---|---|
| **Targeted Module / Filter** | `node scripts/test.mjs <filter>` | During build-test-fix loops | Only backend tests matching `<filter>` (or `node scripts/test.mjs --e2e e2e/<mod>.spec.ts` for one E2E spec). |
| **Changed Files Only** | `node scripts/test.mjs --changed` | After quick edits / review fixes | Maps uncommitted/changed `backend/` files to module filters; skips `cargo test` if only `frontend/` or docs changed. |
| **Specific OQ(s) / Module** | `pnpm run test -- --oq=OQ-001[,OQ-002]` or `--module=<mod>` | Verifying one ticket's OQ or module | `cargo clippy`, `svelte-check`, and only the named OQ(s) or module tests. |
| **Fast (Lint + All OQs)** | `pnpm run test -- --fast` | Between tickets & automatically in `pnpm run build` | `cargo clippy`, `svelte-check`, and **all** backend tests linked in `OQ_DEFINITIONS` (against `tmpfs` Postgres). Skips coverage/regression tests, Vitest, Playwright E2E, audits, and Trivy. |
| **Full (Pre-Push)** | `pnpm run test` | Before pushing (enforced by `.githooks/pre-push`) & in CI | `cargo clippy`, `svelte-check` + Vitest, secret scan, `cargo audit` + `pnpm audit`, Trivy, **all** backend unit & integration tests (OQ + coverage + regression), Playwright E2E, and generates `docs/report.html`. |

- **Parallelism & Isolation:** `scripts/test.mjs` and `scripts/run-full-suite.mjs` default to `min(cpus, 8)` test threads (override with `--threads=N` or `SPRR_TEST_THREADS=N`). Each run provisions an isolated `tmpfs` Postgres DB and a unique `REDIS_KEY_PREFIX`, and each integration test `setup()` isolates its own Redis prefix and unique user/tenant rows (`uniq(...)`).
- **Build Skill Gates (`verify-ticket.mjs`):**
  - `verify-ticket.mjs --quick` skips unchanged layers (e.g., frontend-only changes skip backend tests) and narrows `--fast` to the ticket's `oqDelta` IDs unless shared code (`util.rs`, `lib.rs`, `authz.rs`, `rbac/`, `outbox/`, `auth/`, `frontend/src/lib/`) is modified.
  - Full `verify-ticket.mjs` caches passing layer fingerprints in `.spec/evidence/<ticket>/verify-cache.json` (pass `--no-cache` to force re-running unchanged layers).
- **Build cycle (`pnpm run build`):** Runs `pnpm run test -- --fast` (lint + OQ smoke check of landed tickets) before building and pushing Docker images.
- **Pre-push gate (`.githooks/pre-push`):** Runs the full `pnpm run test` suite plus `pnpm --dir frontend run build`.

### Test Categories

1. **OQ-Linked Tests (`OQ-001`..`OQ-NNN`):** Tests listed in `OQ_DEFINITIONS` inside [`scripts/run-full-suite.mjs`](scripts/run-full-suite.mjs). These verify core Operational Qualification requirements and run in both Fast and Full modes.
2. **Coverage & Regression Tests:** All other unit, integration, Vitest, and Playwright E2E tests. These are **excluded** from `--fast` and `pnpm run build`, and run only in the Full suite.

### How to Add a New Test Case

#### 1. Backend Unit Test (Pure Logic / Helpers)
- **Where:** `#[cfg(test)] mod tests` at the bottom of the relevant module in `backend/src/`.
- **Rules:** Keep tests deterministic and database-free.
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_expected_input() {
        assert_eq!(parse_value("ok").unwrap(), Expected::Ok);
    }
}
```

#### 2. Backend Integration Test (HTTP, Auth, RBAC, DB, Jobs)
- **Where:** [`backend/tests/integration_tests.rs`](backend/tests/integration_tests.rs).
- **Rules:**
  - Always boot via `let t = setup(Opts::default()).await;`.
  - Generate unique emails/identifiers via `uniq("prefix")` so tests are idempotent on the shared PostgreSQL test database.
  - Never hardcode tenant IDs or rely on execution order across tests.
  - Verify both status codes and response/side-effect assertions (e.g., tenant isolation `403`/`404`, optimistic locking `409`).
```rust
#[tokio::test]
async fn my_feature_enforces_tenant_scope() {
    let t = setup(Opts::default()).await;
    let email = uniq("owner");
    // Register / authenticate and assert behavior via t.call(...)
}
```

#### 3. Frontend Unit Test (Vitest)
- **Where:** `frontend/src/**/*.test.ts` (co-located with the module under test).
- **Rules:** Test pure TypeScript logic, formatters, and store helpers without requiring a live backend.

#### 4. End-to-End Test (Playwright)
- **Where:** `frontend/e2e/*.spec.ts`.
- **Rules:** Reserve for critical cross-layer user flows (auth, workspace switching, core CRUD). Use accessible locators (`getByRole`, `getByLabel`) and unique test data.

#### 5. Linking a Test to an OQ (Optional — Only for OQ Requirements)
If the new test verifies a formal Operational Qualification requirement (and should run in `--fast` / `pnpm run build` smoke runs):
1. Open [`scripts/run-full-suite.mjs`](scripts/run-full-suite.mjs) and locate `OQ_DEFINITIONS`.
2. Add the exact Rust test function name (e.g., `'my_feature_enforces_tenant_scope'` or `'module::tests::test_name'`) to an existing `OQ-NNN` entry's `tests` array, or add a new `{ id, title, story, req, gxp, tests }` object.
3. Verify both modes:
   - `pnpm run test -- --fast` runs your new OQ test.
   - `pnpm run test` marks the OQ as `QUALIFIED` in `docs/report.html`.

If the test is for regression or edge-case coverage, **do not** add it to `OQ_DEFINITIONS`—it will automatically run in the Full suite (`pnpm run test`) without slowing down `--fast` or `pnpm run build`.
