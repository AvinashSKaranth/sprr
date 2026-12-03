<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { CrudView, Input, Select, Textarea, Button, Modal, initMultistyleUI, iconClass } from 'svelte-multistyle-ui';
  import { api, type Workspace } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { toast } from '$lib/toast.svelte';

  type Row = Omit<Workspace, 'billing_name' | 'billing_email' | 'billing_plan' | 'billing_address' | 'tax_id' | 'status'> & {
    status: string;
    billing_plan: string;
    billing_name: string;
    billing_email: string;
    billing_address: string;
    tax_id: string;
    [key: string]: any;
  };

  const STATUS_OPTIONS = [
    { value: 'active', label: 'Active' },
    { value: 'locked', label: 'Locked' },
    { value: 'archived', label: 'Archived' },
  ];

  const PLAN_OPTIONS = [
    { value: 'free', label: 'Free' },
    { value: 'pro', label: 'Pro' },
    { value: 'enterprise', label: 'Enterprise' },
  ];

  const STYLE_OPTIONS = [
    { value: 'material', label: 'Material' },
    { value: 'material3', label: 'Material 3' },
    { value: 'fluent', label: 'Fluent' },
    { value: 'brutalist', label: 'Brutalist' },
    { value: 'pixel', label: 'Pixel' },
    { value: 'neon', label: 'Neon' },
    { value: 'metro', label: 'Metro' },
    { value: 'bootstrap', label: 'Bootstrap' },
    { value: 'cartoon', label: 'Cartoon' },
    { value: 'illustration', label: 'Illustration' },
    { value: 'carbon', label: 'Carbon' },
    { value: 'liquid-glass', label: 'Liquid Glass' },
  ];

  const THEME_OPTIONS = [
    { value: 'default', label: 'Default (Blue)' },
    { value: 'ocean', label: 'Ocean' },
    { value: 'forest', label: 'Forest' },
    { value: 'rose', label: 'Rose' },
    { value: 'midnight', label: 'Midnight (Dark)' },
    { value: 'gold', label: 'Gold' },
    { value: 'slate', label: 'Slate' },
    { value: 'candy', label: 'Candy' },
    { value: 'storm', label: 'Storm (Dark)' },
    { value: 'royal', label: 'Royal (Dark)' },
  ];

  const FONT_OPTIONS = [
    { value: 'auto', label: 'Style Default' },
    { value: "'Roboto', system-ui, sans-serif", label: 'Roboto' },
    { value: "'Inter', system-ui, sans-serif", label: 'Inter' },
    { value: "'Segoe UI', system-ui, sans-serif", label: 'Segoe UI' },
    { value: "'IBM Plex Sans', system-ui, sans-serif", label: 'IBM Plex Sans' },
    { value: 'Georgia, serif', label: 'Georgia (Serif)' },
    { value: "'JetBrains Mono', monospace", label: 'JetBrains Mono' },
  ];

  const columns = [
    { key: 'name', label: 'Workspace', primary: true },
    { key: 'status', label: 'Status', type: 'badge', options: STATUS_OPTIONS },
    { key: 'billing_plan', label: 'Plan', type: 'badge', options: PLAN_OPTIONS },
    { key: 'billing_name', label: 'Billing Name' },
    { key: 'billing_email', label: 'Billing Email' },
    { key: 'tax_id', label: 'Tax / VAT ID' },
  ];

  const filterFields = [
    { key: 'name', label: 'Workspace', type: 'text' },
    { key: 'status', label: 'Status', type: 'select', options: STATUS_OPTIONS },
    { key: 'billing_plan', label: 'Plan', type: 'select', options: PLAN_OPTIONS },
    { key: 'billing_name', label: 'Billing Name', type: 'text' },
    { key: 'billing_email', label: 'Billing Email', type: 'text' },
  ];

  let tenants = $state<Row[]>([]);
  let loading = $state(true);
  let createOpen = $state(false);
  let newName = $state('');
  let creating = $state(false);
  const activeTenantName = $derived(
    tenants.find((t) => t.current || t.tenant_id === session.user?.tenant_id)?.name ?? '',
  );

  async function fetchTenants() {
    loading = true;
    try {
      const res = await api.listTenants();
      tenants = (res.data || []).map((w) => ({
        ...w,
        status: w.status || 'active',
        billing_plan: w.billing_plan || 'free',
        billing_name: w.billing_name ?? '',
        billing_email: w.billing_email ?? '',
        billing_address: w.billing_address ?? '',
        tax_id: w.tax_id ?? '',
        ui_style: w.ui_style || 'material',
        ui_theme: w.ui_theme || 'default',
        ui_font: w.ui_font || 'auto',
      }));
    } catch (err: any) {
      toast.error(err.message || 'Failed to fetch workspaces.');
    } finally {
      loading = false;
    }
  }

  onMount(fetchTenants);

  async function handleSwitch(item: Row) {
    if (item.tenant_id === session.user?.tenant_id) return;
    try {
      await api.switchTenant(item.tenant_id);
      toast.success(`Switched workspace context to '${item.name}'.`);
      await session.checkAuth();
      await fetchTenants();
    } catch (err: any) {
      toast.error(err.message || 'Failed to switch workspace context.');
    }
  }

  async function handleCreateWorkspace(e: Event) {
    e.preventDefault();
    const name = newName.trim();
    if (!name) {
      toast.error('Workspace name is required.');
      return;
    }
    creating = true;
    try {
      const created = await api.createTenant(name);
      const createdRow: Row = {
        tenant_id: created.tenant_id,
        name: created.name,
        status: 'active',
        billing_plan: 'free',
        billing_name: '',
        billing_email: '',
        billing_address: '',
        tax_id: '',
        ui_style: 'material',
        ui_theme: 'default',
        ui_font: 'auto',
        can_admin: true,
        current: false,
        roles: ['Tenant Admin'],
        created_at: new Date().toISOString(),
      };
      tenants = [createdRow, ...tenants];
      createOpen = false;
      newName = '';
      toast.success(`Workspace '${name}' created.`);
      await tick();
      (document.querySelector('.s-crud-title-link') as HTMLButtonElement | null)?.click();
    } catch (err: any) {
      toast.error(err.message || 'Failed to create workspace.');
    } finally {
      creating = false;
    }
  }

  async function handleSave(draft: Row, _initial: Row, { isNew }: { isNew: boolean }) {
    const name = String(draft.name ?? '').trim();
    if (!name) throw new Error('Workspace name is required.');
    if (isNew) {
      const created = await api.createTenant(name);
      toast.success(`Workspace '${name}' created.`);
      return {
        ...draft,
        tenant_id: created.tenant_id,
        name: created.name,
        status: 'active',
        billing_plan: 'free',
        billing_name: '',
        billing_email: '',
        billing_address: '',
        tax_id: '',
        ui_style: 'material',
        ui_theme: 'default',
        ui_font: 'auto',
        can_admin: true,
        current: false,
        roles: ['Tenant Admin'],
        created_at: new Date().toISOString(),
      };
    } else {
      const updated = await api.updateTenant(draft.tenant_id, {
        name,
        billing_name: draft.billing_name ?? '',
        billing_email: draft.billing_email ?? '',
        billing_plan: draft.billing_plan || 'free',
        billing_address: draft.billing_address ?? '',
        tax_id: draft.tax_id ?? '',
        ui_style: draft.ui_style || 'material',
        ui_theme: draft.ui_theme || 'default',
        ui_font: draft.ui_font || 'auto',
      });
      if (draft.tenant_id === session.user?.tenant_id) {
        initMultistyleUI({
          style: draft.ui_style || 'material',
          theme: draft.ui_theme || 'default',
          mode: 'light',
          font: draft.ui_font || 'auto',
        });
      }
      toast.success(`Updated '${name}'.`);
      return {
        ...draft,
        ...updated,
        status: updated.status || draft.status || 'active',
        billing_plan: updated.billing_plan || draft.billing_plan || 'free',
        billing_name: updated.billing_name ?? '',
        billing_email: updated.billing_email ?? '',
        billing_address: updated.billing_address ?? '',
        tax_id: updated.tax_id ?? '',
        ui_style: updated.ui_style || 'material',
        ui_theme: updated.ui_theme || 'default',
        ui_font: updated.ui_font || 'auto',
      };
    }
  }

  async function handleArchive(item: Row) {
    try {
      await api.archiveTenant(item.tenant_id);
      toast.success(`Workspace '${item.name}' archived.`);
      await fetchTenants();
    } catch (err: any) {
      toast.error(err.message || 'Failed to archive workspace.');
    }
  }

  async function handleLock(item: Row) {
    try {
      await api.lockTenant(item.tenant_id);
      toast.success(`Workspace '${item.name}' locked.`);
      await fetchTenants();
    } catch (err: any) {
      toast.error(err.message || 'Failed to lock workspace.');
    }
  }

  async function handleRestore(item: Row) {
    try {
      await api.restoreTenant(item.tenant_id);
      toast.success(`Workspace '${item.name}' restored to active.`);
      await fetchTenants();
    } catch (err: any) {
      toast.error(err.message || 'Failed to restore workspace.');
    }
  }
