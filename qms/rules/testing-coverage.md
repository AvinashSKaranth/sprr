# Testing & Quality Strategy (>95% Coverage) (QMS-RULE-005)

## 1. The >95% Test Coverage Mandate
In order to guarantee stability in mission-critical and enterprise environments, code in this repository must maintain an aggregate test coverage of **>95%** across core domain logic, API handlers, and security middleware.

## 2. Required Test Tiers
1. **Unit Tests**:
   - Model rule validation failures.
   - Password hashing and verification.
   - Role permission assertions.
   - Svelte 5 state runes and reactive derivations.
2. **Integration Tests (Axum + `tower::ServiceExt::oneshot`)**:
   - Authentication flows: register, login, invalid credentials (401), session expiry.
   - Row-level tenancy isolation: cross-tenant access returns 404/401.
   - Optimistic locking: valid version updates (200), stale version conflicts (409).
   - Soft delete: deletion sets flag, subsequent reads return 404.
   - Security headers: verify all 6 required headers are present on responses.
   - Rate limiting: burst requests exceeding limit receive 429.
3. **End-to-End Tests**:
   - Full flow testing against running seeded server.

## 3. Storage Test Strategy (Postgres on tmpfs & SQLite In-Memory)
To guarantee 100% database engine fidelity without disk I/O bottlenecks or persistent test residue:
1. **PostgreSQL on `tmpfs` (In-Memory RAM Mount)**:
   - When running tests (`npm test`, `npm run test:backend`, or `.githooks/pre-push`), an ephemeral PostgreSQL instance is mounted directly on `tmpfs`:
     `--tmpfs /var/lib/postgresql/data:rw,noexec,nosuid,size=512m`
     with `fsync=off -c synchronous_commit=off -c full_page_writes=off`.
   - The entire database runs purely in RAM. Zero disk writes, zero storage fragmentation, and lightning-fast execution.
   - On exit, the container is destroyed and memory is immediately reclaimed.
2. **In-Memory SQLite Fallback**:
   - If Docker is not available in the local environment, the test runner automatically falls back to isolated in-memory SQLite (`sqlite::memory:`).

## 4. Enforcement Commands
```bash
# Run backend tests against in-memory PostgreSQL on tmpfs (or SQLite fallback)
npm run test:backend

# Explicitly test PostgreSQL on tmpfs
npm run test:postgres

# Run tests against SQLite in-memory directly
npm run test:sqlite

# Run frontend checks
npm run test:frontend

# Run unified test suite
npm test
```
Pre-push hooks refuse code submission if tests fail or coverage drops below thresholds.
