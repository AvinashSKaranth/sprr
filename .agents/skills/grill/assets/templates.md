# Grill artifact templates

All files live in the requirement folder. IDs are the contract with `/plan`, `/build`, and the validators. Keep them exact.

| ID | Defined in | Meaning |
|---|---|---|
| `FLOW-01` | brd.md | End-to-end journey with its own business outcome |
| `FR-001`, `NFR-001` | brd.md | Requirements |
| `ASM-001`, `OQ-001` | brief.md | Assumptions and open questions |
| `ADR-001` | brief.md | Decisions |
| `ENT-01` | domain.md | Entity |
| `TR-01` | domain.md | Lifecycle transition (a button or action in the UI) |
| `SCR-01` | screens.md | Screen or view |
| `US-001` | stories.md | Story |
| `AC-001-G01` / `-B01` / `-D01` | stories.md | Acceptance criterion: allowed / disallowed / default behaviour |
| `AC-001-R01` | stories.md | Regression criterion: existing behaviour that must not change |

<!-- ===================================================================== -->
## FILE: as-is.md

```markdown
# As-is — {{PROJECT}}

Ask type: {{new product | new module | change}} · Inventory: `node .agents/skills/grill/scripts/inspect-workspace.mjs`

## Platform reuse
| Concept (glossary) | Table / module | Existing screen | Used by this requirement for |
|---|---|---|---|
| Workspace | `tenants` / tenants | /tenants | {{scope of every product record}} |
| Member, Role | `memberships`, `roles` / rbac | /admin | {{product roles seeded as Roles}} |

## Existing areas this requirement touches
| Area | Current behaviour (fact) | Source | Planned change |
|---|---|---|---|
| {{Task status}} | {{todo → doing → done; members may move own tasks}} | `backend/src/modules/tasks/mod.rs`, REQ-002 US-007 | {{add blocked}} |

## Conflicts found
| Topic | Spec says | Code does | Resolution (round) |
|---|---|---|---|
```

<!-- ===================================================================== -->
## FILE: research.md

```markdown
# Domain research — {{PROJECT}}

Searches used: {{n}}/50 · Fetches used: {{n}}/500 · Tools: {{tinyfish | websearch | firecrawl}}

## Comparable products
| Product (named here only; never in other artifacts or the wireframe) | Positioning | Notable capabilities | Source |
|---|---|---|---|

## Modules
- [confirmed] **{{Module}}**: {{purpose}}. Sources: {{urls}}

## Entities & typical fields
- [changed: user wants X] **{{Entity}}**: {{field list}}

## Lifecycles
- [proposed] **{{Entity}}**: {{state → state → state}}

## Screens & views · Workflows · Notifications · Reports & metrics · Edge cases
(same tagged-bullet format)
```

<!-- ===================================================================== -->
## FILE: brd.md

```markdown
---
artifact: brd.md
project: "{{PROJECT}}"
mode: "{{GREENFIELD | BROWNFIELD}}"
generated_by: grill
---

# BRD — {{PROJECT}}

## 1. Summary
- **Problem:** {{…}}
- **Outcome & KPIs:** KPI-01 {{measurable}}, KPI-02 {{…}}
- **Brownfield integration:** {{touched modules/routes/tables, from inspect-workspace}}

## 2. Personas
| Persona | Role | Scope (tenant/workspace) | Goals | Cannot |
|---|---|---|---|---|
| `PER-01` | {{role}} | {{scope}} | {{…}} | {{…}} |

## 3. Journeys
| Flow | Persona | Start screen | Steps (SCR / TR) | Success screen & outcome | Failure & recovery |
|---|---|---|---|---|---|
| `FLOW-01` {{name}} | PER-01 | SCR-01 | SCR-01 (page) → TR-02 → SCR-04 (slide-over) → back to SCR-01 | SCR-05, {{record state}} | {{visible state + next action}} |

### Edge cases
| ID | Trigger | System behaviour | User sees |
|---|---|---|---|
| `EDGE-01` | {{…}} | {{…}} | {{…}} |

## 4. Functional requirements
| ID | Pri | Module | Requirement (testable) | Stories |
|---|---|---|---|---|
| `FR-001` | P0 | {{module}} | {{…}} | US-001 |

## 5. Non-functional requirements
| ID | Category | Target | Enforcement |
|---|---|---|---|
| `NFR-001` | Security headers | HSTS, CSP, nosniff, X-Frame-Options DENY, Referrer-Policy, Permissions-Policy | Middleware + E2E header assertion |
| `NFR-002` | Dependencies | No unpatched High/Critical CVEs | `cargo audit`, `npm audit --audit-level=high` |
| `NFR-003` | SAST | Zero blocker findings | `semgrep --config=p/owasp-top-ten --error` |
| `NFR-004` | Tests | Every AC has a named test; coverage gate per brief | OQ tests per module |
| `NFR-005` | Performance | {{users / RPS}}, API P95 < {{ms}} | {{…}} |

## 6. Scope
- **In scope (v1):** {{…}}
- **Out of scope:** {{…}}
```

