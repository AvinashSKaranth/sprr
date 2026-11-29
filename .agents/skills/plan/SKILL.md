---
name: plan
description: Lightweight technical planning & feature-gated DAG engine for SPRR. Converts .spec/ specifications into dependency-mapped tickets, validates against qms/rules/, checks ticketing connectivity, and seals .spec/plan-lock.json.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `plan` — Technical Planning & Ticket DAG Engine (SPRR Stack)

Convert specifications from [`.spec/`](file:///.spec/) into an execution-ready, feature-gated engineering backlog for **$ARGUMENTS**.

## Core Rules

1. **Verify Ticketing Connectivity**: Run `node .agents/skills/plan/scripts/check-ticketing.mjs` (prefers GitHub Issues `gh`, falls back to local `.spec/tickets/`).
2. **Features Are the Reconciliation Unit**: Group Epics into vertical features (`FEAT-xxx`), starting with walking skeleton `FEAT-001`. A feature only starts after the previous feature's E2E gate passes.
3. **Atomic Tickets (`TCK-xxx`) with Context Packs**: Each ticket represents 1 verifiable PR/unit of work touching declared files with explicit acceptance criteria IDs (`AC-xxx-xx`, `TAC-xxx-xx`).
4. **Mandatory Verification Commands**:
   - Backend: `cargo test --manifest-path backend/Cargo.toml`
   - Frontend: `npm run --prefix frontend check && npm run --prefix frontend build`
   - Unified: `npm run test`
5. **Seal the Plan**: Run validator with `--seal` to write `.spec/plan-lock.json`.

---

## Phased Workflow

### Phase 1: Spec Audit & OQ Reconciliation
- Inspect [`.spec/stories.md`](file:///.spec/stories.md), [`.spec/brd.md`](file:///.spec/brd.md), and [`.spec/decision.md`](file:///.spec/decision.md).
- Resolve any blocking open questions in [`qms/OQs/`](file:///qms/OQs/) via `AskUserQuestion`.

### Phase 2: Feature & Ticket Decomposition
- Decompose into features (`FEAT-001`, `FEAT-002`...).
- Slices tickets across modular directories:
  - Database DDL in `backend/src/db/migrations/`
  - Models in `backend/src/models/`
  - Endpoints in `backend/src/modules/`
  - Components in `frontend/src/`
- Every ticket must include:
  - `filesToCreate`, `filesToModify`, `filesToDelete`
  - Explicit AC IDs from the story (Good Cases `G-AC-...`, Bad Cases `B-AC-...`, Default `D-AC-...`)
  - Verification commands

### Phase 3: Validation & Sealing
```bash
node .agents/skills/plan/scripts/validate-plan-dag.mjs .spec/plan-manifest.json --seal
```

### Phase 4: Sync & Hand-off
```bash
node .agents/skills/plan/scripts/sync-tickets.mjs --manifest .spec/plan-manifest.json --provider <github|local>
```
Once tickets are synced, hand off to `/build`.
