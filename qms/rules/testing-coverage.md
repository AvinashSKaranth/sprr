# Testing, OQ & Coverage Strategy (QMS-RULE-005)

Testing in SPRR is intentionally split into **per-module OQ verification**, **defensive default behavior**, **post-ticket coverage measurement**, and **independent adversarial review**.

---

## 1. Per-Module Gate: OQ (Operational Qualification) Tests
While modules (`MOD-xxx`) are being built, tests **only need to cover OQ behavior** — proving what a user **is allowed** to do and **is not allowed** to do:

1. **Good Cases (`AC-nnn-Gnn` — Allowed Actions):**
   - Valid inputs, authorized roles, expected `200`/`201` responses, persisted state, and ALCOA+ `audit_logs` entries.
2. **Known Bad Cases (`AC-nnn-Bnn`, shared `AC-000-Bnn` — Disallowed Actions):**
   - Unauthenticated access (`401`), unauthorized RBAC role (`403`), cross-tenant access (`404`/`401`), invalid/malformed payloads (`400`/`422`), stale optimistic-lock version (`409`), and rate-limit bursts (`429`).
3. **Defensive Default Behavior (`AC-nnn-Dnn`, shared `AC-000-Dnn` — Preventing Unknown Cases):**
   - **Every user story MUST define Default Behavior (`AC-nnn-Dnn`)** to prevent unknown or unhandled cases (defensive programming):
     - Fail-closed authorization (deny by default when role/scope/setting is missing).
     - Bounded defaults (default `page`/`limit`, max caps, safe fallback values for omitted fields).
     - Stripping/ignoring undeclared payload fields and handling empty/edge inputs gracefully without 500s.

---

## 2. Optional Release Gate: Code Coverage
- A line/branch coverage gate is **optional**. `/grill` asks whether it is required and records `Coverage gate: off | NN%` in the requirement's `brief.md`.
- When enabled, `/plan` sets `runtime.coverageCommand` to fail below that threshold, and `verify-release.mjs` runs it once after all modules are verified, never per module.
- Tools: `cargo llvm-cov` (Rust backend) and `vitest run --coverage` (Svelte frontend).

---

## 3. Pre-PR Gate: Independent Adversarial Review
Before opening or merging a release PR, run an **Adversarial Review** (see [`.agents/skills/adversarial-review/SKILL.md`](../../.agents/skills/adversarial-review/SKILL.md)) using an independent agent/CLI (**Claude, Codex, AGY, OpenCode, Pi, etc.**) to challenge:
- Authz & row-level tenant isolation bypasses
- Missing known Bad Cases in OQ tests
- Missing or unsafe Default Behaviors (`AC-nnn-Dnn`) on unknown inputs
- ALCOA+ / OWASP / concurrency regressions

---

## 4. Storage Test Strategy (Postgres on `tmpfs` & SQLite In-Memory)
1. **PostgreSQL on `tmpfs` (In-Memory RAM Mount):**
   - `npm test`, `npm run test:backend`, and `npm run test:postgres` spin up ephemeral Postgres on `tmpfs` (`fsync=off -c synchronous_commit=off -c full_page_writes=off`) with zero disk residue.
2. **In-Memory SQLite Fallback:**
   - `npm run test:sqlite` or automatic fallback when Docker is unavailable.

## 5. Commands
```bash
npm run test:backend    # Backend OQ & integration tests (Postgres tmpfs or SQLite)
npm run test:frontend   # svelte-check + vitest
npm test                # Full deterministic suite + OQ report
```
