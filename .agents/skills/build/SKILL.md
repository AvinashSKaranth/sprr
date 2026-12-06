---
name: build
description: Implementation and release gate engine for SPRR. Builds one module-sized ticket (MOD-xxx) at a time end to end (schema, API, pages, workflows, outcomes, tests), verifies and reviews it once per module, then runs the release gate and opens a pull request.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit, Task, Agent
---

# `build` — Module Implementation & Verification Engine (SPRR Stack)

Execute the sealed module plan for **$ARGUMENTS**. From the repository root, set `manifest` to the requirement's plan and use it for every command.

```bash
manifest=".spec/REQ-<nnn>-<ShortName>/plan-manifest.json"
req="$(dirname "$manifest")"
node .agents/skills/doctor/scripts/doctor.mjs --need build
```

## Stack Invariants
- **Backend:** Rust Axum 0.8 + `dbmr` models (`require_scope(["tenant_id"])`, `version_column`, `safe_delete`). New tables go through `node scripts/migration-add.mjs` and `node scripts/gen-crud.mjs`. See the repository `AGENTS.md` §6.
- **Frontend:** Svelte 5 runes + `svelte-multistyle-ui`, `--t-*` tokens only, API through `$lib/api`.
- **Quality:** OQ tests for every AC, [ALCOA+](../../../qms/rules/alcoa.md), [OWASP](../../../qms/rules/owasp.md). Coverage gate only if the brief turned it on ([testing rule](../../../qms/rules/testing-coverage.md)).

## Module Loop

Modules run strictly in `order`. Get the next eligible one with `node .agents/skills/build/scripts/build-orchestrator.mjs status --manifest "$manifest"`.

### 1. Claim
```bash
node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket MOD-00n --manifest "$manifest"
```

### 2. Load context once
Read `$req/tickets/MOD-00n.md`. Then read only the module's ids in `domain.md` (entities, fields, transitions, permissions), `screens.md`, `stories.md`, and the matching `data-screen` sections of `wireframe.html`. Do not re-read the whole spec for every file you write.

### 3. Implement the whole module, in this order
1. **Schema:** migrations (up and down) for every module entity: fields, constraints, indexes, tenant scope, version, soft delete.
2. **Backend:** dbmr models with validation from the field tables; routes; lifecycle transition endpoints enforcing guards and role permissions; audit records; notifications. Register the routes in OpenAPI and run `node scripts/gen-api.mjs`.
3. **Backend tests:** integration tests named with AC ids. Cover every `G`, `B`, and `D` criterion of the module, plus the baseline `AC-000-*` criteria for its endpoints.
4. **Frontend:** every listed screen, following the wireframe: lists with their columns, filters, and actions; forms with the declared validation; detail views with transition buttons; boards, dashboards, and reports. Include empty, denied, error, and conflict states.
5. **E2E:** `frontend/e2e/<module>.spec.ts`. Each test name contains the `e2eAcceptanceCriteria` ids and the module's `FLOW-xx` ids it walks.

Stay inside `scope` and `filesToModify`. Drift is reported; justify it or move the change.

### 4. Verify, gate, review (once per module)
```bash
node .agents/skills/build/scripts/verify-ticket.mjs  --ticket  MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/build-orchestrator.mjs complete --ticket MOD-00n --manifest "$manifest"
node .agents/skills/build/scripts/verify-feature.mjs --feature MOD-00n --manifest "$manifest"
```
`verify-feature` builds, seeds, and starts the app, runs this module's E2E tests plus those of every earlier module (regression), and writes evidence to `$req/evidence/MOD-00n/`.

Then run **one** [adversarial review](../adversarial-review/SKILL.md) of the module diff (`git diff <startedAtCommit>..HEAD`), using an independent agent or CLI.
- **At most 2 review rounds per module.** Fix only `CRITICAL` and `HIGH` findings, and re-run verify-ticket and verify-feature after the fixes.
- Log `MEDIUM` and lower findings in `$req/review-log.md` for the release PR instead of fixing them now.

### 5. Commit
```bash
git add -- $(node .agents/skills/build/scripts/build-orchestrator.mjs stage --ticket MOD-00n --manifest "$manifest")
git commit -m "feat(MOD-00n): <module title>"
```

## Release

After every module is VERIFIED:
```bash
./.githooks/pre-push
node .agents/skills/build/scripts/verify-release.mjs --manifest "$manifest"
node .agents/skills/build/scripts/raise-pr.mjs --manifest "$manifest"
```
`verify-release` runs the full E2E suite, checks that every FLOW and every E2E AC has a passing test, runs the audits, and runs the coverage command only if the plan set one. The PR body includes `review-log.md`.
