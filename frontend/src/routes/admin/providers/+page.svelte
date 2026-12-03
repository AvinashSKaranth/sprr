<script lang="ts">
  import { onMount } from 'svelte';
  import { Input, Select, Textarea, Button, Checkbox, Tabs, Modal, iconClass } from 'svelte-multistyle-ui';
  import { api, type AuthProviderRecord } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { toast } from '$lib/toast.svelte';

  const PRESETS: Record<
    string,
    { provider_id: string; name: string; auth_url: string; token_url: string; userinfo_url: string; scopes: string }
  > = {
    google: {
      provider_id: 'google',
      name: 'Google',
      auth_url: 'https://accounts.google.com/o/oauth2/v2/auth',
      token_url: 'https://oauth2.googleapis.com/token',
      userinfo_url: 'https://openidconnect.googleapis.com/v1/userinfo',
      scopes: 'openid email profile',
    },
    microsoft: {
      provider_id: 'microsoft',
      name: 'Microsoft',
      auth_url: 'https://login.microsoftonline.com/common/oauth2/v2.0/authorize',
      token_url: 'https://login.microsoftonline.com/common/oauth2/v2.0/token',
      userinfo_url: 'https://graph.microsoft.com/oidc/userinfo',
      scopes: 'openid email profile',
    },
    apple: {
      provider_id: 'apple',
      name: 'Apple',
      auth_url: 'https://appleid.apple.com/auth/authorize',
      token_url: 'https://appleid.apple.com/auth/token',
      userinfo_url: '',
      scopes: 'name email',
    },
    okta: {
      provider_id: 'okta',
      name: 'Okta',
      auth_url: 'https://<your-domain>.okta.com/oauth2/default/v1/authorize',
      token_url: 'https://<your-domain>.okta.com/oauth2/default/v1/token',
      userinfo_url: 'https://<your-domain>.okta.com/oauth2/default/v1/userinfo',
      scopes: 'openid email profile',
    },
    oidc: {
      provider_id: 'oidc',
      name: 'Enterprise OIDC',
      auth_url: '',
      token_url: '',
      userinfo_url: '',
      scopes: 'openid email profile',
    },
    oauth: {
      provider_id: 'oauth',
      name: 'Custom OAuth2',
      auth_url: '',
      token_url: '',
      userinfo_url: '',
      scopes: 'email',
    },
    saml: {
      provider_id: 'saml',
      name: 'SAML 2.0 SSO',
      auth_url: '',
      token_url: '',
      userinfo_url: '',
      scopes: '',
    },
  };

  const KIND_OPTIONS = [
    { value: 'google', label: 'Google' },
    { value: 'microsoft', label: 'Microsoft Entra ID' },
    { value: 'apple', label: 'Apple Sign In' },
    { value: 'okta', label: 'Okta' },
    { value: 'oidc', label: 'Generic OIDC' },
    { value: 'oauth', label: 'Generic OAuth 2.0' },
    { value: 'saml', label: 'SAML 2.0' },
  ];

  let providers = $state<AuthProviderRecord[]>([]);
  let allowSelfRegistration = $state(true);
  let loading = $state(true);
  let saving = $state(false);

  let kind = $state('google');
  let providerId = $state('google');
  let name = $state('Google');
  let enabled = $state(true);
  let clientId = $state('');
  let clientSecret = $state('');
  let authUrl = $state(PRESETS.google.auth_url);
  let tokenUrl = $state(PRESETS.google.token_url);
  let userinfoUrl = $state(PRESETS.google.userinfo_url);
  let scopes = $state(PRESETS.google.scopes);
  let samlSsoUrl = $state('');
  let samlEntityId = $state('');
  let samlCertPem = $state('');

  const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost:5173';
  const callbackUrl = $derived(`${origin}/api/auth/oauth/${providerId || '<provider_id>'}/callback`);

  function applyPreset(nextKind: string) {
    kind = nextKind;
    const p = PRESETS[nextKind];
    if (!p) return;
    providerId = p.provider_id;
    name = p.name;
    authUrl = p.auth_url;
    tokenUrl = p.token_url;
    userinfoUrl = p.userinfo_url;
    scopes = p.scopes;
  }

  async function load() {
    loading = true;
    try {
      const [pRes, sRes] = await Promise.all([api.adminListProviders(), api.adminGetSettings()]);
      providers = pRes.data ?? [];
      allowSelfRegistration = sRes.allow_self_registration;
    } catch (e: any) {
      toast.error(e.message || 'Failed to load identity providers.');
    } finally {
      loading = false;
    }
  }

  async function toggleSelfRegistration() {
    const next = !allowSelfRegistration;
    try {
      const res = await api.adminUpdateSettings(next);
      allowSelfRegistration = res.allow_self_registration;
      toast.success(
        allowSelfRegistration
          ? 'Self-registration enabled. Users can create workspaces on /login.'
          : 'Self-registration disabled. New users require an invite.',
      );
    } catch (err: any) {
      toast.error(err.message || 'Failed to update registration setting.');
    }
  }

  onMount(load);

  async function saveProvider(e: Event) {
    e.preventDefault();
    saving = true;
    try {
      await api.adminUpsertProvider({
        provider_id: providerId.trim().toLowerCase(),
        name: name.trim(),
        kind,
        enabled,
        client_id: clientId.trim() || undefined,
        client_secret: clientSecret.trim() || undefined,
        auth_url: authUrl.trim() || undefined,
        token_url: tokenUrl.trim() || undefined,
        userinfo_url: userinfoUrl.trim() || undefined,
        scopes: scopes.trim() || undefined,
        saml_sso_url: samlSsoUrl.trim() || undefined,
        saml_entity_id: samlEntityId.trim() || undefined,
        saml_cert_pem: samlCertPem.trim() || undefined,
      });
      toast.success(`Saved provider '${name}'. It is now ${enabled ? 'visible on /login' : 'disabled'}.`);
      clientSecret = '';
      await load();
      providerModalOpen = false;
    } catch (err: any) {
      toast.error(err.message || 'Failed to save provider.');
    } finally {
      saving = false;
    }
  }

  let activeTab = $state<'providers' | 'settings'>('providers');
  let providerModalOpen = $state(false);
  let isEditing = $state(false);
  const tabItems = [
    { id: 'providers', label: 'Identity Providers' },
    { id: 'settings', label: 'Platform Settings' },
  ];

  function openNewProvider() {
    isEditing = false;
    applyPreset('google');
    clientId = '';
    clientSecret = '';
    samlSsoUrl = '';
    samlEntityId = '';
    samlCertPem = '';
    enabled = true;
    providerModalOpen = true;
  }

  function editExisting(p: AuthProviderRecord) {
    isEditing = true;
    kind = p.kind;
    providerId = p.provider_id;
    name = p.name;
    enabled = p.enabled;
    clientId = p.client_id ?? '';
    clientSecret = '';
    authUrl = p.auth_url ?? '';
    tokenUrl = p.token_url ?? '';
    userinfoUrl = p.userinfo_url ?? '';
    scopes = p.scopes ?? '';
    samlSsoUrl = p.saml_sso_url ?? '';
    samlEntityId = p.saml_entity_id ?? '';
    samlCertPem = '';
    providerModalOpen = true;
  }

  async function toggleEnabled(p: AuthProviderRecord) {
    try {
      await api.adminToggleProvider(p.provider_id, !p.enabled);
      toast.success(`${p.name} ${!p.enabled ? 'enabled' : 'disabled'}.`);
      await load();
      providerModalOpen = false;
    } catch (err: any) {
      toast.error(err.message || 'Failed to update provider.');
    }
  }

  async function remove(p: AuthProviderRecord) {
    try {
      await api.adminDeleteProvider(p.provider_id);
      toast.success(`Deleted ${p.name}.`);
      await load();
      providerModalOpen = false;
    } catch (err: any) {
      toast.error(err.message || 'Failed to delete provider.');
    }
  }
