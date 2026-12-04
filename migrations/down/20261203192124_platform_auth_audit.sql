-- ==============================================================================
-- Migration Down: platform_auth_audit
-- Timestamp: 20261203192124 (2026-12-03T19:21:24.673Z)
-- ==============================================================================

DROP TABLE IF EXISTS platform_auth_audit;

-- @postgres
DROP FUNCTION IF EXISTS prevent_platform_auth_audit_mutation();
