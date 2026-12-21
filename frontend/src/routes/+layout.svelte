<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { initMultistyleUI, iconClass } from 'svelte-multistyle-ui';
  import { api, type Workspace } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { page, accessFor, matchRoute } from '$lib/router/index.svelte';
  import { t, i18n, setLocale, LOCALES } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';
  import AuthModal from '$lib/components/AuthModal.svelte';
  import ToastContainer from '$lib/components/ToastContainer.svelte';
  import QueryableSelect, { type QueryableOption } from '$lib/components/QueryableSelect.svelte';

  let { children }: { children?: Snippet } = $props();

  // App-wide look: Material style, default (blue) theme, light mode.
  initMultistyleUI({ style: 'material', theme: 'default', mode: 'light' });

  let healthStatus = $state('checking');
  let workspaces = $state<Workspace[]>([]);
  let totalWorkspaces = $state(0);
  let currentWorkspace = $state<Workspace | null>(null);
  const switchableWorkspaces = $derived(workspaces.filter((w) => w.status !== 'archived'));
  const workspaceOptions = $derived<QueryableOption[]>(
    switchableWorkspaces.map((w) => ({
      value: w.tenant_id,
      label: w.name,
      hint: w.status === 'locked' ? 'Locked' : undefined,
    })),
  );
  const activeWorkspace = $derived(
    currentWorkspace ?? workspaces.find((w) => w.tenant_id === session.user?.tenant_id) ?? null,
  );
  const activeStyle = $derived(activeWorkspace?.ui_style || 'material');
  const activeTheme = $derived(activeWorkspace?.ui_theme || 'default');
  const activeFont = $derived(activeWorkspace?.ui_font || 'auto');

  $effect(() => {
    initMultistyleUI({ style: activeStyle, theme: activeTheme, mode: 'light', font: activeFont });
  });

  $effect(() => {
    if (session.isAuthenticated) {
      Promise.all([
        api.listTenants({ limit: 25 }).catch(() => null),
        api.currentTenant().catch(() => null),
      ]).then(([listRes, curRes]) => {
        workspaces = listRes?.data ?? [];
        totalWorkspaces = listRes?.total ?? listRes?.count ?? workspaces.length;
        currentWorkspace = (curRes as Workspace | null) ?? null;
      });
    } else {
      workspaces = [];
      totalWorkspaces = 0;
      currentWorkspace = null;
    }
  });

  async function queryWorkspaces(q: string): Promise<QueryableOption[]> {
    const res = await api.listTenants({ q: q.trim() || undefined, limit: 25 });
    return (res.data ?? [])
      .filter((w) => w.status !== 'archived')
      .map((w) => ({
        value: w.tenant_id,
        label: w.name,
        hint: w.status === 'locked' ? 'Locked' : undefined,
      }));
  }

  async function quickSwitchWorkspace(targetId: string) {
    if (!targetId || targetId === session.user?.tenant_id) return;
    try {
      await api.switchTenant(targetId);
      await session.checkAuth();
      window.location.reload();
    } catch (e: any) {
      toast.error(e.message || 'Failed to switch workspace.');
    }
  }
  const isMatched = $derived(!!matchRoute(page.path));
  const access = $derived(accessFor(page.path));
  const allowed = $derived(
    !isMatched || access === 'public' || (session.isAuthenticated && (access === 'auth' || session.can(access[0], access[1]))),
  );

  interface NavItem {
    href: string;
    icon: string;
    label: string;
    show: boolean;
  }
  const nav = $derived<NavItem[]>([
    { href: '/', icon: 'dashboard', label: t('nav.dashboard'), show: !!session.user?.is_superadmin },
    { href: '/tenants', icon: 'domain', label: t('nav.tenants'), show: !!session.user?.is_superadmin },
    // gen:crud nav
  ]);
  const visibleNav = $derived(nav.filter((n) => n.show));
  const isActive = (href: string) => (href === '/' ? page.path === '/' : page.path.startsWith(href));

  onMount(async () => {
    try {
      healthStatus = (await api.getHealth()).status;
    } catch {
      healthStatus = 'offline';
    }
  });
</script>

