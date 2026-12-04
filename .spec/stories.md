# User Stories & Acceptance Criteria — SPRR Platform

Every story is specified with:
1. **Good Cases (Happy Paths)**
2. **Bad Cases (Error Cases That Must Be Caught)**
3. **Default Behaviour (Fallback / Unspecified Handling)**

---

## Story: US-001 — User Authentication & Tenant Registration

**Narrative:**  
As a new or returning user,  
I want to register an account, create or join a tenant, and sign in,  
So that I can access my workspace securely.

**Linked Requirements:** `FR-001`, `ADR-001`, `ADR-002`  
**Components:** `backend/src/modules/auth/`, `frontend/src/lib/components/AuthModal.svelte`  
**Database Tables:** `users`, `tenants`, `audit_logs`

### 1. Good Cases
- **Scenario: G-AC-001-01 (Successful Registration & Auto-Tenant Provisioning)**
  - **Given** an unregistered email `alice@acme.com` and a password of >= 6 characters
  - **When** submitting `POST /api/auth/register` with `{ email, password, tenant_name: "Acme Corp" }`
  - **Then** status is `201 Created`
  - **And** a new tenant is created and user record stored with hashed password (Argon2id)
  - **And** response body contains session token and user details (with `password_hash` hidden)
  - **And** Set-Cookie header sets `sprr_session` with HttpOnly flag
  - **And** an audit log is created with action `REGISTER`

- **Scenario: G-AC-001-02 (Successful Login)**
  - **Given** an existing active user `alice@acme.com`
  - **When** submitting `POST /api/auth/login` with correct password
  - **Then** status is `200 OK`
  - **And** a new session token is created in the configured Session Store
  - **And** audit log records `LOGIN`

- **Scenario: G-AC-001-03 (Session Verification)**
  - **Given** an active session token provided in `Authorization: Bearer <token>` or `sprr_session` cookie
  - **When** querying `GET /api/auth/me`
  - **Then** status is `200 OK` returning `{ "user": { "id", "email", "tenant_id", "role" } }`

### 2. Bad Cases (Must Get Caught)
- **Scenario: B-AC-001-01 (Duplicate Email Registration)**
  - **Given** user `alice@acme.com` is already registered
  - **When** submitting registration with the same email
  - **Then** status is `409 Conflict` with message indicating email already exists

- **Scenario: B-AC-001-02 (Weak Password or Empty Fields)**
  - **Given** a registration request with an empty email or password < 6 characters
  - **When** `POST /api/auth/register` is received
  - **Then** status is `400 Bad Request` or `422 Unprocessable Entity`

- **Scenario: B-AC-001-03 (Invalid Credentials on Login)**
  - **Given** an incorrect password or non-existent email
  - **When** `POST /api/auth/login` is received
  - **Then** status is `401 Unauthorized` with generic message `"Invalid email or password"`

- **Scenario: B-AC-001-04 (Accessing Protected Route Without Auth)**
  - **Given** an unauthenticated request
  - **When** calling `GET /api/auth/me`
  - **Then** status is `401 Unauthorized`

### 3. Default Behaviour
- **D-AC-001-01 (Missing Tenant Name):** If `tenant_name` is omitted during registration, system defaults to `"Default Workspace"`.
- **D-AC-001-02 (Missing Role):** New user registrations default to role `"user"`.
- **D-AC-001-03 (Default Session Duration):** All sessions have a default TTL of 7 days (604,800 seconds).

---

## Story: US-002 — Scoped Item CRUD with Optimistic Locking & Soft Delete

**Narrative:**  
As an authenticated workspace member,  
I want to create, inspect, update, and soft-delete items in my tenant workspace,  
So that team data is managed concurrently without collisions or data loss.

**Linked Requirements:** `FR-002`, `ADR-003`, `ADR-004`  
**Components:** `backend/src/modules/items/`, `frontend/src/lib/components/ItemList.svelte`  
**Database Tables:** `items`, `audit_logs`

### 1. Good Cases
- **Scenario: G-AC-002-01 (Create Scoped Item)**
  - **Given** an authenticated user with `tenant_id = "tenant-a"`
  - **When** submitting `POST /api/items` with `{ title: "Task 1", status: "todo" }`
  - **Then** status is `200 OK`
  - **And** stored record has `version = 1`, `tenant_id = "tenant-a"`, `is_deleted = false`
  - **And** `created_by` is populated from the user session

