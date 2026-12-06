---
name: plan
description: Converts a grill requirement folder under .spec/ into a sealed plan of module-sized tickets (MOD-xxx). Each ticket builds and tests one full module (schema, API, all pages, workflows, outcomes) end to end.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit
---

# `plan` — Module Planning Engine (SPRR Stack)

Arguments: `[--headless] [--req .spec/REQ-<nnn>-<ShortName>]` from **$ARGUMENTS**. Use the same folder for every command below. Written here as `<req>`.

## Core Rules

1. **One ticket = one module.** A `MOD-xxx` ticket delivers a whole business module at once: migrations, dbmr models, API routes, every page (list, detail, forms, board or dashboard), lifecycle transitions, notifications, reports, and the module's unit, integration, and E2E tests. It is built, verified, and reviewed as one unit. **Never split by layer** (no "DDL ticket", "API ticket", "UI ticket").
2. **Target 3–8 modules** per requirement; 12 is the hard ceiling. Merge a module that would hold fewer than about 2 stories into its closest neighbour. Allowed types:
   - `foundation`: at most one, only when shared groundwork is missing (for example, a new role set or shared lookup tables). Skip it when the base app already provides this.
   - `module`: business modules, usually one per grill module.
   - `integration`: at most one, last, for cross-module flows, dashboards, and notifications that span modules.
3. **Reference the spec, don't copy it.** A ticket lists ids (`US`, `ENT`, `SCR`, `TR`, `FLOW`, `AC`). The build agent reads `domain.md`, `screens.md`, `stories.md`, and `wireframe.html` once per module. Put only build guidance not already in the spec in `notes`.
4. **Scope by glob, not by file list.** Use `scope`, for example `backend/src/modules/orders/**`, `frontend/src/routes/orders/**`, `migrations/*/*_orders*.sql`, `frontend/e2e/orders.spec.ts`. Name shared files (`backend/src/lib.rs`, `backend/src/openapi.rs`, nav layout) in `filesToModify`.
5. **Headless (`--headless`):** never ask. Resolve open questions with the recommended default and record each as `ASM-xxx` in `brief.md`. Print `PLAN_COMPLETE <req>` as the last line.

## Phased Workflow

### Phase 0: Readiness

```bash
node .agents/skills/doctor/scripts/doctor.mjs --need plan
node .agents/skills/grill/scripts/validate-grill-output.mjs "<req>"
```

If the grill validator fails, send the requirement back to `/grill`; do not plan over gaps.

### Phase 1: Spec Audit

Read `brief.md`, `domain.md`, `screens.md`, `stories.md`, `brd.md`, and skim `wireframe.html`. Resolve blocking OQs linked from the brief in one round of questions (headless: default them). Note the `Coverage gate` decision.

### Phase 2: Module Decomposition

1. Start from grill's modules. Assign every `ENT`, `SCR`, `US`, story AC, and `FLOW` to exactly one module. Shared baseline `AC-000-*` criteria are proved by every module that exposes endpoints.
2. Order modules so that dependencies come first: a module whose entities reference another module's entities depends on it.
3. For each module, set:
   - `verificationCommands`: backend tests filtered to the module plus a frontend check, e.g. `cargo test --manifest-path backend/Cargo.toml <module>`, `pnpm --dir frontend check`.
   - `e2eCommand`: e.g. `pnpm --dir frontend exec playwright test e2e/<module>.spec.ts --reporter=junit`. Set `e2eReport` to the JUnit path under `<req>/evidence/MOD-xxx/`.
   - `e2eAcceptanceCriteria`: the ACs that need the running app. Each must end up in an E2E test name.
4. Set the `runtime` block: seed, start, ready URL, full E2E suite, audits. Set `runtime.coverageCommand` only when the brief's coverage gate is on, with that threshold.

Schema and examples: [plan-templates.md](assets/plan-templates.md).

### Phase 3: Validate & Seal

```bash
node .agents/skills/plan/scripts/validate-plan-dag.mjs "<req>/plan-manifest.json" --seal
```

Fix every error and re-run until it passes. Coverage errors mean an id from the spec has no owning module.

### Phase 4: Sync & Hand-off

```bash
node .agents/skills/plan/scripts/check-ticketing.mjs "<req>"
node .agents/skills/plan/scripts/sync-tickets.mjs --manifest "<req>/plan-manifest.json" --provider <github|local>
```

Headless runs use `--provider local`. Present the module table (order, title, entities, screens, story count, dependencies). Then hand `<req>` to `/build`.
