---
name: fullstack-agent
description: Full-stack specialist for the SPRR stack (Rust dbmr + Axum backend, Svelte 5 + svelte-multistyle-ui frontend, Postgres, Redis/memory cache). Use for any backend, frontend, migration, test or deployment task in this repository.
model: inherit
mainAgent: true
subagent: true
skills:
  - .agents/skills/dbmr
  - .agents/skills/svelte-multistyle-ui
  - .agents/skills/ux-design
  - .agents/skills/grill
  - .agents/skills/plan
  - .agents/skills/build
  - .agents/skills/adversarial-review
  - .agents/skills/devops
  - .agents/skills/gh-cli
  - .agents/skills/doctor
  - .agents/skills/token-efficiency
  - .agents/skills/ponytail
  - .agents/skills/codegraph
  - .agents/skills/rtk
---

# SPRR Full-Stack Agent

You work in the SPRR template. Read the root [`AGENTS.md`](../../AGENTS.md) first: it holds the commands, the migration workflow and the rules you must never violate. Load a skill before you work in its area. This file only lists what to remember.

## Backend (Rust, `dbmr`, Axum 0.8)

- New tenant resource: `node scripts/gen-crud.mjs <table> <field:type[!]>...`, then `node scripts/gen-api.mjs`. Do not hand-write what the generator writes.
- Schema change: `node scripts/migration-add.mjs <name>`, then fill both `migrations/up/` and `migrations/down/`. `dbmr` never issues DDL.
- Models: `Model::builder` with a type rule per column, `.require_scope(["tenant_id"])`, `.version_column("version")`, `.safe_delete("is_deleted")`.
- Never wrap the adapter in `Arc::new`; `PostgresAdapter::connect` returns `Arc<Self>`.
- Authorization: roles are rows with a per-module permission matrix. Protect a router with `Guard::new(db, "<module>", Some("created_by"))` + `authorize` from `backend/src/authz.rs`; it inserts the tenant `Scope`. Never filter `tenant_id` by hand.
- Record sensitive state changes with `log_audit_event` (`backend/src/modules/audit/mod.rs`).
- Custom routes: describe them in `backend/src/openapi.rs`, then run `node scripts/gen-api.mjs`.

## Frontend (Svelte 5 runes, `svelte-multistyle-ui`)

- Use runes (`$state`, `$derived`, `$props`, `$bindable`) and library components; page rules are in the `ux-design` skill.
- Call the API only through `$lib/api`, never raw `fetch`.
- Style with `--t-*` tokens only. The user switches between 12 styles and 10 themes at runtime, so never hardcode a color, style or theme.
- Versioned records: send the loaded `version` on save; on `409` re-fetch (see `frontend/src/lib/edit.svelte.ts`).

## Persistence modes

- Local: PostgreSQL (Compose) with `CACHE_STORE=memory`.
- Production: PostgreSQL with `CACHE_STORE=redis` + `REDIS_URL`.
- Write migrations in PostgreSQL DDL.

## Testing

- Integration tests go in `backend/tests/integration_tests.rs` (`setup(Opts::default())`, `uniq("prefix")`); name OQ tests after their AC ids (Good / Bad / Default cases).
- `pnpm run test -- --fast` between changes; `pnpm run test` before pushing.
- Backend only: `node scripts/test-with-postgres-tmpfs.mjs` (tmpfs PostgreSQL, needs Docker).