- **Scenario: G-AC-002-02 (Read Item with ETag)**
  - **Given** an existing item `#10` at version `1`
  - **When** submitting `GET /api/items/10`
  - **Then** status is `200 OK` with header `ETag: "1"`

- **Scenario: G-AC-002-03 (Update with Matching Version / If-Match)**
  - **Given** item `#10` at version `1`
  - **When** submitting `PATCH /api/items/10` with header `If-Match: "1"` and `{ title: "Updated" }`
  - **Then** status is `200 OK`
  - **And** the record is updated, version bumped to `2`, and response carries `ETag: "2"`

- **Scenario: G-AC-002-04 (Soft Delete)**
  - **Given** item `#10` exists
  - **When** submitting `DELETE /api/items/10`
  - **Then** status is `200 OK`
  - **And** row in DB has `is_deleted = 1`
  - **And** audit log records `DELETE` action

### 2. Bad Cases (Must Get Caught)
- **Scenario: B-AC-002-01 (Cross-Tenant Access Attempt)**
  - **Given** an item belonging to `tenant-a`
  - **When** a user from `tenant-b` sends `GET /api/items/10`, `PATCH /api/items/10`, or `DELETE /api/items/10`
  - **Then** status is `404 Not Found` (cross-tenant row is completely hidden)

- **Scenario: B-AC-002-02 (Concurrent Update Collision / Stale ETag)**
  - **Given** item `#10` has been updated to version `2`
  - **When** another client sends `PATCH /api/items/10` with header `If-Match: "1"` (or `"version": 1`)
  - **Then** status is `409 Conflict` (update rejected, record unmodified)

- **Scenario: B-AC-002-03 (Missing Version on Update)**
  - **Given** a versioned model
  - **When** a client sends `PATCH /api/items/10` without `If-Match` or version in body
  - **Then** status is `428 Precondition Required`

- **Scenario: B-AC-002-04 (Read Soft-Deleted Item)**
  - **Given** item `#10` has `is_deleted = 1`
  - **When** calling `GET /api/items/10`
  - **Then** status is `404 Not Found`

- **Scenario: B-AC-002-05 (Viewer Role Mutation Attempt)**
  - **Given** authenticated user has role `"viewer"`
  - **When** calling `POST /api/items`, `PATCH /api/items/10`, or `DELETE /api/items/10`
  - **Then** status is `403 Forbidden`

### 3. Default Behaviour
- **D-AC-002-01 (Default Status):** If `status` is omitted on create, defaults to `"todo"`.
- **D-AC-002-02 (Collection Sorting):** When sorting is omitted on `GET /api/items`, defaults to `-id` (newest first).
- **D-AC-002-03 (Collection Paging):** Default page size is 30, max allowed size is 200.
- **D-AC-002-04 (Unknown Fields):** Extra undeclared JSON properties sent in the request body are stripped automatically.

---

## Story: US-003 — Tenant Management & Workspace Switching

**Narrative:**  
As a workspace manager or admin,  
I want to inspect and manage tenant workspaces,  
So that organizations can collaborate cleanly within their own boundaries.

**Linked Requirements:** `FR-003`, `ADR-003`  
**Components:** `backend/src/modules/tenants/`, `frontend/src/lib/components/TenantPicker.svelte`  
**Database Tables:** `tenants`, `users`

### 1. Good Cases
- **Scenario: G-AC-003-01 (Manager Lists Own Tenant Details)**
  - **Given** an authenticated user with role `manager` in `tenant-a`
  - **When** calling `GET /api/tenants/tenant-a`
  - **Then** status is `200 OK` returning tenant name and metadata

- **Scenario: G-AC-003-02 (Admin Lists All Tenants)**
  - **Given** an authenticated user with role `admin`
  - **When** calling `GET /api/tenants`
  - **Then** status is `200 OK` with list of all tenants across the system

### 2. Bad Cases (Must Get Caught)
- **Scenario: B-AC-003-01 (Non-Admin Attempts Global Tenant List)**
  - **Given** an authenticated user with role `user` or `manager`
  - **When** calling `GET /api/tenants`
  - **Then** status is `403 Forbidden`

### 3. Default Behaviour
- **D-AC-003-01 (Tenant Status):** New tenants default to status `"active"`.
