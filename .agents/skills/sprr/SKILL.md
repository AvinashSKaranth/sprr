---
name: sprr
description: Compact platform reference for SPRR (Rust/Axum/dbmr + Svelte 5/svelte-multistyle-ui): auth/RBAC/Guard middleware, gen-crud, util helpers, audit trail, email outbox, background jobs, frontend stores/router, and cleanup rules. Read this once instead of exploring authz.rs, lib.rs, gen-crud.mjs, or dbmr source.
---

# `sprr` — Platform API & Architecture Reference

**Read this once per build module.** Do NOT read `backend/src/authz.rs`, `backend/src/lib.rs`, `scripts/gen-crud.mjs`, `verify-ticket.mjs`, or external `dbmr` source unless you hit a compiler error this card doesn't cover.

---

## 1. `gen-crud` (Always Start New Tables Here)

```bash
node scripts/gen-crud.mjs <table_plural> <field>:<string|text|integer|numeric|boolean|datetime>[!] ...
```
- `!` marks required. Automatically adds `tenant_id`, `version`, `is_deleted`, `created_by`, `updated_by`, `created_at`, `modified_at`, RBAC module row, `backend/src/modules/<table>/mod.rs`, `migrations/{up,down}/`, `frontend/src/routes/<table>/+page.svelte`, and wires `lib.rs`, `modules/mod.rs`, `router/index.svelte.ts`, and `+layout.svelte`.
- After editing custom routes in `backend/src/openapi.rs`, run: **`node scripts/gen-api.mjs`** (keeps `frontend/src/lib/api/schema.d.ts` and `openapi_snapshot` in sync).
- **Cleanup after `gen-crud`:**
  - **Join/mapper tables** (`story_tags`, `*_members`, `*_likes`, `*_followers`): delete the generated frontend page and remove its nav link from `+layout.svelte`.
  - **Append-only / system-written tables** (`notifications`, `status_updates`, `audit_*`): use `RouterOptions::read_only()` (or disable create/delete) — never expose a `+` Create button or raw `*_id` columns.
  - **Columns & icons:** hide raw `*_file_id` / `*_user_id` / FK IDs in `CrudView`; give every sidebar link in `+layout.svelte` a distinct Material Symbol icon.

---

## 2. Auth, RBAC & Middleware (`crate::authz`)

- `principal_middleware` already runs globally — injects `axum::Extension<Principal>` (cookie `sprr_session` + CSRF `x-csrf-token` on unsafe methods, or Bearer API key).
- Extract caller in custom handlers: `let p = authz::principal(req_ext)?;` and `let tenant = p.tenant()?;`.
- Check RBAC explicitly inside custom handlers:
  - `p.require("<table>", Action::Approve, Level::Tenant)?;` (actions: `Read`, `Write`, `Update`, `Delete`, `Approve`; levels: `Own`, `Tenant`, `Global`).
- Protect routers with `Guard` middleware:
  ```rust
  create_model_router_with(model, RouterOptions::default())
      .layer(from_fn_with_state(Guard::new(db, "<table>", Some("created_by")), authorize))
  ```
  For a custom transition route, override the action: `.action(Action::Approve)` (or check `p.require(...)` in the handler).
- Product roles: add them to `system_roles()` in `backend/src/modules/rbac/mod.rs` and update `rbac::tests::system_roles_shape`.

---

## 3. `dbmr` Hooks & `crate::util`

- `ModelHooks::new().before_save(|mut r, ctx| async move { ... Ok(r) })` runs on **both** create and update — put shared logic there once instead of duplicating `before_create` + `before_save`.
  - **Strip privileged columns** (`status`, `version`, `is_deleted`, `tenant_id`, owner/counter columns on update) in `before_save` so generic `PATCH`/`PUT` cannot mass-assign them.
  - Column rules already enforce `required`, `maxLength:N`, and `in:a,b,c`. Return `Err(AppError::UnprocessableEntity("...".into()))` for custom hook failures.
  - `DbValue` variants: `Text(String)`, `Integer(i64)`, `Boolean(bool)`, `Json(Value)`.
