import { describe, it, expect, vi, beforeEach } from 'vitest';
import { ApiError, api } from '$lib/api';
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

describe('API client', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it('parses ApiError message and status on non-OK response', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ message: 'Version conflict', type: 'danger' }), {
          status: 409,
          headers: { 'Content-Type': 'application/json' },
        })
      )
    );

    await expect(api.updateItem('tok', 1, { title: 'x' })).rejects.toMatchObject({
      status: 409,
      message: 'Version conflict',
    });
  });

  it('sends Authorization header when listing jobs', async () => {
    const mockFetch = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ data: [], count: 0 }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      })
    );
    vi.stubGlobal('fetch', mockFetch);

    const res = await api.listJobs('secret-token');
    expect(res.count).toBe(0);
    expect(mockFetch).toHaveBeenCalledWith('/api/jobs?sort=-job_id', {
      headers: {
        'Content-Type': 'application/json',
        Authorization: 'Bearer secret-token',
      },
    });
  });
});
