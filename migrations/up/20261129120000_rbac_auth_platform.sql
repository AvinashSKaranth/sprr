-- ==============================================================================
-- RBAC + auth platform
--   modules, roles, role_permissions, membership_roles (multi-role per tenant)
--   api_keys (tenant-scoped, bound to a role)
--   user_sessions (server-side session registry: list + revoke)
--   auth_tokens (magic codes, email verification, password reset, MFA challenges, OAuth state)
--   users: superadmin flag, email verification, lockout, TOTP
-- Existing memberships.role / invites.role values are migrated to system roles.
-- ==============================================================================

CREATE TABLE IF NOT EXISTS modules (
    module_key TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    owner_column TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0
);

INSERT INTO modules (module_key, name, description, owner_column, sort_order) VALUES
    ('items', 'Items', 'Example business records', 'created_by', 10),
    ('files', 'Files', 'Uploaded documents', 'created_by', 20),
    ('jobs', 'Jobs', 'Background job queue', 'created_by', 30),
    ('audit', 'Audit Trail', 'ALCOA+ audit log', 'user_id', 40),
    ('users', 'Users', 'Workspace members and invites', NULL, 50),
    ('roles', 'Roles', 'Roles and permission matrix', NULL, 60),
    ('api_keys', 'API Keys', 'Tenant-scoped API keys', 'created_by', 70),
    ('tenants', 'Workspace', 'Workspace settings', NULL, 80);

CREATE TABLE IF NOT EXISTS roles (
    role_id SERIAL PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    is_system BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    modified_at TIMESTAMPTZ,
    UNIQUE (tenant_id, name)
);

CREATE TABLE IF NOT EXISTS role_permissions (
    role_permission_id SERIAL PRIMARY KEY,
    role_id INTEGER NOT NULL REFERENCES roles(role_id) ON DELETE CASCADE,
    module_key TEXT NOT NULL REFERENCES modules(module_key) ON DELETE CASCADE,
    can_read BOOLEAN NOT NULL DEFAULT false,
    can_write BOOLEAN NOT NULL DEFAULT false,
    can_update BOOLEAN NOT NULL DEFAULT false,
    can_delete BOOLEAN NOT NULL DEFAULT false,
    can_approve BOOLEAN NOT NULL DEFAULT false,
    can_tenant BOOLEAN NOT NULL DEFAULT false,
    can_global BOOLEAN NOT NULL DEFAULT false,
    UNIQUE (role_id, module_key)
);

CREATE TABLE IF NOT EXISTS membership_roles (
    membership_role_id SERIAL PRIMARY KEY,
    membership_id INTEGER NOT NULL REFERENCES memberships(membership_id) ON DELETE CASCADE,
    role_id INTEGER NOT NULL REFERENCES roles(role_id) ON DELETE CASCADE,
    UNIQUE (membership_id, role_id)
);

CREATE INDEX IF NOT EXISTS idx_roles_tenant ON roles(tenant_id);
CREATE INDEX IF NOT EXISTS idx_role_permissions_role ON role_permissions(role_id);
CREATE INDEX IF NOT EXISTS idx_membership_roles_membership ON membership_roles(membership_id);

-- System roles for every existing tenant
INSERT INTO roles (tenant_id, name, description, is_system)
SELECT tenant_id, 'Admin', 'Full control of the workspace', true FROM tenants;
INSERT INTO roles (tenant_id, name, description, is_system)
SELECT tenant_id, 'Manager', 'Manage and approve workspace data', true FROM tenants;
INSERT INTO roles (tenant_id, name, description, is_system)
SELECT tenant_id, 'Member', 'Create and manage own records', true FROM tenants;
INSERT INTO roles (tenant_id, name, description, is_system)
SELECT tenant_id, 'Viewer', 'Read-only access', true FROM tenants;

-- Admin: everything, tenant-wide
INSERT INTO role_permissions (role_id, module_key, can_read, can_write, can_update, can_delete, can_approve, can_tenant, can_global)
SELECT r.role_id, m.module_key, true, true, true, true, true, true, false
FROM roles r CROSS JOIN modules m WHERE r.name = 'Admin' AND r.is_system = true;

