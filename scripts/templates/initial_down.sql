-- Rollback Initial Schema Migration
-- @postgres
DROP TRIGGER IF EXISTS trg_audit_logs_immutable ON audit_logs;
DROP FUNCTION IF EXISTS prevent_audit_log_mutation();

-- @sqlite
DROP TRIGGER IF EXISTS trg_audit_logs_no_update;
DROP TRIGGER IF EXISTS trg_audit_logs_no_delete;

-- @all
DROP INDEX IF EXISTS idx_audit_tenant;
DROP INDEX IF EXISTS idx_email_outbox_due;
DROP INDEX IF EXISTS idx_job_schedules_due;
DROP INDEX IF EXISTS idx_jobs_due;
DROP INDEX IF EXISTS idx_jobs_tenant_status;
DROP INDEX IF EXISTS idx_files_tenant;
DROP INDEX IF EXISTS idx_passkeys_user;
DROP INDEX IF EXISTS idx_auth_tokens_email;
DROP INDEX IF EXISTS idx_auth_tokens_hash;
DROP INDEX IF EXISTS idx_user_sessions_user;
DROP INDEX IF EXISTS idx_api_keys_tenant;
DROP INDEX IF EXISTS idx_membership_roles_membership;
DROP INDEX IF EXISTS idx_role_permissions_role;
DROP INDEX IF EXISTS idx_roles_tenant;
DROP INDEX IF EXISTS idx_invites_email;
DROP INDEX IF EXISTS idx_invites_tenant;
DROP INDEX IF EXISTS idx_memberships_tenant;
DROP INDEX IF EXISTS idx_memberships_user;

DROP TABLE IF EXISTS audit_logs;
DROP TABLE IF EXISTS email_outbox;
DROP TABLE IF EXISTS job_schedules;
DROP TABLE IF EXISTS jobs;
DROP TABLE IF EXISTS files;
DROP TABLE IF EXISTS app_settings;
DROP TABLE IF EXISTS auth_providers;
DROP TABLE IF EXISTS passkeys;
DROP TABLE IF EXISTS auth_tokens;
DROP TABLE IF EXISTS user_sessions;
DROP TABLE IF EXISTS api_keys;
DROP TABLE IF EXISTS membership_roles;
DROP TABLE IF EXISTS role_permissions;
DROP TABLE IF EXISTS roles;
DROP TABLE IF EXISTS modules;
DROP TABLE IF EXISTS invites;
DROP TABLE IF EXISTS memberships;
DROP TABLE IF EXISTS users;
DROP TABLE IF EXISTS tenants;
