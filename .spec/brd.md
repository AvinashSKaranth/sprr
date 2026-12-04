# Business & Product Requirements Document (BRD) — SPRR Platform

## 1. Executive Summary & Stack Locking
The SPRR platform provides a production-grade, enterprise-ready full-stack application template.
The stack is strictly locked:
- **Backend:** Rust + Axum 0.8 + `dbmr` (database-agnostic model routing).
- **Frontend:** Svelte 5 (Runes) + `svelte-multistyle-ui`.
- **Database:** SQLite (single-instance / local dev) and PostgreSQL (scalable production).
- **Session Store:** In-Memory (single-instance / local dev) and Redis (scalable production).
- **Quality & Regulatory:** ALCOA+ data integrity, GxP traceability, OWASP Top 10 security, and >95% test coverage.

## 2. Personas & RBAC Permission Matrix

| Persona ID | Role Name | Description | Scope | Allowed Actions | Restricted Actions |
|---|---|---|---|---|---|
| `PER-01` | **Admin** | System Administrator | Global / All Tenants | Full system administration, manage all tenants, view global audit logs | Cannot bypass database encryption |
| `PER-02` | **Manager** | Workspace Manager | Scoped to Tenant | Manage users within own tenant, manage items, view tenant audit logs | Cannot access foreign tenants |
| `PER-03` | **User** | Standard Operator | Scoped to Tenant | Create, read, update, delete own items within tenant | Cannot manage other users, cannot access foreign tenants |
| `PER-04` | **Viewer** | Read-Only Auditor | Scoped to Tenant | Read-only inspection of tenant items | All mutations (`POST`, `PUT`, `PATCH`, `DELETE`) return 403 Forbidden |

## 3. End-to-End User Journeys (Primary Happy Paths)

- **`FLOW-01` (User Registration & Tenant Provisioning):** Anonymous user provides email and password -> system hashes password with Argon2id -> creates tenant -> creates user -> returns session token + Set-Cookie -> user lands in dashboard.
- **`FLOW-02` (Scoped Entity Lifecycle with Optimistic Locking):** Authenticated user creates an item (`v1`) -> fetches item with `ETag: "1"` -> updates item with `If-Match: "1"` -> server bumps version to `2` -> subsequent fetch returns updated content with `ETag: "2"`.
- **`FLOW-03` (Soft Deletion & Audit Trail):** User deletes item -> system flags `is_deleted = 1` -> item becomes hidden from queries -> immutable record inserted in `audit_logs`.
