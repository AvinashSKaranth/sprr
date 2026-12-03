<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type AuthProviderInfo } from '../api';
  import { isPasskeySupported, verifyPasskeyMfa } from '../passkey';
  import { t } from '../i18n.svelte';
  import { session } from '../session.svelte';
  import { Card, Alert, iconClass } from 'svelte-multistyle-ui';

  let { initialMode = 'login' }: { initialMode?: 'login' | 'register' } = $props();

  let mode = $state<'login' | 'register' | 'magic' | 'mfa' | 'forgot'>('login');
  $effect(() => {
    mode = initialMode;
  });
  let mfaToken = $state('');
  let mfaMethods = $state<string[]>(['totp']);
  let mfaCode = $state('');
  let email = $state('');
  let password = $state('');
  let magicCode = $state('');
  let magicSent = $state(false);
  let tenantName = $state('');
  let errorMsg = $state('');
  let infoMsg = $state('');
  let isSubmitting = $state(false);
  let providers = $state<AuthProviderInfo[]>([]);
  let allowSelfRegistration = $state(true);

  const externalProviders = $derived(providers.filter((p) => p.kind === 'oauth' || p.kind === 'saml'));
  const magicEnabled = $derived(providers.some((p) => p.id === 'email_magic'));

  onMount(async () => {
    try {
      const res = await api.getAuthProviders();
      providers = res.providers;
      allowSelfRegistration = res.allow_self_registration ?? true;
      if (!allowSelfRegistration && mode === 'register') {
        mode = 'login';
      }
    } catch {
      providers = [{ id: 'email_password', name: 'Email & Password', kind: 'password' }];
    }
  });

  async function handleSubmit(e: Event) {
    e.preventDefault();
    errorMsg = '';
    infoMsg = '';
    isSubmitting = true;

    try {
      if (mode === 'login') {
        const res = await api.login(email, password);
        if (res.mfa_required && res.mfa_token) {
          mfaToken = res.mfa_token;
          mfaMethods = res.mfa_methods ?? ['totp'];
          mode = 'mfa';
        } else if (res.user) {
          session.setUser(res.user);
        }
      } else if (mode === 'mfa') {
        session.setUser((await api.verifyMfa(mfaToken, mfaCode)).user);
      } else if (mode === 'forgot') {
        infoMsg = (await api.forgotPassword(email)).message;
      } else if (mode === 'register') {
        session.setUser((await api.register(email, password, tenantName || undefined)).user);
      } else if (mode === 'magic') {
        if (!magicSent) {
          const res = await api.requestMagicLink(email);
          magicSent = true;
          infoMsg = res.message;
        } else {
          session.setUser((await api.verifyMagicCode(email, magicCode)).user);
        }
      }
    } catch (err: any) {
      errorMsg = err.message || 'Operation failed';
    } finally {
      isSubmitting = false;
    }
  }

  async function handlePasskeyMfa() {
    errorMsg = '';
    infoMsg = '';
    isSubmitting = true;
    try {
      const res = await verifyPasskeyMfa(mfaToken);
      session.setUser(res.user);
    } catch (err: any) {
      errorMsg = err.message || 'Passkey verification failed.';
    } finally {
      isSubmitting = false;
    }
  }
</script>