</script>

<CrudView
  title="Registered Workspaces"
  subtitle={activeTenantName ? `Active workspace: ${activeTenantName}` : 'Manage your workspaces'}
  bind:data={tenants}
  {columns}
  {filterFields}
  {loading}
  idField="tenant_id"
  primaryKey="name"
  titleAction="edit"
  searchPlaceholder="Search workspaces, plan, billing…"
  createLabel="+ New Workspace"
  allowCreate={true}
  allowAdd={true}
  allowEdit={true}
  allowView={true}
  allowArchive={true}
  allowDelete={false}
  allowImport={false}
  selectable={false}
  oncreate={() => {
    newName = '';
    createOpen = true;
  }}
  onsave={handleSave}
  onarchive={handleArchive}
>
  {#snippet cell({ item, column }: { item: Row; column: any })}
    {#if column.key === 'name'}
      <span class="ws-name">
        <strong>{item.name}</strong>
        {#if item.current}
          <span class="active-pill">Active Context</span>
        {/if}
      </span>
    {:else if column.key === 'status'}
      <span class="status-pill status-{item.status || 'active'}">{item.status || 'active'}</span>
    {:else if column.key === 'billing_plan'}
      <span class="plan-pill">{(item.billing_plan || 'free').toUpperCase()}</span>
    {:else}
      {item[column.key] || '—'}
    {/if}
  {/snippet}

  {#snippet rowActions({ item, view, edit, archive }: { item: Row; view: () => void; edit: () => void; archive: () => void })}
    {#if !item.current && item.status !== 'archived'}
      <button type="button" class="s-crud-menu-item" onclick={() => handleSwitch(item)}>
        <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">swap_horiz</i>
        <span>Switch To</span>
      </button>
    {/if}
    <button type="button" class="s-crud-menu-item" onclick={view}>
      <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">visibility</i>
      <span>View Details</span>
    </button>
    {#if item.can_admin}
      <button type="button" class="s-crud-menu-item" onclick={edit}>
        <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">edit</i>
        <span>Edit &amp; Billing</span>
      </button>
      {#if item.status === 'active'}
        <button type="button" class="s-crud-menu-item" onclick={() => handleLock(item)}>
          <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">lock</i>
          <span>Lock Workspace</span>
        </button>
      {/if}
      {#if item.status !== 'archived' && !item.current}
        <button type="button" class="s-crud-menu-item danger" onclick={archive}>
          <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">archive</i>
          <span>Archive</span>
        </button>
      {/if}
      {#if item.status === 'archived' || item.status === 'locked'}
        <button type="button" class="s-crud-menu-item" onclick={() => handleRestore(item)}>
          <i class="{iconClass} s-crud-menu-icon" aria-hidden="true">unarchive</i>
          <span>Restore Active</span>
        </button>
      {/if}
    {/if}
  {/snippet}

  {#snippet editPage({ item, save, cancel }: { item: Row; save: () => void; cancel: () => void })}
    <div class="s-crud-subpage-card ws-form-card">
      {#if !item.tenant_id}
        <h3>Create Workspace</h3>
        <div class="ws-form-grid">
          <Input label="Workspace Name *" placeholder="e.g. Acme Corp Operations" bind:value={item.name} />
        </div>
      {:else}
        <div class="ws-edit-head">
          <div>
            <h3>Edit Workspace &amp; Billing</h3>
            <p class="ws-muted">Status: <strong>{item.status || 'active'}</strong></p>
          </div>
          {#if item.can_admin}
            <div class="ws-status-btns">
              {#if item.status === 'active'}
                <Button variant="outlined" onclick={() => handleLock(item).then(cancel)}>Lock</Button>
              {/if}
              {#if item.status !== 'archived' && !item.current}
                <Button variant="outlined" onclick={() => handleArchive(item).then(cancel)}>Archive</Button>
              {/if}
              {#if item.status === 'archived' || item.status === 'locked'}
                <Button variant="outlined" onclick={() => handleRestore(item).then(cancel)}>Restore Active</Button>
              {/if}
            </div>
          {/if}
        </div>

        <div class="ws-form-grid">
          <Input label="Workspace Name *" placeholder="Workspace name" bind:value={item.name} />
          <Select
            label="Billing Plan"
            options={PLAN_OPTIONS}
            searchable={false}
            bind:value={item.billing_plan}
          />
          <Input label="Billing Legal / Company Name" placeholder="e.g. Acme Corporation Inc." bind:value={item.billing_name} />
          <Input label="Billing Email" type="email" placeholder="billing@company.com" bind:value={item.billing_email} />
          <Input label="Tax / VAT / EIN ID" placeholder="e.g. US-12-3456789" bind:value={item.tax_id} />
          <div class="ws-full-row">
            <Textarea label="Billing Address" rows={3} placeholder="Street, City, State, Postal Code, Country" bind:value={item.billing_address} />
          </div>
          <Select label="Visual Style" options={STYLE_OPTIONS} searchable={false} bind:value={item.ui_style} />
          <Select label="Color Theme" options={THEME_OPTIONS} searchable={false} bind:value={item.ui_theme} />
          <Select label="Font Family" options={FONT_OPTIONS} searchable={false} bind:value={item.ui_font} />
        </div>
      {/if}

      <div class="ws-form-actions">
        <Button variant="outlined" onclick={cancel}>Cancel</Button>
        <Button variant="contained" onclick={save}>{item.tenant_id ? 'Save Changes' : 'Create Workspace'}</Button>
      </div>
    </div>
  {/snippet}
</CrudView>

<Modal bind:open={createOpen} title="Create Workspace" size="small">
  <form onsubmit={handleCreateWorkspace} class="create-ws-form">
    <Input label="Workspace Name *" placeholder="e.g. Acme Corp Operations" required bind:value={newName} />
    <div class="modal-actions">
      <Button variant="outlined" onclick={() => (createOpen = false)}>Cancel</Button>
      <Button type="submit" variant="contained" disabled={creating}>
        {creating ? 'Creating...' : 'Create Workspace'}
      </Button>
    </div>
  </form>
</Modal>

<style>
  .create-ws-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .ws-name {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
  }

  .active-pill {
    font-size: 0.7rem;
    font-weight: 600;
    padding: 0.15rem 0.45rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--t-success) 16%, transparent);
    color: var(--t-text-success);
  }

  .status-pill,
  .plan-pill {
    display: inline-block;
    font-size: 0.75rem;
    font-weight: 600;
    padding: 0.2rem 0.55rem;
    border-radius: 999px;
    text-transform: capitalize;
  }

  .status-active {
    background: color-mix(in srgb, var(--t-success) 14%, transparent);
    color: var(--t-text-success);
  }

  .status-locked {
    background: color-mix(in srgb, var(--t-warning) 18%, transparent);
    color: var(--t-text-warning);
  }

  .status-archived {
    background: color-mix(in srgb, var(--t-text) 10%, transparent);
    color: var(--t-text-hint);
  }

  .plan-pill {
    background: color-mix(in srgb, var(--t-primary) 12%, transparent);
    color: var(--t-primary);
  }

  .ws-form-card {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .ws-edit-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .ws-edit-head h3,
  .ws-form-card h3 {
    margin: 0;
  }

  .ws-muted {
    margin: 0.25rem 0 0;
    font-size: 0.85rem;
    color: var(--t-text-hint);
  }

  .ws-status-btns {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .ws-form-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 1rem;
  }

  .ws-full-row {
    grid-column: 1 / -1;
  }

  .ws-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--t-border);
  }
</style>
