// Typed API client generated from the backend's OpenAPI spec.
// Regenerate after backend route changes: `npm run gen:api` (root).
// Auth is the HttpOnly `sprr_session` cookie; unsafe methods echo the `sprr_csrf`
// cookie in `x-csrf-token` (double-submit). No token ever touches JS storage.
import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

type S = components['schemas'];
export type User = S['User'];
export type Perm = S['Perm'];
export type Session = S['Session'];
export type Job = Required<S['jobs']>;
export type AuditLog = Required<S['audit_logs']>;
export type FileRow = Required<S['files']>;
export type Role = S['Role'];
export type Member = S['Member'];
export type Invite = S['Invite'];
export type Workspace = S['Workspace'];
export type ApiKey = S['ApiKey'];
export type Schedule = S['Schedule'];
export type SessionInfo = S['SessionInfo'];
export type PasskeyInfo = S['PasskeyInfo'];
export type AuthProviderRecord = S['AuthProviderRecord'];
export type Module = S['Module'];
export type AuthProviderInfo = S['Provider'];
export interface PageResult<T> {
  data: T[];
  count: number;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
    public type?: string,
  ) {
    super(message);
  }
}

export function csrfToken(): string | undefined {
  return document.cookie.match(/(?:^|;\s*)sprr_csrf=([^;]+)/)?.[1];
}

const csrf: Middleware = {
  onRequest({ request }) {
    if (!['GET', 'HEAD', 'OPTIONS'].includes(request.method)) {
      const t = csrfToken();
      if (t) request.headers.set('x-csrf-token', t);
    }
    return request;
  },
};

/** Fired on any 401 so the session store can drop the user. */
export const unauthorized = new EventTarget();
const authWatch: Middleware = {
  onResponse({ response, schemaPath }) {
    if (response.status === 401 && schemaPath !== '/api/auth/me') unauthorized.dispatchEvent(new Event('401'));
    return undefined;
  },
};

export const client = createClient<paths>({
  baseUrl: typeof location !== 'undefined' ? location.origin : '',
  credentials: 'same-origin',
  // Looked up per call so tests can stub global fetch.
  fetch: (r) => globalThis.fetch(r),
});
client.use(csrf, authWatch);

/** Throws ApiError on non-2xx, else returns the typed body. */
export async function unwrap<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  const { data, error, response } = await p;
  if (!response.ok) {
    const e = (error ?? {}) as { message?: string; type?: string };
    throw new ApiError(response.status, e.message ?? `Request failed with status ${response.status}`, e.type);
  }
  return data as T;
}

export interface HealthReport {
  status: string;
  version: string;
  uptime_seconds: number;
  timestamp: string;
  apis: Record<string, string>;
  database: {
    type: string;
    status: string;
    latency_ms: number;
  };
  session_store: {
    type: string;
    status: string;
  };
  jobs: {
    total: number;
    pending: number;
    processing: number;
    waiting: number;
    completed: number;
    dead: number;
  };
  prometheus: {
    requests_total: number;
    requests_2xx: number;
    requests_4xx: number;
    requests_5xx: number;
    raw: string;
  };
}

const id = (n: number) => ({ params: { path: { id: String(n) } } });

