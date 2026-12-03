---
name: grill
description: Lightweight product & architecture discovery engine for SPRR. Interrogates personas, happy-path flows, and edge cases, enforces ALCOA+ and OWASP rules from qms/rules/, and generates Good/Bad/Default user stories into .spec/stories.md.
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
3. **Write Directly to `.spec/`**: Output artifacts live in [`.spec/`](file:///.spec/): `brd.md`, `decision.md`, `stories.md`, and `wireframes/`.

---

## Phased Workflow

### Phase 1: Product & Persona Discovery
- Query problem statement, target personas (`PER-xx`), roles, and tenant boundaries.
- Trace happy-path flows (`FLOW-01`, `FLOW-02`...) and failure modes.

### Phase 2: UI Styling & Theming
- Confirm visual style (13 presets: `material`, `brutalist`, `fluent`, `liquid-glass`, `neon`, etc.) and theme (10 presets: `ocean`, `forest`, `midnight`, etc.) using `svelte-multistyle-ui`.

### Phase 3: Persistence Mode
- Confirm deployment tier:
  - **Single-Instance**: SQLite + In-Memory Session Store (`DATABASE_TYPE=sqlite`, `SESSION_STORE=memory`).
  - **Scalable**: PostgreSQL + Redis Session Store (`DATABASE_TYPE=postgres`, `SESSION_STORE=redis`).

### Phase 4: Artifact Generation in `.spec/`
Using [`qms/templates/story-template.md`](file:///qms/templates/story-template.md), generate:
1. [`.spec/brd.md`](file:///.spec/brd.md): Requirements and user journeys.
2. [`.spec/decision.md`](file:///.spec/decision.md): Architecture Decision Records.
3. [`.spec/stories.md`](file:///.spec/stories.md): Every story must specify:
   - **Good Cases (`G-AC-*`)**: Valid inputs, expected 200/201 responses, audit records (what the user is allowed to do).
   - **Bad Cases (`B-AC-*`)**: Known disallowed actions — invalid data (400/422), 401 unauth, 403 forbidden, 404 cross-tenant isolation, 409 stale version conflict, 429 rate limit.
   - **Default Behaviour (`D-AC-*` — Mandatory Defensive Programming)**: Explicit fail-closed / bounded fallback behavior for every story to prevent unknown or unhandled cases (omitted fields, missing permissions, empty/oversized inputs, default pagination/sorting).
4. [`.spec/wireframes/`](file:///.spec/wireframes/): Interactive HTML wireframe prototype (`index.html`) built with **Alpine.js + `multistyle-ui`** (`https://avinashskaranth.github.io/multistyle-ui/multistyle.min.css`, `multistyle.min.js`, and `vendor/alpine.min.js`) matching the `svelte-multistyle-ui` styles, themes, and components so the user can quickly review the UI flows in a browser before planning.

### Phase 5: Output Validation & Wireframe Review
Run:
```bash
node .agents/skills/grill/scripts/validate-grill-output.mjs .spec
```
Once validation passes with code `0`, present the `.spec/wireframes/index.html` wireframe to the user for review before handing off to `/plan`.
