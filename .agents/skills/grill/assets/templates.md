<!-- =====================================================================
     FILE 1 TEMPLATE: brd.md
     ===================================================================== -->

---

artifact: brd.md
project: "{{PROJECT_NAME}}"
mode: "{{GREENFIELD_OR_BROWNFIELD}}"
status: locked
generated_by: grill

---

# Business & Product Requirements Document (BRD) — {{PROJECT_NAME}}

## 1. Executive Summary & Project Mode

- **Project Mode:** `{{GREENFIELD | BROWNFIELD}}`
- **Problem Statement:** {{Clear statement of the core problem and business/technical driver}}
- **Value Proposition & Success KPIs:**
  - **KPI-01:** {{Measurable target}}
  - **KPI-02:** {{Measurable target}}
- **Codebase Integration Summary (Brownfield Only):**
  - **Detected Stack & Frameworks:** {{From inspect-workspace.mjs}}
  - **Touched Modules & Routes:** {{Exact paths}}
  - **Database Schema Impact:** {{New tables, altered columns, backwards-compatibility constraints}}

## 2. Target Personas & Permission Matrix

| Persona ID | Role Name | Description     | Auth Level / Scope | Permitted Actions | Restricted / Forbidden Actions |
| :--------- | :-------- | :-------------- | :----------------- | :---------------- | :----------------------------- |
| `PER-01`   | {{Role}}  | {{Description}} | {{Scope}}          | {{Allowed}}       | {{Denied}}                     |
| `PER-02`   | {{Role}}  | {{Description}} | {{Scope}}          | {{Allowed}}       | {{Denied}}                     |

## 3. End-to-End User Journeys

### 3.1 Primary Happy Path Flows

Every primary happy-path flow MUST carry a `FLOW-xx` id — these ids key the recorded end-to-end proof and are required by the feature/release gates.

1. **FLOW-01 ({{Name}}):** {{Step-by-step actor -> system -> persistence -> UI response flow}}
2. **FLOW-02 ({{Name}}):** {{Step-by-step actor -> system -> persistence -> UI response flow}}

For each user-facing flow, record where the user starts and where they land on success. Include any change to their role or active workspace.

| Flow | Starting role and screen | Action | Success screen, role, and workspace | Failure and recovery |
| --- | --- | --- | --- | --- |
| `FLOW-01` | {{Role and route or view}} | {{User action}} | {{Route or view and resulting access}} | {{Visible state and available next action}} |

### 3.2 Edge Cases & Failure Modes

| Scenario ID | Trigger / Failure Condition | Expected System Behavior                 | User-Facing Recovery State               |
| :---------- | :-------------------------- | :--------------------------------------- | :--------------------------------------- |
| `EDGE-01`   | {{Condition}}               | {{Graceful handling / retry / rollback}} | {{Toast / inline error / fallback view}} |

## 4. Functional Requirements

| Req ID   | Priority | Category                    | Requirement Specification                      | Linked Stories |
| :------- | :------- | :-------------------------- | :--------------------------------------------- | :------------- |
| `FR-001` | `P0`     | {{Core / Auth / Data / UI}} | {{Unambiguous testable requirement statement}} | `US-001`       |
| `FR-002` | `P0`     | {{Category}}                | {{Unambiguous testable requirement statement}} | `US-002`       |
| `FR-003` | `P1`     | {{Category}}                | {{Unambiguous testable requirement statement}} | `US-003`       |

## 5. Non-Functional Requirements & Locked Security/QA Baseline

| NFR ID    | Category                             | Target / Mandatory Standard                                                                                                                                              | Verification / Enforcement Mechanism                             |
| :-------- | :----------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :--------------------------------------------------------------- |
| `NFR-001` | **HTTP Security Headers**            | Enforce `Strict-Transport-Security`, `Content-Security-Policy`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, and `Permissions-Policy`. | Middleware (`ADR-006`) + Automated Header Assertion in E2E tests |
| `NFR-002` | **Dependency Vulnerability Audit**   | Zero unpatched High/Critical CVEs in direct or transitive dependencies.                                                                                                  | `{{dependencyAudit command from resolve-toolchain.mjs}}` in CI   |
| `NFR-003` | **SAST & Code Smell Gate**           | Zero security hotspots, taint vulnerabilities, or blocker code smells.                                                                                                   | `{{sastAndCodeSmell command from resolve-toolchain.mjs}}` in CI  |
| `NFR-004` | **Automated Test Coverage**          | Minimum **80% line and branch coverage** across core business logic and API handlers.                                                                                    | `{{coverageTool command from resolve-toolchain.mjs}}` in CI      |
| `NFR-005` | **Scale, Throughput & Latency**      | Support `{{CONCURRENT_USERS / RPS}}` with API P95 latency under `{{LATENCY_BUDGET_MS}}ms`.                                                                               | Load profile matched to `ADR-003`                                |
| `NFR-006` | **Availability, Backups & Recovery** | RPO: `{{RPO}}`, RTO: `{{RTO}}`, automated migrations and rollback safety.                                                                                                | Deployment & DB runbook (`ADR-003`, `ADR-004`)                   |

