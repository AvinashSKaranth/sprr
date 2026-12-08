---
name: plan
description: Converts a grill requirement folder under .spec/ into a sealed plan of module-sized tickets (MOD-xxx). Each ticket builds and tests one full module (schema, API, all pages, workflows, outcomes) end to end.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `plan` — Module Planning Engine (SPRR Stack)

Arguments: `[--headless] [--req .spec/REQ-<nnn>-<ShortName>]` from **$ARGUMENTS**. Use the same folder for every command below. Written here as `<req>`.

## Core Rules

1. **One ticket = one module.** A `MOD-xxx` ticket delivers a whole business module at once: migrations, dbmr models, API routes, every page (list, detail, forms, board or dashboard), lifecycle transitions, notifications, reports, and the module's unit, integration, and E2E tests. It is built, verified, and reviewed as one unit. **Never split by layer** (no "DDL ticket", "API ticket", "UI ticket").
2. **Target 3–8 modules** per requirement; 12 is the hard ceiling. A large grill (10+ modules) is merged down, not copied: plan modules are build units, so group grill modules that share entities or a screen. Start from grill's modules, then merge: a module with fewer than about 2 stories, or with no screen of its own, joins the neighbour whose entities it references. Acceptance criteria that span modules (a notification raised in one and shown in another, a dashboard over several) go to the `integration` module. Allowed types:
   - `foundation`: at most one, only when shared groundwork is missing (for example, a new role set or shared lookup tables). Skip it when the base app already provides this.
   - `module`: business modules, usually one per grill module.
   - `integration`: at most one, last, for cross-module flows, dashboards, and notifications that span modules. It owns one walk-through E2E test that runs a full journey through every module in the browser, to prove the modules connect.
3. **Reference the spec, don't copy it.** A ticket lists ids (`US`, `ENT`, `SCR`, `TR`, `FLOW`, `AC`). The build agent reads `domain.md`, `screens.md`, `stories.md`, and `wireframe.html` once per module. Put only build guidance not already in the spec in `notes`.
4. **Scope by glob, not by file list.** Use `scope`, for example `backend/src/modules/orders/**`, `frontend/src/routes/orders/**`, `migrations/*/*.sql`, `frontend/e2e/orders.spec.ts`. Name shared files (`backend/src/lib.rs`, `backend/src/openapi.rs`, nav layout) in `filesToModify`.
5. **Headless (`--headless`):** never ask. Resolve open questions with the recommended default and record each as `ASM-xxx` in `brief.md`. Print `PLAN_COMPLETE <req>` as the last line.

## Phased Workflow

### Phase 0: Readiness

```bash
node .agents/skills/doctor/scripts/doctor.mjs --need plan
node .agents/skills/grill/scripts/validate-grill-output.mjs "<req>"
```

If the grill validator fails, send the requirement back to `/grill`; do not plan over gaps.

### Phase 1: Spec Audit

Read `brief.md`, `domain.md`, `screens.md`, `stories.md`, `brd.md`, and skim `wireframe.html`. Resolve blocking OQs linked from the brief in one round of questions (headless: default them). Note the `Coverage gate` decision.

### Phase 2: Module Decomposition

1. Start from grill's modules. Assign every `ENT`, `SCR`, `US`, story AC, and `FLOW` to exactly one module. When one AC of a story needs an entity that a later module builds, move that AC (not the story) to the later module and say so in its `notes`. Shared baseline `AC-000-*` criteria are proved by every module that exposes endpoints.
2. Order modules so that dependencies come first: a module whose entities reference another module's entities depends on it.
3. For each module, set:
   - `verificationCommands`: the module's backend tests, the whole backend suite, and a frontend check: `node scripts/test-with-postgres-tmpfs.mjs --sqlite <module>`, `node scripts/test-with-postgres-tmpfs.mjs --sqlite`, `pnpm --dir frontend check`.
   - `e2eCommand`: `node scripts/test-with-postgres-tmpfs.mjs --sqlite --e2e e2e/<module>.spec.ts --reporter=junit`. Set `e2eReport` to the JUnit path under `<req>/evidence/MOD-xxx/`. Always go through this runner: it creates the isolated test database and Playwright boots the app. Keep `--sqlite` whatever the persistence tier: module gates run on in-memory SQLite, and the pre-push suite covers PostgreSQL.
   - `acceptanceCriteria`: every `G`, `B`, `D`, and `R` criterion of the linked stories. `e2eAcceptanceCriteria`: the ACs that need the running app (the main `G` path of each story and each `R` regression). Each must end up in an E2E test name.
