---
name: plan
description: Converts a grill requirement folder under .spec/ into a sealed plan of cohesive capability module tickets (MOD-xxx) — owner table plus coupled child/event tables — plus a context contract, a declared seam ledger, and a final qualification ticket that runs the OQ/full-E2E suite after the build. Each module ticket builds and tests one full table end to end.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `plan` — Module Planning Engine (SPRR Stack)

Arguments: `[--headless] [--req .spec/REQ-<nnn>-<ShortName>]` from **$ARGUMENTS**. Use the same folder for every command below. Written here as `<req>`.

Manifest version is **4** (`"version": 4`). A v3 manifest does not validate under v4: re-plan it (no module is DONE yet, so re-sealing is allowed).

## Core Rules

1. **One cohesive capability = one module.** A `MOD-xxx` ticket delivers one independently testable, reviewable vertical slice end to end: its owner table **plus** any tightly coupled child, event, or workflow tables (migrations, dbmr models, APIs, lifecycle transitions, screens, notifications, and unit/integration/E2E tests). Aim for **≥1 screen or ≥4 own (non-baseline) ACs** per `module` — never create micro-modules for a single 1-API event table or 0-screen `extends` column. Fold satellite tables (`submissions` → Publications, `story_read_events` → Stats, `responses`/`claps` → Stories, `users` suspension → Moderation) into their owner module. Never split one capability by layer (no "DDL ticket", "API ticket", "UI ticket").
   - *Mapper/link tables* (`team_memberships`, `project_members`, `task_assignees`, `task_tags`, `*_followers`, `comment_likes`) and *tag tables* fold into their owning module with `"mapper": true` / `"tag": true`.
   - `platform` tables (`users`, `files`, `audit_logs`, …) never count toward ownership. An `extends` table may fold into the capability module that uses it.
