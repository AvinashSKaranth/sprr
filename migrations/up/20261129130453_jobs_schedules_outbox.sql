-- Cron schedules that enqueue jobs, and a transactional email outbox.

CREATE TABLE IF NOT EXISTS job_schedules (
    schedule_id SERIAL PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    job_type TEXT NOT NULL,
    payload TEXT NOT NULL DEFAULT '{}',
    cron TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT true,
    next_run_at TIMESTAMPTZ NOT NULL,
    last_run_at TIMESTAMPTZ,
    created_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (tenant_id, name)
);
CREATE INDEX IF NOT EXISTS idx_job_schedules_due ON job_schedules (enabled, next_run_at);

-- Rows are written in the same request as the change that triggers them and drained
-- by the worker. body_text is cleared once sent (it may carry one-time tokens).
CREATE TABLE IF NOT EXISTS email_outbox (
    outbox_id SERIAL PRIMARY KEY,
    tenant_id TEXT,
    to_email TEXT NOT NULL,
    template TEXT NOT NULL,
    subject TEXT NOT NULL,
    body_text TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    run_at TIMESTAMPTZ NOT NULL,
    locked_at TIMESTAMPTZ,
    sent_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_email_outbox_due ON email_outbox (status, run_at);