<div class="app-shell theme-{activeTheme}">
  <header class="topbar">
    <div class="topbar-left">
      <a href="/" class="logo">
        <i class="{iconClass} logo-mark">bolt</i>
        <span>SPRR</span>
      </a>
      {#if session.isAuthenticated}
        {#if totalWorkspaces > 1 || switchableWorkspaces.length > 1}
          <QueryableSelect
            compact
            ariaLabel="Switch workspace"
            placeholder="Select workspace..."
            searchPlaceholder="Search workspaces..."
            value={session.user?.tenant_id ?? ''}
            selectedLabel={activeWorkspace?.name || 'Workspace'}
            options={workspaceOptions}
            onQuery={queryWorkspaces}
            onSelect={(targetId) => quickSwitchWorkspace(targetId)}
          />
        {:else}
          <div class="topbar-workspace" title={activeWorkspace?.name || 'Workspace'}>
            <i class={iconClass} aria-hidden="true">apartment</i>
            <span>{activeWorkspace?.name || 'Workspace'}</span>
          </div>
        {/if}
      {/if}
    </div>
    <div class="topbar-right">
      <select aria-label={t('profile.language')} class="locale-select" value={i18n.locale} onchange={(e) => setLocale(e.currentTarget.value)}>
        {#each LOCALES as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
      </select>
      <span class="health" class:ok={healthStatus === 'ok'}>
        <span class="dot"></span>API {healthStatus}
      </span>
      {#if session.isAuthenticated}
        <a href="/settings" class="settings-link" class:active={page.path.startsWith('/settings')}>
          <i class={iconClass}>settings</i><span>Settings</span>
        </a>
        <span class="user">
          <i class={iconClass}>account_circle</i>
          <span class="email">{session.user?.email}</span>
        </span>
        <button type="button" class="logout" onclick={() => session.logout()}>
          <i class={iconClass}>logout</i>{t('nav.logout')}
        </button>
      {:else}
        <a href="/login" class="login-link">
          <i class={iconClass}>login</i>Sign In
        </a>
      {/if}
    </div>
  </header>

  <div class="body">
    {#if session.isAuthenticated && visibleNav.length > 0}
    <aside class="sidebar">
      <nav>
        {#each visibleNav as n (n.href)}
          <a href={n.href} class:active={isActive(n.href)}>
            <i class={iconClass}>{n.icon}</i>
            <span>{n.label}</span>
          </a>
        {/each}
      </nav>
      <div class="links">
        <a href="/docs" target="_blank" rel="noreferrer">API Docs</a>
        <a href="/openapi.json" target="_blank" rel="noreferrer">OpenAPI</a>
        <a href="/docs/report.html" target="_blank" rel="noreferrer">OQ Report</a>
      </div>
    </aside>
    {/if}

    <main class="content">
      {#if session.isLoading}
        <div class="gate"><p>{t('common.loading')}</p></div>
      {:else if !allowed && !session.isAuthenticated}
        <div class="gate">
          <h2>{t('auth.required')}</h2>
          <p>{t('auth.requiredBody', { path: page.path })}</p>
          <AuthModal />
        </div>
      {:else if !allowed}
        <div class="gate">
          <h2>403</h2>
          <p>{t('auth.forbidden')}</p>
        </div>
      {:else}
        {@render children?.()}
      {/if}
    </main>
  </div>
  <ToastContainer />
</div>

<style>
  :global(body) {
    margin: 0;
    font-family: var(--t-font, 'Roboto', system-ui, sans-serif);
    background: var(--t-surface-bg, #f8fafc);
    color: var(--t-text, #334155);
  }

  .app-shell.theme-default {
    --t-surface-bg: #f8fafc;
    --t-surface-dim: #f8fafc;
    --t-card-surface: #fbfcfd;
    --t-text: #334155;
    --t-text-hint: color-mix(in srgb, #334155 58%, transparent);
    --t-text-muted: var(--t-text-hint);
    --t-text-disabled: color-mix(in srgb, #334155 45%, transparent);
  }

  .app-shell {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    overflow-x: clip;
    font-family: var(--t-font, 'Roboto', system-ui, sans-serif);
    background: var(--t-surface-bg);
    color: var(--t-text);
  }

  .topbar {
    position: sticky;
    top: 0;
    z-index: 50;
    height: 56px;
    width: 100%;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0 1rem 0 1.25rem;
    background: var(--t-primary);
    color: var(--t-card-bg);
    box-shadow: var(--t-shadow-md);
  }

  .topbar-left {
    display: flex;
    align-items: center;
    gap: 1rem;
    min-width: 0;
  }

  .topbar-workspace {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.28rem 0.6rem;
    border-radius: 6px;
    background: color-mix(in srgb, var(--t-card-bg) 16%, transparent);
    font-size: 0.82rem;
    font-weight: 500;
  }
  .topbar-workspace i { font-size: 1rem; }

  .logo {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    color: inherit;
    text-decoration: none;
    font-size: 1.2rem;
    font-weight: 500;
    letter-spacing: 0.02em;
  }

  .topbar-right {
    display: flex;
    align-items: center;
    gap: 1rem;
    font-size: 0.875rem;
  }

  .locale-select {
    background: transparent;
    color: inherit;
    border: 1px solid color-mix(in srgb, var(--t-card-bg) 50%, transparent);
    border-radius: 4px;
    padding: 0.25rem 0.4rem;
    font: inherit;
  }
  .locale-select option { color: var(--t-text); }

  .health {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    text-transform: uppercase;
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.05em;
  }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--t-error); }
  .health.ok .dot { background: var(--t-success); }

  .user, .logout, .login-link, .settings-link { display: flex; align-items: center; gap: 0.35rem; }
  .settings-link {
    color: inherit;
    text-decoration: none;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    padding: 0.4rem 0.6rem;
    border-radius: 4px;
  }
  .settings-link:hover, .settings-link.active {
    background: color-mix(in srgb, var(--t-card-bg) 15%, transparent);
  }
  .login-link {
    color: inherit;
    text-decoration: none;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    padding: 0.4rem 0.7rem;
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--t-card-bg) 45%, transparent);
  }
  .login-link:hover { background: color-mix(in srgb, var(--t-card-bg) 15%, transparent); }
  .logout {
    background: transparent;
    color: inherit;
    border: none;
    font: inherit;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    padding: 0.4rem 0.6rem;
    border-radius: 4px;
    cursor: pointer;
  }
  .logout:hover { background: color-mix(in srgb, var(--t-card-bg) 15%, transparent); }

  .body { flex: 1; display: flex; min-height: 0; }

  .sidebar {
    width: 240px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--t-card-bg);
    border-right: 1px solid var(--t-border);
    position: sticky;
    top: 56px;
    height: calc(100vh - 56px);
    overflow-y: auto;
  }

  nav { display: flex; flex-direction: column; padding: 0.5rem; gap: 2px; }

  nav a {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    padding: 0.65rem 0.9rem;
    border-radius: 0 24px 24px 0;
    margin-left: -0.5rem;
    padding-left: 1.4rem;
    color: var(--t-text);
    text-decoration: none;
    font-size: 0.9rem;
    font-weight: 500;
  }
  nav a i { color: var(--t-text-hint); }
  nav a:hover { background: color-mix(in srgb, var(--t-text) 6%, transparent); }
  nav a.active { background: color-mix(in srgb, var(--t-primary) 12%, transparent); color: var(--t-primary); }
  nav a.active i { color: var(--t-primary); }

  .workspace {
    margin: auto 0.75rem 0.5rem;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    border-radius: 8px;
    background: var(--t-surface-bg);
    font-size: 0.75rem;
    font-family: monospace;
    color: var(--t-text-hint);
    overflow: hidden;
  }
  .workspace span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .workspace-switcher {
    margin: auto 0.75rem 0.5rem;
    padding: 0.55rem 0.65rem;
    border-radius: 8px;
    background: var(--t-surface-bg);
    border: 1px solid var(--t-border);
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .ws-label {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.72rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--t-text-hint);
  }
  .ws-select {
    width: 100%;
    padding: 0.35rem 0.45rem;
    border-radius: 6px;
    border: 1px solid var(--t-border);
    background: var(--t-surface);
    color: var(--t-text);
    font-size: 0.84rem;
    font-weight: 500;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
    padding: 0.75rem 1rem 1rem;
    border-top: 1px solid var(--t-border);
    font-size: 0.75rem;
  }
  .links a { color: var(--t-text-hint); text-decoration: none; }
  .links a:hover { color: var(--t-primary); }

  .content {
    flex: 1;
    min-width: 0;
    padding: 1.5rem 2rem;
    box-sizing: border-box;
  }

  .gate { text-align: center; padding: 3rem 1rem; max-width: 500px; margin: 2rem auto; }
  .gate p { color: var(--t-text-hint); margin-bottom: 1.5rem; }

  :global(.token-form) {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    max-width: 360px;
    margin: 3rem auto;
  }
  :global(.token-form input),
  :global(.token-form button) {
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-surface);
    color: var(--t-text);
  }

  @media (max-width: 800px) {
    .topbar { padding: 0 0.65rem; }
    .topbar-left { gap: 0.5rem; }
    .topbar-right { gap: 0.35rem; }
    .topbar-workspace, .health, .locale-select, .settings-link span, .email { display: none; }
    .settings-link, .logout { padding: 0.35rem; font-size: 0; }
    .settings-link i, .logout i { font-size: 1.25rem; }
    .sidebar { width: 56px; }
    nav a { margin-left: 0; padding: 0.65rem; justify-content: center; border-radius: 8px; }
    nav a span, .workspace, .links { display: none; }
    .content { padding: 1rem; }
  }
</style>
