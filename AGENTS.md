# Agent Guide: SPRR Full-Stack Webapp Template

Welcome to **SPRR** (**S**velte 5 + **P**ostgres/SQLite + **R**ust dbmr + **R**edis/Memory Store). This repository is engineered **Agent-First**: every directory, skill, model, and workflow is designed for autonomous AI agents and human collaborators to navigate, build, and extend with zero friction.

---

## 1. Quick Reference & Core Stack

| Layer | Scalable / Production | Non-Scalable / Local Dev | Key Tech / Library |
|---|---|---|---|
| **Backend** | Rust + Axum 0.8 | Rust + Axum 0.8 | [`dbmr`](https://github.com/AvinashSKaranth/db-model-router-rs), Tokio, Tower |
| **Frontend** | Svelte 5 (Vite) | Svelte 5 (Vite) | [`svelte-multistyle-ui`](https://github.com/AvinashSKaranth/svelte-multistyle-ui), Runes |
| **Database** | PostgreSQL | SQLite | `PostgresAdapter` / `SqliteAdapter` |
| **Session** | Redis | In-Memory Store | `RedisSessionStore` / `MemorySessionStore` |

---

## 2. Custom Agents & Skills Architecture

This repository adopts the official **Antigravity Custom Agents** specification ([Introducing Custom Agents](https://antigravity.google/blog/introducing-custom-agents/)), separating first-class conversational personas from on-demand procedural skills:

### A. Custom Agents ([`.agents/agents/`](file:///C:/Workspace/eForge/sprr/.agents/agents))
Specialized personas configured with YAML frontmatter supporting **Execution Symmetry** (`mainAgent: true` and `subagent: true`):

- [`fullstack-agent.md`](file:///C:/Workspace/eForge/sprr/.agents/agents/fullstack-agent.md): Universal full-stack specialist across Rust (`dbmr`), Svelte 5 (`svelte-multistyle-ui`), persistence dual-mode, and deployment.
- [`grill-agent.md`](file:///C:/Workspace/eForge/sprr/.agents/agents/grill-agent.md): Requirements discovery and interrogation specialist. Produces `.spec/brd.md` and user stories following Good/Bad/Default criteria.
- [`plan-agent.md`](file:///C:/Workspace/eForge/sprr/.agents/agents/plan-agent.md): Architecture, RFC, data modeling, and DAG task breakdown specialist. Establishes dependencies and seals `.spec/plan-lock.json`.
- [`build-agent.md`](file:///C:/Workspace/eForge/sprr/.agents/agents/build-agent.md): Test-driven implementation specialist. Enforces >95% test coverage, in-memory tmpfs Postgres integration tests, and pre-push hook validation.

### B. Agent Skills ([`.agents/skills/`](file:///C:/Workspace/eForge/sprr/.agents/skills))
On-demand procedural workflows and reference manuals progressively disclosed to agents:

- [`dbmr`](file:///C:/Workspace/eForge/sprr/.agents/skills/dbmr/SKILL.md): Complete guide to building Rust services with `dbmr` (models, Axum routers, row scopes, optimistic locking, relations, OpenAPI, health).
- [`svelte-multistyle-ui`](file:///C:/Workspace/eForge/sprr/.agents/skills/svelte-multistyle-ui/SKILL.md): Design system guide for 13 visual styles, 10 color themes, component props, and YAML generator CLI.
- [`grill`](file:///C:/Workspace/eForge/sprr/.agents/skills/grill/SKILL.md): Runbook for interrogating requirements, uncovering implicit assumptions, and probing edge cases.
- [`plan`](file:///C:/Workspace/eForge/sprr/.agents/skills/plan/SKILL.md): Runbook for architectural decomposition, RFCs, and dependency-ordered task breakdown.
- [`build`](file:///C:/Workspace/eForge/sprr/.agents/skills/build/SKILL.md): Runbook for test-driven code synthesis, error handling, and verification.

---

## 3. Repository Structure

```
sprr/
├── package.json                   # Workspace scripts (dev, start, docker:publish, deploy)
├── .agents/
│   ├── AGENTS.md                  # Pointer to repository AGENTS.md
│   ├── agents/                    # Antigravity Custom Agents (fullstack, grill, plan, build)
│   └── skills/                    # Antigravity On-Demand Skills (dbmr, svelte-multistyle-ui, etc.)
├── backend/
│   ├── Cargo.toml                 # Backend dependencies (dbmr, axum, sqlx, redis)
│   ├── src/
│   │   ├── main.rs                # Axum server, routing & OpenAPI
│   │   ├── config.rs              # Env parsing + startup validation (fails fast in production)
│   │   ├── db/                    # DB adapters (SQLite & Postgres) & DDL migrations
│   │   ├── session/               # Pluggable SessionStore (Memory & Redis) & middleware
│   │   ├── models/                # dbmr Model declarations (User, Tenant, Item)
│   │   └── auth/                  # Login, register, me, logout handlers
│   └── tests/                     # Integration tests (ServiceExt::oneshot)
├── frontend/
│   ├── package.json               # Svelte 5, svelte-multistyle-ui, vite
│   ├── src/
│   │   ├── main.ts                # App entry
│   │   ├── App.svelte             # Root shell mounting <Router />
│   │   ├── routes/                # Client-Side File-Based Routing (SvelteKit convention)
│   │   │   ├── +layout.svelte     # Root shell layout with navigation, style/theme pickers
│   │   │   ├── +page.svelte       # Dashboard overview (/)
│   │   │   ├── items/
│   │   │   │   └── +page.svelte   # Scoped items CRUD (/items)
│   │   │   ├── jobs/
│   │   │   │   └── +page.svelte   # Durable async jobs queue (/jobs)
│   │   │   ├── audit/
│   │   │   │   └── +page.svelte   # GxP / ALCOA+ Audit Trail (/audit)
│   │   │   ├── tenants/
│   │   │   │   └── +page.svelte   # Multi-tenant workspace switcher (/tenants)
│   │   │   ├── profile/
│   │   │   │   └── +page.svelte   # Profile, password change & team invites (/profile)
│   │   │   └── +error.svelte      # 404 Not Found error view
│   │   └── lib/                   # Generated API client (api/), session, i18n, EditStore, router + guards
│   └── pages/                     # Sample YAML templates for CLI generator
├── docker-compose.yml             # Full stack (Postgres + Redis + App)
└── README.md                      # Human-facing documentation
```

---

## 4. Development & Testing Commands

### Unified NPM / PNPM Workspace Commands (Root)
```bash
# Start both backend and frontend concurrently for local dev
npm run dev

# Start scalable production stack via Docker Compose
npm run start

# Database migrations
npm run migration-add <name>   # Create a timestamped up/down migration pair
npm run migrate                # Run all pending migrations
npm run migrate:status         # Show migration history and pending status
npm run migrate:down           # Rollback the latest applied migration

# Build and publish Docker containers
npm run docker:publish

# Deploy stack
npm run deploy

# Demo data, CRUD scaffolding, backups
npm run seed                   # demo workspace + one user per system role
npm run gen:crud -- <table> <field:type[!]>...   # see README "CRUD Generator"
npm run gen:api                # after any backend route change
npm run db:backup / db:restore -- <file>

# Run full deterministic verification suite (tmpfs Postgres tests, Clippy, Svelte diagnostics, Audit, Trivy, OQs, and docs/report.html)
npm test
```

### Backend (Rust)
```bash
# Run backend with SQLite and In-Memory session store (default zero-dependency)
cd backend && cargo run

# Run tests
cd backend && cargo test

# Run with PostgreSQL and Redis
DATABASE_TYPE=postgres DATABASE_URL=postgres://postgres:postgres@localhost:5432/app CACHE_STORE=redis REDIS_URL=redis://localhost:6379 cargo run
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
After adding or changing a backend route: describe it in `backend/src/openapi.rs` (custom routes) and run `npm run gen:api` (root) to refresh the typed client. Call the API only through `$lib/api` (`api.*` or `client.GET/POST…`), never raw `fetch`.

---

## 5. Database Migrations Workflow

The database schema is managed through file-based chronological migrations supporting dual persistence (PostgreSQL for production & SQLite for zero-dependency local dev).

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
    id SERIAL PRIMARY KEY, -- or INTEGER PRIMARY KEY AUTOINCREMENT in SQLite
    name TEXT NOT NULL UNIQUE,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW() -- or TEXT / datetime in SQLite
);
```
Every applied migration file name (e.g. `20261121000000_create_initial_schema.sql`) is recorded upon successful execution.

### Creating New Migrations
To create a new migration pair:
```bash
npm run migration-add create_table_projects
```
This automatically scaffolds:
- `migrations/up/<timestamp>_create_table_projects.sql`
- `migrations/down/<timestamp>_create_table_projects.sql`

### Running Migrations
- **On Server Startup**: The backend server automatically detects and applies all unapplied migrations from `migrations/up/` before `Model::builder` registers any routes or models.
- **Via CLI / NPM Script**:
  - `npm run migrate` runs all pending forward migrations.
  - `npm run migrate:status` inspects migration history and displays `[APPLIED]` vs `[PENDING]`.
  - `npm run migrate:down` rolls back the most recent applied migration.

### Multi-Database Dialect Compatibility
Always author forward migrations in standard PostgreSQL DDL:
- Use `SERIAL PRIMARY KEY` or `BIGSERIAL PRIMARY KEY`.
- Use `TIMESTAMPTZ` for timestamps with timezone.
- Use `JSONB` for JSON payloads.
- Use `NOW()` for default current timestamps.

The migration runner ([`backend/src/db/migrations.rs`](file:///C:/Workspace/eForge/sprr/backend/src/db/migrations.rs)) automatically translates these statements when running against SQLite:
- `SERIAL PRIMARY KEY` / `BIGSERIAL PRIMARY KEY` -> `INTEGER PRIMARY KEY AUTOINCREMENT`
- `TIMESTAMPTZ` -> `TEXT`
- `JSONB` -> `TEXT`
- `NOW()` -> `datetime('now', 'utc')`

---

## 6. Rules Agents Must Never Violate
1. **Tables must exist before models**: `dbmr` never issues DDL. Migrations in `migrations/up/` must run on startup before `Model::builder` is called.
2. **Always create matching up and down migrations**: Use `npm run migration-add <name>` so schema changes are fully reversible.
3. **Never wrap `db` in `Arc::new`**: `SqliteAdapter::connect` and `PostgresAdapter::connect` return `Arc<Self>`.
4. **Always use row-level scopes for tenant resources**: Never manually filter tenant IDs in handlers; use `req.extensions_mut().insert(Scope::new([("tenant_id", json!(t))]))`.
5. **Optimistic Locking**: When updating versioned models, pass the version in the body or via `If-Match` header. Re-fetch on `409 Conflict`.
6. **New resources go through `npm run gen:crud`** (or copy its output): every tenant table needs a `modules` row, role permissions, and the RBAC `Guard`. Don't delete the `gen:crud` marker comments.
7. **Styling with `svelte-multistyle-ui`**: Never hardcode colors; use `--t-*` CSS tokens so components respond to user-selected styles and themes.
