<script lang="ts">
  import { onMount } from 'svelte';
  import QRCode from 'qrcode';
  import { Modal, Input, Button, iconClass } from 'svelte-multistyle-ui';
  import { api, type PasskeyInfo, type SessionInfo } from '$lib/api';
  import { isPasskeySupported, registerPasskey } from '$lib/passkey';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  let sessions = $state<SessionInfo[]>([]);
  let passkeys = $state<PasskeyInfo[]>([]);
  let tenantName = $state('');
  let curPw = $state('');
  let newPw = $state('');

  // Add 2FA Device Modal
  let add2faOpen = $state(false);
  let add2faMethod = $state<'choose' | 'totp' | 'passkey'>('choose');
  let mfaSecret = $state<{ secret: string; otpauth_url: string } | null>(null);
  let mfaQrDataUrl = $state('');
  let totpName = $state('');
  let mfaCode = $state('');
  let recovery = $state<string[]>([]);
  let passkeyName = $state('');
  let addingPasskey = $state(false);

  // Disable TOTP Modal
  let disableTotpOpen = $state(false);
  let mfaDisablePw = $state('');
  let mfaDisableCode = $state('');

  const has2fa = $derived(Boolean(session.user?.mfa_enabled) || passkeys.length > 0);

  async function run<T>(fn: () => Promise<T>, ok?: string): Promise<T | undefined> {
    try {
      const r = await fn();
      if (ok) toast.success(ok);
      return r;
    } catch (e: any) {
      toast.error(e.message || 'Operation failed');
    }
  }

  async function load() {
    const [sRes, pRes, tRes] = await Promise.all([
      run(api.listSessions),
      run(api.listPasskeys),
      api.currentTenant().catch(() => null),
    ]);
    sessions = sRes?.data ?? [];
    passkeys = pRes?.data ?? [];
    tenantName = tRes?.name ?? '';
  }
  onMount(load);

  async function changePassword(e: Event) {
    e.preventDefault();
    if (await run(() => api.changePassword(curPw, newPw), 'Password changed. Other sessions were signed out.')) {
      curPw = newPw = '';
      load();
    }
  }

  function openAdd2faModal() {
    add2faMethod = 'choose';
    mfaSecret = null;
    mfaQrDataUrl = '';
    totpName = '';
    mfaCode = '';
    passkeyName = '';
    add2faOpen = true;
  }

  async function chooseTotp() {
    add2faMethod = 'totp';
    const res = await run(api.mfaSetup);
    if (res) {
      mfaSecret = res;
      mfaQrDataUrl = await QRCode.toDataURL(res.otpauth_url, { width: 200, margin: 2 });
    }
  }

  async function enableMfa(e: Event) {
    e.preventDefault();
    const label = totpName.trim();
    if (!label) {
      toast.error('Please enter a name for this authenticator device.');
      return;
    }
    const r = await run(() => api.mfaEnable(mfaCode, label), 'Authenticator app enabled.');
    if (r) {
      recovery = r.recovery_codes;
      mfaSecret = null;
      mfaQrDataUrl = '';
      totpName = '';
      mfaCode = '';
      add2faOpen = false;
      await session.checkAuth();
      await load();
    }
  }

  async function disableMfa(e: Event) {
    e.preventDefault();
    if (await run(() => api.mfaDisable(mfaDisablePw, mfaDisableCode), 'Authenticator app removed.')) {
      mfaDisablePw = mfaDisableCode = '';
      disableTotpOpen = false;
      await session.checkAuth();
      await load();
    }
  }

  async function addPasskey(e: Event) {
    e.preventDefault();
    const label = passkeyName.trim();
    if (!label) {
      toast.error('Please enter a name for this passkey.');
      return;
    }
    addingPasskey = true;
    try {
      await registerPasskey(label);
      passkeyName = '';
      add2faOpen = false;
      toast.success('Passkey registered.');
      await load();
    } catch (err: any) {
      toast.error(err.message || 'Passkey registration failed.');
    } finally {
      addingPasskey = false;
    }
  }
