---
name: adversarial-review
description: Tool-agnostic adversarial code, security, OQ, and defensive-default review skill for SPRR. Can be executed by an independent AI CLI or agent (Claude, Codex, AGY, OpenCode, Pi, etc.) after all tickets are built and before opening a PR.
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
```

The pre-filter deterministically checks added/modified hunks for:
- **Backend:** raw SQL string interpolation in `format!()`, double `Arc::new(db)`, `unwrap()`/`expect()` panics in `modules/`, fail-open `unwrap_or(true)` security defaults, secret fields in `json!()`, and missing `migrations/down/*.sql` pairs.
- **Frontend:** raw `fetch()` outside `$lib/api`, emojis in `.svelte`, raw internal IDs (`tenant_id`, `audit_log_id`, `job_id`) rendered in UI, hardcoded hex colors without `--t-*` tokens, and stale `openapi.json` when backend modules change.

Pass its output (plus `git diff`) to the LLM reviewer below.

---

## 2. Step 2: Run LLM Adversarial Review with Any Agent / CLI

Provide the reviewer with the git diff (`git diff main...HEAD` or `git diff`) and the selected requirement's `stories.md`:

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
   - Are SQL queries parameterized (`?`) with zero raw user-input interpolation?
4. **Frontend & UX Consistency:**
   - Does the frontend avoid raw `fetch` (uses `$lib/api`), avoid showing raw internal IDs/GUIDs, and handle loading/error/empty states gracefully?

---

## 4. Output Format & Gate Rule

The reviewer must output findings ordered by severity:
- **`CRITICAL`** — Auth bypass, cross-tenant leak, SQLi, secret exposure, fail-open default.
- **`HIGH`** — Missing OQ bad-case test, missing defensive default causing 500/panic, missing audit log.
- **`MEDIUM` / `LOW`** — Edge-case UX, validation gap, or non-blocking hardening.

**Gate:** All `CRITICAL` and `HIGH` findings must be fixed and re-tested before `raise-pr.mjs` or merging.
