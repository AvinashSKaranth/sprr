---
name: build
description: Implementation and release gate engine for SPRR. Builds one module-sized ticket (MOD-xxx) at a time end to end (schema, API, pages, workflows, outcomes, tests), verifies and reviews it once per module, then runs the release gate and opens a pull request.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit, Task, Agent
---

# `build` — Module Implementation & Verification Engine (SPRR Stack)

Arguments: `[--headless] [--req .spec/REQ-<nnn>-<ShortName>] [--module MOD-00n]` from **$ARGUMENTS**. From the repository root:

```bash
req=".spec/REQ-<nnn>-<ShortName>"
manifest="$req/plan-manifest.json"
node .agents/skills/doctor/scripts/doctor.mjs --need build
```

## Core Rules

1. **One module per context.** Build exactly one `MOD-xxx`, commit it, then start the next one with a fresh context (a new session or a subagent). With `--module`, build only that module and stop.
2. **The gates decide, not you.** A module is finished when `verify-feature.mjs` marks it `VERIFIED`. Never edit `status`, `verifiedAt`, `acceptanceCriteria`, `e2eAcceptanceCriteria`, commands, or `plan-lock.json` by hand, and never delete or weaken a test to get a pass. If a criterion is wrong, stop and report it.
3. **Generate first, then customise.** Every new table starts with `node scripts/gen-crud.mjs`. It writes the migration pair, the `modules` row and role permissions, the dbmr model and router with the RBAC `Guard`, the wiring in `backend/src/lib.rs`, a full `CrudView` screen (list with search, filters, sort, paging, export, and the view/create/edit form), the route guard, and the nav entry. Hand-writing these is the main source of failed builds.
4. **Build the spec, nothing else.** Fields, states, transitions, roles, screens, and messages come from `domain.md`, `screens.md`, `stories.md`, and the `wireframe.html` sections of this module. Do not invent or drop any. Stay inside the ticket's `scope` and `filesToModify`, with one standing exception: shared code. `backend/src/util.rs` and `frontend/src/lib/**` are open to every module, and when a helper you need already sits privately in an earlier module, move it there and update that module's import (stage that file by name in step 5 and note it in `review-log.md`). No spikes, demo pages, or trial routes stay in the tree.
5. **Reuse the platform.** Never create tables or screens for what the base app owns (see `domain.md` → Platform reuse and `.spec/GLOSSARY.md`). People are `users.user_id`, the workspace is `tenant_id`, uploads are `files`, history is `audit_logs`, mail goes through the email outbox, background work is a Job.
6. **Gate commands are slow** (Rust compile plus a browser run: 3–15 minutes). Run them with your shell tool's longest timeout. If it is capped lower, run the command in the background with output redirected to a file, and poll the file. Do not start a second copy while one is running.
7. **Fix the first error first.** Read the end of the gate output, fix the root cause, re-run the same gate. Do not move to the next step while a gate fails.

## Headless Mode (`--headless`)

Used by automated runs. Never ask. Resolve doubts with the spec, then the wireframe, then the simplest behaviour that satisfies the acceptance criteria, and note the choice in `$req/review-log.md`.
- Do the adversarial review yourself against the checklist when no independent agent is available.
- Skip the Release section; the harness runs it.
- Last line: `MODULE_DONE MOD-00n` only after `verify-feature.mjs` printed that the module is VERIFIED. If you cannot get there, print `MODULE_BLOCKED MOD-00n <one-line reason>`.

## Module Loop

Modules run strictly in `order`. Without `--module`, get the next one:
`node .agents/skills/build/scripts/build-orchestrator.mjs status --manifest "$manifest"`

### 1. Claim
```bash
node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket MOD-00n --manifest "$manifest"
```
If the module is already `IN_PROGRESS` or `DONE`, an earlier session started it: look at `git status` and `git log --oneline -5`, and continue from the first failing gate in step 4.

### 2. Load context once
Read `$req/tickets/MOD-00n.md`. Its **Design** section is decided: build exactly those tables (`gen-crud` ones with the generator, `platform` ones not at all), exactly those custom endpoints, and make each screen call the listed APIs with the listed parameters. Do not add an endpoint for a view that the generated list serves with query parameters. If the design cannot work, stop and report it (`MODULE_BLOCKED`); do not quietly build something else. Then read only this module's ids in `domain.md` (entities, fields, transitions, permissions), `screens.md`, `stories.md` (every AC of the linked stories), and the matching `data-screen` sections of the wireframe (the module's file under `wireframe/` when it is split, else `wireframe.html`). Then **look before you build**: list the `pub fn`s of `backend/src/util.rs`, the helper functions of the modules this one depends on (`grep -n "^fn \|^pub fn " backend/src/modules/*/mod.rs`), and `frontend/src/lib/`. Write a short note at the top of this module's section in `$req/review-log.md`: **Reuses** (existing functions, components, and endpoints you will call), **Reached from** (the nav entry, link, or button that takes a user to each new screen), **Used by** (later modules named in the ticket). Shared helpers that exist today: error replies (`util::bad_request`, `not_found`, `conflict`, `unprocessable`, …), `util::page_window(limit, offset)` for list paging, `audit::record` for audit rows, `outbox::queue` for email. A helper that two modules need (paging, slugs, error replies, audit wrappers, validators) lives in the shared place, never as a second private copy; `verify-ticket` fails on copies (`[DUPLICATE_HELPER]`).

