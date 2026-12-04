<!-- =====================================================================
     FILE 1 SCHEMA: .spec/plan-manifest.json
     ===================================================================== -->

{
"version": 2,
"project": "{{PROJECT_NAME}}",
"mode": "{{GREENFIELD | BROWNFIELD}}",
"ticketingProvider": "{{github | local | jira | linear}}",
"specDir": "{{ABSOLUTE_OR_RELATIVE_PATH_TO_DIRECTORY_CONTAINING_BRD_DECISION_STORIES_OQ_WIREFRAME}}",
"generatedAt": "2026-11-10T00:00:00Z",

"runtime": {
  "seedCommand": "{{EXACT_COMMAND_TO_SEED_DB_OR_TEST_DATA, e.g. npm run seed:test}}",
  "startCommand": "{{EXACT_COMMAND_TO_START_PRODUCTION_OR_TEST_SERVER, e.g. npm run build && npm start}}",
  "readyUrl": "{{URL_THAT_MUST_ANSWER_200_WHEN_APP_IS_UP, e.g. http://localhost:3000/health}}",
  "readyTimeoutMs": 120000,
  "fullE2eCommand": "{{COMMAND_THAT_RUNS_THE_ENTIRE_E2E_SUITE, e.g. npx playwright test}}",
  "fullE2eReport": ".spec/evidence/release/results.xml",
  "auditCommands": [
    "npm audit --audit-level=high",
    "npx semgrep --config=p/owasp-top-ten --error"
  ],
  "coverageCommand": "{{COMMAND_THAT_FAILS_BELOW_80_PERCENT_COVERAGE}}",
  "releaseReportsFromFullE2e": true
},

"features": [
  {
    "id": "FEAT-001",
    "title": "{{ONE_VERTICAL_SLICE, e.g. User signs in and sees their dashboard}}",
    "order": 1,
    "linkedStories": ["US-001"],
    "linkedRequirements": ["FR-001", "NFR-001"],
    "linkedADRs": ["ADR-001"],
    "linkedFlows": [],
    "tickets": ["TCK-001", "TCK-002", "TCK-003"],
    "flows": ["FLOW-01"],
    "e2eCommand": "{{COMMAND_THAT_RUNS_ONLY_THIS_FEATURES_E2E_TESTS, e.g. npx playwright test tests/e2e/auth.spec.ts}}",
    "e2eReport": ".spec/evidence/FEAT-001/results.xml",
    "e2eAcceptanceCriteria": ["AC-001-01", "AC-001-02"],
    "commands": [
      "{{EXACT_COMMAND_PROVING_THE_FEATURE_END_TO_END}}"
    ],
    "acceptanceCriteria": ["AC-001-01", "AC-001-02", "TAC-003-01"],
    "dependsOnFeatures": []
  }
],
"oqDelta": {
"toDelete": [
{
"id": "OQ-001",
"reason": "Superseded by CR-001 / Resolved during plan Phase 1",
"action": "DELETE_FROM_OQ_MD_AND_CLOSE_ISSUE"
}
],
"toAdd": [
{
"id": "OQ-IMP-001",
"question": "Should webhook retry dead-letter items trigger PagerDuty or Slack alert?",
"blockerType": "SOFT_ASSUMPTION",
"defaultAssumption": "Log to structured error sink and emit webhook_dlq metric",
"impactsTickets": ["TCK-004"]
}
]
},
"executionWaves": {
"wave-0": ["TCK-001", "TCK-002"],
"wave-1": ["TCK-003"],
"wave-2": ["TCK-004"]
},
"tickets": [
{
"id": "TCK-001",
"title": "[TCK-001] Bootstrap security headers middleware and SAST/coverage gates",
"type": "foundation",
"priority": "P0",
"complexity": "S",
"wave": 0,
"status": "TODO",
"remoteIssueNumber": null,
"remoteIssueUrl": null,
"linkedStories": ["US-001"],
"linkedRequirements": ["NFR-001", "NFR-002", "NFR-003", "NFR-004"],
"linkedADRs": ["ADR-001", "ADR-006"],
"wireframeView": null,
"dependsOn": [],
"blocks": ["TCK-003"],
"blockedByOQ": [],
"featureId": "FEAT-001",
"filesToCreate": ["src/middleware/security.ts"],
"filesToModify": ["package.json"],
"filesToDelete": [],
"description": "Configure strict CSP, HSTS, X-Frame-Options headers and wire CI test coverage and SAST scripts.",
"acceptanceCriteria": [
{ "id": "AC-001-01", "text": "Given any HTTP response, When headers are inspected, Then strict CSP, HSTS, and X-Content-Type-Options: nosniff are present." },
{ "id": "TAC-001-01", "text": "Given the test suite runs, When coverage falls below 80%, Then the command exits non-zero." }
],
"verificationCommands": [
"npm test -- --coverage",
"npm audit --audit-level=high"
],
"context": {
"specDir": "./specs",
"problemStatement": "{{ONE_PARAGRAPH_WHY_THIS_TICKET_EXISTS}}",
"stories": [
{
"id": "US-001",
"narrative": "As a {{PERSONA}}, I want {{GOAL}}, so that {{VALUE}}.",
"acceptanceCriteria": [
{ "id": "AC-001-01", "text": "Given ..., When ..., Then ..." }
],
"filesAndTables": ["src/routes/auth.ts", "users table"],
"outOfScope": ["Password reset flow (US-004)"]
}
],
"adrs": [
{
"id": "ADR-004",
"decision": "{{EXACT_DECISION_FROM_DECISION_MD, VERBATIM_OR_FAITHFUL_SUMMARY}}",
"consequences": "{{CONSTRAINTS_THIS_TICKET_MUST_RESPECT}}"
}
],
"contracts": {
"api": [
{ "method": "POST", "path": "/api/auth/login", "request": { "email": "string", "password": "string" }, "response": { "token": "string", "expiresAt": "ISO8601" } }
],
"dataModel": [
{ "table": "users", "columns": ["id uuid pk", "email citext unique", "password_hash text", "created_at timestamptz"] }
],
"producedInterfaces": [
{ "name": "authenticateUser", "signature": "authenticateUser(email: string, password: string): Promise<{ token: string, expiresAt: string }>", "module": "src/services/auth.ts" }
],
"consumedInterfaces": [
{ "name": "db", "signature": "import { db } from 'src/db'", "fromTicket": "TCK-002" }
]
},
"wireframeView": "view-1",
"wireframeFragment": "{{EXACT_HTML/TAILWIND_FRAGMENT_FOR_view-1_FROM_wireframe.html_IF_UI_RELATED}}",
"testPlan": [
{ "id": "AC-001-01", "testFile": "tests/auth/login.test.ts", "type": "integration", "description": "Asserts HSTS/CSP headers present on every response" }
],
"definitionOfDone": [
"All AC-xxx-xx acceptance criteria pass.",
"verify-ticket.mjs --ticket TCK-001 exits 0.",
"No files outside filesToCreate/filesToModify/filesToDelete were changed (or the drift was explicitly declared in the ticket)."
]
}
}
]
}

