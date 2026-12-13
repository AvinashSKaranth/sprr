---
name: devops
description: DevOps runbook for SPRR - environment variables and production config, Docker Compose, Nginx proxy, GitHub Actions CI, migrations, database backup/restore, health probes, Prometheus/OpenTelemetry, image build and deploy. Use whenever configuring environments, containers, CI, backups, probes, observability or a deployment.
---

# DevOps & Production Operations (SPRR)

Run every command from the repository root. Root scripts are in [`package.json`](../../../package.json); the package manager is `pnpm`. Only the scripts listed here exist: there is no `docker:*`, `migrate:status` or `migrate:down` script.

## 1. Environment & Production Configuration

Configured via `.env` (template: `.env.example`; parsing and validation: [`backend/src/config.rs`](../../../backend/src/config.rs)). Never print or commit `.env`.

- **Local development**
  - `pnpm run init` writes `.env` with `DATABASE_URL` pointing to Compose PostgreSQL on port 5432, `CACHE_STORE=redis`, and `REDIS_URL` pointing to Compose Redis on port 6379.
  - `NODE_ENV=development`.
- **Production** (`NODE_ENV=production`: the server refuses to start on any of these problems)
  - `SESSION_SECRET`: 32+ random chars, no `change-me` placeholder (`openssl rand -base64 48`).
  - `PUBLIC_BASE_URL=https://your-domain.com` (required).
  - Production needs `DATABASE_URL=postgres://...` and `CACHE_STORE=redis` + `REDIS_URL=redis://:...`.
  - `TRUSTED_PROXY=true` behind Nginx or a load balancer (`X-Forwarded-*` is trusted).
  - `CORS_ALLOWED_ORIGINS=https://your-domain.com`, `SUPERADMIN_EMAILS=admin@your-domain.com`.
- **Uploads**
  - Local disk (default): `STORAGE_DIR=/app/data/uploads`, `MAX_UPLOAD_MB=25`.
  - S3 / MinIO / R2: `S3_BUCKET`, `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` (`AWS_ENDPOINT` + `AWS_ALLOW_HTTP=true` for local MinIO only).

## 2. Containers & Docker Compose

[`docker-compose.yml`](../../../docker-compose.yml) services:

- `postgres` (`postgres:16-alpine`, volume `postgres_data`, healthcheck `pg_isready`)
- `redis` (`redis:7-alpine`, password from `REDIS_PASSWORD`, volume `redis_data`)
- `backend` (`backend/Dockerfile`, port `3000`, volume `uploads_data` at `/app/data/uploads`, waits for healthy `postgres` and `redis`; needs `SESSION_SECRET` set)
- `frontend` (`frontend/Dockerfile` + [`frontend/nginx.conf`](../../../frontend/nginx.conf), port `80`, serves the SPA and proxies `/api/`, `/openapi.json`, `/docs` to `http://backend:3000`)

```bash
pnpm run start            # docker compose up (foreground)
docker compose up -d      # detached
docker compose down       # stop
docker compose build      # build images only
pnpm run build            # fast gate (lint + OQ), build images, push if CONTAINER_REGISTRY is set (or --registry=<url>)
pnpm run deploy           # deploy to DEPLOY_TARGET: compose (default, `docker compose up -d --build`) | ssh | ecs | eks; override with --target=<t>
```

## 3. Migrations & Backups

Migration format, dialect rules and the `_migrations` table are in [AGENTS.md §5](../../../AGENTS.md). Commands:

```bash
node scripts/migration-add.mjs <name>     # create the paired migrations/up + migrations/down files
pnpm run migrate up                       # apply pending migrations
pnpm run migrate status                   # [APPLIED] vs [PENDING]
pnpm run migrate down                     # roll back the latest applied migration
pnpm run db:backup                        # -> backups/sprr-<UTC timestamp>.dump
pnpm run db:restore -- <file.dump> [--yes] [--compose]
```

- The baseline `migrations/*/20261121000000_create_initial_schema.sql` and all subsequent migrations are committed in `migrations/`.
- The backend also applies pending migrations at startup. Each file runs in one transaction, but there is no PostgreSQL advisory lock: with several replicas, run `pnpm run migrate up` as a pre-deploy job, then scale up.

## 4. CI & Verification Gates

Test tiers and how to add tests are in [AGENTS.md §8](../../../AGENTS.md). CI is [`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml).

```bash
pnpm run test -- --fast                              # clippy, svelte-check, OQ-linked backend tests only
pnpm run test                                        # full suite: lint, audits, Trivy, all backend tests, Vitest, Playwright E2E -> docs/report.html
node scripts/test.mjs            # backend tests on the tmpfs PostgreSQL (docker-compose.test.yml, 127.0.0.1:5433)
pnpm --dir frontend run check && pnpm --dir frontend run test
```

The suite starts or reuses the test Compose PostgreSQL project itself.

After any backend route or OpenAPI change run `pnpm run gen:api` and commit `frontend/openapi.json` and `frontend/src/lib/api/schema.d.ts`.

## 5. Health Probes, Observability & Scaling

- **Liveness:** `GET /livez` (process only; never touches the DB).
- **Readiness:** `GET /readyz` (DB ping; fails while draining during graceful shutdown).
- **Metrics:** `GET /metrics` (Prometheus).
- **Logs:** `LOG_FORMAT=json` (default in production), `RUST_LOG=sprr_backend=info,tower_http=info`.
- **Traces:** `OTEL_EXPORTER_OTLP_ENDPOINT=http://otel-collector:4318` + `OTEL_SERVICE_NAME=sprr-backend` (OTLP/HTTP).
- **Job workers:** `JOB_WORKERS=2` (default) loops per backend instance (jobs + email outbox, `SKIP LOCKED`). Set `JOB_WORKERS=0` on API-only replicas when dedicated worker replicas run.