Read one existing module for the shape of handlers, not to copy its private helpers: `backend/src/modules/api_keys/mod.rs` (custom handlers with a `Guard`) and `frontend/src/routes/api-keys/+page.svelte`. Rules that apply to all code are in `AGENTS.md` §5–§6 and the [dbmr](../dbmr/SKILL.md) and [svelte-multistyle-ui](../svelte-multistyle-ui/SKILL.md) skills.

### 3. Implement the whole module, in this order

1. **Schema.** For each `Status: new` entity:
   ```bash
   node scripts/gen-crud.mjs <table_plural> <field>:<string|text|integer|numeric|boolean|datetime>[!] ...
   ```
   `!` marks a required field. `tenant_id`, `version`, `is_deleted`, `created_by`, `updated_by`, and timestamps are added for you. Then edit the generated pair in `migrations/up/` and `migrations/down/`: foreign keys (`INTEGER REFERENCES parents(parent_id)`), lifecycle column (`status TEXT NOT NULL DEFAULT '<first state>' CHECK (status IN (...))`), unique indexes, and the default role permissions. Write PostgreSQL DDL only. `gen-crud` makes one table = one RBAC module = one route; when a spec module has several tables, generate each, keep the migrations and models, and delete the extra generated pages, nav entries, and routers you replace with your own. The generated router lets any writer set every column: strip lifecycle and counter columns from client input in a `before_save` hook (or do not mount the generic write routes) so `status` changes only through transitions. For an entity marked `Platform: extends`, add columns with `node scripts/migration-add.mjs add_<what>_to_<table>` and `ALTER TABLE ... ADD COLUMN`. Never edit a migration that an earlier module committed.
