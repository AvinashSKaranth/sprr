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

1. **One module per context.** Build exactly one `MOD-xxx`, commit it, then start the next one with a fresh context (a new session or a subagent). With `--module`, build only that module and stop. Exception: modules the plan flagged `parallel: true` may run concurrently (see *Parallel modules* below) — still one module per context/worktree.
2. **The gates decide, not you.** A module is finished when `verify-feature.mjs` marks it `VERIFIED`. Never edit `status`, `verifiedAt`, `acceptanceCriteria`, `e2eAcceptanceCriteria`, commands, or `plan-lock.json` by hand, and never delete or weaken a test to get a pass. If a criterion is wrong, stop and report it.
3. **Generate first, then customise.** Every new table starts with `node scripts/gen-crud.mjs`. It writes the migration pair, the `modules` row and role permissions, the dbmr model and router with the RBAC `Guard`, the wiring in `backend/src/lib.rs`, a full `CrudView` screen (list with search, filters, sort, paging, export, and the view/create/edit form), the route guard, and the nav entry. Hand-writing these is the main source of failed builds.
4. **Build the spec, nothing else.** Fields, states, transitions, roles, screens, and messages come from `domain.md`, `screens.md`, `stories.md`, and the `wireframe.html` sections of this module. Do not invent or drop any. Stay inside the ticket's `scope` and `filesToModify`, with one standing exception: shared code. `backend/src/util.rs` and `frontend/src/lib/**` are open to every module, and when a helper you need already sits privately in an earlier module, move it there and update that module's import (stage that file by name in step 5 and note it in `review-log.md`). No spikes, demo pages, or trial routes stay in the tree.
5. **Reuse the platform.** Never create tables or screens for what the base app owns (see `domain.md` → Platform reuse and `.spec/GLOSSARY.md`). People are `users.user_id`, the workspace is `tenant_id`, uploads are `files`, history is `audit_logs`, mail goes through the email outbox, background work is a Job.
6. **Gate commands are slow — run the cheap one while iterating.** The full gate (`verify-ticket` + `verify-feature`) costs 4–11 minutes and runs **once per module, on the final tree, immediately before commit**. While iterating, run `verify-ticket.mjs --quick` (plan-lock, placeholder/secret scan, scope drift, AC-named-test scan, OQ doc/registration/test checks, duplicate-helper scan, and `pnpm run test -- --fast` only — no whole backend suite, no Vitest, no browser) plus `node scripts/test.mjs <module>` for this module's own tests. Run every command with your shell tool's longest timeout; if it is capped lower, run it in the background with output redirected to a file and poll the file. Do not start a second copy while one is running.
7. **Never hand-roll a test database.** Run backend tests only through `node scripts/test.mjs [filter]` (or `pnpm run test [-- --fast]`, which uses the same provisioning). Never `createdb`, never `DROP DATABASE`, never set `DATABASE_URL` yourself, never call bare `cargo test` — the runner provisions an isolated tmpfs database on `127.0.0.1:5433` and tears it down. A hand-rolled `localhost:5433` URL against a database you created yourself costs minutes per test and can hang until the shell timeout.
8. **Fix the first error first.** Read the end of the gate output, fix the root cause, re-run the same gate. Do not move to the next step while a gate fails.

## Headless Mode (`--headless`)

Used by automated runs. Never ask. Resolve doubts with the spec, then the wireframe, then the simplest behaviour that satisfies the acceptance criteria, and note the choice in `$req/review-log.md`.
- Do the adversarial review yourself against the checklist when no independent agent is available.
- Skip the Release section; the harness runs it.
- Last line: `MODULE_DONE MOD-00n` only after `verify-feature.mjs` printed that the module is VERIFIED. If you cannot get there, print `MODULE_BLOCKED MOD-00n <one-line reason>`.

## Module Loop

Modules run in `order`, subject to the DAG: a module may start once every `dependsOn` is DONE **and VERIFIED** (`dependencies.md` shows direct + transitive prerequisites). Sequential is the default.

