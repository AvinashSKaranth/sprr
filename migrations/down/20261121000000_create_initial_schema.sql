-- Rollback Initial Schema Migration
-- @postgres
DROP TRIGGER IF EXISTS trg_audit_logs_immutable ON audit_logs;
DROP FUNCTION IF EXISTS prevent_audit_log_mutation();

-- @sqlite
DROP TRIGGER IF EXISTS trg_audit_logs_no_update;
DROP TRIGGER IF EXISTS trg_audit_logs_no_delete;

-- @all
DROP INDEX IF EXISTS idx_audit_tenant;
DROP INDEX IF EXISTS idx_items_tenant;
DROP INDEX IF EXISTS idx_invites_email;
DROP INDEX IF EXISTS idx_invites_tenant;
DROP INDEX IF EXISTS idx_memberships_tenant;
DROP INDEX IF EXISTS idx_memberships_user;

DROP TABLE IF EXISTS items;
DROP TABLE IF EXISTS audit_logs;
DROP TABLE IF EXISTS invites;
DROP TABLE IF EXISTS memberships;
DROP TABLE IF EXISTS users;
DROP TABLE IF EXISTS tenants;
