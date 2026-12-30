---
name: adversarial-review
description: Adversarial code, security, OQ-coverage and fail-closed-default review of an SPRR diff, run by an independent agent or CLI (Claude, Codex, AGY, OpenCode, Pi). Use after the build skill finishes a module, before opening or merging a PR, or when asked to review a diff.
---

# Adversarial Review (SPRR)

Run an independent, skeptical review of the diff, specifications, and OQ tests **before release/PR** using a different model or agent CLI (**Claude, Codex, AGY, OpenCode, Pi**, etc.) in read-only/review mode.

The reviewer's job is to **break assumptions** — assume bugs, permission leaks, missing bad-case OQs, and unhandled edge cases exist until proven otherwise in code and tests.

---

## 1. Step 1: Run Deterministic Diff Pre-Filter

Before invoking an LLM reviewer, run the deterministic pre-filter script to catch mechanical bugs, security red flags, and missing invariants across the full diff:

```bash
node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs
# Or against a base branch:
node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs --base origin/main
# Cross-file pair checks (.env vs compose, i18n locale parity):
node .agents/skills/adversarial-review/scripts/check-pairs.mjs
```

`verify-ticket.mjs` runs `prefilter-diff.mjs` automatically and fails on `CRITICAL` / `HIGH`. To silence a justified one-off false positive in code, add `// allow <rule>: <reason>` on the same or immediately preceding line (a non-empty reason is required).

The pre-filter deterministically checks added/modified hunks (and accepts `--base <ref> [--head <ref>]`; skips `*_tests.rs` and `#[cfg(test)]` for production-only Rust rules) for:
- **Backend:** raw SQL string interpolation in `format!()` (allows `ALL_CAPS` constants & safe clause vars), direct `.adapter().query()` with `?`, `ctx.user["user_id"].as_str()`, double `Arc::new(db)`, `unwrap()`/`expect()` panics in `modules/`, fail-open `unwrap_or(true)` defaults, `version` stripped in `before_save`, `boolean|nullable` rules, unchecked `CAST(? AS INTEGER)`, pool calls inside an open transaction (`pool-in-transaction`), ad-hoc `.replace(",", ".")` decimal parsing (`comma-decimal`), missing `after_delete` audit on `safe_delete` models, custom `.patch()` alongside generated update routes, swallowed `let _ =` DB/audit calls, blind `version + 1` fallbacks, missing `migrations/up` columns, secret fields in `json!()`, and missing `migrations/down/*.sql`, destructive `down` statements without `-- Loses:` (`down-deletes`), append-only triggers missing `TRUNCATE` protection (`append-only-truncate`), `ON CONFLICT`, or FK constraints.
- **Frontend & tests:** unverified `{@html}`, raw `fetch()` outside `$lib/api`, `{#each}` keyed by text/message/self (`each-text-key`), `<input type="number" step="any">` (`typed-number`), `.replace(",", ".")` (`comma-decimal`), plain `Set`/`Map` in `$state()` (`plain-set-in-state`), silent `catch` (`silent-catch`), success message before `await` clearing fields (`saved-before-ready`), `id=in(...)` dbmr filters, client-side `.filter()` on `listAuditLogs()`, duplicate `onMount`+`$effect` `load()`, native `confirm()`/`alert()`, emojis in `.svelte`, raw internal IDs (`#{..._id}`, `tenant_id`, `audit_log_id`, `job_id`), hardcoded hex colors without `--t-*` tokens, stubbed `assert!(true)` tests, generic `is_client_error()` assertions (`test-any-refusal`), negative JSON-field assertions (`test-field-not-there`), `OQ_DEFINITIONS` test-name mismatches, stale `openapi.json`, and committed `.webm` Playwright videos.

Pass its output (plus `git diff`) to the LLM reviewer below.

**What stays with the reviewer:** do not burn review tokens re-checking rules above. Focus on **wrong meanings** — calculations mixing old and new values, limits checked before an operation but not during it, state transitions that leave an actor stuck, privilege escalation through confirmation/reset flows, and missing invariants across modules. When fixing a finding, search for the same mistake elsewhere in the repo and record the rule that would have caught it in `review-log.md`.