**Picking the next ticket (loop driver vs orchestrator).** The orchestrator is a deterministic state machine, not an autonomous loop: `next` computes the ready set (dependencies DONE+VERIFIED; `parallel:true` ready modules included), `start` claims one, `complete` closes it. The *loop* is the calling session/driver: after a module commits, re-run `orchestrator next` and claim the first ready ticket it returns (its `readyTickets`/`parallelSafeSubagentBatch`) — never assume the numerically next MOD is available, and never continue in the same session indefinitely. **Context bound:** one module per fresh session/subagent is the hard bound. In a single headless OpenCode session there is no hard token cap; bound growth with compaction budgeting in `opencode.json` — `"compaction": { "auto": true, "keep": { "tokens": 15000 }, "buffer": "40%" }` starts compaction once 60% of the window is used (larger buffer = earlier compaction = smaller working context) — and/or have the external driver spawn a fresh `opencode run` session per module, handing it `--module <next from orchestrator next>`.

#### Pipelined build + review (optional `--pipeline`)
To avoid blocking the next module on the previous module's review/fix cycle, run two lanes in **separate git worktrees**:
- **Build lane:** implement `MOD-00n`, pass `4a` (`verify-ticket --quick` + `node scripts/test.mjs <module>`), commit on `feat/MOD-00n`, then hand it off to review:
  ```bash
  node .agents/skills/build/scripts/build-orchestrator.mjs ready-for-review --ticket MOD-00n --branch feat/MOD-00n --manifest "$manifest"
  node .agents/skills/build/scripts/build-orchestrator.mjs next --pipeline --manifest "$manifest"
  node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket MOD-00n+1 --pipeline --manifest "$manifest"
  ```
  Start `MOD-00n+1` in a fresh worktree branched from `feat/MOD-00n`. Never run both lanes in the same working directory.
- **Review lane (concurrent subagent in `MOD-00n`'s worktree):** run `4c` adversarial review on `feat/MOD-00n`, fix any `CRITICAL`/`HIGH` findings (same 2-round cap + narrowed-residual exception), merge `feat/MOD-00n` into the integration branch, then run the full `4b` gate (`verify-ticket`, `orchestrator complete`, `verify-feature --union`) on the integrated tree.
- **Shared-contract blocker rule:** if `MOD-00n`'s review fixes a shared file (`lib.rs`, `openapi.rs`, `rbac/mod.rs`, `util.rs`, `integration_tests.rs`, `router/index.svelte.ts`, or a migration), pause `MOD-00n+1` before its `4b` gate and rebase the fix commit onto `MOD-00n+1`.
- **Resource cap:** set `SPRR_TEST_THREADS=4` per lane when both lanes run backend tests concurrently.
- **Barriers unchanged:** qualification (`type: "qualification"`) and release never start while any dependency is only `IN_REVIEW` (enforced by `build-orchestrator.mjs`).

#### Parallel modules (optional per-module `parallel: true` in the plan)
The plan flags a module `parallel: true` only when it shares a DAG level with other flagged modules, their owned files are disjoint (declared wiring files excluded), and no seam targets a same-level module (validator-enforced at seal). Build those concurrently:
- One **git worktree + fresh subagent context per module**; each runs the full module loop (claim → implement → verify-ticket → verify-feature scoped to own + dependency E2E) inside its worktree.
- **Wiring files** (`lib.rs`, `modules/mod.rs`, `openapi.rs`, router, layout, `integration_tests.rs`) are merged **serially by an integrator** in DAG order after each module verifies — never edited concurrently. Migration timestamp collisions are renamed at merge (keeping order).
- Worktree gates are advisory proof only: do not trust worktree-local `DONE`/`verifiedAt` after merging (wiring merges change files, invalidating fingerprints). The integrator merges each branch in DAG order (renaming colliding migration timestamps, applying wiring diffs serially), then **in the integrated tree** re-runs `verify-ticket` (records `fingerprintAtVerify` on merged files), `orchestrator complete`, and `verify-feature` for that module before it counts VERIFIED. Seams, integration and qualification remain barriers: never parallel.
- Without the flag (or `--module`), behaviour is today's strict sequence.
`node .agents/skills/build/scripts/build-orchestrator.mjs status --manifest "$manifest"`

### 1. Claim
```bash
node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket MOD-00n --manifest "$manifest"
```
If the module is already `IN_PROGRESS` or `DONE`, an earlier session started it: look at `git status` and `git log --oneline -5`, and continue from the first failing gate in step 4.

### 2. Load context once
**First**, read `.agents/skills/sprr/SKILL.md` (auth/RBAC/`Guard`, `gen-crud` cleanup checklist, `util`, `audit`, `outbox`, `jobs`, Svelte 5/`$lib` stores). It replaces reading `authz.rs`, `lib.rs`, `gen-crud.mjs`, and `verify-ticket.mjs`.
Then read `$req/tickets/MOD-00n.md`. Its **§0 Context** section and `$req/CONTEXT.md` (the sealed context contract: shell/host map, conventions, seam ledger) are binding background for every session — honour seams touching this module and never re-decide shared chrome here. Its **Design** section is decided: build exactly those tables (`gen-crud` ones with the generator, `platform` ones not at all), exactly those custom endpoints, and make each screen call the listed APIs with the listed parameters. Do not add an endpoint for a view that the generated list serves with query parameters. If the design cannot work, stop and report it (`MODULE_BLOCKED`); do not quietly build something else. Then read only this module's ids in `domain.md` (entities, fields, transitions, permissions), `screens.md`, and the matching `data-screen` sections of the wireframe (the module's file under `wireframe/` when it is split, else `wireframe.html`). Its stories and every criterion's text are already embedded in the ticket (§Stories, §3) and sealed in the manifest — `stories.md` in `$req` is the same source if present in this repo, but the ticket does not depend on it (and never on another run's folder). ACs owned by other modules that this module's stories reference are listed in the ticket's Tests section only where this module must prove them. Then **look before you build**: list the `pub fn`s of `backend/src/util.rs`, the helper functions of the modules this one depends on (`grep -n "^fn \|^pub fn " backend/src/modules/*/mod.rs`), and `frontend/src/lib/`. Write a short note at the top of this module's section in `$req/review-log.md`: **Reuses** (existing functions, components, and endpoints you will call), **Reached from** (the nav entry, link, or button that takes a user to each new screen), **Used by** (later modules named in the ticket). Shared helpers that exist today: error replies (`util::bad_request`, `not_found`, `conflict`, `unprocessable`, …), `util::page_window(limit, offset)` for list paging, `audit::record` for audit rows, `outbox::queue` for email. A helper that two modules need (paging, slugs, error replies, audit wrappers, validators) lives in the shared place, never as a second private copy; `verify-ticket` fails on copies (`[DUPLICATE_HELPER]`).