4. Set the `runtime` block exactly as in the template: `startCommand: null`, the full E2E suite through the same runner, audits. Set `runtime.coverageCommand` only when the brief's coverage gate is on, with that threshold.

### Phase 2b: Technical Design (the whole requirement at once)

Plan sees every module together; a build session sees one. So the choices that span modules are made here, in each module's `design` block, and the build follows them.

1. **Tables.** One row per entity of the module: table name, the `ENT` it stores, and `source`:
   - `gen-crud`: a new table, generated by `scripts/gen-crud.mjs` (the default for every `Status: new` entity).
   - `platform`: the entity lives in a base-app table (`users`, `files`, `audit_logs`, ...). Nothing is created; name the columns added, if any, in `notes`.
   - `extends`: an earlier module's table gets new columns here.
2. **APIs.** List every endpoint the module's screens and jobs need, each with an `API-nnn` id that is unique in the plan:
   - `generated`: the CRUD routes `gen-crud` gives each table (`GET /api/<table>` with paging, filters such as `?status=open&assignee_id=7`, `?name=%ann%`, `?id=in(1,2)`, sort, `?include=<relation>`; `GET/PUT/DELETE /api/<table>/{id}`; `POST /api/<table>`). List the table's route once.
   - `platform`: an existing base-app endpoint (`/api/files`, `/api/tenants/...`), reused unchanged.
   - `custom`: written by hand. Allowed only with a `why` from this list: a lifecycle transition (`POST /api/<table>/{id}/<action>`, one per `TR-xx`, named in `transition`); a write that touches more than one table; an aggregate for a dashboard or report; a read for anonymous visitors or with rules a column filter cannot express; an upload or export.
   **Reuse before adding.** A list, a board, a calendar, a "my items" view, a picker, and a search box over the same entity are one generated list endpoint with different query parameters, not five endpoints. Two screens that need the same aggregate share one custom endpoint with a parameter (`?group_by=assignee`). Write the parameters in the screen's call.
3. **Screens.** For every `SCR` of the module: its route, how it is built (`build`), and the calls it makes, in the order the user triggers them, each as `API-nnn` plus the parameters or the action (`"API-004 ?status=open&sort=due_date (board columns)"`, `"API-007 on Cancel button (TR-03)"`). A screen may call an API of an earlier module.
   - `crud-view` (the default; use it wherever it fits): the full screen `gen-crud` generates from the library's `CrudView`, bound to the table's generated API. One generated page already gives the list with search, column filters, sort, paging, saved views, CSV export, bulk delete, and the view, create, and edit form (as a page, drawer, or modal). So the list, detail, and form `SCR`s of one entity are normally **one** `crud-view` route: give them the same `route` and `table`. List what the build must adjust in `customise`: columns shown, `badge` options for status and enum fields, row `actions` for transitions (each calls its custom API), `childResources` for child tables shown inside the parent, `detailMode`, which `allow*` switches are off.
   - `custom`: written by hand, only with a `why`: a board, calendar, dashboard or report, a public or anonymous page, a rich editor, a wizard, or a detail page that combines several entities beyond parent and children.
   - `static`: no API call (help, landing).
4. **Check the whole picture** before sealing: every `TR` has exactly one custom API; every API is called by a screen or marked `internal: true` (a job or webhook uses it); no two APIs share a method and path; and a later module never re-creates a table or endpoint an earlier one owns (it lists the earlier `API-nnn` in its screen calls instead).

Schema and examples: [plan-templates.md](assets/plan-templates.md).

### Phase 3: Validate & Seal

```bash
node .agents/skills/plan/scripts/validate-plan-dag.mjs "<req>/plan-manifest.json" --seal
```

Fix every error and re-run until it passes. Coverage errors mean an id from the spec has no owning module.

### Phase 4: Sync & Hand-off

```bash
node .agents/skills/plan/scripts/check-ticketing.mjs "<req>"   # skip when the provider is local
node .agents/skills/plan/scripts/sync-tickets.mjs --manifest "<req>/plan-manifest.json" --provider <github|local>
```

Headless runs use `--provider local`. Present the module table (order, title, entities, screens, story count, dependencies). Then hand `<req>` to `/build`.