<!-- =====================================================================
     FILE 2 TEMPLATE: .spec/cr-plan.md
     ===================================================================== -->

---

artifact: cr-plan.md
project: "{{PROJECT_NAME}}"
mode: "{{GREENFIELD | BROWNFIELD}}"
ticketing_provider: "{{github | local | jira | linear}}"
generated_by: plan

---

# Technical Execution Plan & CR Reconciliation — {{PROJECT_NAME}}

## 1. Change Request (CR) & OQ Lifecycle Delta (Brownfield / Iterative Reconciliation)

### 1.1 Obsolete OQs & Legacy Artifacts Marked for Deletion

| ID       | Type          | Previous State  | Reason for Deletion / Deprecation         | Action Taken                                   |
| :------- | :------------ | :-------------- | :---------------------------------------- | :--------------------------------------------- |
| `OQ-001` | Open Question | Open in `oq.md` | Resolved / Superseded by new architecture | Removed from `oq.md` & closed in Issue Tracker |

### 1.2 Newly Introduced Implementation OQs (`OQ-IMP-xxx`)

| ID           | Blocker Class     | Question / Technical Edge Case | Default Assumption (if Soft) | Blocked Tickets |
| :----------- | :---------------- | :----------------------------- | :--------------------------- | :-------------- |
| `OQ-IMP-001` | `SOFT_ASSUMPTION` | {{Question}}                   | {{Default behavior}}         | `TCK-004`       |

---

## 2. Dependency Graph (Mermaid DAG)

    graph TD
      TCK-001["[TCK-001] Wave 0: Security & Foundation"] --> TCK-003["[TCK-003] Wave 1: Core API"]
      TCK-002["[TCK-002] Wave 0: DB Schema & Migrations"] --> TCK-003
      TCK-003 --> TCK-004["[TCK-004] Wave 2: UI & E2E Integration"]

---

## 3. Execution Waves & Ticket Backlog

