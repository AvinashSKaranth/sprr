<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Tenant } from '$lib/api';
  import { session } from '$lib/session.svelte';

  let tenants = $state<Tenant[]>([]);
  let isLoading = $state(true);
  let errorMsg = $state<string | null>(null);
  let successMsg = $state<string | null>(null);

  // New Tenant Form
  let newTenantId = $state('');
  let newTenantName = $state('');
  let isCreating = $state(false);

  async function fetchTenants() {
    if (!session.token) return;
    isLoading = true;
    errorMsg = null;
    try {
      const res = await api.listTenants(session.token);
      tenants = res.data || [];
    } catch (err: any) {
      errorMsg = err.message || 'Failed to fetch tenants.';
    } finally {
      isLoading = false;
    }
  }

  async function handleSwitchTenant(targetTenantId: string) {
    if (!session.token || targetTenantId === session.user?.tenant_id) return;
    errorMsg = null;
    successMsg = null;
    try {
      const res = await api.switchTenant(session.token, targetTenantId);
      if (session.user && res.token) {
        session.setSession(res.token, {
          ...session.user,
          tenant_id: res.tenant_id,
          role: res.role,
        });
      }
      successMsg = `Switched workspace context to '${targetTenantId}'.`;
      await session.checkAuth();
      await fetchTenants();
    } catch (err: any) {
      errorMsg = err.message || 'Failed to switch workspace context.';
    }
  }

  async function handleCreateTenant(e: SubmitEvent) {
    e.preventDefault();
    if (!session.token || !newTenantName.trim()) return;

    isCreating = true;
    errorMsg = null;
    successMsg = null;

    try {
      await api.createTenant(session.token, {
        tenant_id: newTenantId.trim() || undefined,
        name: newTenantName.trim(),
      });
      successMsg = `Workspace '${newTenantName}' created successfully.`;
      newTenantId = '';
      newTenantName = '';
      await fetchTenants();
    } catch (err: any) {
      errorMsg = err.message || 'Failed to create workspace.';
    } finally {
      isCreating = false;
    }
  }

  onMount(() => {
    fetchTenants();
  });
</script>