---

## 2. Step 2: Run LLM Adversarial Review with Any Agent / CLI

Provide the reviewer with the git diff (`git diff main...HEAD` or `git diff`) and the requirement's `.spec/<REQ-dir>/stories.md` (replace `REQ-001-BaseApp` below with the requirement under review):

- **Claude Code:**
  ```bash
  claude -p "Read .agents/skills/adversarial-review/SKILL.md and review the current git diff against .spec/REQ-001-BaseApp/stories.md."
  ```
- **OpenAI Codex CLI:**
  ```bash
  codex exec "Read .agents/skills/adversarial-review/SKILL.md and review the current git diff against .spec/REQ-001-BaseApp/stories.md."
  ```
- **Antigravity (`agy`) / Subagent:**
  Invoke `research` or `self` subagent with `.agents/skills/adversarial-review/SKILL.md` and ask for `CRITICAL` / `HIGH` / `MEDIUM` / `LOW` findings with `file:line` citations.
- **OpenCode / Pi:**
  ```bash
  opencode run "Read .agents/skills/adversarial-review/SKILL.md and review git diff."
  # or
  pi -p "Read .agents/skills/adversarial-review/SKILL.md and review git diff."
  ```

---

## 3. Adversarial Review Checklist

1. **Allowed vs Not-Allowed (OQ Coverage):**
   - Does every route, handler, and UI action have OQ tests for **Good Cases** (`AC-nnn-Gnn`) AND **known Bad Cases** (`AC-nnn-Bnn` and shared `AC-000-Bnn`: unauthenticated `401`, wrong role `403`, cross-tenant `404`, malformed input `400`/`422`, stale version `409`, rate limit `429`)?
   - Can any handler be reached without `Guard` or `Scope::new([("tenant_id", ...)])`?
2. **Defensive Default Behavior (`AC-nnn-Dnn`, shared `AC-000-Dnn`):**
   - What happens when optional fields, query params, headers, or settings are **omitted, empty, null, negative, or huge**?
   - Does every authorization/configuration check **fail closed** (deny by default) rather than failing open?
   - Are limits/pagination clamped (e.g. `.clamp(1, 500)`) and undeclared fields stripped?
3. **Data Integrity & Security (ALCOA+ / OWASP):**
   - Are sensitive state changes recorded in `audit_logs`?
   - Are secrets (`client_secret_enc`, `totp_secret`, `password_hash`, tokens) excluded from API responses and logs?
   - Are SQL queries parameterized (`?` placeholders + `&[DbValue]`, as in `st.db.query(sql, &params)`) with zero raw user-input interpolation?
5. **Fit with the rest of the app** (read `backend/src/util.rs`, `frontend/src/lib/`, and the modules this one depends on, not only the diff):
   - Does any new function copy one that already exists (error replies, paging, slugs, audit wrappers, validators)? `HIGH`: it must be shared.
   - Can a user actually reach every new screen from the app (nav entry, link, or button), as a role that is allowed to?
   - Does the module apply the same rule as the modules it touches (same permission for the same action, same meaning of a status, same limits)?
   - Is there leftover trial code (spike or demo routes, unused endpoints, commented-out blocks)?
4. **Frontend & UX Consistency:**
   - Does the frontend avoid raw `fetch` (uses `$lib/api`), avoid showing raw internal IDs/GUIDs, and handle loading/error/empty states gracefully?

---

## 4. Output Format & Gate Rule

The reviewer must output findings ordered by severity:
- **`CRITICAL`** — Auth bypass, cross-tenant leak, SQLi, secret exposure, fail-open default.
- **`HIGH`** — Missing OQ bad-case test, missing defensive default causing 500/panic, missing audit log.
- **`MEDIUM` / `LOW`** — Edge-case UX, validation gap, or non-blocking hardening.

Every finding cites `file:line`. If there are none, say so in one line.

**Gate:** All `CRITICAL` and `HIGH` findings must be fixed and re-tested (`pnpm run test -- --fast`) before running `.agents/skills/build/scripts/raise-pr.mjs` or merging.