## 6. Explicit Scope Boundaries

- **In Scope (v1):**
  - {{Item}}
- **Explicitly Out of Scope (v2+ / Non-Goals):**
  - {{Item}}

<!-- =====================================================================
     FILE 2 TEMPLATE: brief.md
     ===================================================================== -->

---

artifact: brief.md
project: "{{PROJECT_NAME}}"
mode: "{{GREENFIELD_OR_BROWNFIELD}}"
status: locked
generated_by: grill

---

# Requirement Brief — {{PROJECT_NAME}}

- **Problem and outcome:** {{What changes for users and why}}
- **Scope:** {{What this requirement covers}}
- **Assumptions and open questions:** {{Assumptions and links to relevant records in qms/OQs/}}

## Architecture Decisions

## ADR-001: Project Mode & Codebase Integration Strategy

- **Status:** Accepted
- **Context:** {{Whether Greenfield or Brownfield; summary of existing directory layout, routers, auth, and ORM schemas discovered by inspect-workspace.mjs}}
- **Options Considered:**
  1. {{Option 1}}
  2. {{Option 2}}
- **Decision:** {{Exact integration pattern, module boundaries, and shared middleware strategy}}
- **Consequences:** {{Positive impacts, coupling risks, and migration safeguards}}

---

## ADR-002: Programming Language, Framework & Library Ecosystem

- **Status:** Accepted
- **Context:** {{Domain requirements and specialized library dependencies that dictated the stack}}
- **Options Considered:**
  1. {{Candidate 1 — Pros / Cons}}
  2. {{Candidate 2 — Pros / Cons}}
- **Decision:**
  - **Backend Runtime & Framework:** `{{Backend}}`
  - **Frontend / Client Framework:** `{{Frontend}}`
  - **Core Domain Libraries:** `{{Key packages}}`
- **Consequences:** {{Developer velocity, type safety, and operational characteristics}}

---

## ADR-003: Scale, Budget, Compute & Deployment Topology

- **Status:** Accepted
- **Context:**
  - **Traffic Shape & RPS:** `{{Spiky / Steady / High-Constant}}`
  - **Job Duration / Stateful Needs:** `{{Short HTTP vs Long-running / WebSockets / Workers}}`
  - **Monthly Infrastructure Budget:** `{{Budget tier}}`
- **Options Evaluated (`recommend-infra.mjs` Matrix):**
  | Compute Option | Fit Score | Pros | Cons |
  | :--- | :--- | :--- | :--- |
  | Serverless (AWS Lambda / CF Workers) | `{{Score}}` | Scale-to-zero, zero OS ops | Cold starts, execution duration limits |
  | Managed Containers (ECS Fargate / Fly.io / Railway) | `{{Score}}` | No cold starts, supports long jobs/WS | Baseline monthly container cost |
  | Dedicated Compute (AWS EC2 / Hetzner VPS / Bare Metal) | `{{Score}}` | Lowest cost per vCPU at high load, GPU/OS control | Higher operational & patching overhead |
- **Decision:** {{Selected Compute Platform + CI/CD Rollout Strategy (Blue/Green, Canary, Rolling) + IaC tool}}
- **Consequences:** {{Cost curve, scaling triggers, and operational runbook needs}}

---

## ADR-004: Database, Caching & Persistence Topology

- **Status:** Accepted
- **Context:** {{Data relationality, read/write ratio, multi-tenancy model, and retention requirements}}
- **Options Considered:**
  1. {{Option 1}}
  2. {{Option 2}}
- **Decision:**
  - **Primary Database:** `{{PostgreSQL / SQLite / MySQL / MongoDB / DynamoDB / None}}`
  - **ORM / Query Layer & Migrations:** `{{Prisma / Drizzle / SQLx / SQLAlchemy / GORM}}`
  - **Caching / Queue / Specialized Storage:** `{{Redis / Valkey / pgvector / S3 / R2}}`
  - **Multi-Tenancy & Indexing Strategy:** {{Row-level security / tenant_id composite indexes / schema-per-tenant}}
- **Consequences:** {{Backup schedule, connection pooling requirements, and migration lock safety}}

---

## ADR-005: UI Architecture, Aesthetic Direction & Design Tokens

- **Status:** Accepted
- **Context:** `{{LOCKED FROM EXISTING APP (Brownfield) | NEW DESIGN SYSTEM (Greenfield)}}`
- **Decision:**
  - **Aesthetic Direction & Theme Polarity:** `{{Style + Dark/Light/Adaptive}}`
  - **Google Fonts Pairing:** Heading: `{{Font 1}}`, Body: `{{Font 2}}`, Mono: `{{Font 3}}`
  - **Style, Theme & Mode:** `{{shared preset names}}` or `{{custom theme and corresponding library tokens}}`
  - **Shared UI:** `{{navigation, component choices, and required controls}}`
  - **Layout Topology:** `{{Sidebar Shell / Command Bar / Split-Pane / Mobile Bottom Nav}}`