// Thin facade so pages read naturally; every call is type-checked against the spec.
export const api = {
  getHealth: async (): Promise<HealthReport> => {
    const r = await fetch('/api/health', { credentials: 'same-origin' });
    if (!r.ok) throw new ApiError(r.status, `Health check failed with status ${r.status}`);
    return r.json();
  },

  // --- auth
  getAuthProviders: () => unwrap(client.GET('/api/auth/providers')),
  register: (email: string, password: string, tenant_name?: string) =>
    unwrap(client.POST('/api/auth/register', { body: { email, password, tenant_name } })),
  login: (email: string, password: string, tenant_id?: string) =>
    unwrap(client.POST('/api/auth/login', { body: { email, password, tenant_id } })),
  verifyMfa: (mfa_token: string, code: string) => unwrap(client.POST('/api/auth/mfa/verify', { body: { mfa_token, code } })),
  me: () => unwrap(client.GET('/api/auth/me')),
  logout: () => unwrap(client.POST('/api/auth/logout')),
  requestMagicLink: (email: string) => unwrap(client.POST('/api/auth/email/magic-link', { body: { email } })),
  verifyMagicCode: (email: string, code: string) => unwrap(client.POST('/api/auth/email/verify', { body: { email, code } })),
  changePassword: (current_password: string, new_password: string) =>
    unwrap(client.POST('/api/auth/password', { body: { current_password, new_password } })),
  forgotPassword: (email: string) => unwrap(client.POST('/api/auth/password/forgot', { body: { email } })),
  resetPassword: (token: string, new_password: string) =>
    unwrap(client.POST('/api/auth/password/reset', { body: { token, new_password } })),
  requestVerification: () => unwrap(client.POST('/api/auth/verify-email/request')),
  confirmVerification: (token: string) => unwrap(client.POST('/api/auth/verify-email/confirm', { body: { token } })),
  acceptInvite: (token: string, password?: string) => unwrap(client.POST('/api/auth/invites/accept', { body: { token, password } })),
  listSessions: () => unwrap(client.GET('/api/auth/sessions')),
  revokeSession: (session_id: string) => unwrap(client.DELETE('/api/auth/sessions/{session_id}', { params: { path: { session_id } } })),
  revokeOtherSessions: () => unwrap(client.POST('/api/auth/sessions/revoke-others')),
  mfaSetup: () => unwrap(client.POST('/api/auth/mfa/setup')),
  mfaEnable: (code: string, name?: string) => unwrap(client.POST('/api/auth/mfa/enable', { body: { code, name } })),
  mfaDisable: (password: string, code: string) => unwrap(client.POST('/api/auth/mfa/disable', { body: { password, code } })),
  listPasskeys: () => unwrap(client.GET('/api/auth/passkeys')),
  deletePasskey: (passkey_id: number) => unwrap(client.DELETE('/api/auth/passkeys/{passkey_id}', { params: { path: { passkey_id } } })),
  passkeyRegisterStart: () => unwrap(client.POST('/api/auth/passkeys/register/start')),
  passkeyRegisterFinish: (body: { challenge_token: string; name?: string; credential: unknown }) =>
    unwrap(client.POST('/api/auth/passkeys/register/finish', { body })),
  mfaPasskeyStart: (mfa_token: string) => unwrap(client.POST('/api/auth/mfa/passkey/start', { body: { mfa_token } })),
  mfaPasskeyFinish: (body: { mfa_token: string; challenge_token: string; credential: unknown }) =>
    unwrap(client.POST('/api/auth/mfa/passkey/finish', { body })),
  adminListProviders: () => unwrap(client.GET('/api/auth/admin/providers')),
  adminUpsertProvider: (body: {
    provider_id: string;
    name: string;
    kind: string;
    enabled?: boolean;
    client_id?: string;
    client_secret?: string;
    auth_url?: string;
    token_url?: string;
    userinfo_url?: string;
    scopes?: string;
    saml_sso_url?: string;
    saml_entity_id?: string;
    saml_cert_pem?: string;
  }) => unwrap(client.POST('/api/auth/admin/providers', { body })),
  adminToggleProvider: (provider_id: string, enabled: boolean) =>
    unwrap(client.PATCH('/api/auth/admin/providers/{provider_id}', { params: { path: { provider_id } }, body: { enabled } })),
  adminDeleteProvider: (provider_id: string) =>
    unwrap(client.DELETE('/api/auth/admin/providers/{provider_id}', { params: { path: { provider_id } } })),
  adminGetSettings: () => unwrap(client.GET('/api/auth/admin/settings')),
  adminUpdateSettings: (allow_self_registration: boolean) =>
    unwrap(client.PATCH('/api/auth/admin/settings', { body: { allow_self_registration } })),

  listAuditLogs: () => unwrap(client.GET('/api/audit', { params: { query: { sort: '-audit_log_id' } } })) as Promise<PageResult<AuditLog>>,

  // --- workspaces
  listTenants: (query?: { q?: string; limit?: number; offset?: number }) =>
    unwrap(client.GET('/api/tenants', query ? { params: { query } } : {})),
  currentTenant: () => unwrap(client.GET('/api/tenants/current')),
  createTenant: (name: string) => unwrap(client.POST('/api/tenants', { body: { name } })),
  switchTenant: (tenant_id: string) => unwrap(client.POST('/api/tenants/switch', { body: { tenant_id } })),
  updateTenant: (
    tenant_id: string,
    body: {
      name?: string;
      billing_name?: string;
      billing_email?: string;
      billing_plan?: string;
      billing_address?: string;
      tax_id?: string;
      ui_style?: string;
      ui_theme?: string;
      ui_font?: string;
    },
  ) => unwrap(client.PATCH('/api/tenants/{tenant_id}', { params: { path: { tenant_id } }, body })),
  archiveTenant: (tenant_id: string) => unwrap(client.POST('/api/tenants/{tenant_id}/archive', { params: { path: { tenant_id } } })),
  lockTenant: (tenant_id: string) => unwrap(client.POST('/api/tenants/{tenant_id}/lock', { params: { path: { tenant_id } } })),
  restoreTenant: (tenant_id: string) => unwrap(client.POST('/api/tenants/{tenant_id}/restore', { params: { path: { tenant_id } } })),

  // --- rbac
  listModules: () => unwrap(client.GET('/api/rbac/modules')),
  listRoles: () => unwrap(client.GET('/api/rbac/roles')),
  getRole: (role_id: number) => unwrap(client.GET('/api/rbac/roles/{role_id}', { params: { path: { role_id } } })),
  createRole: (name: string, description?: string) => unwrap(client.POST('/api/rbac/roles', { body: { name, description } })),
  updateRole: (role_id: number, body: { name?: string; description?: string }) =>
    unwrap(client.PATCH('/api/rbac/roles/{role_id}', { params: { path: { role_id } }, body })),
  deleteRole: (role_id: number) => unwrap(client.DELETE('/api/rbac/roles/{role_id}', { params: { path: { role_id } } })),
  setRolePermissions: (role_id: number, perms: Record<string, Perm>) =>
    unwrap(client.PUT('/api/rbac/roles/{role_id}/permissions', { params: { path: { role_id } }, body: perms })),
  listMembers: () => unwrap(client.GET('/api/rbac/members')),
  setMemberRoles: (user_id: number, role_ids: number[]) =>
    unwrap(client.PUT('/api/rbac/members/{user_id}/roles', { params: { path: { user_id } }, body: { role_ids } })),
  removeMember: (user_id: number) => unwrap(client.DELETE('/api/rbac/members/{user_id}', { params: { path: { user_id } } })),
  listInvites: () => unwrap(client.GET('/api/rbac/invites')),
  invite: (email: string, role_ids: number[]) => unwrap(client.POST('/api/rbac/invites', { body: { email, role_ids } })),
  revokeInvite: (invite_id: number) => unwrap(client.DELETE('/api/rbac/invites/{invite_id}', { params: { path: { invite_id } } })),

  // --- api keys
  listApiKeys: () => unwrap(client.GET('/api/api-keys')),
  createApiKey: (name: string, role_id: number, expires_in_days?: number) =>
    unwrap(client.POST('/api/api-keys', { body: { name, role_id, expires_in_days } })),
  revokeApiKey: (api_key_id: number) => unwrap(client.DELETE('/api/api-keys/{api_key_id}', { params: { path: { api_key_id } } })),

  // --- jobs
  listJobs: (status?: string) =>
    unwrap(client.GET('/api/jobs', { params: { query: { sort: '-job_id', ...(status ? { status } : {}) } as any } })) as Promise<PageResult<Job>>,
  jobTypes: () => unwrap(client.GET('/api/jobs/types')),
  enqueueJob: (body: { job_type: string; payload?: unknown; max_attempts?: number; delay_secs?: number }) =>
    unwrap(client.POST('/api/jobs', { body })),
  retryJob: (n: number) => unwrap(client.POST('/api/jobs/{id}/retry', id(n))),
  resumeJob: (n: number) => unwrap(client.POST('/api/jobs/{id}/resume', id(n))),
  cancelJob: (n: number) => unwrap(client.POST('/api/jobs/{id}/cancel', id(n))),
};

/** Untyped CRUD helper for dbmr resources (generated pages use it through CrudPage). */
export function crud<T extends Record<string, unknown>>(base: string) {
  const c = client as any;
  const one = (n: unknown) => ({ params: { path: { id: String(n) } } });
  return {
    list: (search?: string) => unwrap<PageResult<T>>(c.GET(base, { params: { query: { search: search?.trim() || undefined } } })),
    get: (n: unknown) => unwrap<T>(c.GET(`${base}/{id}`, one(n))),
    create: (body: Partial<T>) => unwrap<T>(c.POST(base, { body })),
    update: (n: unknown, body: Partial<T>) => unwrap<T>(c.PATCH(`${base}/{id}`, { ...one(n), body })),
    remove: (n: unknown) => unwrap<unknown>(c.DELETE(`${base}/{id}`, one(n))),
  };
}