Read one existing module for the shape of handlers, not to copy its private helpers: `backend/src/modules/api_keys/mod.rs` (custom handlers with a `Guard`) and `frontend/src/routes/api-keys/+page.svelte`. Rules that apply to all code are in `AGENTS.md` §5–§6 and the [sprr](../sprr/SKILL.md), [dbmr](../dbmr/SKILL.md), and [svelte-multistyle-ui](../svelte-multistyle-ui/SKILL.md) skills.

**Context budget (don't waste cache-read tokens):** never read `scripts/gen-crud.mjs`, `verify-ticket.mjs`, or whole `backend/tests/integration_tests.rs` / `backend/src/authz.rs` / `backend/src/lib.rs` — use `codegraph explore "<symbol>"` when `.codegraph/` exists (confirm exhaustive callers with `grep`), or targeted `grep -n` + line-ranged reads. Every KB read at module start is re-sent on every tool call for the rest of the module.

### 3. Implement the whole module, in this order

1. **Schema.** For each `Status: new` entity:
   ```bash
   node scripts/gen-crud.mjs <table_plural> <field>:<string|text|integer|numeric|boolean|datetime>[!] ...
   ```
   `!` marks a required field. `tenant_id`, `version`, `is_deleted`, `created_by`, `updated_by`, and timestamps are added for you. Then edit the generated pair in `migrations/up/` and `migrations/down/`: foreign keys (`INTEGER REFERENCES parents(parent_id)`), lifecycle column (`status TEXT NOT NULL DEFAULT '<first state>' CHECK (status IN (...))`), unique indexes, and the default role permissions. Write PostgreSQL DDL only. `gen-crud` makes one table = one RBAC module = one route; when a spec module has several tables, generate each, keep the migrations and models, and delete the extra generated pages, nav entries, and routers you replace with your own. The generated router lets any writer set every column: strip lifecycle and counter columns from client input in a `before_save` hook (or do not mount the generic write routes) so `status` changes only through transitions. Translate the ticket's table shape (Design §1b) into the generated model, not just the columns: declare `relations` in the dbmr model exactly as named there (screens call `?include=<relation>` — an undeclared relation cannot be emitted), honour `unique`/`search` in index + model rules and `fk` in the migration DDL, and for `router.readOnly`/append-only tables (`status_updates`, `notifications`) do not mount the generic write routes. Mapper/tag tables are generated like any table; delete their generated pages/nav entries. For an entity marked `Platform: extends`, add columns with `node scripts/migration-add.mjs add_<what>_to_<table>` and `ALTER TABLE ... ADD COLUMN`. Never edit a migration that an earlier module committed.
2. **Roles.** Product roles are rows in `roles`, created per workspace. Add each one to `system_roles()` in `backend/src/modules/rbac/mod.rs` with its module permissions from the permission matrix, keeping `Tenant Admin`, and update the unit test `rbac::tests::system_roles_shape` to match.
3. **Backend.** In `backend/src/modules/<table>/mod.rs`: column rules from the field table (`required|string|maxLength:120`, enums as `in:a,b,c`, rule list in the dbmr skill's `references/model-api.md`), then the routes CRUD cannot express. Use `PATCH /api/<table>/{id}` for partial updates (changing a subset of fields); `PUT /api/<table>/{id}` is full-record replacement and validates all `required` columns (returning `422` if any are omitted). Each `TR-xx` is `POST /api/<table>/{id}/<action>`: load the row in the caller's scope, check the `from` state and the guard, check the role with `Guard::new(...).action(...)`, update `status` with the version check, write an audit record (`audit::record(&st.audit, &p, &tenant, "ORDER_CANCEL", "orders", &id.to_string(), json!({...}))`), queue the notification (`outbox::queue` for email). Return `409` (`util::conflict`) for a wrong state or stale version and `422` (`util::unprocessable`) for a failed guard, using the exact message from the spec. What the handlers need: put `db: Db` and `audit: Model` in the router's state struct (see `ApiKeyState`) for `audit::record`; a new email needs `backend/templates/email/<name>.txt` plus an entry in `TEMPLATES` in `outbox/mod.rs` before `outbox::queue` works; background work is `jobs::runner::enqueue` with a handler registered in `jobs/handlers.rs`; `{id}` path parameters arrive as strings. Describe custom routes in `backend/src/openapi.rs`, then run `node scripts/gen-api.mjs`.
4. **Backend tests.** Append to `backend/tests/integration_tests.rs` under a `// ---- <module>` comment, using its helpers (`setup`, `register`, `add_member`, `call`). Name every test `<module>_ac_<story>_<kind><nn>_<what>` (for example `orders_ac_003_b01_cancel_after_served_is_rejected`): the module word is the test filter and the AC id is the proof. Cover every `G`, `B`, `D`, and `R` criterion of the module, plus the baseline `AC-000-*` cases for its endpoints (401, 403, other tenant 404, 422, stale version 409). Criteria in the ticket's `deferredCriteria` are proved later (at the qualification gate) — do not fake them here; `verify-ticket` skips them by design. **Register this module's OQ(s) now:** the OQ doc already exists in `qms/OQs/OQ-NNN-<SLUG>.md` (Plan raised it via CR — if it is missing, the CR has not merged: stop and report `MODULE_BLOCKED`, do not build ahead of it). Use that doc as the test-case specification: write its named tests covering **good cases (G) and bad cases (B)** (bad = fails closed: 401/403/404/409/422 as applicable), add the entry to `OQ_DEFINITIONS` in `scripts/run-full-suite.mjs` with exactly those test names, run the OQ suite (`pnpm run test -- --fast`) until green, then flip the doc's status to `QUALIFIED` — all before the pre-commit gate. **Flip only when every test named in the `OQ_DEFINITIONS` entry exists in the sources and actually exercises the behaviour**; a name in the entry is not proof, and `verify-ticket` reports a missing test as a failure. If an OQ's proof depends on a table a later module owns, leave the doc `PLANNED` with the dependency noted and route the criterion through `deferredCriteria` — do not flip on a proxy test. `pnpm run test -- --fast` stays in this module's `verificationCommands`, so a later module that breaks this OQ fails its own gate before committing.
5. **Frontend.** One route folder per screen under `frontend/src/routes/`. Follow each screen's `build` in the ticket. `crud-view`: keep the generated page and only adjust it as `customise` says: edit `columns` (labels, order, `type: 'badge'` with `options` for status and enums), add row `actions` for transitions (each calls its custom API, then reloads), `childResources` for child tables, `detailMode`, the `allow*` switches, and a `{#snippet cell(...)}` for special cells; props are in the svelte-multistyle-ui skill's `references/CrudView.md`. Several `SCR`s with the same route are that one page. `custom`: write the page by hand, following the wireframe section for layout, labels, columns, filters, and empty, denied, error, and conflict states. Call the API only through `$lib/api`. Hide what the role may not do with `session.can('<module>', '<action>')`. Every new route needs an entry in `ACCESS` in `frontend/src/lib/router/index.svelte.ts`: `['<module>', 'read']`, `'auth'`, or `'public'` for a screen anonymous visitors may open. Use `--t-*` tokens and `svelte-multistyle-ui` components only. Give the controls the E2E test needs a stable `data-test` attribute.
6. **Frontend unit tests (Vitest) — after the frontend, before E2E.** Cover this module's frontend business logic and custom components with co-located `frontend/src/**/*.test.ts`: pure logic in `lib/` (stores, formatters, composables, validators, derived state) and UI unit cases for every hand-built component/screen behaviour (props, events, five states). Deterministic, database-free, no live backend (mock `$lib/api`). Name cases with their criterion id (`ac_<story>_<kind><nn>` in the test/describe name, same planned names as the ticket's Tests section) so `verify-ticket` can find them. They run in `verificationCommands` (`pnpm --dir frontend test`) **before** any E2E — a logic/component defect must fail here, not in the browser.
7. **E2E (incremental, one test at a time — use the `playwright-cli` skill).** `frontend/e2e/<module>.spec.ts`. Start each test with `registerAdmin(page)` from `./helpers` (fresh workspace, signed in as Tenant Admin). For a second actor use `apiUser(playwright, baseURL)` (API client + Bearer token) and `signIn(page, email)`; for platform actions register `SUPERADMIN_EMAIL`. Use `E2E_PASSWORD` from the helpers, never a literal password. Tests run one at a time against one backend, so create your own data in each test. One test per `FLOW-xx` of the module, walking it as the wireframe flow does, and tests for the remaining `e2eAcceptanceCriteria`. Every one of those ids must appear in the title of a passing test: `test('FLOW-02 AC-004-G01 AC-004-G02: editor publishes a story', ...)`. A module with no FLOW and no E2E criterion still ships a minimal spec (one API-driven journey test using the helpers, title carrying the module slug) so its `e2eCommand` runs at least one real test — `verify-feature` will not accept an empty suite.
   - **Checklist workflow (never run the full suite while iterating):**
     1. Before writing code, list a short checklist in `$req/review-log.md` of every E2E test to build for this module (each `FLOW-xx`, `e2eAcceptanceCriteria` id, and UI OQ).
     2. Build and validate **one test at a time** using a partial run:
        `node scripts/test.mjs --e2e e2e/<module>.spec.ts -g "<FLOW-01|AC-001-G01>"`
        Use the `playwright-cli` skill (`.agents/skills/playwright-cli/` or `.claude/skills/playwright-cli/`) to inspect selectors/snapshots interactively instead of blind trial-and-error.
     3. Mark each checklist item passing as you go. Do **not** run the whole spec or full E2E suite after every edit.
     4. Once **all** checklist items pass individually, run the module spec once (`node scripts/test.mjs --e2e e2e/<module>.spec.ts`), and let `4b` (`verify-feature --union`) run the full E2E suite **once** on the final tree.
     5. Keep action/expect timeouts tight (`actionTimeout: 10s`, `expect: 5s`, `timeout: 30s` in `frontend/playwright.config.ts`) so broken selectors fail early — never raise timeouts to minutes to mask a broken flow.

8. **Seams owned by this module.** If the ticket's §0/Design lists seams this module owns (files in other modules' scopes, also in `filesToModify`), implement them now, after the module's own code works: wire the producer/widget/hook into the listed earlier-module files exactly as the seam describes. Editing a DONE module's file for a declared seam is allowed (the lock covers the plan, not code) — but the module's own gates must still pass afterwards, and its whole-backend-suite verification command will catch breakage. Never make an undeclared cross-module edit; if a seam is missing, that is a plan defect — stop and report (`MODULE_BLOCKED`).