<!-- ===================================================================== -->
## FILE: brief.md

```markdown
---
artifact: brief.md
project: "{{PROJECT}}"
generated_by: grill
---

# Brief — {{PROJECT}}

- **Problem and outcome:** {{…}}
- **Scope:** {{modules in v1}}
- **Coverage gate:** {{off | NN%}}
- **Persistence tier:** Scalable (PostgreSQL + Redis)

## Assumptions
| ID | Assumption | Source (round / research) | Risk if wrong |
|---|---|---|---|
| `ASM-001` | {{…}} | round-04 Q2 default | {{…}} |

## Impact (new module or change)
- **Existing data:** {{backfill / default / null for existing rows}}
- **API and screens:** {{additive | breaking (ADR-0xx)}}
- **Roles:** {{existing Roles that gain or lose module permissions}}
- **Audit and notifications:** {{new events}}
- **Rollout:** {{migration order, flag, data fix Job}}

## Open questions
| ID | Question | Blocks | Record |
|---|---|---|---|
| `OQ-0nn` | {{…}} | {{module}} | qms/OQs/OQ-0nn-….md (number after the highest existing file in `qms/OQs/`) |

## Architecture decisions

### ADR-001: Fixed SPRR stack (not discussed)
Rust Axum 0.8 + dbmr (`require_scope`, `version_column`, `safe_delete`), Svelte 5 runes + svelte-multistyle-ui, PostgreSQL + Redis, Docker deploy. Security headers, rate limiting, ALCOA+ audit trail, gitleaks, cargo/npm audit, semgrep.

### ADR-002: Integration strategy
{{Greenfield: new modules under backend/src/modules/<module>, frontend/src/routes/<module>. Brownfield: touched modules and migration safety.}}

### ADR-003: Persistence & tenancy
{{Tier, tenant scoping column, indexes, soft delete, optimistic locking.}}

### ADR-004: UI direction
Style `{{style}}`, theme `{{theme}}`, mode `{{light|dark|adaptive}}`. Layout `{{sidebar | top nav | split pane}}`. Interaction defaults: detail `{{slide-over over list | page}}`, quick create `{{modal | page}}`, long create `{{wizard | page}}`. Shared components: {{CrudView, Drawer, Kanban, …}}.

### ADR-0xx: Domain-specific decisions
Any choice made during the interviews that constrains the build (for example "order totals computed server-side only").
```

<!-- ===================================================================== -->
## FILE: domain.md

```markdown
# Domain model — {{PROJECT}}

## Platform reuse
Platform concepts are not redefined here (see `.spec/GLOSSARY.md`).

| Concept | Table | How this product uses it |
|---|---|---|
| Workspace | `tenants` | every product entity carries `tenant_id` |
| User | `users` | assignee, author (`*_user_id`) |
| Audit record | `audit_logs` | activity feed on detail screens |

## Module: {{Name}}
Purpose: {{…}} · Primary roles: {{…}}

### ENT-01 {{Entity}}
Status: {{new | changed}} · Platform: {{none | extends `<table>` | reuses `<table>`}}
Scope: {{tenant | workspace | project}} · Soft delete: {{yes/no}} · Versioned: {{yes/no}}

| Field | Type | Required | Validation / default | Editable by |
|---|---|---|---|---|
| name | text(120) | yes | unique per {{parent}} | admin, manager |
| status | enum | yes | default `draft` (see lifecycle) | via transitions only |
| price_cents | integer | yes | ≥ 0 | admin |

Relations: belongs to ENT-02 (many-to-one; deleting ENT-02 is blocked while ENT-01 rows exist).

#### Lifecycle
States: `draft`, `published`, `archived`

| ID | From → To | Action label | Roles | Guard | Side effects |
|---|---|---|---|---|---|
| `TR-01` | draft → published | Publish | admin | ≥ 1 item | audit, notify followers |
| `TR-02` | published → archived | Archive | admin | — | audit |

#### Permissions
| Role | Create | Read | Update | Delete | Transitions |
|---|---|---|---|---|---|
| admin | ✓ | ✓ | ✓ | ✓ | TR-01, TR-02 |
| viewer | — | ✓ | — | — | — |

## Notifications
| Event | Trigger (TR / action) | Recipients | Channel |
|---|---|---|---|

## Reports & outcomes
| Report | Module | Metrics / columns | Filters | Roles | Export |
|---|---|---|---|---|---|
```

