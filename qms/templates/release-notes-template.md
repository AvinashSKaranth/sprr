# Release Notes Template (QMS-TMP-004)

# Release Notes — v{{VERSION}}

- **Release Date:** {{YYYY-MM-DD}}
- **Commit SHA:** `{{COMMIT_SHA}}`
- **Environment:** `{{ENVIRONMENT}}`
- **Test Coverage:** `{{COVERAGE_PERCENTAGE}}%` (>95% required)

## 1. Summary of Changes
{{Executive summary of the release}}

## 2. Added Capabilities & User Stories
| Story ID | Title | Module | Traceable Requirements |
|---|---|---|---|
| `US-xxx` | {{Title}} | `{{Module}}` | `FR-xxx`, `ADR-xxx` |

## 3. Security, GxP & ALCOA+ Verification
- [x] Security headers active on all HTTP responses (CSP, HSTS, X-Frame-Options, X-Content-Type-Options)
- [x] Rate limiting active (100 req/min)
- [x] Immutable audit trail verified
- [x] Dependency vulnerability audit: 0 high/critical CVEs
- [x] Static analysis (Clippy & Svelte Check): 0 errors / 0 warnings

## 4. Database Migrations
- Migration files applied: `{{MIGRATION_FILES}}`
- Backward-compatibility verified on SQLite and PostgreSQL.