**Implementation safety checklist (enforced by `prefilter-diff.mjs`):**
- **SQL & authz:** route raw queries through `Db::query` with `?` (never `.adapter().query()`), read `ctx.user` via `util::ctx_user_id()` (never `.as_str()` on numeric `user_id`), filter `is_deleted = FALSE` in custom SQL, and pass a unique `"<table>.<column>"` AAD context to `SecretBox` / `dbmr::core::{encrypt,decrypt}`.
- **Validation & locking:** never strip `version` in `before_save`, never mark `NOT NULL` booleans `boolean|nullable`, and bound numeric inputs (min + max) before DB writes.
- **Audit & routes:** register `after_delete` alongside `after_create`/`after_update` on `safe_delete` models; if overriding `PATCH` with custom guards, disable generated `PUT`/bulk update routes.
- **Errors:** never use `let _ =` on DB/audit calls or `version + 1` fallbacks on empty `RETURNING` updates.
- **Tests:** never commit `assert!(true)` stubs; never use generic `is_client_error()` or negative JSON-field `assert_ne!`; verify every name in `OQ_DEFINITIONS` exists as `fn <name>` in `backend/tests/integration_tests.rs`.
- **Frontend:** no unverified `{@html}` (sanitize or render text), no `confirm()`/`alert()`, no `{#each}` keyed by text/message/self, no `<input type="number" step="any">` or `.replace(",", ".")`, no `$state(new Set/Map)`, no silent `catch {}`, clear fields before showing a saved message, use `<singular>_id` (not `id=in(...)`) for dbmr queries, and don't double-call `load()` in both `onMount` and `$effect`.

