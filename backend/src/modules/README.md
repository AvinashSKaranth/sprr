# SPRR Domain Modules Architecture

This directory houses the domain-driven modular structure of the SPRR backend. Every business domain (e.g. `auth`, `tenants`, `items`, `audit`) is encapsulated in its own module directory.

---

## 1. Module Folder Structure

Each module typically follows this structure:

```
backend/src/modules/<module_name>/
├── mod.rs        # Public interface: exports model builder, router builder, and public types
├── model.rs      # dbmr Model definition (columns, validation rules, hooks, scopes, versioning)
└── handlers.rs   # Custom Axum route handlers (if the module extends standard dbmr CRUD)
```

---

## 2. Standard Modules Included in SPRR

| Module | Route Prefix | Scope / Protection | Key Capabilities |
|---|---|---|---|
| **`auth`** | `/api/auth` | Public + Session Extractor | Argon2id hashing, register, login, session tokens, `/me`, logout, tenant switching |
| **`tenants`** | `/api/tenants` | Protected (Manager / Admin) | Tenant CRUD, status management (`active`, `suspended`), workspace switching |
| **`items`** | `/api/items` | Tenant Scoped (`tenant_id`) | ETag optimistic locking, soft delete (`is_deleted`), RBAC (read-only for viewers) |
| **`audit`** | `/api/audit` | Read-Only (Manager / Admin) | ALCOA+ compliant immutable audit logging, actor attribution, UTC timestamps |

---

## 3. How to Scaffold a New Domain Module

Follow these 4 steps when adding a new business capability:

### Step 1: Add Migration in `backend/src/db/migrations.rs`
Always ensure the table exists before building models. Add DDL for both SQLite and PostgreSQL:
```rust
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tenant_id TEXT NOT NULL,
    name TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    is_deleted BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
);
```

### Step 2: Create Module Folder & `mod.rs`
Create `backend/src/modules/projects/mod.rs`:
```rust
use std::sync::Arc;
use axum::Router;
use dbmr::{create_model_router, DatabaseAdapter, Model};

pub fn build_project_model(db: Arc<dyn DatabaseAdapter>) -> Result<Model, dbmr::AppError> {
    Model::builder(db, "projects")
        .column("id", "integer")
        .column("tenant_id", "required|string")
        .column("name", "required|string|maxLength:120")
        .column("version", "integer")
        .column("is_deleted", "boolean")
        .safe_delete("is_deleted")
        .version_column("version")
        .require_scope(["tenant_id"])
        .build()
}

pub fn projects_router(model: Model) -> Router {
    create_model_router(model)
}
```

### Step 3: Register in `backend/src/modules/mod.rs`
```rust
pub mod projects;
```

### Step 4: Mount Router & OpenAPI in `backend/src/main.rs`
```rust
let projects = build_project_model(db.clone())?;
let projects_router = projects_router(projects.clone());

// Mount in app router:
.nest("/api/projects", projects_router)
```
