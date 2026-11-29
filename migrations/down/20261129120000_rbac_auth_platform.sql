-- Reverse of 20261129120000_rbac_auth_platform.sql
-- Legacy single-role columns are restored from the highest system role held.

DROP TABLE IF EXISTS auth_tokens;
DROP TABLE IF EXISTS user_sessions;
DROP TABLE IF EXISTS api_keys;

ALTER TABLE items DROP COLUMN approved_at;
ALTER TABLE items DROP COLUMN approved_by;

ALTER TABLE users ADD COLUMN session_version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users DROP COLUMN totp_recovery_codes;
ALTER TABLE users DROP COLUMN totp_enabled_at;
ALTER TABLE users DROP COLUMN totp_secret;
ALTER TABLE users DROP COLUMN locked_until;
ALTER TABLE users DROP COLUMN failed_login_count;
ALTER TABLE users DROP COLUMN email_verified_at;
ALTER TABLE users DROP COLUMN is_superadmin;

ALTER TABLE invites ADD COLUMN role TEXT NOT NULL DEFAULT 'user';
ALTER TABLE invites DROP COLUMN role_ids;

ALTER TABLE memberships ADD COLUMN role TEXT NOT NULL DEFAULT 'user';
UPDATE memberships SET role = 'admin' WHERE membership_id IN (
    SELECT mr.membership_id FROM membership_roles mr JOIN roles r ON r.role_id = mr.role_id WHERE r.name = 'Admin'
);

DROP TABLE IF EXISTS membership_roles;
DROP TABLE IF EXISTS role_permissions;
DROP TABLE IF EXISTS roles;
DROP TABLE IF EXISTS modules;