### 4. Verify, gate, review (once per module)

**4a. Iterate cheaply (build loop).** After each edit batch:
```bash
node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs
node .agents/skills/build/scripts/verify-ticket.mjs --ticket MOD-00n --manifest "$manifest" --quick
node scripts/test.mjs <module>          # this module's own backend tests (including the non-OQ ones)
```
`--quick` runs every static check (plan lock, placeholder/secret scan, scope drift, `prefilter-diff.mjs`, AC-named-test scan, OQ doc/registration/test checks, duplicate-helper scan) and **only** `pnpm run test -- --fast` from `verificationCommands` — no whole backend suite, no Vitest, no browser. It does **not** record `lastVerifiedAt`, so it cannot satisfy `verify-feature`. While building E2E tests, run one test at a time with `node scripts/test.mjs --e2e e2e/<module>.spec.ts -g "<id>"`; run `node scripts/test.mjs --e2e e2e/<module>.spec.ts` once only after all checklist items pass individually.

**Escalation:** if the working diff touches shared code — `backend/src/util.rs`, `backend/src/lib.rs`, `backend/src/modules/mod.rs`, `backend/src/modules/rbac/**`, `backend/src/modules/outbox/**`, `backend/src/modules/auth/**`, `backend/src/authz.rs`, the helper section of `backend/tests/integration_tests.rs`, or `frontend/src/lib/**` — run `node scripts/test.mjs` (the whole backend suite) instead of `--quick` for that iteration. Shared code is the only reason the whole suite exists. (`verify-ticket --quick` also auto-escalates to all sealed commands when the diff touches those files.)

