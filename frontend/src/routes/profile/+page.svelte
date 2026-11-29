<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiKey, type Role, type SessionInfo } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  let sessions = $state<SessionInfo[]>([]);
  let keys = $state<ApiKey[]>([]);
  let roles = $state<Role[]>([]);
  let curPw = $state('');
  let newPw = $state('');
  let mfaSecret = $state<{ secret: string; otpauth_url: string } | null>(null);
  let mfaCode = $state('');
  let mfaDisablePw = $state('');
  let recovery = $state<string[]>([]);
  let keyName = $state('');
  let keyRole = $state<number | null>(null);
  let newKey = $state('');

  const canKeys = $derived(session.can('api_keys'));

  /** Runs an action, toasts its error, returns its result (or undefined). */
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
    sessions = (await run(api.listSessions))?.data ?? [];
    if (canKeys) {
      keys = (await run(api.listApiKeys))?.data ?? [];
      roles = (await run(api.listRoles))?.data ?? [];
    }
  }
  onMount(load);

  async function changePassword(e: Event) {
    e.preventDefault();
    if (await run(() => api.changePassword(curPw, newPw), 'Password changed. Other sessions were signed out.')) {
      curPw = newPw = '';
      load();
    }
  }

  async function enableMfa(e: Event) {
    e.preventDefault();
    const r = await run(() => api.mfaEnable(mfaCode));
    if (r) {
      recovery = r.recovery_codes;
      mfaSecret = null;
      mfaCode = '';
      session.checkAuth();
    }
  }

  async function disableMfa(e: Event) {
    e.preventDefault();
    if (await run(() => api.mfaDisable(mfaDisablePw, mfaCode), 'Two-factor disabled.')) {
      mfaDisablePw = mfaCode = '';
      session.checkAuth();
    }
  }

  async function createKey(e: Event) {
    e.preventDefault();
    if (keyRole == null) return;
    const r = await run(() => api.createApiKey(keyName, keyRole!));
    if (r) {
      newKey = r.key;
      keyName = '';
      load();
    }
  }
</script>

<div class="page">
  <h2>{session.user?.email}</h2>
  <p class="muted">
    {session.user?.roles.map((r) => r.name).join(', ')} · {session.user?.tenant_id}
    {#if !session.user?.email_verified}
      · <button class="link" onclick={() => run(api.requestVerification, 'Verification email sent.')}>{t('profile.verifyEmail')}</button>
    {/if}
  </p>

  <section class="panel">
    <h3>{t('auth.newPassword')}</h3>
    <form onsubmit={changePassword} class="row">
      <input type="password" placeholder="Current password" autocomplete="current-password" required bind:value={curPw} />
      <input type="password" placeholder="New password" autocomplete="new-password" minlength="8" required bind:value={newPw} />
      <button class="primary">{t('common.save')}</button>
    </form>
  </section>

  <section class="panel">
    <h3>{t('profile.mfa')}: {session.user?.mfa_enabled ? t('profile.mfaOn') : t('profile.mfaOff')}</h3>
    {#if recovery.length}
      <p>{t('profile.recovery')}</p>
      <pre class="codes">{recovery.join('\n')}</pre>
    {/if}
    {#if session.user?.mfa_enabled}
      <form onsubmit={disableMfa} class="row">
        <input type="password" placeholder="Password" required bind:value={mfaDisablePw} />
        <input placeholder="123456" inputmode="numeric" required bind:value={mfaCode} />
        <button class="danger">{t('common.delete')}</button>
      </form>
    {:else if mfaSecret}
      <p>{t('profile.mfaScan')}</p>
      <code class="secret">{mfaSecret.secret}</code>
      <p><a href={mfaSecret.otpauth_url}>otpauth://</a></p>
      <form onsubmit={enableMfa} class="row">
        <input placeholder="123456" inputmode="numeric" autocomplete="one-time-code" required bind:value={mfaCode} />
        <button class="primary">{t('common.save')}</button>
      </form>
    {:else}
      <button class="primary" onclick={async () => (mfaSecret = (await run(api.mfaSetup)) ?? null)}>{t('profile.mfaSetup')}</button>
    {/if}
  </section>

  <section class="panel">
    <div class="head">
      <h3>{t('profile.sessions')}</h3>
      <button onclick={async () => { await run(api.revokeOtherSessions); load(); }}>{t('profile.revokeOthers')}</button>
    </div>
    <table>
      <tbody>
        {#each sessions as s (s.session_id)}
          <tr>
            <td>{s.user_agent ?? '—'}{#if s.current} <strong>({t('profile.thisDevice')})</strong>{/if}</td>
            <td>{s.ip_address ?? ''}</td>
            <td>{s.last_seen_at ? new Date(s.last_seen_at).toLocaleString() : ''}</td>
            <td>
              {#if !s.current}
                <button onclick={async () => { await run(() => api.revokeSession(s.session_id)); load(); }}>{t('profile.revoke')}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  {#if canKeys}
    <section class="panel">
      <h3>{t('profile.apiKeys')}</h3>
      {#if newKey}
        <p>{t('profile.keyOnce')}</p>
        <code class="secret">{newKey}</code>
      {/if}
      <form onsubmit={createKey} class="row">
        <input placeholder="Name" required bind:value={keyName} />
        <select required bind:value={keyRole}>
          {#each roles as r (r.role_id)}<option value={r.role_id}>{r.name}</option>{/each}
        </select>
        <button class="primary">{t('common.create')}</button>
      </form>
      <table>
        <tbody>
          {#each keys as k (k.api_key_id)}
            <tr class:revoked={k.revoked_at}>
              <td>{k.name}</td>
              <td><code>{k.key_prefix}…</code></td>
              <td>{k.role_name}</td>
              <td>{k.last_used_at ? new Date(k.last_used_at).toLocaleString() : '—'}</td>
              <td>
                {#if !k.revoked_at}
                  <button onclick={async () => { await run(() => api.revokeApiKey(k.api_key_id)); load(); }}>{t('profile.revoke')}</button>
                {/if}
              </td>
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
  }
  .head { display: flex; justify-content: space-between; align-items: center; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; margin: 0.5rem 0; }
  input, select {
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
  button.primary { background: var(--t-primary); color: var(--t-primary-foreground); border-color: var(--t-primary); }
  button.danger { color: var(--t-danger); border-color: var(--t-danger); }
  button.link { border: none; background: none; color: var(--t-primary); padding: 0; }
  table { width: 100%; border-collapse: collapse; margin-top: 0.5rem; }
  td { padding: 0.4rem; border-top: 1px solid var(--t-border); font-size: 0.9rem; }
  tr.revoked { opacity: 0.5; }
  .secret, .codes {
    display: block;
    padding: 0.5rem;
    background: var(--t-background);
    border: 1px dashed var(--t-border);
    border-radius: 6px;
    word-break: break-all;
  }
</style>