- **Consequences:** Directly governs `wireframe.html` and frontend component implementation in `build`.

---

## ADR-006: Locked Security, SAST, Code Smell & Testing Toolchain

- **Status:** Locked (Mandatory Automated Baseline from `resolve-toolchain.mjs`)
- **Decision Matrix:**
  | Layer | Tool / Standard | Exact Enforcement Command / Config |
  | :--- | :--- | :--- |
  | **HTTP Security Headers** | `{{securityHeaders}}` | `HSTS`, `CSP`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, `Permissions-Policy` |
  | **Secret Scanning** | Gitleaks | `gitleaks detect --source . -v` |
  | **Dependency Audit (SCA)** | `{{dependencyAudit}}` | Block CI build on High/Critical vulnerabilities |
  | **SAST & Code Smells** | `{{sastAndCodeSmell}}` | Zero warnings/errors policy in CI |
  | **Unit & Integration Tests** | `{{unitAndIntegrationTest}}` | Mandatory per User Story (`US-xxx`) |
  | **Code Coverage Gate** | `{{coverageTool}}` | Enforced **>= 80% line & branch coverage** |

<!-- =====================================================================
     FILE 3 TEMPLATE: stories.md
     ===================================================================== -->

---

artifact: stories.md
project: "{{PROJECT_NAME}}"
status: locked
generated_by: grill

---

# User Stories, Epics & Acceptance Criteria — {{PROJECT_NAME}}

## Epic 1: {{Epic Name — e.g., Foundation, Security Middleware & Core Schema}}

### US-001: {{Story Title}}

- **Priority:** `P0`
- **Linked Requirements & ADRs:** `FR-001`, `NFR-001`, `ADR-001`, `ADR-004`
- **Wireframe View ID:** `view-{{id}}`
- **Narrative:** As a {{PERSONA}}, I want {{GOAL}}, so that {{VALUE}}.
- **Acceptance Criteria (AC IDs are MANDATORY — these IDs become test names and E2E gate keys):**
  - `AC-001-01` — Given {{precondition}}, When {{action}}, Then {{observable result}}.
  - `AC-001-02` — Given {{precondition}}, When {{edge/failure condition}}, Then {{graceful behavior + recovery}}.
- **Linked E2E Flow:** `FLOW-01` (must match a FLOW id in brd.md)
- **Affected Files / Routes / Tables:** `{{paths}}`, `{{tables}}`
- **Required Tests:** unit (`tests/unit/{{x}}.test.ts`), integration (`tests/integration/{{x}}.test.ts`), E2E (`tests/e2e/{{flow}}.spec.ts` — test name MUST contain the AC ids it proves, e.g. `test('AC-001-01: valid credentials establish a session', ...)`)

---

## Open Questions, Risks & Assumptions

Include this section in `brief.md` when applicable. Link open questions to their records in `qms/OQs/`.

## 1. Open Questions (`OQ-xxx`)

| ID       | Owner     | Question       | Impact        | Blocks           | Deadline    | Status |
| :------- | :-------- | :------------- | :------------ | :--------------- | :---------- | :----- |
| `OQ-001` | {{owner}} | {{question}}   | {{impact}}    | `TCK-xxx` / `FEAT-xxx` | {{date}} | open   |

## 2. Assumptions (`ASM-xxx`)

| ID        | Assumption      | Validated By    | Risk if Wrong |
| :-------- | :-------------- | :-------------- | :------------ |
| `ASM-001` | {{assumption}}  | {{evidence}}    | {{risk}}      |

## 3. Risks (`RSK-xxx`)

| ID        | Risk        | Likelihood | Impact | Mitigation      |
| :-------- | :---------- | :--------- | :----- | :-------------- |
| `RSK-001` | {{risk}}    | {{H/M/L}}  | {{H/M/L}} | {{mitigation}}  |

## 4. Third-Party Spikes

| ID         | Library/Service | Open Question       | Timebox   |
| :--------- | :-------------- | :------------------ | :-------- |
| `SPIKE-01` | {{library}}     | {{what to validate}} | {{days}}  |

<!-- =====================================================================
     FILE 5 TEMPLATE: traceability — FLOW ids in brd.md (MANDATORY)
     ===================================================================== -->

In `brd.md` §3 (End-to-End User Journeys), every PRIMARY happy-path flow MUST carry a FLOW id, e.g.:

3.1 Primary Happy Path Flows

1. **FLOW-01 ({{Name}}):** {{Step-by-step actor -> system -> persistence -> UI response flow}}
2. **FLOW-02 ({{Name}}):** {{...}}

These ids are the keys of the recorded end-to-end proof: every FLOW-xx must have a Playwright/API test whose name contains it, and verify-release fails if it does not.