**4b. Gate once, on the final tree, immediately before commit.**
```bash
node .agents/skills/build/scripts/verify-ticket.mjs  --ticket  MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/build-orchestrator.mjs complete --ticket MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/verify-feature.mjs --feature MOD-00n --manifest "$manifest" --union
```
- `verify-ticket` runs **all** of the module's `verificationCommands`: the module's filtered backend tests, the whole backend suite (so changes to shared code such as `system_roles()` or email templates are caught), `pnpm --dir frontend check`, `pnpm --dir frontend test` (Vitest), and `pnpm run test -- --fast` (the full OQ run of the whole app). It also requires a test named with every acceptance criterion of the module, and scans the diff for placeholders, secrets and duplicated helpers. **This is the one full test run per module; do not run it earlier and do not run it twice on an unchanged tree.**
- `verify-feature --union` runs this module's E2E tests **and every earlier module's** in a **single** Playwright invocation (one test database, one backend boot, one Vite boot) instead of one invocation per module. It requires a passing test named with each `e2eAcceptanceCriteria` id and each `FLOW-xx`, writes evidence to `$req/evidence/MOD-00n/`, and marks the module `VERIFIED`. Do not start the app yourself. Intermediate gates may pass `--skip-regression`; the qualification module always runs everything.
- To debug faster, run one piece directly: `node scripts/test.mjs <module>` (backend) or `node scripts/test.mjs --e2e e2e/<module>.spec.ts` (browser; failures leave traces in `frontend/test-results/`). Never provision a database yourself (Core Rule 7).

