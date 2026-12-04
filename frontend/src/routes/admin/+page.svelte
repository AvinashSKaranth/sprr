<script lang="ts">
  import { onMount } from 'svelte';
  import { Tabs, Modal, Input, Button, Checkbox } from 'svelte-multistyle-ui';
  import { api, type Invite, type Member, type Role } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { page } from '$lib/router/index.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  const initialTab = page.query.tab === 'roles' ? 'roles' : page.query.tab === 'invites' ? 'invites' : 'users';
  let activeTab = $state(initialTab);
  let roles = $state<Role[]>([]);
  let members = $state<Member[]>([]);
  let invites = $state<Invite[]>([]);
  let tenantName = $state<string>('');
  let loading = $state(true);

  // Edit Member Roles modal
  let roleModalOpen = $state(false);
  let editingMember = $state<Member | null>(null);
  let memberRoleDraft = $state<number[]>([]);
  let savingMemberRoles = $state(false);

  // Create Role modal
  let createRoleOpen = $state(false);
  let newRole = $state('');
  let newRoleDesc = $state('');

  // Invite form
  let inviteEmail = $state('');
  let inviteRoles = $state<number[]>([]);
  let inviteToken = $state('');

  const canEditRoles = $derived(session.can('roles', 'update'));
  const canManageUsers = $derived(session.can('users', 'write'));

  const tabItems = $derived([
    { id: 'users', label: 'Members' },
    ...(canManageUsers ? [{ id: 'invites', label: 'Invites' }] : []),
    { id: 'roles', label: 'Roles' },
  ]);

  async function run<T>(fn: () => Promise<T>, ok?: string): Promise<T | undefined> {
    try {
      const r = await fn();
      if (ok) toast.success(ok);
      return r;
    } catch (e: any) {
      toast.error(e.message || 'Operation failed');
      return undefined;
    }
  }

  async function load() {
    loading = true;
    try {
      const [rRes, mRes, iRes, tRes] = await Promise.all([
        run(api.listRoles),
        run(api.listMembers),
        canManageUsers ? run(api.listInvites) : Promise.resolve(undefined),
        api.currentTenant().catch(() => null),
      ]);
      roles = rRes?.data ?? [];
      members = mRes?.data ?? [];
      invites = iRes?.data ?? [];
      tenantName = tRes?.name ?? session.user?.tenant_id ?? '';
    } finally {
      loading = false;
    }
  }

  onMount(load);

  function openMemberRolesModal(m: Member) {
    editingMember = m;
    memberRoleDraft = m.roles.map((r) => r.role_id);
    roleModalOpen = true;
  }

  function toggleDraftRole(roleId: number) {
    memberRoleDraft = memberRoleDraft.includes(roleId)
      ? memberRoleDraft.filter((id) => id !== roleId)
      : [...memberRoleDraft, roleId];
  }

  async function saveMemberRoles() {
    if (!editingMember) return;
    savingMemberRoles = true;
    try {
      if (await run(() => api.setMemberRoles(editingMember!.user_id, memberRoleDraft), 'Member roles updated.')) {
        roleModalOpen = false;
        editingMember = null;
        await load();
      }
    } finally {
      savingMemberRoles = false;
    }
  }

  async function addRole(e: Event) {
    e.preventDefault();
    const name = newRole.trim();
    if (!name) return;
    const r = await run(() => api.createRole(name, newRoleDesc.trim() || undefined), `Role '${name}' created.`);
    if (r) {
      newRole = '';
      newRoleDesc = '';
      createRoleOpen = false;
      await load();
    }
  }

  function toggleInviteRole(roleId: number) {
    inviteRoles = inviteRoles.includes(roleId)
      ? inviteRoles.filter((id) => id !== roleId)
      : [...inviteRoles, roleId];
  }

  async function sendInvite(e: Event) {
    e.preventDefault();
    const email = inviteEmail.trim();
    if (!email) return;
    const r = await run(() => api.invite(email, inviteRoles), `Invite sent to ${email}.`);
    if (r) {
      inviteToken = r.token ?? '';
      inviteEmail = '';
      inviteRoles = [];
      await load();
    }
  }

  function roleNamesFor(ids: number[]): string {
    return ids
      .map((id) => roles.find((r) => r.role_id === id)?.name ?? `#${id}`)
      .join(', ');
  }
