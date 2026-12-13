# Plan templates (manifest v4: one primary table per module + context contract + qualification)

## plan-manifest.json

```json
{
  "version": 4,
  "project": "Restaurant OMS",
  "mode": "BROWNFIELD",
  "ticketingProvider": "local",
  "generatedAt": "2026-12-06T00:00:00Z",
  "contextContract": {
    "shell": "Sidebar nav from gen-crud routes; screens mount in hosts per screen.host; app-shell unread badge reads API-034 (MOD-005).",
    "conventions": [
      "All screens call the API only through $lib/api; --t-* tokens only",
      "Every list screen uses the generated endpoint with query params (filters, sort, include, output_content_type)"
    ],
    "seams": [
      {
        "id": "SEAM-001",
        "owner": "MOD-002",
        "modules": ["MOD-001", "MOD-002"],
        "files": ["backend/src/modules/menu/handlers.rs"],
        "description": "MOD-002 emits the audit/notification side effect inside MOD-001's transition handler; producer lives with the transition (TR-01), store unchanged."
      }
    ]
  },
  "runtime": {
    "startCommand": null,
    "fullE2eCommand": "node scripts/test.mjs --e2e --reporter=junit",
    "fullE2eReport": ".spec/REQ-002-RestaurantOms/evidence/release/results.xml",
    "auditCommands": ["cargo audit --file backend/Cargo.lock", "pnpm --dir frontend audit --audit-level=high"],
    "coverageCommand": null
  },
  "modules": [
    {
      "id": "MOD-001",
      "title": "Menu categories",
      "type": "module",
      "order": 1,
      "dependsOn": [],
      "blockedByOQ": [],
      "linkedStories": ["US-001"],
      "linkedRequirements": ["FR-001"],
      "entities": ["ENT-01"],
      "screens": ["SCR-01"],
      "transitions": [],
      "flows": ["FLOW-01"],
      "scope": [
        "migrations/*/*.sql",
        "backend/src/modules/menu_categories/**",
        "frontend/src/routes/menu_categories/**",
        "frontend/e2e/menu_categories.spec.ts"
      ],
      "filesToModify": ["backend/src/modules/mod.rs", "backend/src/lib.rs", "backend/src/openapi.rs", "backend/src/modules/rbac/mod.rs", "backend/tests/integration_tests.rs", "frontend/src/routes/+layout.svelte", "frontend/src/lib/router/index.svelte.ts", "frontend/src/lib/api/schema.d.ts", "frontend/src/lib/api/index.ts", "frontend/openapi.json"],
      "acceptanceCriteria": [{ "id": "AC-000-B01", "text": "Given no session, When any /api route is called, Then 401." }, { "id": "AC-001-G01", "text": "Given a menu category, When I create it, Then it appears in the list." }],
      "e2eAcceptanceCriteria": ["AC-001-G01"],
      "verificationCommands": [
        "node scripts/test.mjs menu_categories",
        "node scripts/test.mjs",
        "pnpm --dir frontend check"
      ],
      "e2eCommand": "node scripts/test.mjs --e2e e2e/menu_categories.spec.ts --reporter=junit",
      "e2eReport": ".spec/REQ-002-RestaurantOms/evidence/MOD-001/results.xml",
      "design": {
        "tables": [
          { "name": "menu_categories", "entity": "ENT-01", "source": "gen-crud", "scopeColumn": "tenant_id", "versioned": true, "safeDelete": false, "unique": ["tenant_id,name"], "search": ["name"], "relations": [{ "name": "items", "kind": "has_many", "table": "menu_items" }], "fk": [], "router": {} }
        ],
        "apis": [
          { "id": "API-001", "kind": "generated", "method": "CRUD", "path": "/api/menu_categories" }
        ],
        "screens": [
          { "id": "SCR-01", "route": "/menu_categories", "build": "crud-view", "table": "menu_categories", "library": { "component": "CrudView" }, "calls": ["API-001 list with search, filters, sort, paging"], "customise": "columns name; detailMode drawer" }
        ]
      },
      "buildsOn": ["platform: users, roles (rbac), files, audit_logs"],
      "usedBy": ["MOD-002 menu items belong to a category"],
      "notes": "Use scripts/gen-crud.mjs; archive via status column if the spec lifecycle requires it.",
      "outOfScope": ["Menu items (MOD-002)"],
      "status": "TODO"
    },
    {
      "id": "MOD-090",
      "title": "Qualification: OQ suite, full E2E and release evidence",
      "type": "qualification",
      "order": 90,
      "dependsOn": ["MOD-001"],
      "blockedByOQ": [],
      "linkedStories": [],
      "linkedRequirements": [],
      "entities": [],
      "screens": [],
      "transitions": [],
      "flows": [],
      "scope": ["frontend/e2e/**"],
      "filesToModify": [],
      "acceptanceCriteria": ["QC-001-01", "QC-001-02", "QC-001-03"],
      "e2eAcceptanceCriteria": [],
      "deferredCriteria": [],
      "proves": ["AC-001-G01", "FLOW-01"],
      "qualification": { "requires": ["oq", "full", "e2e", "release", "audit", "drift"] },
      "verificationCommands": [
        "pnpm run test -- --fast",
        "pnpm run test"
      ],
      "e2eCommand": "node scripts/test.mjs --e2e --reporter=junit",
      "e2eReport": ".spec/REQ-002-RestaurantOms/evidence/MOD-090/results.xml",
      "design": { "tables": [], "apis": [], "screens": [] },
      "buildsOn": ["all build modules VERIFIED"],
      "usedBy": [],
      "notes": "Runs after every build module is VERIFIED. Evidence in evidence/MOD-090/ goes stale if any module contract (design/dependsOn/AC/commands) changes.",
      "outOfScope": [],
      "status": "TODO"
    }
  ],
  "oqDelta": { "toDelete": [], "toAdd": [{ "id": "OQ-008", "title": "Menu categories: tenant-scoped CRUD and search", "module": "MOD-001", "stories": ["US-001"], "reqs": "FR-001", "gxp": "ALCOA+ Segregation of Data", "tests": ["menu_categories_ac_001_g01_create_appears_list"] }] }
}
```

