# Plan templates (manifest v3: modules)

## plan-manifest.json

```json
{
  "version": 3,
  "project": "Restaurant OMS",
  "mode": "BROWNFIELD",
  "ticketingProvider": "local",
  "generatedAt": "2026-12-06T00:00:00Z",
  "runtime": {
    "startCommand": null,
    "fullE2eCommand": "node scripts/test-with-postgres-tmpfs.mjs --sqlite --e2e --reporter=junit",
    "fullE2eReport": ".spec/REQ-002-RestaurantOms/evidence/release/results.xml",
    "auditCommands": ["cargo audit --file backend/Cargo.lock", "pnpm --dir frontend audit --audit-level=high"],
    "coverageCommand": null
  },
  "modules": [
    {
      "id": "MOD-001",
      "title": "Menu management: categories, items, modifiers, availability",
      "type": "module",
      "order": 1,
      "dependsOn": [],
      "blockedByOQ": [],
      "linkedStories": ["US-001", "US-002", "US-003"],
      "linkedRequirements": ["FR-001", "FR-002"],
      "entities": ["ENT-01", "ENT-02", "ENT-03"],
      "screens": ["SCR-01", "SCR-02", "SCR-03", "SCR-04"],
      "transitions": ["TR-01", "TR-02"],
      "flows": ["FLOW-01"],
      "scope": [
        "migrations/*/*.sql",
        "backend/src/modules/menu*/**",
        "frontend/src/routes/menu*/**",
        "frontend/e2e/menu.spec.ts"
      ],
      "filesToModify": ["backend/src/modules/mod.rs", "backend/src/lib.rs", "backend/src/openapi.rs", "backend/src/modules/rbac/mod.rs", "backend/tests/integration_tests.rs", "frontend/src/routes/+layout.svelte", "frontend/src/lib/router/index.svelte.ts", "frontend/src/lib/api/schema.d.ts", "frontend/src/lib/api/index.ts", "frontend/openapi.json", "backend/src/modules/jobs/handlers.rs", "backend/src/modules/outbox/mod.rs"],
      "acceptanceCriteria": ["AC-000-B01", "AC-000-B02", "AC-001-G01", "AC-001-B01", "AC-001-D01", "AC-002-G01"],
      "e2eAcceptanceCriteria": ["AC-001-G01", "AC-002-G01"],
      "verificationCommands": [
        "node scripts/test-with-postgres-tmpfs.mjs --sqlite menu",
        "node scripts/test-with-postgres-tmpfs.mjs --sqlite",
        "pnpm --dir frontend check"
      ],
      "e2eCommand": "node scripts/test-with-postgres-tmpfs.mjs --sqlite --e2e e2e/menu.spec.ts --reporter=junit",
      "e2eReport": ".spec/REQ-002-RestaurantOms/evidence/MOD-001/results.xml",
      "design": {
        "tables": [
          { "name": "menu_categories", "entity": "ENT-01", "source": "gen-crud" },
          { "name": "menu_items", "entity": "ENT-02", "source": "gen-crud" },
          { "name": "files", "entity": "ENT-03", "source": "platform", "notes": "item photo is a files row; menu_items.photo_file_id" }
        ],
        "apis": [
          { "id": "API-001", "kind": "generated", "method": "CRUD", "path": "/api/menu_categories" },
          { "id": "API-002", "kind": "generated", "method": "CRUD", "path": "/api/menu_items" },
          { "id": "API-003", "kind": "custom", "method": "POST", "path": "/api/menu_items/{id}/publish", "transition": "TR-01", "why": "lifecycle transition" },
          { "id": "API-004", "kind": "custom", "method": "POST", "path": "/api/menu_items/{id}/retire", "transition": "TR-02", "why": "lifecycle transition" },
          { "id": "API-005", "kind": "platform", "method": "POST", "path": "/api/files" }
        ],
        "screens": [
          { "id": "SCR-01", "route": "/menu_items", "build": "crud-view", "table": "menu_items", "calls": ["API-002 list with search, filters, sort, paging", "API-001 (category options)"], "customise": "columns name, category, price, status; status as badge; row actions Publish and Retire" },
          { "id": "SCR-02", "route": "/menu_items", "build": "crud-view", "table": "menu_items", "calls": ["API-002 GET {id}", "API-003 on Publish (TR-01)", "API-004 on Retire (TR-02)"], "customise": "detailMode drawer; same page as SCR-01" },
          { "id": "SCR-03", "route": "/menu_items", "build": "crud-view", "table": "menu_items", "calls": ["API-002 POST/PUT", "API-005 photo upload"], "customise": "the create/edit form of the same page; photo field uploads to files" },
          { "id": "SCR-04", "route": "/menu/board", "build": "custom", "why": "board", "calls": ["API-002 ?status=in(draft,published,retired) (one column per status; same endpoint as SCR-01)"] }
        ]
      },
      "buildsOn": ["platform: users, roles (rbac), files, audit_logs, email outbox", "util.rs error helpers"],
      "usedBy": ["MOD-002 reads menu items and prices", "MOD-005 dashboard counts items"],
      "notes": "Use scripts/gen-crud.mjs for each table; price stored as integer cents.",
      "outOfScope": ["Online payments (later requirement)"],
      "status": "TODO"
    }
  ],
  "oqDelta": { "toDelete": [], "toAdd": [] }
}
```