| Wave       | Ticket ID | Remote Issue | Title                             | Priority | Depends On (Blockers) | Blocks    | Blocked By OQ |
| :--------- | :-------- | :----------- | :-------------------------------- | :------- | :-------------------- | :-------- | :------------ |
| **Wave 0** | `TCK-001` | `#1` / Local | Bootstrap security & QA toolchain | `P0`     | None                  | `TCK-003` | None          |
| **Wave 0** | `TCK-002` | `#2` / Local | Core database schema & migration  | `P0`     | None                  | `TCK-003` | None          |
| **Wave 1** | `TCK-003` | `#3` / Local | Implement domain service & API    | `P0`     | `TCK-001`, `TCK-002`  | `TCK-004` | None          |
| **Wave 2** | `TCK-004` | `#4` / Local | Build UI view & Playwright E2E    | `P1`     | `TCK-003`             | None      | None          |

<!-- =====================================================================
     FILE 7 TEMPLATE: Feature Manifest Blocks (reference)
     ===================================================================== -->

Features are the reconciliation unit. See FILE 5 for the feature gate contract. The manifest block is:

```json
{
  "id": "FEAT-001",
  "title": "User signs in and lands on dashboard",
  "order": 1,
  "linkedStories": ["US-001"],
  "linkedRequirements": ["FR-001", "NFR-001"],
  "linkedADRs": ["ADR-001", "ADR-005"],
  "tickets": ["TCK-002", "TCK-005", "TCK-007"],
  "flows": ["FLOW-01"],
  "e2eCommand": "npx playwright test tests/e2e/signin.spec.ts",
  "e2eReport": ".spec/evidence/FEAT-001/results.xml",
  "e2eAcceptanceCriteria": ["AC-001-01", "AC-001-02"],
  "commands": ["npm run build"],
  "acceptanceCriteria": ["AC-001-01", "AC-001-02", "TAC-007-01"],
  "dependsOnFeatures": []
}
```

**E2E acceptance criteria vs technical ACs:**
- `e2eAcceptanceCriteria`: the subset that requires a real, built app + browser/API journey. The verify-feature gate requires a PASSING Playwright/API test whose name contains each ID.
- Tickets may also have `TAC-xxx-xx` criteria; those are proved by the ticket's `verificationCommands` (unit/integration/lint/audit), not by E2E.

**Flows (FLOW-xx):** Every BRD user journey with an independent business outcome must have a FLOW id in brd.md. Feature `flows` maps the FLOW ids it proves. verify-release requires every FLOW-xx to appear in `features[].flows` and have a passing E2E test.

<!-- =====================================================================
     FILE 3 TEMPLATE: Ticket Context Pack (MANDATORY, replaces terse tickets)
     ===================================================================== -->

```markdown
## Context Pack — TCK-007

**Why this exists (problemStatement):** …

### Linked Stories & Acceptance Criteria
- US-001 narrative …
  - [x] AC-001-01 …
  - [ ] AC-001-02 …

### ADRs
- ADR-005 — decision verbatim … consequences …

### Contracts
- API: POST /api/session → { token, expiresAt }
- DB: users(id uuid pk, email citext unique, …)
- Produced: `createSession(userId: string): Promise<SessionToken>` in `src/auth/session.ts` (imported by TCK-009, TCK-010)
- Consumed: `db` from TCK-002's `src/db/client.ts`

### Wireframe
view-1 — (exact fragment from wireframe.html, if UI)

### Test Plan
- AC-001-01 → tests/e2e/signin.spec.ts (Playwright, name contains AC-001-01)
- TAC-007-01 → tests/unit/session.test.ts

### Out of scope / Do NOT touch
- Password reset (US-004) — future feature FEAT-004
```

<!-- =====================================================================
     FILE 4/5/6 (lock, re-seal, replan log) — see below
     ===================================================================== -->

**.spec/plan-lock.json (v2)** is written by `validate-plan-dag.mjs <manifest> [--seal]`. It locks:
- Each feature's `flows`, `e2eCommand`, `e2eReport`, `e2eAcceptanceCriteria`, `commands`
- Each ticket's `acceptanceCriteria` and `verificationCommands`
- The `runtime` block (seedCommand, startCommand, readyUrl, fullE2eCommand, auditCommands, coverageCommand)

A re-seal after an approved replan refuses to seal over changed DONE tickets. A lock mismatch makes verify-ticket / verify-feature / verify-release FAIL.

**.spec/replan-log.md** — append-only record of every delta-mode replan (trigger, affected tickets/features, spec artifacts updated, new seal timestamp, carried risks).

**Feature gate (verify-feature.mjs) summary:** build → seed → start → wait-ready → run this feature's E2E + ALL previously-done features' E2E (regression) → write .spec/evidence/FEAT-xxx/{report,video,trace} + feature acceptance report → mark feature VERIFIED. Only then may the next feature start.