**4c. Review.** Only after 4b is green on the final tree, run **one** [adversarial review](../adversarial-review/SKILL.md) of the module diff (`git diff <startedAtCommit>`) as the **last step of the ticket**, before committing, using an independent agent or CLI (same model in a fresh context is fine). Review is not interleaved with building/testing — it closes the ticket. CRITICAL/HIGH findings send the module back into the loop.
- **At most 2 review rounds per module.** After a fix, re-run **4a** (`--quick` + module tests) and, when the fix touched `frontend/**`, `verify-feature --skip-regression`; then re-run the **full 4b gate** once on the final tree. The module is committed only after 4b is green on the tree being committed.
- **Narrowed-residual exception.** If round 2 leaves at most one CRITICAL/HIGH with a localized, well-specified fix, one additional fix + review round is permitted; record it in `$req/review-log.md`. Otherwise stop and report.
- Log `MEDIUM` and lower findings in `$req/review-log.md` for the release PR instead of fixing them now.

### 5. Commit
```bash
eval "$(node .agents/skills/build/scripts/build-orchestrator.mjs stage --ticket MOD-00n --manifest "$manifest")"   # prints a full `git add -- …` command
git add "$req"
git commit -m "feat(MOD-00n): <module title>"
```

## Release

The **qualification module** (`type: "qualification"`, last order) is built like any other ticket, in order, after every build module is VERIFIED: claim it, read its ticket (run order in §1: fast OQ suite → full suite/E2E → audits/drift → evidence), run its `verificationCommands` and `e2eCommand` through the normal gates, and let `verify-feature` mark it VERIFIED only when every `proves` id has a passing test and the OQ report is all QUALIFIED. It writes no code; a failure maps back to the module owning the criterion — fix there, re-verify that module, then re-run qualification (its evidence is stale after any contract change). Then run one **cross-module review** of the whole branch (`git diff <first module's startedAtCommit>..HEAD`) with an independent agent. It looks only across modules: the same rule written differently in two modules (who may edit, what a status means, a limit), a flow that breaks at the handoff from one module to the next, repeated code, and leftover trial code. Fix `CRITICAL` and `HIGH`, log the rest.

The qualification module runs `pnpm run test -- --fast`, `pnpm run test` and the full E2E suite; if `runtime.verifyTimeoutMs` is still 600000, raise it to 1200000 and `runtime.e2eTimeoutMs` to 1800000 in the manifest before the last three build modules — the whole backend suite alone is projected at ~330s by MOD-013. Then:
```bash
./.githooks/pre-push
node .agents/skills/build/scripts/verify-release.mjs --manifest "$manifest"
git add .spec && git commit -m "chore: release evidence"   # verify-release writes evidence under .spec/ — it must be committed or raise-pr refuses the dirty tree
node .agents/skills/grill/scripts/spec-drift.mjs --strict    # everything built must be in a spec
node .agents/skills/grill/scripts/spec-drift.mjs --snapshot  # new baseline for the next requirement
git add .spec/as-built.json && git commit -m "chore: record as-built snapshot"
node .agents/skills/build/scripts/raise-pr.mjs --manifest "$manifest"
```
If the strict drift check fails, something was built that no requirement describes. Add it to the requirement's specs (or remove it) before releasing; never snapshot over unspecified drift.
`verify-release` runs the full E2E suite, checks that every FLOW and every E2E AC has a passing test, runs the audits, and runs the coverage command only if the plan set one. The PR body includes `review-log.md`.