### Field rules

| Field | Rule |
|---|---|
| `type` | `foundation` (at most one, first), `module`, `integration` (at most one, last) |
| `order` | Unique integer. Modules are built and gated strictly in this order |
| `dependsOn` | Only modules with a lower `order` |
| `design.tables` | One per entity of the module: `name`, `entity`, `source` = `gen-crud` \| `platform` \| `extends` |
| `design.apis` | `id` (`API-nnn`, unique in the plan), `kind` = `generated` \| `custom` \| `platform`, `method`, `path`. `custom` needs `why`; a transition's API names its `transition`. `internal: true` when no screen calls it |
| `design.screens` | One per `SCR` of the module: `id`, `route`, `build` = `crud-view` (generated `CrudView` page; needs `table`, optional `customise`) \| `custom` (hand-written; needs `why`) \| `static`, and `calls` (each starts with an `API-nnn` of this or an earlier module, then the parameters or the action) |
| `buildsOn` | Required, at least one line. Existing code this module must call instead of rebuilding: platform pieces and, per earlier module, the entity, endpoint, or rule it relies on |
| `usedBy` | What later modules will take from this one ("MOD-004 reads story status"). Empty only for the last module |
| `entities`, `screens`, `linkedStories`, `flows` | Every id defined in the spec is owned by exactly one module |
| `acceptanceCriteria` | All story ACs of the linked stories, plus the baseline `AC-000-*` criteria the module must prove. `TAC-xxx-nn` for technical criteria. Plain id strings are fine |
| `scope` | Path globs (`**` spans directories). Files touched outside scope + `filesToModify` are reported as drift |
| `coverageCommand` | `null` unless the brief's `Coverage gate` is a percentage |
| `startCommand` | Always `null`. `scripts/test-with-postgres-tmpfs.mjs` provisions an isolated test database and Playwright's `webServer` boots the backend and Vite; a bare `playwright test` or `cargo test` fails in this repo |
| `--sqlite` | Always keep it in plan commands: module gates run on in-memory SQLite (fast, no Docker). The pre-push suite and CI run the same tests on PostgreSQL |
| `verificationCommands` | Three, in this order: the module's filtered backend tests, the whole backend suite (no filter), `pnpm --dir frontend check` |
| `filesToModify` | Exact paths only (globs are not expanded here; use `scope` for globs) |
| test filter | The word after the runner (`menu`) is a `cargo test` name filter: backend test names of the module must contain it |
| `status`, `startedAt`, `verifiedAt`, … | Written by `/build` scripts. Do not set by hand |

## plan-lock.json

Written by `validate-plan-dag.mjs <manifest> --seal`. It locks each module's acceptance criteria, verification commands, flows, and E2E gate, plus the `runtime` block. Editing a DONE module after sealing makes the build gates fail. Add a new module instead, and record the change in `replan-log.md`.

## Ticket markdown

`sync-tickets.mjs` renders `tickets/MOD-xxx.md` from the manifest. The ticket is a pointer into the spec, not a copy of it.