<!-- ===================================================================== -->
## FILE: screens.md

```markdown
# Screen inventory — {{PROJECT}}

## Workflow compositions
Each FLOW as pattern-annotated steps; the wireframe builds these journeys, not isolated pages.
| Flow | Steps (screen · pattern · exit) | Outcome & return |
|---|---|---|
| `FLOW-01` {{name}} | SCR-01 (page) → TR-01 → SCR-04 (slide-over over SCR-01; close returns, filters preserved) → SCR-01 | {{record state + where the user lands}} |

### SCR-01 {{Screen name}}
- **Module / route:** {{module}} · `/{{route}}` (route only when Pattern is `page`)
- **Pattern:** {{page | slide-over | modal | inline | tab | wizard-step | split}} · **Host:** {{SCR-xx it opens over, for overlays}}
- **Workflow:** {{FLOW-01 step n — the job this surface serves; every SCR serves one}}
- **Entry → exit/return:** {{opened from …; complete → …, cancel/close → …}}
- **Type:** {{list | detail | form | board | calendar | dashboard | public | settings}}
- **Roles:** {{…}} · **Entities:** ENT-01, ENT-02
- **Content:** {{columns / form fields / widgets, using field names from domain.md}}
- **Filters · search · sort:** {{…}}
- **Actions:** Create, Edit, Delete, TR-01 Publish, bulk {{…}}
- **States:** empty {{copy}}, loading, denied (role X), validation errors, conflict (409)
- **Navigates to:** SCR-02 (row click opens slide-over SCR-04), SCR-03 (create)
```

<!-- ===================================================================== -->
## FILE: stories.md

```markdown
---
artifact: stories.md
project: "{{PROJECT}}"
generated_by: grill
---

# Stories — {{PROJECT}}

## Baseline criteria (apply to every endpoint, tested once per module)
- `AC-000-B01` Given no session, When any /api route is called, Then 401.
- `AC-000-B02` Given a role without the permission, When a write is attempted, Then 403.
- `AC-000-B03` Given a record in another tenant, When it is read or changed, Then 404.
- `AC-000-B04` Given an invalid payload, When submitted, Then 422 with field errors.
- `AC-000-B05` Given a stale version, When updated, Then 409.
- `AC-000-B06` Given the rate limit is exceeded, Then 429 with Retry-After.
- `AC-000-D01` Unknown body fields are stripped.
- `AC-000-D02` Missing pagination defaults to page 0, size 30 (max 200).
- `AC-000-D03` Missing sort defaults to newest first.
- `AC-000-D04` Soft-deleted rows never appear in standard queries.

## Module: {{Name}}

### US-001: {{Title}}
- **Priority:** P0 · **Persona:** PER-01 · **Requirements:** FR-001
- **Screens:** SCR-01, SCR-02 · **Entities:** ENT-01 · **Transitions:** TR-01 · **Flow:** FLOW-01
- **Narrative:** As a {{persona}}, I want {{goal}}, so that {{value}}.
- **Acceptance criteria:**
  - `AC-001-G01` Given {{…}}, When {{…}}, Then {{observable result + audit record}}.
  - `AC-001-B01` Given {{story-specific disallowed case}}, When {{…}}, Then {{error + recovery}}.
  - `AC-001-D01` Given {{omitted / unexpected input specific to this story}}, When {{…}}, Then {{bounded fallback}}.
```

Test names must contain the AC ids they prove, for example `test('AC-001-G01: admin publishes a menu', …)`.
