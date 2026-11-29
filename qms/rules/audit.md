# Audit Trail Architecture & Rules (QMS-RULE-003)

## 1. Schema Contract
The `audit_logs` table tracks all security, authentication, and domain entity mutations:

| Column | Type (SQLite / Postgres) | Purpose |
|---|---|---|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` / `SERIAL PRIMARY KEY` | Sequential surrogate identifier |
| `tenant_id` | `TEXT NOT NULL` | Multi-tenant partition boundary |
| `user_id` | `TEXT NOT NULL` | Identity who performed the operation |
| `action` | `TEXT NOT NULL` | Action verb: `CREATE`, `UPDATE`, `DELETE`, `LOGIN`, `LOGOUT`, `ROLE_CHANGE` |
| `resource` | `TEXT NOT NULL` | Target entity: `items`, `users`, `tenants`, `auth` |
| `resource_id` | `TEXT NOT NULL` | Identifier of the affected record |
| `details` | `TEXT` / `JSONB` | JSON diff / metadata (old value, new value, IP address, user agent) |
| `created_at` | `TEXT` / `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | UTC timestamp when recorded |

## 2. Immutability Directives
- **Zero Update/Delete Allowed**: The `audit_logs` table has NO update or delete endpoints exposed in the API router.
- Service code can only execute `INSERT` into `audit_logs`.
- Hidden columns (e.g. `password_hash`) must be stripped before persisting to `details`.
