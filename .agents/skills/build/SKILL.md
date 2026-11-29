---
name: build
description: Lightweight implementation and release gate engine for SPRR. Executes feature-gated tickets, enforces TDD (>95% coverage), respects ALCOA+ audit trails, runs pre-push security gates, and creates pull requests.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit, Task, Agent
---

# `build` — Implementation & Verification Engine (SPRR Stack)

Execute the feature-gated engineering backlog from `.spec/plan-manifest.json` for **$ARGUMENTS**.

## Stack Invariants
- **Backend:** Rust Axum 0.8 + `dbmr` models (`require_scope(["tenant_id"])`, `version_column`, `safe_delete`).
- **Frontend:** Svelte 5 with Runes (`$state`, `$derived`, `$props`) + `svelte-multistyle-ui`.
- **Quality Gates:** Maintain **>95% coverage** ([`qms/rules/testing-coverage.md`](file:///qms/rules/testing-coverage.md)), ALCOA+ data integrity ([`qms/rules/alcoa.md`](file:///qms/rules/alcoa.md)), and OWASP security headers ([`qms/rules/owasp.md`](file:///qms/rules/owasp.md)).

---

## Phased Workflow

### Phase 1: Ticket Execution Loop
For each ready ticket in the active feature:
1. **Claim Ticket:**
   ```bash
   node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket <TCK-ID>
   ```
2. **Implement Code & Tests:**
   - Touch only declared files (`filesToCreate` / `filesToModify`).
   - Write tests covering all Good Cases, Bad Cases (401, 403, 404, 409, 429), and Default Behaviors.
3. **Verify Ticket:**
   ```bash
   node .agents/skills/build/scripts/verify-ticket.mjs --ticket <TCK-ID>
   ```
4. **Complete & Commit:**
   ```bash
   node .agents/skills/build/scripts/build-orchestrator.mjs complete --ticket <TCK-ID>
   git add -- $(node .agents/skills/build/scripts/build-orchestrator.mjs stage --ticket <TCK-ID>)
   git commit -m "feat(<TCK-ID>): <summary> (closes #<issue>)"
   ```

### Phase 2: Feature Gate
When all tickets of a feature are DONE:
```bash
node .agents/skills/build/scripts/verify-feature.mjs --feature <FEAT-ID>
```
Starts the running server, probes `/health`, runs regression tests, and records evidence in `.spec/evidence/<FEAT-ID>/`.

### Phase 3: Pre-Push Security Gate & Pull Request
1. **Run Local Pre-Push Security Audit:**
   ```bash
   ./.githooks/pre-push
   ```
2. **Verify Release & Raise PR:**
   ```bash
   node .agents/skills/build/scripts/verify-release.mjs
   node .agents/skills/build/scripts/raise-pr.mjs
   ```
The PR will only open after all quality gates, security headers, and >95% coverage thresholds are verified.
