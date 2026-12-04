---
name: grill
description: Lightweight product and architecture discovery for SPRR. Captures personas, flows, edge cases, and Good/Bad/Default stories in a requirement folder under .spec/.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `grill` — Discovery & Requirements Engine (SPRR Stack)

Conduct product and architectural discovery for **$ARGUMENTS**. The stack is locked to **Rust (Axum + dbmr)** and **Svelte 5 (svelte-multistyle-ui)**.

## Core Rules

1. **Ask 1 to 3 High-Signal Questions per Turn**: Use `AskUserQuestion`. Never dump a massive questionnaire.
2. **Follow Repo QMS Standards**:
   - Data integrity: [`qms/rules/alcoa.md`](file:///qms/rules/alcoa.md)
   - Security: [`qms/rules/owasp.md`](file:///qms/rules/owasp.md)
   - Audit trail: [`qms/rules/audit.md`](file:///qms/rules/audit.md)
   - Testing (>95% coverage): [`qms/rules/testing-coverage.md`](file:///qms/rules/testing-coverage.md)
3. **Use One Folder per Requirement**. Reuse the existing `.spec/REQ-<number>-<ShortName>/` folder when revisiting a requirement. For a new requirement, use the next available number after the highest existing requirement ID. Pass the exact folder path to `/plan`.

---

## Phased Workflow

### Phase 1: Product & Persona Discovery
- Query problem statement, target personas (`PER-xx`), roles, and tenant boundaries.
- Trace happy-path flows (`FLOW-01`, `FLOW-02`...) and failure modes.

### Phase 2: UI Styling & Theming
- Confirm visual style (13 presets: `material`, `brutalist`, `fluent`, `liquid-glass`, `neon`, etc.) and theme (10 presets: `ocean`, `forest`, `midnight`, etc.) using `svelte-multistyle-ui`.
- For an existing app, read the shell for established navigation, shared components, and design settings. Treat the BRD and stories as the source for behavior. Bring any conflicts between the brief and the app to the review.

### Phase 3: Persistence Mode
- Confirm deployment tier:
  - **Single-Instance**: SQLite + In-Memory Session Store (`DATABASE_TYPE=sqlite`, `SESSION_STORE=memory`).
  - **Scalable**: PostgreSQL + Redis Session Store (`DATABASE_TYPE=postgres`, `SESSION_STORE=redis`).

### Phase 4: Artifact Generation
Using [`qms/templates/story-template.md`](file:///qms/templates/story-template.md), generate:
1. `brd.md` captures requirements and user journeys.
2. `brief.md` summarizes the problem, scope, and architecture decisions. Record assumptions and link related open questions in `qms/OQs/`.
3. `stories.md` defines the acceptance criteria. Every story must specify:
   - **Good Cases (`G-AC-*`)**: Valid inputs, expected 200/201 responses, audit records (what the user is allowed to do).
   - **Bad Cases (`B-AC-*`)**: Known disallowed actions — invalid data (400/422), 401 unauth, 403 forbidden, 404 cross-tenant isolation, 409 stale version conflict, 429 rate limit.
   - **Default Behaviour (`D-AC-*` — Mandatory Defensive Programming)**: Explicit fail-closed / bounded fallback behavior for every story to prevent unknown or unhandled cases (omitted fields, missing permissions, empty/oversized inputs, default pagination/sorting).
4. `wireframe.html` is the interactive HTML prototype. Follow the [wireframe build guide](assets/wireframe-guide.md).

### Phase 5: Output Validation & Wireframe Review
Run with the selected requirement folder:
```bash
node .agents/skills/grill/scripts/validate-grill-output.mjs ".spec/REQ-001-BaseApp"
```
Once validation passes with code `0`, present the requirement's `wireframe.html` for user review before handing off to `/plan`.
