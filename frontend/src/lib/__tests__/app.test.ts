import { describe, it, expect, vi, beforeEach } from 'vitest';
import { api } from '$lib/api';
import { EditStore } from '$lib/edit.svelte';
import { t, setLocale } from '$lib/i18n.svelte';
import { accessFor } from '$lib/router/index.svelte';
import { toast } from '$lib/toast.svelte';

describe('ToastStore', () => {
  beforeEach(() => {
    toast.clear();
  });

  it('adds and dismisses notifications', () => {
    const id = toast.success('Saved!', 0);
    expect(toast.items.length).toBe(1);
    expect(toast.items[0].kind).toBe('success');
    expect(toast.items[0].message).toBe('Saved!');

    toast.dismiss(id);
    expect(toast.items.length).toBe(0);
  });

  it('supports error, warning, and info helpers', () => {
    toast.error('Failed', 0);
    toast.warning('Careful', 0);
    toast.info('FYI', 0);
    expect(toast.items.map((t) => t.kind)).toEqual(['danger', 'warning', 'info']);
  });
});

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

describe('API client', () => {
  beforeEach(() => vi.restoreAllMocks());

  it('throws ApiError with server message and status', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(json({ message: 'Version conflict', type: 'danger' }, 409)));
    await expect(api.updateTenant('t-1', { name: 'x' })).rejects.toMatchObject({ status: 409, message: 'Version conflict' });
  });

  it('echoes the CSRF cookie on unsafe methods only', async () => {
    document.cookie = 'sprr_csrf=abc123';
    const f = vi.fn().mockImplementation(() => Promise.resolve(json({ data: [], count: 0 })));
    vi.stubGlobal('fetch', f);
    await api.listJobs();
    expect((f.mock.calls[0][0] as Request).headers.get('x-csrf-token')).toBeNull();
    expect((f.mock.calls[0][0] as Request).url).toContain('/api/jobs?sort=-job_id');
    await api.retryJob(7);
    const req = f.mock.calls[1][0] as Request;
    expect(req.method).toBe('POST');
    expect(req.headers.get('x-csrf-token')).toBe('abc123');
  });
});

describe('EditStore', () => {
  type Rec = { id: number; title: string; version: number };
  it('keeps the draft on 409 and can overwrite with the server version', async () => {
    const { ApiError } = await import('$lib/api');
    let server: Rec = { id: 1, title: 'theirs', version: 2 };
    const persist = vi.fn(async (_cur: Rec, body: Partial<Rec>) => {
      if (body.version !== server.version) throw new ApiError(409, 'conflict');
      server = { ...server, ...body, version: server.version + 1 } as Rec;
      return server;
    });
    const ed = new EditStore<Rec>(async () => server, persist);
    ed.open({ id: 1, title: 'old', version: 1 }, ['title']);
    ed.draft.title = 'mine';
    expect(await ed.save()).toBeNull();
    expect(ed.conflict?.title).toBe('theirs');
    expect(ed.draft.title).toBe('mine');
    const saved = await ed.overwrite();
    expect(saved).toMatchObject({ title: 'mine', version: 3 });
  });
});

describe('i18n and guards', () => {
  it('translates, interpolates and falls back to English', () => {
    setLocale('de');
    expect(t('nav.logout')).toBe('Abmelden');
    expect(t('auth.requiredBody', { path: '/x' })).toContain('/x');
    expect(t('missing.key')).toBe('missing.key');
    setLocale('en');
  });

  it('maps paths to access rules', () => {
    expect(accessFor('/')).toBe('public');
    expect(accessFor('/login')).toBe('public');
    expect(accessFor('/jobs')).toEqual(['jobs', 'read']);
    expect(accessFor('/api-keys')).toEqual(['api_keys', 'read']);
    expect(accessFor('/admin')).toEqual(['users', 'read']);
    expect(accessFor('/admin/roles')).toEqual(['roles', 'read']);
    expect(accessFor('/unknown')).toBe('auth');
  });
});