</script>

{#if !session.user?.is_superadmin}
  <section class="panel">
    <h2>Superadmin Required</h2>
    <p class="muted">Only superadmins can register external identity providers.</p>
  </section>
{:else}
  <div class="idp-page">
    <header class="page-head">
      <div>
        <h2>Platform &amp; Identity Providers</h2>
        <p class="subtitle">
          Manage external SSO providers and platform-wide registration policies.
        </p>
      </div>
      {#if activeTab === 'providers'}
        <Button variant="contained" onclick={openNewProvider}>
          <span>Add</span>
          <i class={iconClass} aria-hidden="true">add</i>
        </Button>
      {/if}
    </header>

    <Tabs tabs={tabItems} bind:active={activeTab} />

    {#if activeTab === 'settings'}
      <section class="panel">
        <div class="reg-setting-row">
          <div>
            <h3>Workspace Self-Registration</h3>
            <p class="subtitle">Allow new users to self-register and provision a workspace on <code>/login</code>.</p>
          </div>
          <label class="enable-check">
            <Checkbox checked={allowSelfRegistration} onchange={toggleSelfRegistration} />
            <span>{allowSelfRegistration ? 'Allowed' : 'Invite Only'}</span>
          </label>
        </div>
      </section>
    {:else}
      <section class="panel">
        <h3>Registered Providers ({providers.length})</h3>
        {#if loading}
          <p class="muted">Loading providers…</p>
        {:else if providers.length === 0}
          <p class="muted">No external identity providers registered yet. Only password sign-in is active.</p>
        {:else}
          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Name</th>
                  <th>Slug</th>
                  <th>Kind</th>
                  <th>Status</th>
                  <th class="right">Actions</th>
                </tr>
              </thead>
              <tbody>
                {#each providers as p (p.provider_id)}
                  <tr>
                    <td><strong>{p.name}</strong></td>
                    <td><code>{p.provider_id}</code></td>
                    <td><span class="kind-pill">{p.kind.toUpperCase()}</span></td>
                    <td>
                      <span class="status-pill" class:on={p.enabled}>{p.enabled ? 'Enabled' : 'Disabled'}</span>
                    </td>
                    <td class="right">
                      <div class="row-actions">
                        <Button variant="outlined" size="sm" onclick={() => editExisting(p)}>Edit</Button>
                        <Button variant="outlined" size="sm" onclick={() => toggleEnabled(p)}>
                          {p.enabled ? 'Disable' : 'Enable'}
                        </Button>
                        <Button variant="outlined" size="sm" onclick={() => remove(p)}>Delete</Button>
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </section>
    {/if}
  </div>

  <Modal bind:open={providerModalOpen} title={isEditing ? 'Edit Provider' : 'Add Provider'} size="large">
    <form onsubmit={saveProvider} class="idp-form">
      <div class="form-grid">
        <Select
          label="Provider Type"
          options={KIND_OPTIONS}
          searchable={false}
          value={kind}
          onchange={(v: string) => applyPreset(v)}
        />
        <Input label="Provider Slug *" placeholder="e.g. google, okta-prod" required bind:value={providerId} />
        <Input label="Display Name on /login *" placeholder="e.g. Google" required bind:value={name} />
      </div>

      <div class="callback-box">
        <span>Redirect / Callback URL:</span>
        <code>{callbackUrl}</code>
      </div>

      {#if kind === 'saml'}
        <div class="form-grid">
          <Input label="SAML SSO URL *" placeholder="https://idp.example.com/sso/saml" required bind:value={samlSsoUrl} />
          <Input label="IdP Entity ID *" placeholder="urn:example:idp" required bind:value={samlEntityId} />
          <div class="full-row">
            <Textarea label="IdP signing certificate (PEM)" rows={3} placeholder="-----BEGIN CERTIFICATE-----" bind:value={samlCertPem} />
          </div>
        </div>
      {:else}
        <div class="form-grid">
          <Input label="Client ID *" placeholder="OAuth / OIDC Client ID" required bind:value={clientId} />
          <Input label="Client Secret" type="password" placeholder="Encrypted at rest (leave blank to keep existing)" bind:value={clientSecret} />
          <Input label="Scopes" placeholder="openid email profile" bind:value={scopes} />
          <Input label="Authorization URL *" placeholder="https://..." required bind:value={authUrl} />
          <Input label="Token URL *" placeholder="https://..." required bind:value={tokenUrl} />
          <Input label="Userinfo URL" placeholder="https://..." bind:value={userinfoUrl} />
        </div>
      {/if}

      <div class="form-foot">
        <label class="enable-check">
          <Checkbox bind:checked={enabled} />
          <span>Enabled (show on /login)</span>
        </label>
        <div class="modal-actions">
          <Button variant="outlined" onclick={() => (providerModalOpen = false)}>Cancel</Button>
          <Button type="submit" variant="contained" disabled={saving}>
            {saving ? 'Saving…' : 'Save Provider'}
          </Button>
        </div>
      </div>
    </form>
  </Modal>
{/if}

<style>
  .idp-page {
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

  .modal-actions {
    display: flex;
    gap: 0.5rem;
  }

  .subtitle,
  .muted {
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

  .reg-setting-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .reg-setting-row h3 {
    margin: 0;
  }

  .panel h3 {
    margin: 0 0 1rem;
  }

  .idp-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .form-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 0.9rem;
  }

  .full-row {
    grid-column: 1 / -1;
  }

  .callback-box {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
    padding: 0.55rem 0.75rem;
    border-radius: 8px;
    background: var(--t-card-surface);
    border: 1px dashed var(--t-border);
    font-size: 0.85rem;
  }

  .form-foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.75rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--t-border);
  }

  .enable-check {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.9rem;
    cursor: pointer;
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

  .row-actions {
    display: inline-flex;
    gap: 0.4rem;
  }

  .kind-pill,
  .status-pill {
    font-size: 0.74rem;
    font-weight: 600;
    padding: 0.16rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--t-text) 10%, transparent);
    color: var(--t-text-hint);
  }

  .status-pill.on {
    background: color-mix(in srgb, var(--t-success) 14%, transparent);
    color: var(--t-text-success);
  }
</style>
