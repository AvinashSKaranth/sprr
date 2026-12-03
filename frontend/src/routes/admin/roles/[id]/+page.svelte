<script lang="ts">
  import { onMount } from 'svelte';
  import { Input, Button, Checkbox } from 'svelte-multistyle-ui';
  import { api, type Module, type Perm, type Role } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { page, goto } from '$lib/router/index.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  const ACTIONS = ['read', 'write', 'update', 'delete', 'approve', 'tenant', 'global'] as const;

  let role = $state<Role | null>(null);
  let modules = $state<Module[]>([]);
  let matrix = $state<Record<string, Perm>>({});
  let roleName = $state('');
  let roleDescription = $state('');
  let loading = $state(true);
  let saving = $state(false);

  const canEditRoles = $derived(session.can('roles', 'update'));
  const roleId = $derived(Number(page.params.id));

  async function load() {
    if (!Number.isFinite(roleId) || roleId <= 0) {
      loading = false;
      return;
    }
    loading = true;
    try {
      const [mRes, rRes] = await Promise.all([api.listModules(), api.getRole(roleId)]);
      modules = mRes.data ?? [];
      role = rRes;
      roleName = rRes.name;
      roleDescription = rRes.description ?? '';
      const next: Record<string, Perm> = structuredClone(rRes.permissions ?? {});
      for (const m of modules) next[m.module_key] ??= {};
      matrix = next;
    } catch (e: any) {
      toast.error(e.message || 'Failed to load role.');
      role = null;
    } finally {
      loading = false;
    }
  }

  onMount(load);

  async function saveAll() {
    if (!role) return;
    saving = true;
    try {
      if (!role.is_system && (roleName.trim() !== role.name || roleDescription.trim() !== (role.description ?? ''))) {
        await api.updateRole(role.role_id, {
          name: roleName.trim(),
          description: roleDescription.trim(),
        });
      }
      await api.setRolePermissions(role.role_id, matrix);
      toast.success('Role and permissions saved.');
      await load();
    } catch (e: any) {
      toast.error(e.message || 'Failed to save role.');
    } finally {
      saving = false;
    }
  }

  async function removeRole() {
    if (!role || role.is_system) return;
    try {
      await api.deleteRole(role.role_id);
      toast.success(`Role '${role.name}' deleted.`);
      goto('/admin?tab=roles');
    } catch (e: any) {
      toast.error(e.message || 'Failed to delete role.');
    }
  }
</script>

<div class="role-editor-page">
  <div class="breadcrumb">
    <a href="/admin?tab=roles" class="back-link">← Back to Team &amp; Roles</a>
  </div>

  {#if loading}
    <section class="panel"><p class="muted">Loading role…</p></section>
  {:else if !role}
    <section class="panel"><p class="muted">Role not found.</p></section>
  {:else}
    <section class="panel">
      <div class="role-head">
        <div>
          <h2>{role.name}</h2>
          <p class="muted">
            {role.is_system ? 'System Role' : 'Custom Role'} · {role.member_count} {role.member_count === 1 ? 'member' : 'members'}
          </p>
        </div>
        <div class="head-actions">
          {#if canEditRoles && !role.is_system}
            <Button variant="outlined" onclick={removeRole}>{t('common.delete')}</Button>
          {/if}
          {#if canEditRoles}
            <Button variant="contained" disabled={saving} onclick={saveAll}>
              {saving ? 'Saving…' : t('common.save')}
            </Button>
          {/if}
        </div>
      </div>

      {#if !role.is_system && canEditRoles}
        <div class="meta-grid">
          <Input label="Role Name *" bind:value={roleName} />
          <Input label="Description" bind:value={roleDescription} />
        </div>
      {:else if role.description}
        <p class="desc">{role.description}</p>
      {/if}
    </section>

    <section class="panel">
      <h3>Module Permission Matrix</h3>
      <p class="muted">Configure read, write, update, delete, approve, and scope (tenant/global) access.</p>

      <div class="table-wrap">
        <table class="matrix">
          <thead>
            <tr>
              <th>Module</th>
              {#each ACTIONS as a (a)}
                <th>{a}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each modules as m (m.module_key)}
              <tr>
                <td>
                  <strong>{m.name}</strong>
                  {#if m.description}
                    <div class="mod-desc">{m.description}</div>
                  {/if}
                </td>
                {#each ACTIONS as a (a)}
                  <td class="center">
                    <Checkbox
                      aria-label="{m.name} {a}"
                      checked={Boolean(matrix[m.module_key]?.[a])}
                      disabled={!canEditRoles || (a === 'global' && !session.user?.is_superadmin)}
                      onchange={(e: any) => {
                        matrix[m.module_key] = {
                          ...matrix[m.module_key],
                          [a]: Boolean(e.currentTarget?.checked ?? !matrix[m.module_key]?.[a]),
                        };
                      }}
                    />
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
</div>

<style>
  .role-editor-page {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .back-link {
    color: var(--t-primary);
    text-decoration: none;
    font-weight: 500;
    font-size: 0.9rem;
  }

  .back-link:hover {
    text-decoration: underline;
  }

  .panel {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    padding: 1.25rem 1.5rem;
    box-shadow: var(--t-shadow-xs);
  }

  .role-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .role-head h2,
  .panel h3 {
    margin: 0;
  }

  .head-actions {
    display: flex;
    gap: 0.6rem;
  }

  .muted {
    margin: 0.25rem 0 0;
    color: var(--t-text-hint);
    font-size: 0.875rem;
  }

  .desc {
    margin: 0.75rem 0 0;
    font-size: 0.92rem;
  }

  .meta-grid {
    margin-top: 1rem;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 1rem;
  }

  .table-wrap {
    margin-top: 1rem;
    overflow-x: auto;
  }

  table.matrix {
    width: 100%;
    border-collapse: collapse;
  }

  .matrix th,
  .matrix td {
    padding: 0.65rem 0.5rem;
    border-bottom: 1px solid var(--t-border);
    font-size: 0.9rem;
    text-align: left;
  }

  .matrix th:not(:first-child),
  .matrix td.center {
    text-align: center;
  }

  .matrix th {
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--t-text-hint);
  }

  .mod-desc {
    font-size: 0.78rem;
    color: var(--t-text-hint);
  }
</style>