2. **Roles.** Product roles are rows in `roles`, created per workspace. Add each one to `system_roles()` in `backend/src/modules/rbac/mod.rs` with its module permissions from the permission matrix, keeping `Tenant Admin`, and update the unit test `rbac::tests::system_roles_shape` to match.
3. **Backend.** In `backend/src/modules/<table>/mod.rs`: column rules from the field table (`required|string|maxLength:120`, enums as `in:a,b,c`, rule list in the dbmr skill's `references/model-api.md`), then the routes CRUD cannot express. Each `TR-xx` is `POST /api/<table>/{id}/<action>`: load the row in the caller's scope, check the `from` state and the guard, check the role with `Guard::new(...).action(...)`, update `status` with the version check, write an audit record (`audit::record(&st.audit, &p, &tenant, "ORDER_CANCEL", "orders", &id.to_string(), json!({...}))`), queue the notification (`outbox::queue` for email). Return `409` (`util::conflict`) for a wrong state or stale version and `422` (`util::unprocessable`) for a failed guard, using the exact message from the spec. What the handlers need: put `db: Db` and `audit: Model` in the router's state struct (see `ApiKeyState`) for `audit::record`; a new email needs `backend/templates/email/<name>.txt` plus an entry in `TEMPLATES` in `outbox/mod.rs` before `outbox::queue` works; background work is `jobs::runner::enqueue` with a handler registered in `jobs/handlers.rs`; `{id}` path parameters arrive as strings. Describe custom routes in `backend/src/openapi.rs`, then run `node scripts/gen-api.mjs`.
4. **Backend tests.** Append to `backend/tests/integration_tests.rs` under a `// ---- <module>` comment, using its helpers (`setup`, `register`, `add_member`, `call`). Name every test `<module>_ac_<story>_<kind><nn>_<what>` (for example `orders_ac_003_b01_cancel_after_served_is_rejected`): the module word is the test filter and the AC id is the proof. Cover every `G`, `B`, `D`, and `R` criterion of the module, plus the baseline `AC-000-*` cases for its endpoints (401, 403, other tenant 404, 422, stale version 409).
5. **Frontend.** One route folder per screen under `frontend/src/routes/`. Follow each screen's `build` in the ticket. `crud-view`: keep the generated page and only adjust it as `customise` says: edit `columns` (labels, order, `type: 'badge'` with `options` for status and enums), add row `actions` for transitions (each calls its custom API, then reloads), `childResources` for child tables, `detailMode`, the `allow*` switches, and a `{#snippet cell(...)}` for special cells; props are in the svelte-multistyle-ui skill's `references/CrudView.md`. Several `SCR`s with the same route are that one page. `custom`: write the page by hand, following the wireframe section for layout, labels, columns, filters, and empty, denied, error, and conflict states. Call the API only through `$lib/api`. Hide what the role may not do with `session.can('<module>', '<action>')`. Every new route needs an entry in `ACCESS` in `frontend/src/lib/router/index.svelte.ts`: `['<module>', 'read']`, `'auth'`, or `'public'` for a screen anonymous visitors may open. Use `--t-*` tokens and `svelte-multistyle-ui` components only. Give the controls the E2E test needs a stable `data-test` attribute.
6. **E2E.** `frontend/e2e/<module>.spec.ts`. Start each test with `registerAdmin(page)` from `./helpers` (fresh workspace, signed in as Tenant Admin). For a second actor use `apiUser(playwright, baseURL)` (API client + Bearer token) and `signIn(page, email)`; for platform actions register `SUPERADMIN_EMAIL`. Use `E2E_PASSWORD` from the helpers, never a literal password. Tests run one at a time against one backend, so create your own data in each test. One test per `FLOW-xx` of the module, walking it as the wireframe flow does, and tests for the remaining `e2eAcceptanceCriteria`. Every one of those ids must appear in the title of a passing test: `test('FLOW-02 AC-004-G01 AC-004-G02: editor publishes a story', ...)`.

### 4. Verify, gate, review (once per module)
```bash
node .agents/skills/build/scripts/verify-ticket.mjs  --ticket  MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/build-orchestrator.mjs complete --ticket MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/verify-feature.mjs --feature MOD-00n --manifest "$manifest"
```
- `verify-ticket` runs the module's `verificationCommands` (the module's backend tests, then the whole backend suite so changes to shared code such as `system_roles()` or email templates are caught, then `pnpm --dir frontend check`), requires a test named with every acceptance criterion of the module, and scans the diff for placeholders and secrets.
- `verify-feature` runs this module's E2E tests plus those of every earlier module (regression) through `scripts/test-with-postgres-tmpfs.mjs`, which creates the test database and lets Playwright boot the backend and Vite. Do not start the app yourself. It requires a passing test named with each `e2eAcceptanceCriteria` id and each `FLOW-xx`, writes evidence to `$req/evidence/MOD-00n/`, and marks the module `VERIFIED`.
- To debug faster, run one piece directly: `node scripts/test-with-postgres-tmpfs.mjs <module>` (backend) or `node scripts/test-with-postgres-tmpfs.mjs --e2e e2e/<module>.spec.ts` (browser; failures leave traces in `frontend/test-results/`).

Then run **one** [adversarial review](../adversarial-review/SKILL.md) of the module diff (`git diff <startedAtCommit>..HEAD`), using an independent agent or CLI.
- **At most 2 review rounds per module.** Fix only `CRITICAL` and `HIGH` findings, and re-run verify-ticket and verify-feature after the fixes.
- Log `MEDIUM` and lower findings in `$req/review-log.md` for the release PR instead of fixing them now.

### 5. Commit
```bash
eval "$(node .agents/skills/build/scripts/build-orchestrator.mjs stage --ticket MOD-00n --manifest "$manifest")"   # prints a full `git add -- …` command
git add "$req"
git commit -m "feat(MOD-00n): <module title>"
```

## Release

After every module is VERIFIED, run one **cross-module review** of the whole branch (`git diff <first module's startedAtCommit>..HEAD`) with an independent agent. It looks only across modules: the same rule written differently in two modules (who may edit, what a status means, a limit), a flow that breaks at the handoff from one module to the next, repeated code, and leftover trial code. Fix `CRITICAL` and `HIGH`, log the rest. Then:
```bash
./.githooks/pre-push
node .agents/skills/build/scripts/verify-release.mjs --manifest "$manifest"
node .agents/skills/grill/scripts/spec-drift.mjs --strict    # everything built must be in a spec
node .agents/skills/grill/scripts/spec-drift.mjs --snapshot  # new baseline for the next requirement
git add .spec/as-built.json && git commit -m "chore: record as-built snapshot"
node .agents/skills/build/scripts/raise-pr.mjs --manifest "$manifest"
```
If the strict drift check fails, something was built that no requirement describes. Add it to the requirement's specs (or remove it) before releasing; never snapshot over unspecified drift.
`verify-release` runs the full E2E suite, checks that every FLOW and every E2E AC has a passing test, runs the audits, and runs the coverage command only if the plan set one. The PR body includes `review-log.md`.