</script>

<div class="admin-page">
  <header class="page-head">
    <div>
      <h2>Team &amp; Roles</h2>
      <p class="subtitle">
        Workspace: <strong>{tenantName || 'Workspace'}</strong>
      </p>
    </div>
  </header>

  <Tabs tabs={tabItems} bind:active={activeTab} />

  {#if activeTab === 'users'}
    <section class="panel">
      <div class="section-head">
        <div>
          <h3>{t('admin.members')} ({members.length})</h3>
          <p class="muted">View workspace members and their assigned roles.</p>
        </div>
      </div>

      {#if loading}
        <p class="muted">Loading members…</p>
      {:else if members.length === 0}
        <p class="muted">No members in this workspace.</p>
      {:else}
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Member</th>
                <th>Assigned Roles</th>
                <th class="right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each members as m (m.user_id)}
                <tr>
                  <td>
                    <div class="member-cell">
                      <strong>{m.email}</strong>
                      <div class="badges">
                        {#if m.mfa_enabled}
                          <span class="tag ok">MFA</span>
                        {/if}
                        {#if m.email_verified}
                          <span class="tag">Verified</span>
                        {/if}
                        {#if m.user_id === session.user?.user_id}
                          <span class="tag self">You</span>
                        {/if}
                      </div>
                    </div>
                  </td>
                  <td>
                    <div class="role-badges">
                      {#if m.roles.length === 0}
                        <span class="muted">No roles assigned</span>
                      {:else}
                        {#each m.roles as r (r.role_id)}
                          <span class="role-badge">{r.name}</span>
                        {/each}
                      {/if}
                    </div>
                  </td>
                  <td class="right">
                    <div class="row-actions">
                      {#if canManageUsers}
                        <Button variant="outlined" size="sm" onclick={() => openMemberRolesModal(m)}>
                          Edit Roles
                        </Button>
                      {/if}
                      {#if canManageUsers && m.user_id !== session.user?.user_id}
                        <Button
                          variant="outlined"
                          size="sm"
                          onclick={async () => {
                            if (await run(() => api.removeMember(m.user_id), 'Member removed.')) load();
                          }}
                        >
                          {t('common.delete')}
                        </Button>
                      {/if}
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {:else if activeTab === 'invites' && canManageUsers}
    <section class="panel">
      <div class="section-head">
        <div>
          <h3>{t('admin.invites')}</h3>
          <p class="muted">Invite teammates via email and pre-assign their workspace roles.</p>
        </div>
        <div class="tenant-target-badge">
          <span>Inviting to:</span>
          <strong>{tenantName || 'Workspace'}</strong>
        </div>
      </div>

      <form onsubmit={sendInvite} class="invite-form">
        <div class="invite-fields">
          <Input
            type="email"
            label="Invitee Email *"
            placeholder="teammate@company.com"
            required
            bind:value={inviteEmail}
          />
          <div class="invite-roles-box">
            <span class="field-label">Assign Roles</span>
            <div class="role-checks">
              {#each roles as r (r.role_id)}
                <label class="role-pill" class:checked={inviteRoles.includes(r.role_id)}>
                  <Checkbox
                    checked={inviteRoles.includes(r.role_id)}
                    onchange={() => toggleInviteRole(r.role_id)}
                  />
                  <span>{r.name}</span>
                </label>
              {/each}
            </div>
          </div>
        </div>
        <div class="invite-actions">
          <Button type="submit" variant="contained">
            {t('admin.invite')} to {tenantName || 'Workspace'}
          </Button>
        </div>
      </form>

      {#if inviteToken}
        <div class="dev-token">
          Dev invite link: <code>/accept-invite?token={inviteToken}</code>
        </div>
      {/if}

      {#if invites.filter((i) => !i.accepted_at).length > 0}
        <div class="table-wrap pending-wrap">
          <h4>Pending Invites</h4>
          <table>
            <thead>
              <tr>
                <th>Email</th>
                <th>Roles</th>
                <th>Expires</th>
                <th class="right">Action</th>
              </tr>
            </thead>
            <tbody>
              {#each invites.filter((i) => !i.accepted_at) as inv (inv.invite_id)}
                <tr>
                  <td><strong>{inv.email}</strong></td>
                  <td>{roleNamesFor(inv.role_ids) || 'Member'}</td>
                  <td>{inv.expires_at ? new Date(inv.expires_at).toLocaleDateString() : '—'}</td>
                  <td class="right">
                    <Button
                      variant="outlined"
                      size="sm"
                      onclick={async () => {
                        if (await run(() => api.revokeInvite(inv.invite_id), 'Invite revoked.')) load();
                      }}
                    >
                      {t('profile.revoke')}
                    </Button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {:else}
    <section class="panel">
      <div class="section-head">
        <div>
          <h3>Workspace Roles ({roles.length})</h3>
          <p class="muted">Click any role to open the Role Editor and configure its module permissions.</p>
        </div>
        {#if canEditRoles}
          <Button variant="contained" onclick={() => (createRoleOpen = true)}>+ New Role</Button>
        {/if}
      </div>

      <div class="roles-grid">
        {#each roles as r (r.role_id)}
          <a href="/admin/roles/{r.role_id}" class="role-card">
            <div class="role-card-head">
              <strong>{r.name}</strong>
              {#if r.is_system}
                <span class="tag">System</span>
              {:else}
                <span class="tag custom">Custom</span>
              {/if}
            </div>
            <p class="role-desc">{r.description || 'No description provided.'}</p>
            <div class="role-card-foot">
              <span>{r.member_count} {r.member_count === 1 ? 'member' : 'members'}</span>
              <span class="edit-link">Edit Permissions →</span>
            </div>
          </a>
        {/each}
      </div>
    </section>
  {/if}
</div>

<Modal bind:open={roleModalOpen} title={editingMember ? `Assign Roles — ${editingMember.email}` : 'Assign Roles'} size="small">
  <div class="modal-body">
    <p class="muted">Select the roles for this member in <strong>{tenantName || 'Workspace'}</strong>.</p>
    <div class="modal-roles">
      {#each roles as r (r.role_id)}
        <label class="role-pill" class:checked={memberRoleDraft.includes(r.role_id)}>
          <Checkbox
            checked={memberRoleDraft.includes(r.role_id)}
            onchange={() => toggleDraftRole(r.role_id)}
          />
          <span>{r.name}</span>
        </label>
      {/each}
    </div>
    <div class="modal-actions">
      <Button variant="outlined" onclick={() => (roleModalOpen = false)}>{t('common.cancel')}</Button>
      <Button variant="contained" disabled={savingMemberRoles} onclick={saveMemberRoles}>
        {savingMemberRoles ? 'Saving…' : 'Save Roles'}
      </Button>
    </div>
  </div>
</Modal>

<Modal bind:open={createRoleOpen} title="Create Custom Role" size="small">
  <form onsubmit={addRole} class="modal-body">
    <Input label="Role Name *" placeholder="e.g. Auditor" required bind:value={newRole} />
    <Input label="Description" placeholder="Optional description" bind:value={newRoleDesc} />
    <div class="modal-actions">
      <Button type="button" variant="outlined" onclick={() => (createRoleOpen = false)}>{t('common.cancel')}</Button>
      <Button type="submit" variant="contained">{t('common.create')}</Button>
    </div>
  </form>
</Modal>

<style>
  .admin-page {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .page-head h2 {
    margin: 0;
    font-size: 1.5rem;
  }

  .subtitle {
    margin: 0.25rem 0 0;
    color: var(--t-text-hint);
    font-size: 0.9rem;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .panel {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    padding: 1.25rem 1.5rem;
    box-shadow: var(--t-shadow-xs);
  }

  .section-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
    margin-bottom: 1rem;
  }

  .section-head h3,
  .panel h3,
  .panel h4 {
    margin: 0;
  }

  .muted {
    margin: 0.25rem 0 0;
    color: var(--t-text-hint);
    font-size: 0.875rem;
  }

  .tenant-target-badge {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.45rem 0.75rem;
    border-radius: 8px;
    background: color-mix(in srgb, var(--t-primary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--t-primary) 24%, transparent);
    font-size: 0.85rem;
  }

  .table-wrap {
    overflow-x: auto;
  }

  .pending-wrap {
    margin-top: 1.25rem;
    padding-top: 1rem;
    border-top: 1px solid var(--t-border);
  }

  .pending-wrap h4 {
    margin-bottom: 0.5rem;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.75rem 0.5rem;
    border-bottom: 1px solid var(--t-border);
    text-align: left;
    font-size: 0.9rem;
    vertical-align: middle;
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

  .row-actions {
    display: inline-flex;
    gap: 0.45rem;
    justify-content: flex-end;
  }

  .member-cell {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .badges,
  .role-badges {
    display: flex;
    gap: 0.35rem;
    flex-wrap: wrap;
  }

  .tag,
  .role-badge {
    font-size: 0.72rem;
    font-weight: 600;
    padding: 0.16rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--t-text) 8%, transparent);
    color: var(--t-text);
  }

  .tag {
    color: var(--t-text-hint);
  }

  .role-badge {
    background: color-mix(in srgb, var(--t-primary) 10%, transparent);
    color: var(--t-primary);
  }

  .tag.ok {
    background: color-mix(in srgb, var(--t-success) 14%, transparent);
    color: var(--t-text-success);
  }

  .tag.self,
  .tag.custom {
    background: color-mix(in srgb, var(--t-primary) 12%, transparent);
    color: var(--t-primary);
  }

  .role-checks,
  .modal-roles {
    display: flex;
    flex-wrap: wrap;
    gap: 0.45rem;
  }

  .role-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.25rem 0.6rem;
    border: 1px solid var(--t-border);
    border-radius: 999px;
    font-size: 0.82rem;
    cursor: pointer;
    background: var(--t-card-surface);
  }

  .role-pill.checked {
    border-color: color-mix(in srgb, var(--t-primary) 45%, transparent);
    background: color-mix(in srgb, var(--t-primary) 8%, transparent);
  }

  .invite-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .invite-fields {
    display: grid;
    grid-template-columns: minmax(240px, 340px) 1fr;
    gap: 1rem;
    align-items: start;
  }

  @media (max-width: 760px) {
    .invite-fields {
      grid-template-columns: 1fr;
    }
  }

  .invite-roles-box {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 600;
    color: var(--t-text-hint);
  }

  .invite-actions {
    display: flex;
    justify-content: flex-end;
  }

  .dev-token {
    margin-top: 0.75rem;
    padding: 0.6rem 0.75rem;
    border-radius: 8px;
    background: var(--t-card-surface);
    border: 1px dashed var(--t-border);
    font-size: 0.85rem;
  }

  .roles-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 1rem;
  }

  .role-card {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 1rem 1.1rem;
    border: 1px solid var(--t-border);
    border-radius: 10px;
    background: var(--t-card-surface);
    text-decoration: none;
    color: inherit;
    transition: border-color 0.15s ease, transform 0.15s ease, box-shadow 0.15s ease;
  }

  .role-card:hover {
    border-color: var(--t-primary);
    box-shadow: var(--t-shadow-sm);
    transform: translateY(-1px);
  }

  .role-card-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
  }

  .role-desc {
    margin: 0;
    font-size: 0.85rem;
    color: var(--t-text-hint);
    flex: 1;
  }

  .role-card-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.8rem;
    color: var(--t-text-hint);
    padding-top: 0.5rem;
    border-top: 1px solid var(--t-border);
  }

  .edit-link {
    color: var(--t-primary);
    font-weight: 600;
  }

  .modal-body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--t-border);
  }
</style>