### Field rules

| Field | Rule |
|---|---|
| `version` | Must be `4`. v3 manifests no longer validate: re-plan and re-seal |
| `contextContract` | Required. `shell` (host map/nav/layout as one string), `conventions` (array of strings), `seams`: `{id, owner, modules, files, description}` — `owner` is the module doing cross-scope work, `files` the exact files it may touch inside other modules' scopes. Rendered to `CONTEXT.md` and §0 of every ticket |
| `type` | `foundation` (at most one, first), `module`, `integration` (at most one, before qualification), `qualification` (**exactly one, last, mandatory**) |
| Sizing | **One primary table per build module; no cap, no minimum.** Child tables get their own module. Mapper/link tables and tag tables fold into an owner module (`"mapper": true` / `"tag": true` in `design.tables`) and never count as primary. `platform` tables never count; an `extends` table counts as primary when it is the module's sole non-mapper/non-tag table |
| `order` | Unique integer; qualification has the highest. Modules are built and gated strictly in this order |
| `dependsOn` | Only modules with a lower `order`; qualification depends on **every** other module |
| `parallel` | Optional boolean (default false/absent = sequential). `true` opts the module into concurrent build with other same-DAG-level `parallel` modules: validator requires file-disjoint owned files (declared wiring files excluded — merged serially at integration) and no seam into a same-level module. Integration/qualification are barriers and may not set it. `/build` runs flagged ready modules in separate worktrees |
| `entities`, `screens`, `linkedStories`, `flows`, `transitions` | Every id defined in the spec is owned by **exactly one** module (duplicates are errors); `transitions` are coverage-checked against `domain.md` like the rest |
| `design.tables` | One row per entity of the module plus folded mapper/tag tables: `name`, `entity`, `source` = `gen-crud` \| `platform` \| `extends`. `gen-crud` tables must declare the dbmr shape: `scopeColumn`, `versioned`, `safeDelete`, `unique[]`, `search[]`, `relations[]` (`{name, kind, table}`), `fk[]` (`{column, table}` — target declared same/earlier or platform), optional `router: {readOnly}` for append-only tables |
| `design.apis` | `id` (`API-nnn`, unique in the plan), `kind` = `generated` \| `custom` \| `platform`, `method`, `path`. `custom` needs `why` from the closed enum (`transition` \| `multi-table write` \| `aggregate` \| `public read` \| `upload` \| `export` \| `search`); a transition's API names its `transition`. A custom `export` over a generated table is rejected (use `?output_content_type=csv`). `internal: true` (+ `notes` saying who reads it) when no screen calls it |
| `design.screens` | One per `SCR`: `id`, `route`, `build` = `crud-view` (needs `table` + `library: {component: "CrudView"}`) \| `custom` (needs `why` + `library: {components: [...]}` naming real library components) \| `static` (`library: {components: []}`), optional `host: "SCR-xx"` (host screen owned same/earlier module), and `calls` (each starts with an `API-nnn` of this or an earlier module; every `?include=` must be a declared relation of that API's table). One route base is written by one module only (screens of that module may share it) |
| `deferredCriteria` | Optional per module: `[{id, to}]` — ACs owned here but only provable once module `to` (later order) exists; the qualification module's `proves` must include them |
| `proves` / `qualification.requires` | Qualification only. `proves` ⊇ every `e2eAcceptanceCriteria` id ∪ every owned `FLOW` ∪ every deferred AC id. `requires` ⊆ `oq` \| `full` \| `e2e` \| `release` \| `audit` \| `drift` \| `coverage`, always containing `oq`, `full`, `e2e`, `release`, `audit`, `drift` (`coverage` only when the brief gate is on) |
| Qualification module | No entities/screens/transitions/flows/stories/tables/apis; `acceptanceCriteria` are `QC-nnn-nn` only (one per `requires` entry), `verificationCommands` mirror the runs (`pnpm run test -- --fast`, `pnpm run test`), `e2eCommand` = `runtime.fullE2eCommand`. Executed by `/build` after all modules are VERIFIED |
| `buildsOn` | Required, at least one line. Existing code this module must call instead of rebuilding: platform pieces and, per earlier module, the entity, endpoint, or rule it relies on |
| `usedBy` | What later modules will take from this one. Empty only for the last build module before qualification |
| `acceptanceCriteria` | `{id, text}` objects — text copied **verbatim** from `stories.md` (bare id strings are rejected). All story ACs of the linked stories, plus the baseline `AC-000-*` criteria (also with text) the module must prove. `TAC-xxx-nn` for technical criteria. Qualification: `QC-nnn-nn` plain strings only. The seal hash covers id+text |
| `oqDelta.toAdd` | One entry per build/integration module (validator-enforced): `{id: "OQ-NNN" (next free after the existing `OQ_DEFINITIONS` in `scripts/run-full-suite.mjs`), title, module, stories[], reqs, gxp, tests[]}`. `tests` are the planned backend test names proving it (`<primaryTable>_ac_<story>_<kind><nn>_<slug>`, from the criteria texts). Plan writes the doc `qms/OQs/OQ-NNN-<SLUG>.md` (status PLANNED, good/bad cases named from `tests[]`) via `write-oqs.mjs` and commits it with the sealed plan in a **CR PR** — Build starts only after that CR merges to the default branch. At build the entry is registered in `OQ_DEFINITIONS`, the named tests are written, and the doc flips to QUALIFIED **only when every name in `tests[]` exists in the sources and exercises the behaviour** (a name in the entry is not proof; a test whose proof depends on a later module's table means the criterion belongs in `deferredCriteria`, and the doc stays `PLANNED`); the qualification ticket's `proves` must list every OQ id defined here |
| `scope` | Path globs (`**` spans directories). Files touched outside scope + `filesToModify` are reported as drift; files inside *another* module's scope are allowed only when a seam owned by this module declares them |
| `coverageCommand` | `null` unless the brief's `Coverage gate` is a percentage |
| `startCommand` | Always `null`. `scripts/test.mjs` provisions an isolated test database + Redis and Playwright's `webServer` boots the backend and Vite |
| `verificationCommands` (build modules) | Five, in this order: the module's filtered backend tests, the whole backend suite (no filter), `pnpm --dir frontend check`, `pnpm --dir frontend test` (Vitest unit tests for frontend logic/custom components — run before E2E, named with criterion ids), `pnpm run test -- --fast` (the **full OQ run of the whole app** before this module commits — validator-enforced; a module that breaks an earlier OQ fails here). **All five run once per module, on the final tree, in the pre-commit gate.** While iterating, `/build` runs `verify-ticket.mjs --quick`, which executes every static check plus **only** the `--fast` command (no manifest change, no re-seal). The whole-suite command is justified only when the diff touches shared code (`util.rs`, `lib.rs`, `modules/mod.rs`, `rbac/`, `outbox/`, `auth/`, `authz.rs`, `frontend/src/lib/**`); `--quick` escalates to it automatically in that case |
| `runtime.verifyTimeoutMs` / `runtime.e2eTimeoutMs` | Optional. Set `1200000` / `1800000` for plans with more than ~8 build modules: the whole backend suite grows ~23s per module and `verify-ticket` is projected to reach the 600s default around MOD-012 |
| `filesToModify` | Exact paths only (globs are not expanded here; use `scope` for globs) |
| test filter | The word after the runner (`menu_categories`) is a `cargo test` name filter: backend test names of the module must contain it. Use the primary table name |
| `status`, `startedAt`, `verifiedAt`, … | Written by `/build` scripts. Do not set by hand |

## plan-lock.json

Written by `validate-plan-dag.mjs <manifest> --seal`. It locks each module's acceptance criteria, verification commands, flows, E2E gate, **`design` and `dependsOn`**, plus the `runtime` block and a `contextHash` of the context contract. Editing a DONE module after sealing makes the build gates fail. Because the lock covers design/contracts, any module change invalidates the qualification ticket's evidence: re-run qualification after re-sealing. Add a new module instead of editing completed ones, and record the change in `replan-log.md`.

> `computeLock` in this validator and `computeLock` in `skills/build/scripts/lib.mjs` must stay byte-identical in what they hash. Change one, change both.

## Ticket markdown

`sync-tickets.mjs` renders `tickets/MOD-xxx.md` from the manifest plus `CONTEXT.md` and `dependencies.md` (Mermaid DAG of `dependsOn` edges + per-module direct/transitive prerequisites and entry inputs) at the req root. The DAG is validator-checked at seal: dependencies exist, point only to earlier orders, and are acyclic (cycles reported with their path). Every ticket starts with a §0 context extract (shell line, conventions, seams touching this module), then its linked **stories** (narrative + meta embedded at sync time from the requirement's `stories.md`) and criteria **with their text** — a ticket is self-contained for stories/criteria/tests and must not send the build agent to `stories.md` (which exists only where grill ran) or any other run's folder. A *Tests to write* section lists the planned backend test name per criterion, the E2E title per FLOW/AC, and the module's OQ registration (`oqDelta.toAdd` entry → `OQ_DEFINITIONS`). The qualification ticket renders its `requires` run order, `proves` list, OQs, and evidence rules instead of a build design. Domain/screen/wireframe *details* are still referenced by id into `<req>/` (committed by grill in the same repo before build).
