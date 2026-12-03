-- ==============================================================================
-- Migration Up: platform_auth_audit
-- Timestamp: 20261203192124 (2026-12-03T19:21:24.673Z)
-- ==============================================================================

CREATE TABLE platform_auth_audit (
    platform_auth_audit_id BIGSERIAL PRIMARY KEY,
    actor_user_id BIGINT NOT NULL,
    action TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    details TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- @postgres
CREATE FUNCTION prevent_platform_auth_audit_mutation()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'platform_auth_audit is append-only';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_platform_auth_audit_immutable
BEFORE UPDATE OR DELETE ON platform_auth_audit
FOR EACH ROW EXECUTE FUNCTION prevent_platform_auth_audit_mutation();

-- @sqlite
CREATE TRIGGER trg_platform_auth_audit_no_update
BEFORE UPDATE ON platform_auth_audit
BEGIN
    SELECT RAISE(ABORT, 'platform_auth_audit is append-only');
END;

CREATE TRIGGER trg_platform_auth_audit_no_delete
BEFORE DELETE ON platform_auth_audit
BEGIN
    SELECT RAISE(ABORT, 'platform_auth_audit is append-only');
END;