<div class="tenants-page">
  <div class="page-header">
    <div>
      <h2>Tenants & Workspaces</h2>
      <p class="subtitle">Multi-tenant row-level isolation management and workspace context switching.</p>
    </div>
  </div>

  {#if successMsg}
    <div class="alert success">{successMsg}</div>
  {/if}
  {#if errorMsg}
    <div class="alert danger">{errorMsg}</div>
  {/if}

  <div class="tenants-layout">
    <!-- Active Workspace Card & Creation Form -->
    <div class="sidebar-pane">
      <div class="panel">
        <h3>Active Context</h3>
        <div class="active-badge">
          <span class="dot"></span>
          <strong>{session.user?.tenant_id}</strong>
        </div>
        <p class="muted">Role: <code>{session.user?.role}</code></p>
      </div>

      <div class="panel">
        <h3>Create Workspace</h3>
        <form onsubmit={handleCreateTenant} class="create-form">
          <div class="form-group">
            <label for="tenant-name">Workspace Name *</label>
            <input
              id="tenant-name"
              type="text"
              bind:value={newTenantName}
              placeholder="e.g. Acme Corp Operations"
              required
            />
          </div>

          <div class="form-group">
            <label for="tenant-id">Workspace Slug / ID (Optional)</label>
            <input
              id="tenant-id"
              type="text"
              bind:value={newTenantId}
              placeholder="e.g. acme-ops (auto-generated if empty)"
            />
          </div>

          <button type="submit" class="submit-btn" disabled={isCreating}>
            {isCreating ? 'Provisioning...' : '+ Provision Workspace'}
          </button>
        </form>
      </div>
    </div>

    <!-- Tenants Table -->
    <div class="main-pane">
      <div class="panel">
        <div class="panel-header">
          <h3>Registered Workspaces</h3>
          <button class="refresh-btn" onclick={fetchTenants} disabled={isLoading}>
            {isLoading ? 'Refreshing...' : '🔄 Refresh'}
          </button>
        </div>

        {#if isLoading}
          <div class="loading">Loading workspaces...</div>
        {:else if tenants.length === 0}
          <div class="empty">No workspaces found.</div>
        {:else}
          <table class="tenants-table">
            <thead>
              <tr>
                <th>Workspace ID</th>
                <th>Name</th>
                <th>Status</th>
                <th>Action</th>
              </tr>
            </thead>
            <tbody>
              {#each tenants as t}
                <tr class:current={t.tenant_id === session.user?.tenant_id}>
                  <td><code>{t.tenant_id}</code></td>
                  <td><strong>{t.name}</strong></td>
                  <td><span class="status-tag active">{t.status}</span></td>
                  <td>
                    {#if t.tenant_id === session.user?.tenant_id}
                      <span class="active-label">Active</span>
                    {:else}
                      <button
                        class="switch-btn"
                        onclick={() => handleSwitchTenant(t.tenant_id)}
                      >
                        Switch To
                      </button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .tenants-page {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }

  .page-header h2 {
    font-size: 1.5rem;
    font-weight: 700;
  }

  .subtitle {
    color: var(--t-foreground-muted, #64748b);
    font-size: 0.9rem;
  }

  .tenants-layout {
    display: grid;
    grid-template-columns: 320px 1fr;
    gap: 1.5rem;
  }

  @media (max-width: 800px) {
    .tenants-layout {
      grid-template-columns: 1fr;
    }
  }

  .panel {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
    padding: 1.25rem;
    margin-bottom: 1.5rem;
  }

  .panel h3 {
    font-size: 1.1rem;
    margin-bottom: 0.75rem;
  }

  .panel-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
  }

  .active-badge {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 1.1rem;
    margin-bottom: 0.25rem;
  }

  .active-badge .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: #10b981;
  }

  .create-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .form-group label {
    display: block;
    font-size: 0.85rem;
    font-weight: 600;
    margin-bottom: 0.35rem;
  }

  .form-group input {
    width: 100%;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--t-border, #cbd5e1);
    border-radius: 6px;
    font-size: 0.9rem;
    box-sizing: border-box;
  }

  .submit-btn {
    padding: 0.65rem;
    background: var(--t-primary, #0284c7);
    color: #fff;
    border: none;
    border-radius: 6px;
    font-weight: 600;
    cursor: pointer;
  }

  .submit-btn:hover {
    opacity: 0.95;
  }

  .tenants-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }

  th, td {
    padding: 0.75rem 1rem;
    text-align: left;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
  }

  tr.current {
    background: rgba(2, 132, 199, 0.04);
  }

  .status-tag {
    font-size: 0.75rem;
    padding: 0.2rem 0.5rem;
    border-radius: 4px;
    background: #ecfdf5;
    color: #065f46;
    text-transform: uppercase;
    font-weight: 600;
  }

  .switch-btn {
    background: none;
    border: 1px solid var(--t-border, #cbd5e1);
    padding: 0.35rem 0.75rem;
    border-radius: 6px;
    font-size: 0.8rem;
    cursor: pointer;
    font-weight: 500;
  }

  .switch-btn:hover {
    background: rgba(0, 0, 0, 0.04);
    border-color: var(--t-primary, #0284c7);
    color: var(--t-primary, #0284c7);
  }

  .active-label {
    font-size: 0.8rem;
    font-weight: 700;
    color: #10b981;
  }

  .refresh-btn {
    background: none;
    border: 1px solid var(--t-border, #cbd5e1);
    padding: 0.35rem 0.75rem;
    border-radius: 6px;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .alert {
    padding: 0.75rem 1rem;
    border-radius: 6px;
    font-size: 0.9rem;
  }
  .alert.success { background: #ecfdf5; color: #065f46; border: 1px solid #a7f3d0; }
  .alert.danger { background: #fef2f2; color: #991b1b; border: 1px solid #fecaca; }
  .muted { font-size: 0.85rem; color: var(--t-foreground-muted, #64748b); }
</style>
