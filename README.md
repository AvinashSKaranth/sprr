# SPRR: Full-Stack Webapp Template

> **S**velte 5 + **P**ostgres/SQLite + **R**ust (`dbmr`) + **R**edis/Memory Store  
> Engineered **Agent-First** for human builders and autonomous AI coding agents.

[![Rust](https://img.shields.io/badge/Rust-Axum%200.8-orange.svg)](https://www.rust-lang.org/)
[![dbmr](https://img.shields.io/badge/Data%20Layer-dbmr%200.0.1-blue.svg)](https://github.com/AvinashSKaranth/db-model-router-rs)
[![Svelte](https://img.shields.io/badge/Frontend-Svelte%205-red.svg)](https://svelte.dev/)
[![svelte-multistyle-ui](https://img.shields.io/badge/UI%20Library-svelte--multistyle--ui-purple.svg)](https://github.com/AvinashSKaranth/svelte-multistyle-ui)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

---

## 1. Architectural Highlights

```mermaid
graph TD
    subgraph Client ["Frontend: Svelte 5 + svelte-multistyle-ui"]
        UI["Svelte 5 UI (Runes)"]
        SMS["svelte-multistyle-ui<br/>(13 Styles x 10 Themes)"]
        Store["Auth & Session Store<br/>(Cookies / Bearer)"]
        UI --> SMS
        UI --> Store
    end

    subgraph Server ["Backend: Rust + Axum 0.8 + dbmr"]
        API["Axum HTTP Router"]
        AuthMid["Auth Middleware<br/>(CurrentUser & Scope Injected)"]
        DBMR["dbmr Model Engine<br/>(Validation, Scopes, Soft-Delete, Optimistic Locks)"]
        API --> AuthMid
        AuthMid --> DBMR
    end

    subgraph Storage ["Pluggable Persistence Tier"]
        DBMR -->|DATABASE_TYPE| DB_Switch{Database Adapter}
        DB_Switch -->|postgres| PG[(PostgreSQL<br/>Scalable Production)]
        DB_Switch -->|sqlite| SQLite[(SQLite<br/>Non-scalable / Dev)]

        AuthMid -->|CACHE_STORE| Sess_Switch{Rate-limit Store}
        Sess_Switch -->|redis| Redis[(Redis<br/>Distributed Session)]
        Sess_Switch -->|memory| Mem[(In-Memory<br/>Zero-Dependency Dev)]
    end
```

### Dual-Mode Deployment Architecture

| Layer | Scalable / Production Mode | Non-Scalable / Local Dev Mode | Technology |
|---|---|---|---|
| **Backend** | Rust + Axum 0.8 | Rust + Axum 0.8 | [`dbmr`](https://github.com/AvinashSKaranth/db-model-router-rs), Tokio |
| **Frontend** | Svelte 5 (Vite) | Svelte 5 (Vite) | [`svelte-multistyle-ui`](https://github.com/AvinashSKaranth/svelte-multistyle-ui), Runes |
| **Database** | PostgreSQL | SQLite | `PostgresAdapter` / `SqliteAdapter` |
| **Session Store** | Redis | In-Memory (`RwLock`) | `RedisSessionStore` / `MemorySessionStore` |

---

## 2. Agent-First Repository Design

This repository is optimized for AI agents and agent swarms (Antigravity, Cursor, Claude Code, Cline, etc.).

This repository follows the official **Antigravity Custom Agents** architecture:
- **Custom Agents ([`.agents/agents/`](file:///.agents/agents))**: [`fullstack-agent.md`](file:///.agents/agents/fullstack-agent.md), [`grill-agent.md`](file:///.agents/agents/grill-agent.md), [`plan-agent.md`](file:///.agents/agents/plan-agent.md), [`build-agent.md`](file:///.agents/agents/build-agent.md).
- **Procedural Skills ([`.agents/skills/`](file:///.agents/skills))**:
  - [`dbmr`](file:///.agents/skills/dbmr/SKILL.md): Complete skill for data modeling, validation, row-level scopes, optimistic locking, relations, and Axum REST routers.
  - [`svelte-multistyle-ui`](file:///.agents/skills/svelte-multistyle-ui/SKILL.md): Design system guide for 13 visual styles, 10 color themes, component props, and YAML CLI generation.
  - [`grill`](file:///.agents/skills/grill/SKILL.md): Requirements interrogation, clarifying ambiguities, and edge-case probing.
  - [`plan`](file:///.agents/skills/plan/SKILL.md): System decomposition, task sequencing, and schema design.
  - [`build`](file:///.agents/skills/build/SKILL.md): Test-driven implementation, error recovery, and verification.

See [AGENTS.md](file:///AGENTS.md) for agent operating rules and conventions.

---

## 3. Quickstart & Root Scripts

### Download into an Empty Repo (`degit`)

```bash
# Option A: Scaffold into a new directory
npx degit AvinashSKaranth/sprr my-app
cd my-app
pnpm run init

# Option B: Download into an existing empty git repo (already has .git/)
pnpm dlx degit AvinashSKaranth/sprr . --force
pnpm run init
```

`pnpm run init` creates `.env` with PostgreSQL, the in-memory cache, and a generated session secret. It sets your project name, configures Git hooks, and installs dependencies with `pnpm`. Keep an existing `.env` to preserve your database settings.

| Optional argument | Effect |
| --- | --- |
| `pnpm run init -- my-app` | Use `my-app` as the project name. |
| `pnpm run init -- --db=sqlite` | Configure a local SQLite file and the in-memory cache. |
| `pnpm run init -- my-app --db=postgres --registry=ghcr.io/org --deploy=ssh` | Configure PostgreSQL, container registry, and deploy target. |

For an existing project, edit `DATABASE_TYPE` and `DATABASE_URL` in `.env`, using [`.env.example`](.env.example) as a reference.

### Core Commands

Root `package.json` exposes 6 core commands:

```bash
# 1. Initialize project (.env, hooks, initial migration, pnpm dependencies)
pnpm run init

# 2. Check/start DB, print app URLs, and run backend + frontend concurrently
pnpm run dev

# 3. Run full test suite (lint, audits, unit, integration, E2E) using in-memory test DB
pnpm run test

# 4. Start full production stack via Docker Compose
pnpm run start

# 5. Run full test/lint/audit/Trivy gate, build Docker images, and push to CONTAINER_REGISTRY
pnpm run build

# 6. Deploy to the configured target (compose | ssh | ecs | eks)
pnpm run deploy
```

Utility scripts (migrations, seeding, CRUD/API generation, backups) live in `scripts/` and `backend/src/bin/`:

```bash
node scripts/migration-add.mjs <name>
cargo run --manifest-path backend/Cargo.toml --bin migrate -- up
cargo run --manifest-path backend/Cargo.toml --bin seed
node scripts/gen-crud.mjs projects name:string! budget:numeric notes:text done:boolean due:datetime
node scripts/gen-api.mjs
node scripts/db-backup.mjs backup
```

For production, start from `.env.production.example` (every required variable, with notes).

### Manual Individual Commands

#### Mode A: Local development

PostgreSQL on port 5432 is the default. Start the Compose `postgres` service or set `DATABASE_URL` to your own server. Compose reads `SESSION_SECRET` from the `.env` created by init. If you create `.env` manually, provide a random value of at least 32 characters. Choose SQLite in `.env` for development without an external database.

```bash
# Terminal 1: Start Rust backend using .env
cd backend && cargo run

# Terminal 2: Start Svelte frontend
cd frontend && pnpm dev
```
Open [http://localhost:5173](http://localhost:5173) in your browser.

#### Mode B: Scalable Production Stack (PostgreSQL + Redis + Docker)
Spins up PostgreSQL, Redis, Rust backend, and Svelte frontend in coordinated containers:

```bash
docker compose up -d --build
```
- Frontend: [http://localhost](http://localhost)
- Backend API: [http://localhost:3000](http://localhost:3000)
- OpenAPI Specification: [http://localhost:3000/openapi.json](http://localhost:3000/openapi.json)
- Health Probes: [/livez](http://localhost:3000/livez) (liveness), [/readyz](http://localhost:3000/readyz) (readiness: DB up, not draining), [/health](http://localhost:3000/health)

---

## 4. Frontend Design System & Client-Side `/routes` Architecture

### SvelteKit-Style Client-Side Routing
The frontend adopts the familiar **SvelteKit directory-based routing convention** while remaining a pure client-side Single Page Application (SPA):
```
frontend/src/routes/
├── +layout.svelte        # Global shell: header, nav links, auth gate, toast container
├── +page.svelte          # Public landing page / authenticated dashboard (/)
├── login/+page.svelte    # Password sign-in, registration, TOTP/Passkey MFA & SSO (/login)
├── items/+page.svelte    # Tenant-isolated items CrudView (/items)
├── jobs/+page.svelte     # Durable async jobs queue & cron schedules (/jobs)
├── audit/+page.svelte    # Immutable ALCOA+ Audit Trail CrudView (/audit)
├── tenants/+page.svelte  # Workspaces CrudView: switch, billing, lock/archive (/tenants)
├── api-keys/+page.svelte # Role-bound API keys (/api-keys)
├── admin/                # Tabbed Members, Invites, Roles (/admin), Role Editor (/admin/roles/[id]), Superadmin SSO (/admin/providers)
├── profile/+page.svelte  # Password, QR 2FA, Passkey MFA, active sessions (/profile)
├── reset-password/ verify-email/ accept-invite/   # Emailed-link landing pages
└── +error.svelte         # 404 Not Found error view
```

- **Declarative Navigation**: Standard `<a href="/items">` links are automatically intercepted for smooth client-side page transitions.
- **Programmatic Navigation**: Import `goto('/items')` and the reactive `page` store from `$lib/router`.
- **Pure Client-Side**: No Node.js runtime or SSR required in production; compiles to static static assets (`dist/`) deployable anywhere.

### Typed API Client, Auth & Guards
- **Generated client**: `frontend/src/lib/api/schema.d.ts` is generated from the backend's `/openapi.json` (snapshot in `frontend/openapi.json`). After changing a route, run `npm run gen:api`; the `openapi_snapshot` backend test fails if the snapshot is stale. Custom (non-dbmr) endpoints are described in `backend/src/openapi.rs`.
- **Cookie auth + CSRF**: the browser holds an HttpOnly `sprr_session` cookie; the client echoes the `sprr_csrf` cookie in `x-csrf-token` on unsafe methods. Bearer tokens (API keys) are for machines.
- **Route guards**: `ACCESS` in `$lib/router/index.svelte.ts` maps paths to `public`, `auth`, or `[module, action]`; `session.can(module, action)` hides nav and actions. The API enforces the same rules regardless.
- **409 handling**: `EditStore` (`$lib/edit.svelte.ts`) sends the loaded `version`; on conflict it keeps your draft and offers *reload* or *overwrite*.
- **i18n**: `t('key')` from `$lib/i18n.svelte`; dictionaries in `$lib/locales/{en,es,hi,zh,de}.json` (English fallback).
- **Tests**: `npm run test:frontend` (svelte-check + vitest), `npm run test:e2e` (Playwright: boots a throwaway SQLite backend + Vite; first run `pnpm exec playwright install chromium` in `frontend/`).

### External sign-in

Superadmins configure providers under **Administration → Identity Providers**. Use an HTTPS `PUBLIC_BASE_URL` for SAML and OAuth providers that return form posts. GitHub uses the verified primary email from its email API. When an OAuth provider such as Microsoft returns an email without proof of verification, SPRR sends its own sign-in link to that address before granting a session. Configure email delivery for those providers.

For SAML, give the IdP the callback URL shown in the provider form as both the SP entity ID and the assertion consumer URL. Configure HTTP-Redirect for the sign-in request and HTTP-POST for the signed response. Use an email address NameID and paste the IdP's signing certificate into the provider form.

Provider changes and registration settings are recorded in the append-only `platform_auth_audit` table.

### Visual Styling with `svelte-multistyle-ui`
The template features live visual switching across **13 visual styles** and **10 color themes**:

### Available Styles
`material` · `material3` · `fluent` · `brutalist` · `pixel` · `neon` · `metro` · `bootstrap` · `cartoon` · `illustration` · `carbon` · `liquid-glass`

### Available Color Themes
`default` · `ocean` · `forest` · `rose` · `midnight` (dark) · `gold` · `slate` · `candy` · `storm` (dark) · `royal` (dark)

### CLI Generator Workflow
Generate new Svelte pages from compact YAML DSL definitions:

```bash
npx svelte-multistyle-ui generate \
  --input page.yaml \
  --output frontend/src/routes/example/+page.svelte \
  --style material \
  --theme ocean
```

---

## 5. Backend REST API & `dbmr` Features

### Row-Level Multitenant Scopes
Resources with `.require_scope(["tenant_id"])` automatically enforce row-level tenant isolation:
- Calls without a valid session token receive `401 Unauthorized` / `401 Missing scope`.
- All reads, updates, and deletes are strictly scoped to the authenticated tenant.
- Cross-tenant requests return `404 Not Found`.

### Optimistic Locking
Resources with `.version_column("version")` protect against concurrent update collisions:
- `GET /api/items/:id` returns body with `"version": 1` and header `ETag: "1"`.
- Updates must send `If-Match: "1"` or `"version": 1` in the body.
- If another request updated the record first, the server rejects with `409 Conflict`.

### Soft Deletion
Resources with `.safe_delete("is_deleted")` flag rows rather than purging them:
- `DELETE /api/items/:id` sets `is_deleted = 1`.
- Subsequent queries hide the record (`404 Not Found`).

### CRUD Generator
`npm run gen:crud -- <table> <field:type[!]>...` writes:
- `migrations/{up,down}/<ts>_create_<table>.sql`: table with `tenant_id`, `version`, `is_deleted`, audit columns; registers the RBAC module (`business = true`) and gives every existing role the same access it has to `items`.
- `backend/src/modules/<table>/mod.rs`: dbmr model + router behind the RBAC guard (own/tenant/global scopes, optimistic locking, soft delete).
- `frontend/src/routes/<table>/+page.svelte`: list/create/edit/delete via `CrudPage`, with 409 handling.
- Wiring at the `gen:crud` markers in `lib.rs`, `modules/mod.rs`, the router `ACCESS` map and the nav.

Types: `string`, `text`, `integer`, `numeric`, `boolean`, `datetime`; `!` marks required. New workspaces get Manager/Member/Viewer defaults for every `business` module.

---

## 6. Testing & Quality Verification

`pnpm run test` reads `DATABASE_TYPE` from `.env` (defaulting to PostgreSQL). With SQLite, the suite uses an in-memory database and cache. With PostgreSQL, `docker-compose.test.yml` starts (or reuses) an in-memory `tmpfs` PostgreSQL server on `127.0.0.1:5433` and creates/drops an isolated database per run.

```bash
# Run full unified verification suite (Clippy, svelte-check, Vitest, audits, Trivy, backend + E2E tests)
pnpm run test

# Run backend tests directly on tmpfs PostgreSQL or in-memory SQLite
node scripts/test-with-postgres-tmpfs.mjs
node scripts/test-with-postgres-tmpfs.mjs --sqlite

# Run Playwright E2E directly
node scripts/test-with-postgres-tmpfs.mjs --e2e
node scripts/test-with-postgres-tmpfs.mjs --e2e --sqlite

# Stop the reusable test PostgreSQL container when done
docker compose -f docker-compose.test.yml stop
```

---

## 7. License
Distributed under the MIT License. See [LICENSE](LICENSE) for details.
