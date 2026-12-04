# ALCOA+ Data Integrity Standards (QMS-RULE-001)

All data structures, models, storage operations, and APIs in this repository must comply with **ALCOA+** regulatory data integrity principles:

| Principle | Meaning in SPRR Architecture | Implementation & Enforcement |
|---|---|---|
| **Attributable** | Every record creation, update, and deletion must identify the responsible user and tenant. | Captured via `ctx.user["id"]`, `created_by`, `updated_by`, and the immutable `audit_logs` table. Anonymous mutations are forbidden. |
| **Legible** | Data must be stored in readable, transparent formats across the lifecycle. | UTF-8 JSON payloads, typed columns in `dbmr`, clear relational schemas, and structured logging. |
| **Contemporaneous** | Timestamps must record the exact UTC moment the operation occurred. | Server-generated UTC timestamps (`created_at`, `modified_at`) formatted in RFC 3339 / ISO 8601. Client-supplied timestamps are strictly rejected. |
| **Original** | The primary record must be preserved. Modifications must not overwrite history without traceability. | Soft deletes (`safe_delete("is_deleted")`) preserve row existence. Optimistic locking (`version_column`) ensures sequence integrity. |
| **Accurate** | Data must be free from errors, conforming to strict validation and schemas. | Strict `dbmr` validation rules (`required`, `email`, `maxLength`, etc.), DB constraints (`UNIQUE`, foreign keys), and input sanitization. |
| **+ Complete** | All metadata, including context, user role, and parent foreign keys, must accompany the record. | Audit trail captures full before/after diffs, tenant scope, and operation category. |
| **+ Consistent** | Data operations must follow deterministic, ACID-compliant semantics. | Transactions for multi-row writes (`Transaction::begin(db.as_ref())`); no out-of-order mutations. |
| **+ Enduring** | Data must remain intact across restarts, migrations, and service upgrades. | Persistent storage (PostgreSQL in production, SQLite in dev). Migrations must be non-destructive. |
| **+ Available** | Data must be accessible to authorized users when needed. | Paged queries (`list`), OpenAPI 3.1 documentation, health probes, and automated backups. |
