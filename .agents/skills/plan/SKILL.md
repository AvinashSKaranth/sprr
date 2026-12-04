---
name: plan
description: Converts a requirement folder under .spec/ into dependency-mapped tickets and a sealed feature-gated plan for SPRR.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `plan` — Technical Planning & Ticket DAG Engine (SPRR Stack)

Convert the specifications in the requirement folder selected by **$ARGUMENTS** into an execution-ready, feature-gated engineering backlog. Use the same folder for all commands below. The examples use `.spec/REQ-001-BaseApp`.

## Core Rules

1. **Verify Ticketing Connectivity**. Run `node .agents/skills/plan/scripts/check-ticketing.mjs ".spec/REQ-001-BaseApp"`. The probe prefers GitHub Issues when available. Ticket Markdown is stored locally in the requirement's `tickets/` folder with every provider.
2. **Features Are the Reconciliation Unit**: Group Epics into vertical features (`FEAT-xxx`), starting with walking skeleton `FEAT-001`. A feature only starts after the previous feature's E2E gate passes.
3. **Atomic Tickets (`TCK-xxx`) with Context Packs**: Each ticket represents 1 verifiable PR/unit of work touching declared files with explicit acceptance criteria IDs (`AC-xxx-xx`, `TAC-xxx-xx`).
4. **Mandatory Verification Commands**:
   - Backend: `cargo test --manifest-path backend/Cargo.toml`
   - Frontend: `npm run --prefix frontend check && npm run --prefix frontend build`
   - Unified: `npm run test`
5. **Seal the Plan**. Run the validator with `--seal` to write `plan-lock.json` beside the requirement's `plan-manifest.json`.

---

## Phased Workflow

### Phase 1: Spec Audit & OQ Reconciliation
- Inspect the requirement's `brd.md`, `brief.md`, `stories.md`, and `wireframe.html`.
- Resolve blocking open questions linked from the brief in [`qms/OQs/`](file:///qms/OQs/) via `AskUserQuestion`.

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
Save `plan-manifest.json` in the requirement folder.

```bash
node .agents/skills/plan/scripts/validate-plan-dag.mjs ".spec/REQ-001-BaseApp/plan-manifest.json" --seal
```

### Phase 4: Sync & Hand-off
```bash
node .agents/skills/plan/scripts/sync-tickets.mjs --manifest ".spec/REQ-001-BaseApp/plan-manifest.json" --provider <github|local>
```
Once tickets are synced, hand off the requirement folder to `/build`.
