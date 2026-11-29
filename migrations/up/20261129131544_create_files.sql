-- Uploaded files. Bytes live in object storage under tenants/<tenant_id>/<uuid>;
-- the user-supplied filename is metadata only, never part of the key.
CREATE TABLE IF NOT EXISTS files (
    file_id SERIAL PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE CASCADE,
    storage_key TEXT NOT NULL UNIQUE,
    filename TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size_bytes BIGINT NOT NULL,
    sha256 TEXT NOT NULL,
    created_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_files_tenant ON files (tenant_id, created_at);
