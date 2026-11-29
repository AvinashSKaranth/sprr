# User Story Template (QMS-TMP-001)

Every User Story in `.spec/stories.md` MUST follow this exact structure to guarantee exhaustive test coverage:

```markdown
## Story: US-{{ID}} — {{Story Title}}

**Narrative:**
As a {{Persona / Role}},
I want to {{Action / Capability}},
So that {{Business Outcome / Value}}.

**Linked Requirements:** `FR-{{ID}}`, `ADR-{{ID}}`
**Affected Components:** `backend/src/modules/{{module}}`, `frontend/src/lib/components/{{Component}}.svelte`
**Database Tables:** `{{table_name}}`

---

### 1. Good Cases (Happy Path Scenarios)
*Scenarios where all inputs, permissions, and conditions are valid.*

- **Scenario: G-AC-{{ID}}-01 (Successful Primary Action)**
  - **Given** the user is authenticated as role `{{Role}}` within tenant `{{tenant_id}}`
  - **And** all required fields `{{fields}}` are validly populated
  - **When** the client submits `{{METHOD}} /api/{{endpoint}}`
  - **Then** the system responds with status `200 OK` (or `201 Created`)
  - **And** the record is stored with `version = 1`, `tenant_id = "{{tenant_id}}"`, and timestamps set
  - **And** an immutable record is inserted into `audit_logs`

---

### 2. Bad Cases (Error Cases That Must Be Caught)
*Negative tests, unauthorized attempts, invalid data, boundary violations, and collision states.*

- **Scenario: B-AC-{{ID}}-01 (Missing Authentication / Expired Session)**
  - **Given** an unauthenticated request or invalid session token
  - **When** `{{METHOD}} /api/{{endpoint}}` is called
  - **Then** the response is `401 Unauthorized` with JSON `{"message": "...", "type": "danger"}`

- **Scenario: B-AC-{{ID}}-02 (Insufficient Permissions / RBAC Denial)**
  - **Given** the user has role `viewer` (or unauthorized role)
  - **When** attempting a write action (`POST`, `PUT`, `PATCH`, `DELETE`)
  - **Then** the response is `403 Forbidden`

- **Scenario: B-AC-{{ID}}-03 (Cross-Tenant Access / Scoped Isolation Violation)**
  - **Given** a record exists in tenant `tenant-a`
  - **When** an authenticated user from `tenant-b` attempts to read, modify, or delete it
  - **Then** the response is `404 Not Found` (never leaks existence across tenant boundaries)

- **Scenario: B-AC-{{ID}}-04 (Schema Validation Failure / Malformed Body)**
  - **Given** payload violates rules (e.g. invalid email, string exceeds maxLength, missing required column)
  - **When** the request is submitted
  - **Then** the response is `422 Unprocessable Entity` with specific rule violation details

- **Scenario: B-AC-{{ID}}-05 (Optimistic Locking Collision)**
  - **Given** a versioned record has current version `2`
  - **When** a client submits an update with stale version `1` (or `If-Match: "1"`)
  - **Then** the response is `409 Conflict` (modifications refused, client must re-fetch)

- **Scenario: B-AC-{{ID}}-06 (Rate Limiting Exceeded)**
  - **Given** a client exceeds 100 requests in 1 minute
  - **When** subsequent requests are sent
  - **Then** the response is `429 Too Many Requests` with a `Retry-After` header

---

### 3. Default Behaviour (When Not Covered in the Story)
*Guaranteed fallback behavior for unspecified parameters or unexpected inputs.*

- **D-AC-{{ID}}-01 (Undeclared Payload Fields):** Unrecognized body fields are automatically stripped before writing to database.
- **D-AC-{{ID}}-02 (Omitted Pagination):** When `page` and `size` query params are omitted, defaults to `page=0` and `size=30` (capped at max 200).
- **D-AC-{{ID}}-03 (Omitted Sort Order):** When sort is not specified, defaults to descending order by primary key (`-id`).
- **D-AC-{{ID}}-04 (Empty Search Filter):** An empty `search=` query parameter returns all accessible records within the tenant.
- **D-AC-{{ID}}-05 (Soft Deletion Visibility):** Rows marked `is_deleted = 1` are permanently invisible to standard queries.
```