2. **Ticket types.** `foundation` (at most one, first; only when shared groundwork is missing), `module` (one cohesive capability — 1+ primary tables, ≥1 screen or ≥4 own ACs), `integration` (at most one, **second-to-last**; cross-module flows, dashboards over several modules, and the walk-through E2E), `qualification` (**exactly one, always last**, see rule 8).
3. **Reference the spec, don't copy it.** A ticket lists ids (`US`, `ENT`, `SCR`, `TR`, `FLOW`, `AC`). The build agent reads `domain.md`, `screens.md`, `stories.md`, and `wireframe.html` once per module. Put only build guidance not already in the spec in `notes`.
4. **Scope by glob, not by file list.** Use `scope`, for example `backend/src/modules/orders/**`, `frontend/src/routes/orders/**`, `migrations/*/*.sql`, `frontend/e2e/orders.spec.ts`. Name shared files (`backend/src/lib.rs`, `backend/src/openapi.rs`, nav layout) in `filesToModify`.
5. **Headless (`--headless`):** never ask. Resolve open questions with the recommended default and record each as `ASM-xxx` in `brief.md`. Print `PLAN_COMPLETE <req>` as the last line.
6. **One context contract, re-read by every build session.** The manifest carries a top-level `contextContract` — the shell (every screen's host map, nav, layout), `conventions`, and the **seam ledger** (see rule 7). `sync-tickets.mjs` renders it to `<req>/CONTEXT.md` and embeds a §0 context section in every ticket. Many small tickets are safe only because every build session starts from the same sealed context; never leave shared-chrome or cross-module decisions in chat, commits, or one module's notes.
7. **Seams are declared, never discovered at build time.** Any work that touches another module's scope — editing its handlers, wiring a notification producer into its transition, mounting a screen in its host, shared chrome — is a `seams[]` entry: `{id, owner, modules, files, description}` where `owner` is the module that does the work and `files` are the exact cross-module files. A module's `filesToModify` may list files inside another module's scope **only** when a seam owned by that module declares them (the validator checks this). Prefer designs that need no seams: a transition owns its side effects (its notification/webhook is emitted by the transition's own module through a seam-declared store/hook), and a screen's host is owned by the same or an earlier module.
8. **The last ticket is qualification, not code.** Exactly one `type: "qualification"` module, highest `order`, `dependsOn` every other module. It owns no entities, screens, or tables; it *proves* the finished app: fast OQ suite (`pnpm run test -- --fast`), full suite + full E2E (`pnpm run test`, `runtime.fullE2eCommand`), audits, and the OQ report (`docs/report.html` all QUALIFIED). Its `acceptanceCriteria` are `QC-nnn-nn` ids, one per required run in its `qualification.requires[]` (`oq`, `full`, `e2e`, `release`, `audit`, `drift`, optionally `coverage`); its `proves[]` lists every E2E AC, every FLOW, and every deferred AC (rule 9) in the plan. `/build` executes it after all build modules are VERIFIED; evidence lands in `<req>/evidence/<id>/` and goes stale if any module contract changes (the lock covers `design` + `dependsOn`).
9. **No unprovable gates.** Every AC is owned by exactly one module. If an AC can only be proved once a later module exists, prefer moving the AC to that module (move the AC, not the story); otherwise list it in the owning module's `deferredCriteria: [{id, to}]` and let the qualification ticket prove it. Never gate a module on behaviour no module has built yet without declaring the deferral.
10. **Criteria carry their text; every module defines its OQ and its tests.** `acceptanceCriteria` entries are `{id, text}` objects with the criterion's verbatim text from `stories.md` (baseline `AC-000-*` included) — a bare id is opaque to the build session that must write its test, and the seal hash covers the text. Every build/integration module defines at least one Operational Qualification in the manifest's `oqDelta.toAdd`: `{id (next free OQ-NNN after the existing `OQ_DEFINITIONS` in `scripts/run-full-suite.mjs`), title, module, stories, reqs, gxp, tests}` where `tests` are the module's planned backend test names (`<primaryTable>_ac_<story>_<kind><nn>_<slug>`, one per criterion). At build, that entry is registered in `OQ_DEFINITIONS` (what `--fast` runs) with its doc in `qms/OQs/OQ-NNN-<SLUG>.md`; the qualification ticket runs them all. Tickets render the linked stories, the criteria with text, and a *Tests to write* section (backend names per criterion, E2E titles per FLOW/E2E criterion) — if a test cannot be named from the plan, the plan is not done.

## Phased Workflow

### Phase 0: Readiness

```bash
node .agents/skills/doctor/scripts/doctor.mjs --need plan
node .agents/skills/grill/scripts/validate-grill-output.mjs "<req>"
```

If the grill validator fails, send the requirement back to `/grill`; do not plan over gaps.

### Phase 1: Spec Audit

Read `brief.md`, `domain.md`, `screens.md`, `stories.md`, `brd.md`, and skim `wireframe.html`. **Also read the `dbmr` and `svelte-multistyle-ui` skills** (`.agents/skills/dbmr/SKILL.md`, `.agents/skills/svelte-multistyle-ui/SKILL.md`): the plan is written against those libraries as they exist — generated CRUD surface, CrudView configuration, library components — not against hand-waved endpoints and pages. Resolve blocking OQs linked from the brief in one round of questions (headless: default them). Note the `Coverage gate` decision.

### Phase 2: Module Decomposition (one cohesive capability per module)