- **`crate::util` helpers (use these — don't copy private helpers or `verify-ticket` flags `[DUPLICATE_HELPER]`):**
  - Errors: `util::bad_request`, `unauthorized`, `forbidden`, `not_found`, `conflict`, `unprocessable`, `err(status, msg)`.
  - Paging: `util::page_window(limit, offset) -> (i64, i64)`.
  - Row readers: `util::get_str(&r, k)`, `get_i64`, `get_bool`, `get_ts`.
  - Time & crypto: `util::now()`, `ts(t)`, `parse_ts(s)`, `random_token(bytes)`, `sha256_hex(s)`, `ct_eq(a, b)`, `normalize_email(e)`, `valid_email(e)`, `check_password_policy(p)`.
- Custom transition routes: `POST /api/<table>/{id}/<action>` (`{id}` arrives as `String`). Check current `status` + optimistic `version` (`util::conflict` -> `409` on mismatch).
- **PostgreSQL SQL only:** in raw queries always use **`$1, $2, ...`** placeholders (never SQLite `?`). `?` passes compilation but fails with `400` at runtime against Postgres.
- **Masking / gating in `dbmr` (never `after_find` alone):** `select_columns`, `DISCOVER ?column=`, and `?col=prefix%` filters run in SQL *before* `after_find`. Never rely on `after_find` alone to hide drafts or members-only columns from anonymous reads — fail closed when gating columns are absent, and enforce access in `before_find` or disable `DISCOVER`/filters on public routers.

---

## 4. Audit Trail, Email Outbox & Background Jobs

- **Audit (`crate::modules::audit`):**
  ```rust
  audit::record(&st.audit, &p, tenant, "STORY_PUBLISH", "stories", &id.to_string(), json!({...})).await;
  ```
  Include `audit: Model` and `db: Db` in your router's state struct.
- **Email outbox (`crate::modules::outbox`):**
  1. Add `backend/templates/email/<name>.txt` and register it in `TEMPLATES` in `backend/src/modules/outbox/mod.rs`.
  2. Queue with:
     ```rust
     outbox::queue(&st.db, Some(tenant), &to_email, "<name>", &[("key", "val")]).await?;
     ```
- **Jobs (`crate::modules::jobs::runner`):**
  1. Register handler in `backend/src/modules/jobs/handlers.rs`: `registry.register("my_job", |payload: MyPayload, ctx: JobCtx| async move { Ok(JobOutcome::Done) })`.
  2. Enqueue with:
     ```rust
     runner::enqueue(&st.db, tenant, "my_job", &json!({...}), EnqueueOpts::default()).await?;
     ```
  3. Cron helper: `runner::next_cron(expr, after)`.

---

## 5. Frontend: Svelte 5 Runes + `svelte-multistyle-ui`

- **Runes only:** `$state`, `$derived`, `$effect`, `$props` (never `export let` or `$:`).
- **Library components on custom pages — NO bare HTML form controls:**
  - Import `{ Button, Input, Textarea, Select, Card, Modal, Drawer, Tabs, Badge, FilterBar, TextEditor } from 'svelte-multistyle-ui'`.
  - Style only with `--t-*` theme tokens (`--t-primary`, `--t-surface`, `--t-border`, `--t-text`, `--t-text-hint`).
- **Core `$lib` imports:**
  - `$lib/api` — typed OpenAPI client (CSRF handled automatically).
  - `$lib/session.svelte` — `session.user`, `session.isAuthenticated`, `session.can('<module>', '<action>')`.
  - `$lib/router/index.svelte` — `page`, `goto(href)`, and `ACCESS` map (`'public' | 'auth' | ['<module>', '<action>']`).
  - `$lib/toast.svelte` — `toast.success(...)`, `toast.error(...)`.
  - `$lib/edit.svelte` — `EditStore<T>` for optimistic-locking `409` reload/overwrite UX.

---

## 6. Testing (Never Hand-Roll a Database)

- Backend (module filter): `node scripts/test.mjs <module>`
- Fast OQ suite: `pnpm run test -- --fast`
- Frontend check + Vitest: `pnpm --dir frontend check` and `pnpm --dir frontend test`
- Playwright E2E: `node scripts/test.mjs --e2e e2e/<module>.spec.ts` (use `registerAdmin`, `apiUser`, `signIn`, `E2E_PASSWORD` from `./helpers`).
- **Never** run bare `cargo test`, `createdb`, `dropdb`, `psql`, or set `DATABASE_URL` manually. `[profile.test]` already compiles with `opt-level = 2`.
