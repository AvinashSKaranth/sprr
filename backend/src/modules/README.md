# Backend modules

One directory per domain module. Platform modules (`auth`, `rbac`, `tenants`, `api_keys`, `files`, `jobs`, `outbox`, `audit`, `health`) ship with the template; product modules are added on top.

## Add a module

```bash
node scripts/gen-crud.mjs <table_plural> <field>:<string|text|integer|numeric|boolean|datetime>[!] ...
node scripts/gen-api.mjs
```

`gen-crud` writes the migration pair (`migrations/up`, `migrations/down`, with the `modules` row and role permissions), `backend/src/modules/<table>/mod.rs` (dbmr model + router behind the RBAC `Guard`), the wiring in `mod.rs` and `../lib.rs` at the `// gen:crud` markers, a full `CrudView` screen route, the route guard, and the nav entry. Keep the markers.

Then customise: constraints and foreign keys in the migration, column rules and hooks in the model, and custom routes (lifecycle transitions, reports) next to the generated router. Describe custom routes in `../openapi.rs` and re-run `gen-api`.

Rules: `AGENTS.md` §5–§6. Patterns to copy: `files/mod.rs` (model + generated router), `api_keys/mod.rs` (custom handlers), `audit::log_audit_event`, `outbox::queue`. Tests: `backend/tests/integration_tests.rs`, run with `node scripts/test-with-postgres-tmpfs.mjs <filter>`. Shared helpers live in `util.rs` (error replies, `page_window`) and `audit::record`; a helper two modules need goes there, never a second private copy.