1. Group into independently testable, reviewable capability modules (rule 1: owner table + tightly coupled child/event tables, ≥1 screen or ≥4 own ACs), in dependency order: a module whose table FK-references another module's table (or whose screens call its APIs) comes after it. Mapper/tag tables are declared inside their owner module and never get a ticket. Assign every `ENT`, `SCR`, `US`, `TR`, `FLOW`, and story AC to exactly one module (validator-enforced, including duplicates). Shared baseline `AC-000-*` criteria are proved by every module that exposes endpoints.
2. Screens: a screen is owned by the module of the table it primarily shows. A screen mounted inside another screen (tab, drawer, modal, pane) declares `host: "SCR-xx"`; the host screen must be owned by the same or an earlier module. One route (`/projects/:id`) is written by exactly one module — screens of one module may share its route (one page), two modules may not.
3. For each module, set:
   - `verificationCommands`: the module's backend tests, the whole backend suite, a frontend check, and the frontend unit tests: `node scripts/test.mjs <module>`, `node scripts/test.mjs`, `pnpm --dir frontend check`, `pnpm --dir frontend test`. The `<module>` word is a `cargo test` name filter — backend test names of the module must contain it (use the table name). Frontend unit tests (Vitest, co-located `frontend/src/**/*.test.ts`) cover the module's frontend business logic and custom components and run **before E2E**; name them with their criterion ids like the backend tests.
   - `e2eCommand`: `node scripts/test.mjs --e2e e2e/<module>.spec.ts --reporter=junit`. Set `e2eReport` to the JUnit path under `<req>/evidence/MOD-xxx/`. Always go through this runner: it creates the isolated test database + Redis and Playwright boots the app.
   - `acceptanceCriteria`: every `G`, `B`, `D`, and `R` criterion of the linked stories, as `{id, text}` objects copied verbatim from `stories.md` (rule 10). `e2eAcceptanceCriteria`: the ACs that need the running app (the main `G` path of each story and each `R` regression). Each must end up in an E2E test name. With the module, define its OQ entry in `oqDelta.toAdd` (rule 10): read `scripts/run-full-suite.mjs` `OQ_DEFINITIONS` for the next free `OQ-NNN`, and set `tests` to the planned backend test names (`<table>_ac_<story>_<kind><nn>_<slug>`, one per criterion). The ticket renderer derives the same names + the E2E titles from these criteria, so plan and ticket cannot drift.
4. Set the `runtime` block exactly as in the template: `startCommand: null`, the full E2E suite through the same runner, audits. Set `runtime.coverageCommand` only when the brief's coverage gate is on, with that threshold.
5. The qualification module (rule 8) is appended last with `qualification.requires` (always `oq`, `full`, `e2e`, `release`, `audit`, `drift`; add `coverage` only when the gate is on), `proves` = every `e2eAcceptanceCriteria` id ∪ every `FLOW` ∪ every deferred AC id, `QC-` criteria (one per requires entry), `verificationCommands` mirroring `requires` (fast suite, full suite), and `e2eCommand` = `runtime.fullE2eCommand`.

### Phase 2b: Technical Design (the whole requirement at once)

Plan sees every module together; a build session sees one (plus the context contract). So the choices that span modules are made here, in each module's `design` block, and the build follows them.

