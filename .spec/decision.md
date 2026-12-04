# Architecture & Design Decision Log (ADRs) — SPRR Platform

## ADR-001: Core Full-Stack Technology Stack
- **Status:** Accepted
- **Context:** The application requires high performance, strict type safety, memory safety, and modern UI capabilities with multi-theming.
- **Decision:**
  - **Backend:** Rust with Axum 0.8 framework and Tokio async runtime.
  - **Model & Routing Layer:** `dbmr` (db-model-router-rs) 0.0.1 for database-agnostic model definition, validation, row scopes, soft delete, and generated REST endpoints.
  - **Frontend:** Svelte 5 (using Runes: `$state`, `$derived`, `$props`) with Vite and TypeScript.
  - **UI Library:** `svelte-multistyle-ui` for 13 visual styles and 10 color themes.
- **Consequences:** Eliminates runtime type errors, ensures deterministic memory management, and enables single-command multi-style switching.

---

## ADR-002: Dual-Mode Persistence & Storage Topology
- **Status:** Accepted
- **Context:** Developers require zero-dependency, instant startup for local development and non-scalable deployments, while production requires horizontally scalable multi-container infrastructure.
- **Decision:**
  - **Mode A (Single-Instance / Dev):** SQLite (`sqlite://...`) via `SqliteAdapter` + In-Memory Session Store (`MemorySessionStore` using `tokio::sync::RwLock`).
  - **Mode B (Scalable Production):** PostgreSQL (`postgres://...`) via `PostgresAdapter` + Redis Session Store (`RedisSessionStore`).
  - Selection is driven by `DATABASE_TYPE` (`sqlite` | `postgres`) and `SESSION_STORE` (`memory` | `redis`).
- **Consequences:** Developers can run the application with zero Docker containers locally, while deploying production seamlessly via `docker-compose.yml`.

---

## ADR-003: Row-Level Tenancy Scopes & Data Isolation
- **Status:** Accepted
- **Context:** In multi-tenant environments, cross-tenant data leakage is a critical vulnerability.
- **Decision:**
  - Enforce tenant isolation via `dbmr`'s row-level `Scope`.
  - Auth middleware extracts session data and injects `req.extensions_mut().insert(Scope::new([("tenant_id", json!(tenant))]))`.
  - Models declare `.require_scope(["tenant_id"])` which fails closed with `401 Unauthorized` if no scope is present.
  - Cross-tenant lookups return `404 Not Found` without revealing the existence of the row.
- **Consequences:** Prevents authorization bugs by baking multi-tenancy into the ORM/router layer rather than relying on manual query filters.

---

## ADR-004: ALCOA+ Audit Trail & Regulatory Compliance
- **Status:** Accepted
- **Context:** Regulated and enterprise domains require complete traceability, attribution, and immutability.
- **Decision:**
  - Maintain an append-only `audit_logs` table storing actor ID, tenant ID, action, resource, resource ID, and details.
  - Service methods record audit events on critical mutations.
  - The `audit_logs` table exposes zero update or delete endpoints.
- **Consequences:** Guarantees regulatory compliance with ALCOA+ and GxP standards.

---

## ADR-005: Security Headers & Rate Limiting
- **Status:** Accepted
- **Context:** Protection against XSS, clickjacking, MIME sniffing, and brute-force/DoS attacks.
- **Decision:**
  - Axum middleware injects strict HSTS, CSP, X-Frame-Options, X-Content-Type-Options, and Referrer-Policy headers.
  - Rate limiting middleware restricts traffic to 100 requests per minute per IP / token with standard `429 Too Many Requests` responses.
- **Consequences:** Meets OWASP Top 10 guidelines out-of-the-box.