</script>

<div class="page">
  <header class="page-head">
    <div>
      <h2>{session.user?.email}</h2>
      <p class="muted">
        {session.user?.roles.map((r) => r.name).join(', ')}{tenantName ? ` · ${tenantName}` : ''}
        {#if !session.user?.email_verified}
          &middot; <button type="button" class="link" onclick={() => run(api.requestVerification, 'Verification email sent.')}>{t('profile.verifyEmail')}</button>
        {/if}
      </p>
    </div>
  </header>

  <section class="panel">
    <h3>{t('auth.newPassword')}</h3>
    <form onsubmit={changePassword} class="pw-form">
      <Input type="password" placeholder="Current password" autocomplete="current-password" required bind:value={curPw} />
      <Input type="password" placeholder="New password (min 8 chars)" autocomplete="new-password" minlength={8} required bind:value={newPw} />
      <Button type="submit" variant="contained">{t('common.save')}</Button>
    </form>
  </section>

  <section class="panel">
    <div class="head">
      <div>
        <div class="title-row">
          <h3>{t('profile.mfa')}</h3>
          <span class="status-pill" class:on={has2fa}>{has2fa ? t('profile.mfaOn') : t('profile.mfaOff')}</span>
        </div>
        <p class="muted">Registered second-factor devices used after password sign-in.</p>
      </div>
      <Button variant="contained" onclick={openAdd2faModal}>
        Add <i class={iconClass} aria-hidden="true">add</i>
      </Button>
    </div>

    {#if recovery.length}
      <div class="recovery-box">
        <p><strong>{t('profile.recovery')}</strong></p>
        <pre class="codes">{recovery.join('\n')}</pre>
      </div>
    {/if}

    {#if !has2fa}
      <div class="empty-2fa">
        <i class="{iconClass} empty-icon" aria-hidden="true">verified_user</i>
        <p class="muted">No devices registered yet. Click Add to configure a Passkey or Authenticator App.</p>
      </div>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Method</th>
              <th>Device / Label</th>
              <th>Status / Last Used</th>
              <th class="right">Action</th>
            </tr>
          </thead>
          <tbody>
            {#if session.user?.mfa_enabled}
              <tr>
                <td>
                  <span class="method-cell">
                    <i class={iconClass} aria-hidden="true">qr_code_2</i>
                    TOTP Authenticator
                  </span>
                </td>
                <td><strong>{session.user?.totp_name || 'Authenticator App (QR)'}</strong></td>
                <td>Active</td>
                <td class="right">
                  <Button variant="outlined" size="sm" onclick={() => (disableTotpOpen = true)}>
                    {t('common.delete')}
                  </Button>
                </td>
              </tr>
            {/if}
            {#each passkeys as pk (pk.passkey_id)}
              <tr>
                <td>
                  <span class="method-cell">
                    <i class={iconClass} aria-hidden="true">passkey</i>
                    Passkey (WebAuthn)
                  </span>
                </td>
                <td><strong>{pk.name}</strong></td>
                <td>{pk.last_used_at ? new Date(pk.last_used_at).toLocaleString() : 'Never used'}</td>
                <td class="right">
                  <Button
                    variant="outlined"
                    size="sm"
                    onclick={async () => {
                      if (await run(() => api.deletePasskey(pk.passkey_id), 'Passkey removed.')) load();
                    }}
                  >
                    {t('common.delete')}
                  </Button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <section class="panel">
    <div class="head">
      <h3>{t('profile.sessions')}</h3>
      <Button variant="outlined" size="sm" onclick={async () => { await run(api.revokeOtherSessions); load(); }}>
        {t('profile.revokeOthers')}
      </Button>
    </div>
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Device</th>
            <th>IP Address</th>
            <th>Last Active</th>
            <th class="right">Action</th>
          </tr>
        </thead>
        <tbody>
          {#each sessions as s (s.session_id)}
            <tr>
              <td>{s.user_agent ?? '—'}{#if s.current} <strong>({t('profile.thisDevice')})</strong>{/if}</td>
              <td>{s.ip_address ?? '—'}</td>
              <td>{s.last_seen_at ? new Date(s.last_seen_at).toLocaleString() : '—'}</td>
              <td class="right">
                {#if !s.current}
                  <Button variant="outlined" size="sm" onclick={async () => { await run(() => api.revokeSession(s.session_id)); load(); }}>
                    {t('profile.revoke')}
                  </Button>
                {:else}
                  <span class="muted">—</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
</div>

<Modal bind:open={add2faOpen} title="Add 2FA Device" size="medium">
  {#if add2faMethod === 'choose'}
    <div class="choose-grid">
      <button type="button" class="choice-card" onclick={chooseTotp} disabled={Boolean(session.user?.mfa_enabled)}>
        <i class="{iconClass} choice-icon" aria-hidden="true">qr_code_2</i>
        <strong>Authenticator App (TOTP QR)</strong>
        <span>
          {session.user?.mfa_enabled ? 'Already configured on this account.' : 'Scan a QR code with Google Authenticator, Authy, or 1Password.'}
        </span>
      </button>
      <button type="button" class="choice-card" onclick={() => (add2faMethod = 'passkey')} disabled={!isPasskeySupported()}>
        <i class="{iconClass} choice-icon" aria-hidden="true">passkey</i>
        <strong>Passkey (WebAuthn)</strong>
        <span>
          {isPasskeySupported() ? 'Use Chrome Passkey, Windows Hello, Touch ID, or a security key.' : 'Not supported in this browser.'}
        </span>
      </button>
    </div>
  {:else if add2faMethod === 'totp'}
    <div class="modal-stack">
      {#if mfaSecret}
        <p class="muted">{t('profile.mfaScan')}</p>
        <div class="mfa-setup-grid">
          {#if mfaQrDataUrl}
            <div class="qr-box">
              <img src={mfaQrDataUrl} alt="Authenticator QR Code" width="200" height="200" />
            </div>
          {/if}
          <div class="mfa-manual">
            <span class="muted">Manual secret key:</span>
            <code class="secret">{mfaSecret.secret}</code>
            <form onsubmit={enableMfa} class="modal-stack">
              <Input label="Device / App Name *" placeholder="e.g. iPhone Google Authenticator" required bind:value={totpName} />
              <Input label="6-Digit Verification Code *" placeholder="123456" inputmode="numeric" required bind:value={mfaCode} />
              <div class="modal-actions">
                <Button type="button" variant="outlined" onclick={() => (add2faMethod = 'choose')}>Back</Button>
                <Button type="submit" variant="contained">Verify &amp; Enable</Button>
              </div>
            </form>
          </div>
        </div>
      {:else}
        <p class="muted">Generating authenticator setup…</p>
      {/if}
    </div>
  {:else}
    <form onsubmit={addPasskey} class="modal-stack">
      <p class="muted">Give this passkey a name, then approve the Chrome / Windows Hello prompt.</p>
      <Input label="Device Name *" placeholder="e.g. Chrome Windows Hello" required bind:value={passkeyName} />
      <div class="modal-actions">
        <Button type="button" variant="outlined" onclick={() => (add2faMethod = 'choose')}>Back</Button>
        <Button type="submit" variant="contained" disabled={addingPasskey}>
          {addingPasskey ? 'Waiting for device…' : 'Register Passkey'}
        </Button>
      </div>
    </form>
  {/if}
</Modal>

<Modal bind:open={disableTotpOpen} title="Remove Authenticator App" size="small">
  <form onsubmit={disableMfa} class="modal-stack">
    <p class="muted">Enter your password and a current 6-digit TOTP code to remove the authenticator app.</p>
    <Input type="password" label="Password *" required bind:value={mfaDisablePw} />
    <Input label="6-Digit Code *" placeholder="123456" inputmode="numeric" required bind:value={mfaDisableCode} />
    <div class="modal-actions">
      <Button type="button" variant="outlined" onclick={() => (disableTotpOpen = false)}>{t('common.cancel')}</Button>
      <Button type="submit" variant="contained">Remove</Button>
    </div>
  </form>
</Modal>

<style>
  .page { display: flex; flex-direction: column; gap: 1.25rem; }
  .page-head h2 { margin: 0; font-size: 1.5rem; }
  .muted { margin: 0.25rem 0 0; color: var(--t-text-hint); font-size: 0.9rem; }
  .panel {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    padding: 1.25rem 1.5rem;
    box-shadow: var(--t-shadow-xs);
  }
  .panel h3 { margin: 0; }
  .head { display: flex; justify-content: space-between; align-items: flex-start; gap: 1rem; flex-wrap: wrap; margin-bottom: 0.75rem; }
  .title-row { display: flex; align-items: center; gap: 0.6rem; }
  .status-pill {
    font-size: 0.74rem;
    font-weight: 600;
    padding: 0.16rem 0.55rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--t-text) 10%, transparent);
    color: var(--t-text-hint);
  }
  .status-pill.on {
    background: color-mix(in srgb, var(--t-success) 14%, transparent);
    color: var(--t-text-success);
  }
  .pw-form {
    margin-top: 0.75rem;
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: 0.75rem;
    align-items: end;
  }
  @media (max-width: 720px) {
    .pw-form { grid-template-columns: 1fr; }
  }
  .empty-2fa {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 0.65rem;
    padding: 1.5rem 1rem;
    border: 1px dashed var(--t-border);
    border-radius: 10px;
    background: var(--t-card-surface);
  }
  .empty-icon { font-size: 2rem; color: var(--t-text-hint); }
  .table-wrap { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: 0.7rem 0.5rem; border-bottom: 1px solid var(--t-border); font-size: 0.9rem; text-align: left; }
  th { font-size: 0.78rem; text-transform: uppercase; letter-spacing: 0.04em; color: var(--t-text-hint); }
  .right { text-align: right; }
  .method-cell { display: inline-flex; align-items: center; gap: 0.45rem; }
  .recovery-box {
    margin-bottom: 1rem;
    padding: 0.75rem;
    border-radius: 8px;
    background: color-mix(in srgb, var(--t-warning) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--t-warning) 30%, transparent);
  }
  .recovery-box p { margin: 0 0 0.4rem; }
  .choose-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 0.9rem;
  }
  .choice-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.4rem;
    padding: 1rem;
    border-radius: 10px;
    border: 1px solid var(--t-border);
    background: var(--t-card-surface);
    color: var(--t-text);
    text-align: left;
    cursor: pointer;
  }
  .choice-card:hover:not(:disabled) { border-color: var(--t-primary); }
  .choice-card:disabled { opacity: 0.5; cursor: not-allowed; }
  .choice-card span { font-size: 0.84rem; color: var(--t-text-hint); }
  .choice-icon { font-size: 1.75rem; color: var(--t-primary); }
  .modal-stack { display: flex; flex-direction: column; gap: 0.9rem; }
  .modal-actions { display: flex; justify-content: flex-end; gap: 0.6rem; padding-top: 0.5rem; border-top: 1px solid var(--t-border); }
  .mfa-setup-grid { display: flex; gap: 1.25rem; align-items: flex-start; flex-wrap: wrap; }
  .qr-box { padding: 0.5rem; background: #ffffff; border: 1px solid var(--t-border); border-radius: 10px; display: inline-flex; }
  .mfa-manual { flex: 1; min-width: 220px; display: flex; flex-direction: column; gap: 0.65rem; }
  button.link { border: none; background: none; color: var(--t-primary); padding: 0; cursor: pointer; }
  .secret, .codes {
    display: block;
    padding: 0.5rem;
    background: var(--t-surface-bg);
    border: 1px dashed var(--t-border);
    border-radius: 6px;
    word-break: break-all;
    margin: 0;
  }
</style>
