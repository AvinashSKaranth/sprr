---
name: build
description: Lightweight implementation and release gate engine for SPRR. Executes feature-gated tickets with OQ + defensive default tests during build, runs full coverage (>95%) and adversarial review post-tickets, enforces security gates, and creates pull requests.
user-invocable: true
disable-model-invocation: true
allowed-tools: AskUserQuestion, Read, Glob, Grep, Bash, Write, Edit, Task, Agent
---

# `build` — Implementation & Verification Engine (SPRR Stack)

Execute the feature-gated engineering backlog for **$ARGUMENTS**. From the repository root, set `manifest` to the selected requirement's plan. Use this same manifest for every command.

```bash
manifest=".spec/REQ-001-BaseApp/plan-manifest.json"
```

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
   node .agents/skills/build/scripts/build-orchestrator.mjs start --ticket <TCK-ID> --manifest "$manifest"
   ```
2. **Implement Code & OQ Tests:**
   - Touch only declared files (`filesToCreate` / `filesToModify`).
   - Write **OQ tests** covering what the user is allowed or not allowed to do: all Good Cases (`G-AC-*`), known Bad Cases (`B-AC-*`: 400/422, 401, 403, 404, 409, 429), and Defensive Default Behaviors (`D-AC-*`).
   - Do **not** block individual tickets on full line/branch coverage — full coverage runs after all tickets are finished.
3. **Verify Ticket:**
   ```bash
   node .agents/skills/build/scripts/verify-ticket.mjs --ticket <TCK-ID> --manifest "$manifest"
   ```
4. **Complete & Commit:**
   ```bash
   node .agents/skills/build/scripts/build-orchestrator.mjs complete --ticket <TCK-ID> --manifest "$manifest"
   git add -- $(node .agents/skills/build/scripts/build-orchestrator.mjs stage --ticket <TCK-ID> --manifest "$manifest")
   git commit -m "feat(<TCK-ID>): <summary> (closes #<issue>)"
   ```

### Phase 2: Feature Gate
When all tickets of a feature are DONE:
```bash
node .agents/skills/build/scripts/verify-feature.mjs --feature <FEAT-ID> --manifest "$manifest"
```
Starts the server, probes `/health`, runs regression tests, and records evidence in the requirement's `evidence/<FEAT-ID>/`.

### Phase 3: Post-All-Tickets Coverage, Adversarial Review & Pull Request
1. **Run Local Pre-Push Security Audit & Post-Ticket Coverage Gate:**
   ```bash
   ./.githooks/pre-push
   node .agents/skills/build/scripts/verify-release.mjs --manifest "$manifest"
   ```
   Full line/branch coverage (>95%) is verified here once all tickets are complete.
2. **Run Adversarial Review:**
   Execute an independent adversarial review using [`adversarial-review`](file:///C:/Workspace/eForge/sprr/.agents/skills/adversarial-review/SKILL.md) (via **Claude, Codex, AGY, OpenCode, Pi**, or an isolated review agent) and resolve any `CRITICAL` / `HIGH` findings.
3. **Raise Pull Request:**
   ```bash
   node .agents/skills/build/scripts/raise-pr.mjs --manifest "$manifest"
   ```
   The PR opens only after OQ tests, >95% post-ticket coverage, security headers, and adversarial review are green.
