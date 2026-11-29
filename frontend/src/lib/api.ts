// Typed REST client for dbmr and auth endpoints

export interface User {
  user_id: number;
  email: string;
  role: string;
  tenant_id: string;
}

export interface Item {
  item_id: number;
  tenant_id: string;
  title: string;
  description?: string;
  status: string;
  version: number;
  created_by?: string;
  updated_by?: string;
  created_at?: string;
  modified_at?: string;
  _etag?: string;
}

export interface Tenant {
  tenant_id: string;
  name: string;
  status: string;
  role?: string;
  created_at?: string;
}

export interface AuditLog {
  audit_log_id: number;
  tenant_id: string;
  user_id: string;
  action: string;
  resource: string;
  resource_id: string;
  details?: any;
  prev_hash?: string;
  entry_hash?: string;
  created_at?: string;
}

export interface Job {
  job_id: number;
  tenant_id: string;
  job_type: string;
  payload: string;
  status: 'pending' | 'processing' | 'waiting' | 'completed' | 'dead' | string;
  attempts: number;
  max_attempts: number;
  run_at: string;
  locked_at?: string;
  locked_by?: string;
  last_error?: string;
  step_state: string;
  result?: string;
  created_by?: string;
  created_at?: string;
  modified_at?: string;
}

export interface PageResult<T> {
  data: T[];
  count: number;
}

export class ApiError extends Error {
  status: number;
  type?: string;

  constructor(status: number, message: string, type?: string) {
    super(message);
    this.status = status;
    this.type = type;
  }
}

function getAuthHeaders(token?: string | null): Record<string, string> {
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
  };
  if (token) {
    headers['Authorization'] = `Bearer ${token}`;
  }
  return headers;
}

async function handleResponse<T>(res: Response): Promise<{ data: T; etag?: string }> {
  const etag = res.headers.get('etag') ?? undefined;
  if (!res.ok) {
    let msg = `Request failed with status ${res.status}`;
    let type: string | undefined;
    try {
      const errJson = await res.json();
      if (errJson.message) msg = errJson.message;
      if (errJson.type) type = errJson.type;
    } catch {
      // Body not JSON
    }
    throw new ApiError(res.status, msg, type);
  }
  const data = await res.json();
  return { data, etag };
}

