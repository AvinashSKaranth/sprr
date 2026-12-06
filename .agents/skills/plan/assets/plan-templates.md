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
    "seedCommand": "cargo run --manifest-path backend/Cargo.toml --bin seed",
    "startCommand": "pnpm run dev",
    "readyUrl": "http://localhost:3000/api/health",
    "readyTimeoutMs": 120000,
    "fullE2eCommand": "pnpm --dir frontend exec playwright test --reporter=junit",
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
        "migrations/*/*_menu*.sql",
        "backend/src/modules/menu/**",
        "frontend/src/routes/menu/**",
        "frontend/e2e/menu.spec.ts"
      ],
      "filesToModify": ["backend/src/modules/mod.rs", "backend/src/openapi.rs", "frontend/src/routes/+layout.svelte"],
      "acceptanceCriteria": ["AC-000-B01", "AC-000-B02", "AC-001-G01", "AC-001-B01", "AC-001-D01", "AC-002-G01"],
      "e2eAcceptanceCriteria": ["AC-001-G01", "AC-002-G01"],
      "verificationCommands": [
        "cargo test --manifest-path backend/Cargo.toml menu",
        "pnpm --dir frontend check"
      ],
      "e2eCommand": "pnpm --dir frontend exec playwright test e2e/menu.spec.ts --reporter=junit",
      "e2eReport": ".spec/REQ-002-RestaurantOms/evidence/MOD-001/results.xml",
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
| `entities`, `screens`, `linkedStories`, `flows` | Every id defined in the spec is owned by exactly one module |
| `acceptanceCriteria` | All story ACs of the linked stories, plus the baseline `AC-000-*` criteria the module must prove. `TAC-xxx-nn` for technical criteria. Plain id strings are fine |
| `scope` | Path globs (`**` spans directories). Files touched outside scope + `filesToModify` are reported as drift |
| `coverageCommand` | `null` unless the brief's `Coverage gate` is a percentage |
| `status`, `startedAt`, `verifiedAt`, … | Written by `/build` scripts. Do not set by hand |

## plan-lock.json

Written by `validate-plan-dag.mjs <manifest> --seal`. It locks each module's acceptance criteria, verification commands, flows, and E2E gate, plus the `runtime` block. Editing a DONE module after sealing makes the build gates fail. Add a new module instead, and record the change in `replan-log.md`.

## Ticket markdown

`sync-tickets.mjs` renders `tickets/MOD-xxx.md` from the manifest. The ticket is a pointer into the spec, not a copy of it.
