---
name: devops
description: DevOps, Docker, CI/CD, database backup/restore, production configuration, and observability runbook for SPRR. Use whenever configuring environments, Docker Compose, Nginx reverse proxy, GitHub Actions CI, database backups/migrations, health probes, Prometheus/OpenTelemetry observability, or production deployments.
---

# DevOps & Production Operations (SPRR)

Operational runbook for building, verifying, securing, and deploying **SPRR** (`Rust Axum + dbmr` backend, `Svelte 5 + Nginx` frontend, `PostgreSQL` / `SQLite`, `Redis` / `Memory`).

---

## 1. Environment & Production Configuration

SPRR supports two persistence/cache modes (configured via `.env`, see [`.env.example`](file:///C:/Workspace/eForge/sprr/.env.example) and [`backend/src/config.rs`](file:///C:/Workspace/eForge/sprr/backend/src/config.rs)):

- **Local development (PostgreSQL by default)**:
  - `npm run init` sets `DATABASE_TYPE=postgres` and a local URL for Compose PostgreSQL at port 5432.
  - `npm run init -- --db=sqlite` configures a local SQLite file instead.
  - `CACHE_STORE=memory`
  - `NODE_ENV=development`
- **Scalable Production:**
  - `NODE_ENV=production` (enables strict startup validation; server fails fast on missing/weak secrets or insecure defaults)
  - `DATABASE_TYPE=postgres`, `DATABASE_URL=postgres://...`
  - `CACHE_STORE=redis`, `REDIS_URL=redis://:...` (required with Postgres in production for shared rate limiting)
  - `SESSION_SECRET` (32+ random chars, e.g. `openssl rand -base64 48`)
  - `PUBLIC_BASE_URL=https://your-domain.com`
  - `TRUSTED_PROXY=true` (when behind Nginx / load balancer so client IPs and `X-Forwarded-*` are respected)
  - `CORS_ALLOWED_ORIGINS=https://your-domain.com`
  - `SUPERADMIN_EMAILS=admin@your-domain.com`

### Object Storage (Uploads)
- Local disk by default: `STORAGE_DIR=/app/data/uploads`, `MAX_UPLOAD_MB=25`
- S3 / MinIO / R2: set `S3_BUCKET`, `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` (and `AWS_ENDPOINT` + `AWS_ALLOW_HTTP=true` for local MinIO only).

---

## 2. Containers & Docker Compose

Orchestration is defined in [`docker-compose.yml`](file:///C:/Workspace/eForge/sprr/docker-compose.yml):
- `postgres` (`postgres:16-alpine`, persistent volume `postgres_data`, healthcheck via `pg_isready`)
- `redis` (`redis:7-alpine`, password-protected, volume `redis_data`, healthcheck via `redis-cli ping`)
- `backend` (`backend/Dockerfile`, exposes `3000`, mounts `uploads_data` at `/app/data/uploads`, waits for healthy `postgres` and `redis`)
- `frontend` (`frontend/Dockerfile` + [`frontend/nginx.conf`](file:///C:/Workspace/eForge/sprr/frontend/nginx.conf), exposes `80`, serves SPA with `try_files $uri $uri/ /index.html` and proxies `/api/`, `/openapi.json`, and `/docs` to `http://backend:3000`)

### Common Commands
```bash
npm run docker:build     # Build backend & frontend images
npm run docker:up        # Start full stack detached
npm run docker:down      # Stop stack
npm run deploy           # Build and start detached (docker compose up -d --build)
npm run docker:publish   # Build and push images to registry
```

---

## 3. Migrations, Seeding & Backups

- **Initial Migration:** `migrations/` is gitignored and generated per-project during `npm run init` from `scripts/templates/`.
- **Migration Lifecycle:**
  ```bash
  npm run migrate          # Apply pending migrations in migrations/up/
  npm run migrate:status   # Show [APPLIED] vs [PENDING]
  npm run migrate:down     # Rollback the latest applied migration
  npm run migration-add <name>  # Create paired up/down SQL files
  ```
- **Backups & Restore:**
  ```bash
  npm run db:backup
  npm run db:restore -- <backup-file>
  ```
- **Note on Multi-Instance Postgres Startup:** `run_migrations` wraps each file in a DB transaction, but does not acquire a PostgreSQL advisory lock (`pg_advisory_lock`). In multi-replica rollouts, run `npm run migrate` as a pre-deploy job or scale replicas after migrations complete.

---

## 4. CI/CD & Verification Gates

The full suite reads `DATABASE_TYPE` from the `.env` created by init and defaults to PostgreSQL. SQLite runs the database and cache in memory. The test Compose project runs PostgreSQL on loopback port 5433 with tmpfs storage and is started/reused automatically by `pnpm run test`.

- **CI Pipeline:** [`.github/workflows/ci.yml`](file:///C:/Workspace/eForge/sprr/.github/workflows/ci.yml)
- **Full Deterministic Suite:**
  ```bash
  pnpm run test                                        # Runs scripts/run-full-suite.mjs (lint, audits, Trivy, backend + E2E tests)
  node scripts/test-with-postgres-tmpfs.mjs            # Runs backend tests on the dedicated tmpfs Postgres server
  node scripts/test-with-postgres-tmpfs.mjs --sqlite   # Runs cargo test against in-memory SQLite
  pnpm --dir frontend run check && pnpm --dir frontend run test
  pnpm run build                                       # Runs full gate, builds images, and pushes to CONTAINER_REGISTRY
  pnpm run deploy                                      # Deploys to DEPLOY_TARGET (compose | ssh | ecs | eks)
  ```
- **API Client Sync:** After any backend route or OpenAPI change, always run `npm run gen:api` and commit updated `frontend/openapi.json` and `frontend/src/lib/api/schema.d.ts`.

---

## 5. Health Probes, Observability & Scaling

- **Kubernetes / Load Balancer Probes:**
  - **Liveness:** `GET /livez` (fast process check — never fails on slow DB)
  - **Readiness:** `GET /readyz` (verifies DB `ping()` and `!draining` during graceful shutdown)
- **Metrics & Tracing:**
  - `GET /metrics` — Prometheus metrics endpoint
  - `LOG_FORMAT=json` (default in production) with `RUST_LOG=sprr_backend=info,tower_http=info`
  - `OTEL_EXPORTER_OTLP_ENDPOINT=http://otel-collector:4318` + `OTEL_SERVICE_NAME=sprr-backend` for OpenTelemetry OTLP/HTTP traces
- **Background Job Scaling:**
  - `JOB_WORKERS=2` (default) runs async job loops & email outbox draining per backend instance using `SKIP LOCKED`. Set `JOB_WORKERS=0` on API-only replicas if running dedicated worker replicas.
