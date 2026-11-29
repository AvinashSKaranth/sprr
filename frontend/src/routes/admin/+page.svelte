<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Invite, type Member, type Module, type Perm, type Role } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  const ACTIONS = ['read', 'write', 'update', 'delete', 'approve', 'tenant', 'global'] as const;

  let modules = $state<Module[]>([]);
  let roles = $state<Role[]>([]);
  let members = $state<Member[]>([]);
  let invites = $state<Invite[]>([]);
  let selected = $state<Role | null>(null);
  let matrix = $state<Record<string, Perm>>({});
  let newRole = $state('');
  let inviteEmail = $state('');
  let inviteRoles = $state<number[]>([]);
  let inviteToken = $state('');

  const canEditRoles = $derived(session.can('roles', 'update'));
  const canManageUsers = $derived(session.can('users', 'write'));

  async function run<T>(fn: () => Promise<T>, ok?: string): Promise<T | undefined> {
    try {
      const r = await fn();
      if (ok) toast.success(ok);
      return r;
    } catch (e: any) {
      toast.error(e.message);
    }
  }

  async function load() {
    modules = (await run(api.listModules))?.data ?? [];
    roles = (await run(api.listRoles))?.data ?? [];
    members = (await run(api.listMembers))?.data ?? [];
    invites = (await run(api.listInvites))?.data ?? [];
    if (selected) pick(roles.find((r) => r.role_id === selected!.role_id) ?? null);
  }
  onMount(load);

  function pick(r: Role | null) {
    selected = r;
    matrix = r ? structuredClone($state.snapshot(r.permissions)) : {};
    for (const m of modules) matrix[m.module_key] ??= {};
  }

  async function saveMatrix() {
    if (selected && (await run(() => api.setRolePermissions(selected!.role_id, matrix), 'Permissions saved.'))) load();
  }

  async function addRole(e: Event) {
    e.preventDefault();
    const r = await run(() => api.createRole(newRole));
    if (r) {
      newRole = '';
      await load();
      pick(roles.find((x) => x.role_id === r.role_id) ?? null);
    }
  }

  async function toggleMemberRole(m: Member, roleId: number) {
    const ids = m.roles.map((r) => r.role_id);
    const next = ids.includes(roleId) ? ids.filter((i) => i !== roleId) : [...ids, roleId];
    if (await run(() => api.setMemberRoles(m.user_id, next))) load();
  }

  async function sendInvite(e: Event) {
    e.preventDefault();
    const r = await run(() => api.invite(inviteEmail, inviteRoles), `Invite sent to ${inviteEmail}.`);
    if (r) {
      inviteToken = r.token ?? ''; // only returned in development
      inviteEmail = '';
      load();
    }
  }
</script>

<div class="page">
  <section class="panel">
    <h3>{t('admin.roles')}</h3>
    <div class="roles">
      <ul>
        {#each roles as r (r.role_id)}
          <li>
            <button class:active={selected?.role_id === r.role_id} onclick={() => pick(r)}>
              {r.name} <small>({r.member_count}){r.is_system ? ` · ${t('admin.system')}` : ''}</small>
            </button>
          </li>
        {/each}
      </ul>
      {#if canEditRoles}
        <form onsubmit={addRole} class="row">
          <input placeholder={t('admin.newRole')} required bind:value={newRole} />
          <button class="primary">{t('common.create')}</button>
        </form>
      {/if}
    </div>

    {#if selected}
      <table class="matrix">
        <thead>
          <tr><th></th>{#each ACTIONS as a (a)}<th>{a}</th>{/each}</tr>
        </thead>
        <tbody>
          {#each modules as m (m.module_key)}
            <tr>
              <td>{m.name}</td>
              {#each ACTIONS as a (a)}
                <td>
                  <input
                    type="checkbox"
                    aria-label="{m.name} {a}"
                    bind:checked={matrix[m.module_key][a]}
                    disabled={!canEditRoles || (a === 'global' && !session.user?.is_superadmin)}
                  />
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
      {#if canEditRoles}
        <div class="row">
          <button class="primary" onclick={saveMatrix}>{t('common.save')}</button>
          {#if !selected.is_system}
            <button class="danger" onclick={async () => { if (await run(() => api.deleteRole(selected!.role_id))) { pick(null); load(); } }}>{t('common.delete')}</button>
          {/if}
        </div>
      {/if}
    {/if}
  </section>

  <section class="panel">
    <h3>{t('admin.members')}</h3>
    <table>
      <tbody>
        {#each members as m (m.user_id)}
          <tr>
            <td>{m.email}{#if m.mfa_enabled} 🔐{/if}</td>
            <td>
              {#each roles as r (r.role_id)}
                <label class="chip">
                  <input
                    type="checkbox"
                    checked={m.roles.some((x) => x.role_id === r.role_id)}
                    disabled={!canManageUsers}
                    onchange={() => toggleMemberRole(m, r.role_id)}
                  />
                  {r.name}
                </label>
              {/each}
            </td>
            <td>
              {#if canManageUsers && m.user_id !== session.user?.user_id}
                <button class="danger" onclick={async () => { if (await run(() => api.removeMember(m.user_id))) load(); }}>{t('common.delete')}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  {#if canManageUsers}
    <section class="panel">
      <h3>{t('admin.invites')}</h3>
      <form onsubmit={sendInvite} class="row">
        <input type="email" placeholder="email@example.com" required bind:value={inviteEmail} />
        <select multiple bind:value={inviteRoles}>
          {#each roles as r (r.role_id)}<option value={r.role_id}>{r.name}</option>{/each}
        </select>
        <button class="primary">{t('admin.invite')}</button>
      </form>
      {#if inviteToken}
        <p class="muted">Dev only: <code>/accept-invite?token={inviteToken}</code></p>
      {/if}
      <table>
        <tbody>
          {#each invites.filter((i) => !i.accepted_at) as i (i.invite_id)}
            <tr>
              <td>{i.email}</td>
              <td>{i.expires_at ? new Date(i.expires_at).toLocaleDateString() : ''}</td>
              <td><button onclick={async () => { if (await run(() => api.revokeInvite(i.invite_id))) load(); }}>{t('profile.revoke')}</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 1rem; }
  .muted { color: var(--t-foreground-muted); }
  .panel {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: 10px;
    padding: 1rem 1.25rem;
    overflow-x: auto;
  }
  .roles ul { list-style: none; display: flex; flex-wrap: wrap; gap: 0.4rem; padding: 0; margin: 0 0 0.5rem; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; margin: 0.5rem 0; }
  input:not([type='checkbox']), select {
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-background);
    color: var(--t-foreground);
  }
  button {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-surface);
    color: var(--t-foreground);
    cursor: pointer;
  }
  button.active, button.primary { background: var(--t-primary); color: var(--t-primary-foreground); border-color: var(--t-primary); }
  button.danger { color: var(--t-danger); border-color: var(--t-danger); }
  table { width: 100%; border-collapse: collapse; margin-top: 0.5rem; }
  th, td { padding: 0.4rem; border-top: 1px solid var(--t-border); font-size: 0.9rem; text-align: left; }
  .matrix td:not(:first-child), .matrix th { text-align: center; }
  .chip { display: inline-flex; align-items: center; gap: 0.2rem; margin-right: 0.6rem; }
</style>