1. **Tables.** One row per entity of the module plus its folded mapper/tag tables: table name, the `ENT` it stores, `source`, and the dbmr shape the generator consumes:
   - `scopeColumn` (tenant scope, normally `"tenant_id"`), `versioned` (optimistic locking on/off), `safeDelete` (soft delete on/off), `unique` (columns/indexes), `search` (searchable columns), `relations` (`[{name, kind: belongs_to|has_many|has_one|many_to_many, table}]` — every `?include=<name>` a screen uses must be declared here), `fk` (`[{column, table}]` — the referenced table must be declared by the same or an earlier module, or be a platform table), `router` (`{readOnly}` for append-only tables like `status_updates`/`notifications`, or `{disabled: [...]}` to explicitly block specific `RouterOptions` routes like `delete`/`bulk_delete`; keep all default routes when unsure about future builds' needs).
   - `source`: `gen-crud` (new table via `scripts/gen-crud.mjs`, the default for every `Status: new` primary entity), `platform` (lives in a base-app table; nothing is created), `extends` (an earlier module's table gains columns here). Mapper/tag tables add `"mapper": true` / `"tag": true`.
   - **Prevent common build defects at design time:** when a module needs custom `PATCH` guards/transitions, explicitly declare `router: { disabled: ["update", "bulk_update"] }` so generated `PUT`/bulk routes cannot bypass them; when the business owner differs from `created_by` (e.g., `owner_user_id`, `delegator_user_id`), state it so RBAC `Own` scope is not wired to stale `created_by`; and specify FK `onDelete` / deactivate behavior when soft-deleted child rows reference a parent.
2. **APIs.** List every endpoint the module's screens and jobs need, each with an `API-nnn` id unique in the plan:
   - `generated`: the CRUD routes `gen-crud` gives each table (`GET /api/<table>` with paging, filters such as `?status=open&assignee_id=7`, `?name=%ann%`, `?id=in(1,2)`, sort, `?include=<relation>`, and `?output_content_type=csv|xml` export; `GET/PUT/PATCH/DELETE /api/<table>/{id}`; `POST /api/<table>`; partial updates use `PATCH`). List the table's route once.
   - `platform`: an existing base-app endpoint (`/api/files`, `/api/tenants/...`), reused unchanged.
   - `custom`: written by hand, with `why` from the closed enum — `transition` (for `TR-xx` transitions that need a distinct RBAC action like `Approve` or multi-table orchestration; use `dbmr` `ModelHooks` on `PATCH`/`PUT` for same-role state/field customization instead of adding custom routes), `multi-table write`, `aggregate`, `public read`, `upload`, `export`, `search`. **Never custom what the generated router already serves:** a list/board/calendar/my-items/picker/search over one entity is the generated endpoint with query parameters, and CSV/XML export is `?output_content_type=csv|xml` on it — a custom export route over a generated table is a validator error.
   **Reuse before adding.** Two screens that need the same aggregate share one custom endpoint with a parameter (`?group_by=assignee`). Write the parameters in the screen's call.
3. **Screens.** For every `SCR` of the module: its route, how it is built (`build`), its library contract, and the calls it makes, in the order the user triggers them, each as `API-nnn` plus the parameters or the action (`"API-004 ?status=open&sort=due_date (board columns)"`, `"API-007 on Cancel button (TR-03)"`). A screen may call an API of an earlier module, and every `?include=` it uses must resolve to a declared relation of that API's table.
   - `crud-view` (the default; use it wherever it fits): the full screen `gen-crud` generates from the library's `CrudView`, bound to the table's generated API (`library: {component: "CrudView"}`). One generated page already gives the list with search, column filters, sort, paging, saved views, CSV export, bulk delete, and the view, create, and edit form (as a page, drawer, or modal). So the list, detail, and form `SCR`s of one entity are normally **one** `crud-view` route: give them the same `route` and `table`. Structured `customise`: `columns`, `badge` options for status/enum fields, row `actions` for transitions (each calls its custom API), `childResources` for child tables shown inside the parent, `detailMode`, which `allow*` switches are off.
   - `custom`: written by hand, only with a `why` (see template enum: board, calendar, dashboard/report, public/anonymous page, rich editor, wizard, multi-entity detail, grouped list beyond CrudView). A custom screen must name the library components it is built from in `library: {components: [...]}` (e.g. `FilterBar`, `Drawer`, `CommandPalette`, `Stepper`, charts) — "custom" is not a component. Hand-rolling a widget the library ships (filter bar, palette, drawer, stepper, chart) is a defect the build's adversarial review will flag.
   - `static`: no API call (help, landing), `library: {components: []}`.
4. **Check the whole picture** before sealing: every `TR` has an owning module (via `dbmr` hooks on `PATCH`/`PUT` or a custom `transition` API when a separate RBAC action or multi-table write is needed); every API is called by a screen or marked `internal: true` (a job, webhook, or the app-shell badge reads it — say which in `notes`); no two APIs share a method and path; a later module never re-creates a table, route, or endpoint an earlier one owns (it lists the earlier `API-nnn` in its screen calls); every cross-module file edit is covered by a seam; the qualification module's `proves` covers all E2E ACs, FLOWs, and deferred ACs.

5. **Right-first-time design tables (fill in `notes` / ticket design before sealing).** For each new module, record concise rows (every cell ends with a planned test name or `"N/A — <reason>"`):
   - **Ways-in matrix (highest leverage):** list every way a record or rule can be entered/changed in this project (UI form, direct API, bulk/import, background job, webhook, transition, legacy rows). Confirm every applicable path enforces the same rule.
   - **Who-in-which-state:** roles × lifecycle states — mark `see` / `change` / `decide` so an actor given a task can actually open and finish it.
   - **Setting × target:** for any new setting/type, list every record kind and screen that reads it; explicitly reject unsupported combinations.
   - **Callers:** when changing a shared function or tightening a rule, grep all callers and mark each `changed`, `safe as-is (<why>)`, or `tested`.
   - **New vs old records:** for any new column or stored format, state how existing running, approved, or waiting rows behave.

Schema and examples: [plan-templates.md](assets/plan-templates.md).

### Phase 3: Validate & Seal

```bash
node .agents/skills/plan/scripts/validate-plan-dag.mjs "<req>/plan-manifest.json" --seal
```

Fix every error and re-run until it passes. Coverage errors mean an id from the spec has no owning module (or two). The seal covers each module's ACs, verification commands, flows, E2E gate, `design`, and `dependsOn`, plus the `runtime` block and the context contract hash — editing any of those on a DONE module makes the build gates fail. To change a sealed module, add a new module and record the change in `replan-log.md`.

### Phase 4: Sync & Hand-off

```bash
node .agents/skills/plan/scripts/check-ticketing.mjs "<req>"   # skip when the provider is local
node .agents/skills/plan/scripts/sync-tickets.mjs --manifest "<req>/plan-manifest.json" --provider <github|local>
```

Headless runs use `--provider local`. Sync renders `<req>/CONTEXT.md` (the context contract), `<req>/dependencies.md` (the `dependsOn` DAG as Mermaid plus each module's direct/transitive prerequisites and entry inputs — the build-after map), and one ticket per module, qualification last (its ticket carries the run order: fast OQ → full suite/E2E → audits/drift → evidence, and the stale-evidence rule). Present the module table (order, title, primary table, entities, screens, story count, dependencies, seams touched).

### Phase 5: OQs + CR (Change Request) — before any build starts

11. **OQs are raised by Plan, through a CR, before Build.** The manifest's `oqDelta.toAdd` entries are *definitions*; the committed artefacts are the OQ docs. After sealing and syncing:
    ```bash
    node .agents/skills/plan/scripts/write-oqs.mjs --manifest "<req>/plan-manifest.json"
    git checkout -b plan/<req-dir-lowercase>
    git add <req> qms/OQs
    git commit -m "plan(<req>): sealed module plan + OQs (CR)"
    gh pr create --title "CR: <project> — sealed plan + OQs" --body-file <req>/cr-body.md
    ```
    Features (the sealed plan) and OQs (one `qms/OQs/OQ-NNN-<SLUG>.md` per entry, status `PLANNED`, good/bad test cases named) travel together in this one CR. **`/build` starts only after the CR merges to the default branch** — Build's Phase 0/claim checks the module's OQ docs exist in the tree. At build, the test-case builder uses each OQ doc as its input: it writes the named tests (good **and** bad cases), registers the entry in `OQ_DEFINITIONS`, flips the doc to `QUALIFIED` after they pass, and — before every module commits — runs the full OQ suite (`pnpm run test -- --fast`, in `verificationCommands`), so a later module that breaks an earlier OQ fails its own gate instead of silently regressing the app. Headless: write the docs + commit on the branch and print the PR command; do not merge.