export interface AuthProviderInfo {
  id: string;
  name: string;
  kind: 'password' | 'email_magic' | 'oauth' | string;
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

export const api = {
  async getHealth(): Promise<HealthReport> {
    const res = await fetch('/api/health');
    return (await handleResponse<HealthReport>(res)).data;
  },

  async getOpenApi(): Promise<any> {
    const res = await fetch('/openapi.json');
    return (await handleResponse<any>(res)).data;
  },

  // Auth endpoints
  async getAuthProviders(): Promise<{ providers: AuthProviderInfo[] }> {
    const res = await fetch('/api/auth/providers');
    return (await handleResponse<{ providers: AuthProviderInfo[] }>(res)).data;
  },

  async requestMagicLink(email: string): Promise<{ message: string }> {
    const res = await fetch('/api/auth/email/magic-link', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email }),
    });
    return (await handleResponse<{ message: string }>(res)).data;
  },

  async verifyMagicCode(email: string, code: string) {
    const res = await fetch('/api/auth/email/verify', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email, code }),
    });
    return (await handleResponse<{ token: string; user: User }>(res)).data;
  },

  async register(email: string, password: string, tenant_name?: string) {
    const res = await fetch('/api/auth/register', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email, password, tenant_name }),
    });
    return (await handleResponse<{ token: string; user: User }>(res)).data;
  },

  async login(email: string, password: string) {
    const res = await fetch('/api/auth/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email, password }),
    });
    return (await handleResponse<{ token: string; user: User }>(res)).data;
  },

  async me(token: string) {
    const res = await fetch('/api/auth/me', {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<{ user: User }>(res)).data;
  },

  async logout(token: string) {
    const res = await fetch('/api/auth/logout', {
      method: 'POST',
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<{ message: string }>(res)).data;
  },

  // dbmr Items CRUD endpoints
  async listItems(token: string, search?: string, status?: string): Promise<PageResult<Item>> {
    const params = new URLSearchParams();
    if (search && search.trim()) {
      params.append('search', search.trim());
    }
    if (status && status !== 'all') {
      params.append('status', status);
    }
    params.append('sort', '-item_id');

    const url = `/api/items?${params.toString()}`;
    const res = await fetch(url, {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<PageResult<Item>>(res)).data;
  },

  async createItem(token: string, item: { title: string; description?: string; status?: string }): Promise<Item> {
    const res = await fetch('/api/items', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify(item),
    });
    const { data, etag } = await handleResponse<Item>(res);
    return { ...data, _etag: etag };
  },

  async getItem(token: string, id: number): Promise<Item> {
    const res = await fetch(`/api/items/${id}`, {
      headers: getAuthHeaders(token),
    });
    const { data, etag } = await handleResponse<Item>(res);
    return { ...data, _etag: etag };
  },

  async updateItem(
    token: string,
    id: number,
    patch: Partial<Item>,
    etag?: string
  ): Promise<Item> {
    const headers = getAuthHeaders(token);
    if (etag) {
      headers['If-Match'] = etag.startsWith('"') ? etag : `"${etag}"`;
    }
    const res = await fetch(`/api/items/${id}`, {
      method: 'PATCH',
      headers,
      body: JSON.stringify(patch),
    });
    const { data, etag: newEtag } = await handleResponse<Item>(res);
    return { ...data, _etag: newEtag };
  },

  async deleteItem(token: string, id: number): Promise<{ rows: number; message: string }> {
    const res = await fetch(`/api/items/${id}`, {
      method: 'DELETE',
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<{ rows: number; message: string }>(res)).data;
  },

  async listAuditLogs(token: string): Promise<PageResult<AuditLog>> {
    const res = await fetch('/api/audit?sort=-audit_log_id', {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<PageResult<AuditLog>>(res)).data;
  },

  async listTenants(token: string): Promise<PageResult<Tenant>> {
    const res = await fetch('/api/tenants', {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<PageResult<Tenant>>(res)).data;
  },

  async createTenant(token: string, tenant: { tenant_id?: string; name: string }): Promise<Tenant> {
    const res = await fetch('/api/tenants', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify(tenant),
    });
    return (await handleResponse<Tenant>(res)).data;
  },

  async switchTenant(
    token: string,
    tenant_id: string
  ): Promise<{ message: string; tenant_id: string; role: string; token: string }> {
    const res = await fetch('/api/tenants/switch', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify({ tenant_id }),
    });
    return (await handleResponse<{ message: string; tenant_id: string; role: string; token: string }>(res)).data;
  },

  async changePassword(
    token: string,
    current_password: string,
    new_password: string
  ): Promise<{ message: string; token?: string }> {
    const res = await fetch('/api/auth/password', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify({ current_password, new_password }),
    });
    return (await handleResponse<{ message: string; token?: string }>(res)).data;
  },

  async listTenantMembers(token: string): Promise<PageResult<User>> {
    const res = await fetch('/api/tenants/members', {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<PageResult<User>>(res)).data;
  },

  async inviteTenantMember(
    token: string,
    payload: { email: string; role?: string }
  ): Promise<{ invite_token: string; accept_url: string; email: string; role: string }> {
    const res = await fetch('/api/tenants/invite', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify(payload),
    });
    return (await handleResponse<{ invite_token: string; accept_url: string; email: string; role: string }>(res)).data;
  },

  async acceptInvite(token: string, password?: string) {
    const res = await fetch('/api/auth/invites/accept', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ token, password }),
    });
    return (await handleResponse<{ token: string; user: User }>(res)).data;
  },

  // Async Jobs endpoints
  async listJobs(token: string): Promise<PageResult<Job>> {
    const res = await fetch('/api/jobs?sort=-job_id', {
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<PageResult<Job>>(res)).data;
  },

  async enqueueJob(
    token: string,
    payload: { job_type: string; payload?: Record<string, any>; max_attempts?: number; delay_secs?: number }
  ): Promise<Job> {
    const res = await fetch('/api/jobs', {
      method: 'POST',
      headers: getAuthHeaders(token),
      body: JSON.stringify(payload),
    });
    return (await handleResponse<Job>(res)).data;
  },

  async retryJob(token: string, id: number): Promise<Job> {
    const res = await fetch(`/api/jobs/${id}/retry`, {
      method: 'POST',
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<Job>(res)).data;
  },

  async resumeJob(token: string, id: number): Promise<Job> {
    const res = await fetch(`/api/jobs/${id}/resume`, {
      method: 'POST',
      headers: getAuthHeaders(token),
    });
    return (await handleResponse<Job>(res)).data;
  },
};
