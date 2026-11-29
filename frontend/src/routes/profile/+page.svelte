<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type User } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { toast } from '$lib/toast.svelte';

  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let changingPw = $state(false);

  let members = $state<User[]>([]);
  let loadingMembers = $state(false);

  let inviteEmail = $state('');
  let inviteRole = $state('user');
  let inviting = $state(false);
  let lastInviteUrl = $state<string | null>(null);

  async function loadMembers() {
    if (!session.token) return;
    loadingMembers = true;
    try {
      const res = await api.listTenantMembers(session.token);
      members = res.data;
    } catch (e: any) {
      toast.error(e.message || 'Failed to load workspace members');
    } finally {
      loadingMembers = false;
    }
  }

  onMount(() => {
    loadMembers();
  });

  async function handleChangePassword(e: Event) {
    e.preventDefault();
    if (!session.token) return;
    if (newPassword.length < 6) {
      toast.warning('New password must be at least 6 characters.');
      return;
    }
    if (newPassword !== confirmPassword) {
      toast.warning('New password and confirmation do not match.');
      return;
    }

    changingPw = true;
    try {
      const res = await api.changePassword(session.token, currentPassword, newPassword);
      if (res.token && session.user) {
        session.setSession(res.token, session.user);
      }
      toast.success('Password updated successfully.');
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
    } catch (err: any) {
      toast.error(err.message || 'Failed to update password');
    } finally {
      changingPw = false;
    }
  }

  async function handleInvite(e: Event) {
    e.preventDefault();
    if (!session.token) return;
    if (!inviteEmail.trim() || !inviteEmail.includes('@')) {
      toast.warning('Provide a valid email address.');
      return;
    }

    inviting = true;
    lastInviteUrl = null;
    try {
      const res = await api.inviteTenantMember(session.token, {
        email: inviteEmail.trim(),
        role: inviteRole,
      });
      lastInviteUrl = res.accept_url;
      toast.success(`Invite created for ${inviteEmail.trim()} as ${inviteRole}`);
      inviteEmail = '';
      await loadMembers();
    } catch (err: any) {
      toast.error(err.message || 'Failed to invite member');
    } finally {
      inviting = false;
    }
  }
</script>

<section class="page-header">
  <div>
    <h1>Profile &amp; Workspace Security</h1>
    <p class="subtitle">Manage your account credentials, active tenant session, and workspace members.</p>
  </div>
</section>

<div class="profile-grid">
  <div class="card">
    <h2>Account &amp; Session</h2>
    <dl class="meta-list">
      <dt>Email</dt>
      <dd>{session.user?.email}</dd>
      <dt>Role</dt>
      <dd><code>{session.user?.role}</code></dd>
      <dt>Active Tenant</dt>
      <dd><code>{session.user?.tenant_id}</code></dd>
    </dl>
  </div>

  <div class="card">
    <h2>Change Password</h2>
    <form class="stack-form" onsubmit={handleChangePassword}>
      <label>
        <span>Current Password</span>
        <input type="password" bind:value={currentPassword} required />
      </label>
      <label>
        <span>New Password (min 6 chars)</span>
        <input type="password" bind:value={newPassword} minlength="6" required />
      </label>
      <label>
        <span>Confirm New Password</span>
        <input type="password" bind:value={confirmPassword} minlength="6" required />
      </label>
      <button type="submit" class="btn-primary" disabled={changingPw}>
        {changingPw ? 'Updating...' : 'Update Password'}
      </button>
    </form>
  </div>

  <div class="card full-width">
    <div class="card-head">
      <h2>Workspace Members ({members.length})</h2>
      <button type="button" class="btn-secondary" onclick={loadMembers} disabled={loadingMembers}>
        Refresh
      </button>
    </div>

    {#if session.user?.role === 'admin'}
      <form class="invite-row" onsubmit={handleInvite}>
        <input type="email" placeholder="teammate@example.com" bind:value={inviteEmail} required />
        <select bind:value={inviteRole}>
          <option value="user">user</option>
          <option value="viewer">viewer</option>
          <option value="admin">admin</option>
        </select>
        <button type="submit" class="btn-primary" disabled={inviting}>
          {inviting ? 'Creating Invite...' : 'Send Invite'}
        </button>
      </form>
      {#if lastInviteUrl}
        <p class="subtitle" style="margin-bottom: 1rem;">
          Share invite link: <code>{lastInviteUrl}</code>
        </p>
      {/if}
    {/if}

    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>ID</th>
            <th>Email</th>
            <th>Role</th>
            <th>Tenant</th>
          </tr>
        </thead>
        <tbody>
          {#each members as member (member.user_id)}
            <tr>
              <td>{member.user_id}</td>
              <td>{member.email}</td>
              <td><code>{member.role}</code></td>
              <td><code>{member.tenant_id}</code></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </div>
</div>

<style>
  .page-header {
    margin-bottom: 1.5rem;
  }

  .subtitle {
    color: var(--t-muted-foreground, #64748b);
    margin: 0.25rem 0 0;
  }

  .profile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 1.25rem;
  }

  .full-width {
    grid-column: 1 / -1;
  }

  .card {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: var(--t-radius, 10px);
    padding: 1.25rem;
  }

  .card h2 {
    margin: 0 0 1rem;
    font-size: 1.1rem;
  }

  .card-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
  }

  .card-head h2 {
    margin: 0;
  }

  .meta-list {
    display: grid;
    grid-template-columns: 120px 1fr;
    gap: 0.6rem 1rem;
    margin: 0;
  }

  .meta-list dt {
    color: var(--t-muted-foreground, #64748b);
    font-weight: 500;
  }

  .meta-list dd {
    margin: 0;
  }

  .stack-form {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .stack-form label {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    font-size: 0.875rem;
  }

  .invite-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    margin-bottom: 1rem;
  }

  .invite-row input,
  .invite-row select,
  .stack-form input {
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--t-border, #cbd5e1);
    border-radius: var(--t-radius, 6px);
    background: var(--t-background, #f8fafc);
    color: var(--t-foreground, #0f172a);
  }

  .btn-primary,
  .btn-secondary {
    padding: 0.5rem 0.9rem;
    border-radius: var(--t-radius, 6px);
    cursor: pointer;
    font-weight: 600;
    border: 1px solid transparent;
  }

  .btn-primary {
    background: var(--t-primary, #2563eb);
    color: #ffffff;
  }

  .btn-secondary {
    background: transparent;
    border-color: var(--t-border, #cbd5e1);
    color: var(--t-foreground, #0f172a);
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.875rem;
  }

  th,
  td {
    text-align: left;
    padding: 0.6rem 0.5rem;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
  }
</style>
