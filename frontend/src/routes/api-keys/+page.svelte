<script lang="ts">
  import { onMount } from 'svelte';
  import { Input, Select, Button, Modal, iconClass } from 'svelte-multistyle-ui';
  import { api, type ApiKey, type Role } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  let keys = $state<ApiKey[]>([]);
  let roles = $state<Role[]>([]);
  let tenantName = $state('');
  let loading = $state(true);

  let keyName = $state('');
  let keyRole = $state<string>('');
  let expiresInDays = $state('');
  let newKey = $state('');
  let createOpen = $state(false);

  const canWrite = $derived(session.can('api_keys', 'write'));
  const canDelete = $derived(session.can('api_keys', 'delete'));
  const roleOptions = $derived(roles.map((r) => ({ value: String(r.role_id), label: r.name })));

  async function load() {
    loading = true;
    try {
      const [kRes, rRes, tRes] = await Promise.all([
        api.listApiKeys(),
        api.listRoles(),
        api.currentTenant().catch(() => null),
      ]);
      keys = kRes.data ?? [];
      roles = rRes.data ?? [];
      tenantName = tRes?.name ?? '';
      if (!keyRole && roles.length > 0) {
        keyRole = String(roles[0].role_id);
      }
    } catch (e: any) {
      toast.error(e.message || 'Failed to load API keys.');
    } finally {
      loading = false;
    }
  }

  onMount(load);

  async function createKey(e: Event) {
    e.preventDefault();
    const name = keyName.trim();
    const roleId = Number(keyRole);
    if (!name || !Number.isFinite(roleId) || roleId <= 0) {
      toast.error('Key name and role are required.');
      return;
    }
    const days = expiresInDays.trim() ? Number(expiresInDays.trim()) : undefined;
    try {
      const r = await api.createApiKey(name, roleId, days);
      newKey = r.key;
      keyName = '';
      expiresInDays = '';
      createOpen = false;
      toast.success(`API key '${r.name}' created.`);
      await load();
    } catch (err: any) {
      toast.error(err.message || 'Failed to create API key.');
    }
  }

  async function revokeKey(k: ApiKey) {
    try {
      await api.revokeApiKey(k.api_key_id);
      toast.success(`Revoked API key '${k.name}'.`);
      await load();
    } catch (err: any) {
      toast.error(err.message || 'Failed to revoke API key.');
    }
  }

  async function copyNewKey() {
    if (!newKey || typeof navigator === 'undefined') return;
    await navigator.clipboard.writeText(newKey);
    toast.success('Copied API key to clipboard.');
  }
</script>

<div class="api-keys-page">
  <header class="page-head">
    <div>
      <h2>{t('profile.apiKeys')}</h2>
      <p class="subtitle">
        Role-bound programmatic credentials for workspace <strong>{tenantName || 'Workspace'}</strong>.
      </p>
    </div>
    {#if canWrite}
      <Button variant="contained" onclick={() => (createOpen = true)}>
        <span>Add</span>
        <i class={iconClass} aria-hidden="true">add</i>
      </Button>
    {/if}
  </header>

  {#if newKey}
    <section class="panel secret-banner">
      <div class="secret-head">
        <strong>{t('profile.keyOnce')}</strong>
        <Button variant="outlined" size="sm" onclick={copyNewKey}>Copy Key</Button>
      </div>
      <code class="secret">{newKey}</code>
    </section>
  {/if}

  <section class="panel">
    <h3>Issued Keys ({keys.length})</h3>
    {#if loading}
      <p class="muted">Loading API keys…</p>
    {:else if keys.length === 0}
      <p class="muted">No API keys created in this workspace yet.</p>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>Prefix</th>
              <th>Role</th>
              <th>Last Used</th>
              <th>Expires</th>
              <th>Status</th>
              <th class="right">Action</th>
            </tr>
          </thead>
          <tbody>
            {#each keys as k (k.api_key_id)}
              <tr class:revoked={k.revoked_at}>
                <td><strong>{k.name}</strong></td>
                <td><code>{k.key_prefix}…</code></td>
                <td>{k.role_name ?? '—'}</td>
                <td>{k.last_used_at ? new Date(k.last_used_at).toLocaleString() : 'Never'}</td>
                <td>{k.expires_at ? new Date(k.expires_at).toLocaleDateString() : 'Never'}</td>
                <td>
                  {#if k.revoked_at}
                    <span class="tag rev">Revoked</span>
                  {:else}
                    <span class="tag ok">Active</span>
                  {/if}
                </td>
                <td class="right">
                  {#if !k.revoked_at && canDelete}
                    <Button variant="outlined" size="sm" onclick={() => revokeKey(k)}>{t('profile.revoke')}</Button>
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</div>

<Modal bind:open={createOpen} title="Create API Key" size="small">
  <form onsubmit={createKey} class="create-modal-form">
    <Input label="Key Name *" placeholder="e.g. CI Pipeline" required bind:value={keyName} />
    <Select label="Role *" options={roleOptions} searchable={false} bind:value={keyRole} />
    <Input label="Expires (days)" type="number" placeholder="Optional (e.g. 90)" bind:value={expiresInDays} />
    <div class="modal-actions">
      <Button variant="outlined" onclick={() => (createOpen = false)}>Cancel</Button>
      <Button type="submit" variant="contained">{t('common.create')}</Button>
    </div>
  </form>
</Modal>

<style>
  .api-keys-page {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .page-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .page-head h2 {
    margin: 0;
    font-size: 1.5rem;
  }

  .create-modal-form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .subtitle {
    margin: 0.25rem 0 0;
    color: var(--t-text-hint);
    font-size: 0.9rem;
  }

  .panel {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    padding: 1.25rem 1.5rem;
    box-shadow: var(--t-shadow-xs);
  }

  .panel h3 {
    margin: 0 0 0.75rem;
  }

  .secret-banner {
    border-color: color-mix(in srgb, var(--t-primary) 45%, transparent);
    background: color-mix(in srgb, var(--t-primary) 5%, var(--t-surface));
  }

  .secret-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.5rem;
  }

  .secret {
    display: block;
    padding: 0.6rem 0.75rem;
    background: var(--t-surface);
    border: 1px dashed var(--t-border);
    border-radius: 6px;
    word-break: break-all;
  }

  .create-grid {
    display: grid;
    grid-template-columns: 1.4fr 1fr 0.8fr auto;
    gap: 0.75rem;
    align-items: end;
  }

  @media (max-width: 820px) {
    .create-grid {
      grid-template-columns: 1fr;
    }
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.7rem 0.5rem;
    border-bottom: 1px solid var(--t-border);
    text-align: left;
    font-size: 0.9rem;
  }

  th {
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--t-text-hint);
  }

  .right {
    text-align: right;
  }

  tr.revoked {
    opacity: 0.55;
  }

  .muted {
    color: var(--t-text-hint);
  }

  .tag {
    font-size: 0.72rem;
    font-weight: 600;
    padding: 0.15rem 0.5rem;
    border-radius: 999px;
  }

  .tag.ok {
    background: color-mix(in srgb, var(--t-success) 14%, transparent);
    color: var(--t-text-success);
  }

  .tag.rev {
    background: color-mix(in srgb, var(--t-text) 10%, transparent);
    color: var(--t-text-hint);
  }
</style>