<div class="auth-container">
  <Card>
    <div class="auth-box">
      <div class="auth-tabs">
        <button
          type="button"
          class="tab-btn"
          class:active={mode === 'login'}
          onclick={() => { mode = 'login'; errorMsg = ''; infoMsg = ''; }}
        >
          {t('auth.signIn')}
        </button>
        {#if allowSelfRegistration}
          <button
            type="button"
            class="tab-btn"
            class:active={mode === 'register'}
            onclick={() => { mode = 'register'; errorMsg = ''; infoMsg = ''; }}
          >
            {t('auth.register')}
          </button>
        {/if}
        {#if magicEnabled}
          <button
            type="button"
            class="tab-btn"
            class:active={mode === 'magic'}
            onclick={() => { mode = 'magic'; magicSent = false; errorMsg = ''; infoMsg = ''; }}
          >
            {t('auth.emailCode')}
          </button>
        {/if}
      </div>

      {#if errorMsg}
        <div style="margin-bottom: 1rem;">
          <Alert variant="danger" title="Authentication Error">
            {errorMsg}
          </Alert>
        </div>
      {/if}

      {#if infoMsg}
        <div style="margin-bottom: 1rem;">
          <Alert variant="info" title="Check Your Email">
            {infoMsg}
          </Alert>
        </div>
      {/if}

      <form onsubmit={handleSubmit} class="auth-form">
        {#if mode === 'mfa'}
          {#if mfaMethods.includes('totp')}
            <div class="form-group">
              <label for="auth-mfa">{t('auth.mfaCode')}</label>
              <input id="auth-mfa" type="text" inputmode="numeric" autocomplete="one-time-code" required class="native-input" bind:value={mfaCode} />
            </div>
          {:else}
            <p class="mfa-hint">Verify your identity with your registered passkey to complete sign-in.</p>
          {/if}
        {:else}
        <div class="form-group">
          <label for="auth-email">Email Address</label>
          <input
            id="auth-email"
            type="email"
            required
            placeholder="alice@acme.com"
            class="native-input"
            bind:value={email}
          />
        </div>

        {/if}
        {#if mode === 'login' || mode === 'register'}
          <div class="form-group">
            <label for="auth-password">Password</label>
            <input
              id="auth-password"
              type="password"
              required
              minlength="6"
              placeholder="••••••••"
              class="native-input"
              bind:value={password}
            />
          </div>
        {:else if mode === 'magic' && magicSent}
          <div class="form-group">
            <label for="auth-magic-code">6-Digit Sign-In Code</label>
            <input
              id="auth-magic-code"
              type="text"
              required
              placeholder="123456"
              class="native-input"
              bind:value={magicCode}
            />
          </div>
        {/if}

        {#if mode === 'register'}
          <div class="form-group">
            <label for="auth-tenant-name">Workspace Name (Optional)</label>
            <input
              id="auth-tenant-name"
              type="text"
              placeholder="e.g. Acme Corporation"
              class="native-input"
              bind:value={tenantName}
            />
          </div>
        {/if}

        {#if !(mode === 'mfa' && !mfaMethods.includes('totp'))}
          <div style="margin-top: 1.5rem;">
            <button type="submit" class="submit-btn" disabled={isSubmitting}>
              {#if isSubmitting}
                Processing...
              {:else if mode === 'login' || mode === 'mfa'}
                {t('auth.signIn')}
              {:else if mode === 'forgot'}
                {t('auth.sendReset')}
              {:else if mode === 'register'}
                Register Workspace
              {:else if magicSent}
                Verify Code &amp; Sign In
              {:else}
                Send Sign-In Code
              {/if}
            </button>
          </div>
        {/if}
      </form>
      {#if mode === 'mfa' && mfaMethods.includes('passkey') && isPasskeySupported()}
        <button type="button" class="passkey-btn" disabled={isSubmitting} onclick={handlePasskeyMfa}>
          <i class={iconClass} aria-hidden="true">passkey</i>
          <span>Verify with Passkey</span>
        </button>
      {/if}
      {#if mode === 'login'}
        <button type="button" class="link-btn" onclick={() => { mode = 'forgot'; errorMsg = ''; infoMsg = ''; }}>{t('auth.forgot')}</button>
      {/if}

      {#if externalProviders.length > 0}
        <div class="oauth-divider"><span>or continue with</span></div>
        <div class="oauth-grid">
          {#each externalProviders as provider (provider.id)}
            <a href={`/api/auth/oauth/${provider.id}`} class="oauth-btn">
              {provider.name}
            </a>
          {/each}
        </div>
      {/if}
    </div>
  </Card>
</div>

<style>
  .passkey-btn {
    width: 100%;
    margin-top: 0.65rem;
    padding: 0.65rem 1rem;
    border-radius: 8px;
    border: 1px solid var(--t-border);
    background: var(--t-card-surface);
    color: var(--t-text);
    font-weight: 600;
    font-size: 0.92rem;
    cursor: pointer;
  }
  .passkey-btn:hover {
    border-color: var(--t-primary);
  }
  .link-btn {
    background: none;
    border: none;
    color: var(--t-primary);
    cursor: pointer;
    margin-top: 0.75rem;
    padding: 0;
  }
  .auth-container {
    max-width: 440px;
    margin: 3rem auto;
    width: 100%;
  }
  .auth-box {
    padding: 1.5rem;
  }
  .auth-tabs {
    display: flex;
    border-bottom: 1px solid var(--t-border, #ddd);
    margin-bottom: 1.5rem;
  }
  .tab-btn {
    flex: 1;
    padding: 0.75rem;
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    cursor: pointer;
    font-size: 0.95rem;
    font-weight: 600;
    color: var(--t-text, #666);
  }
  .tab-btn.active {
    color: var(--t-primary, #0066cc);
    border-bottom-color: var(--t-primary, #0066cc);
  }
  .auth-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .form-group {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .form-group label {
    font-size: 0.875rem;
    font-weight: 500;
    color: var(--t-text, #333);
  }
  .native-input {
    padding: 0.6rem 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.95rem;
  }
  .submit-btn {
    width: 100%;
    padding: 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: none;
    background: var(--t-primary, #0066cc);
    color: var(--t-text-on-primary, #ffffff);
    font-size: 1rem;
    font-weight: 600;
    cursor: pointer;
  }
  .submit-btn:disabled {
    opacity: 0.7;
    cursor: not-allowed;
  }
  .oauth-divider {
    display: flex;
    align-items: center;
    text-align: center;
    margin: 1.25rem 0 0.85rem;
    color: var(--t-text-hint, #64748b);
    font-size: 0.8rem;
  }
  .oauth-divider::before,
  .oauth-divider::after {
    content: '';
    flex: 1;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
  }
  .oauth-divider span {
    padding: 0 0.6rem;
  }
  .oauth-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 0.5rem;
  }
  .oauth-btn {
    display: inline-flex;
    justify-content: center;
    align-items: center;
    padding: 0.55rem 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #cbd5e1);
    background: var(--t-surface-bg, #f8fafc);
    color: var(--t-text, #0f172a);
    text-decoration: none;
    font-size: 0.875rem;
    font-weight: 600;
  }
</style>