-- Manager: business modules tenant-wide incl. approve; read users/roles
INSERT INTO role_permissions (role_id, module_key, can_read, can_write, can_update, can_delete, can_approve, can_tenant, can_global)
SELECT r.role_id, m.module_key, true, true, true, true, true, true, false
FROM roles r CROSS JOIN modules m WHERE r.name = 'Manager' AND r.is_system = true AND m.module_key IN ('items', 'files', 'jobs');
INSERT INTO role_permissions (role_id, module_key, can_read, can_write, can_update, can_delete, can_approve, can_tenant, can_global)
SELECT r.role_id, m.module_key, true, false, false, false, false, true, false
FROM roles r CROSS JOIN modules m WHERE r.name = 'Manager' AND r.is_system = true AND m.module_key IN ('audit', 'users', 'roles');

-- Member: own records only
INSERT INTO role_permissions (role_id, module_key, can_read, can_write, can_update, can_delete, can_approve, can_tenant, can_global)
SELECT r.role_id, m.module_key, true, true, true, true, false, false, false
FROM roles r CROSS JOIN modules m WHERE r.name = 'Member' AND r.is_system = true AND m.module_key IN ('items', 'files', 'jobs');

-- Viewer: read business modules tenant-wide
INSERT INTO role_permissions (role_id, module_key, can_read, can_write, can_update, can_delete, can_approve, can_tenant, can_global)
SELECT r.role_id, m.module_key, true, false, false, false, false, true, false
FROM roles r CROSS JOIN modules m WHERE r.name = 'Viewer' AND r.is_system = true AND m.module_key IN ('items', 'files', 'jobs');

-- Map legacy membership roles (admin/manager/user/viewer) onto system roles
INSERT INTO membership_roles (membership_id, role_id)
SELECT ms.membership_id, r.role_id
FROM memberships ms
JOIN roles r ON r.tenant_id = ms.tenant_id AND r.is_system = true
 AND r.name = CASE lower(ms.role) WHEN 'admin' THEN 'Admin' WHEN 'manager' THEN 'Manager' WHEN 'viewer' THEN 'Viewer' ELSE 'Member' END;

ALTER TABLE memberships DROP COLUMN role;

ALTER TABLE invites ADD COLUMN role_ids TEXT NOT NULL DEFAULT '[]';
ALTER TABLE invites DROP COLUMN role;

ALTER TABLE users ADD COLUMN is_superadmin BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE users ADD COLUMN email_verified_at TIMESTAMPTZ;
ALTER TABLE users ADD COLUMN failed_login_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN locked_until TIMESTAMPTZ;
ALTER TABLE users ADD COLUMN totp_secret TEXT;
ALTER TABLE users ADD COLUMN totp_enabled_at TIMESTAMPTZ;
ALTER TABLE users ADD COLUMN totp_recovery_codes TEXT;
ALTER TABLE users DROP COLUMN session_version;

ALTER TABLE items ADD COLUMN approved_by TEXT;
ALTER TABLE items ADD COLUMN approved_at TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS api_keys (
    api_key_id SERIAL PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE CASCADE,
    role_id INTEGER NOT NULL REFERENCES roles(role_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    key_prefix TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    created_by TEXT,
    last_used_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_api_keys_tenant ON api_keys(tenant_id);

CREATE TABLE IF NOT EXISTS user_sessions (
    session_id TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    tenant_id TEXT REFERENCES tenants(tenant_id) ON DELETE SET NULL,
    user_agent TEXT,
    ip_address TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_user_sessions_user ON user_sessions(user_id);

CREATE TABLE IF NOT EXISTS auth_tokens (
    auth_token_id SERIAL PRIMARY KEY,
    purpose TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    user_id INTEGER REFERENCES users(user_id) ON DELETE CASCADE,
    email TEXT,
    data TEXT,
    attempts INTEGER NOT NULL DEFAULT 0,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_auth_tokens_hash ON auth_tokens(token_hash);
CREATE INDEX IF NOT EXISTS idx_auth_tokens_email ON auth_tokens(purpose, email);
