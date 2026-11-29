<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { initMultistyleUI } from 'svelte-multistyle-ui';
  import { api } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { page, accessFor } from '$lib/router/index.svelte';
  import { t, i18n, setLocale, LOCALES } from '$lib/i18n.svelte';
  import StylePicker from '$lib/components/StylePicker.svelte';
  import ThemePicker from '$lib/components/ThemePicker.svelte';
  import AuthModal from '$lib/components/AuthModal.svelte';
  import ToastContainer from '$lib/components/ToastContainer.svelte';

  interface Props {
    children?: Snippet;
  }

  let { children }: Props = $props();

  let healthStatus = $state<string>('checking');
  const access = $derived(accessFor(page.path));
  const allowed = $derived(
    access === 'public' || (session.isAuthenticated && (access === 'auth' || session.can(access[0], access[1]))),
  );

  onMount(async () => {
    // 1. Initialize Multistyle UI
    const style = (localStorage.getItem('sprr_style') as any) || 'material';
    const theme = (localStorage.getItem('sprr_theme') as any) || 'ocean';
    const mode = (localStorage.getItem('sprr_mode') as any) || 'light';

    if (mode === 'dark') {
      document.documentElement.classList.add('dark');
    }

    initMultistyleUI({ style, theme, mode });

    // 2. Probe backend health endpoint
    try {
      const h = await api.getHealth();
      healthStatus = h.status;
    } catch {
      healthStatus = 'offline';
    }
  });
</script>

<div class="app-shell">
  <!-- Top Navigation Bar -->
  <header class="app-header">
    <div class="header-left">
      <a href="/" class="logo">
        <span class="logo-mark">⚡</span>
        <span class="logo-text">SPRR</span>
      </a>

      <!-- SvelteKit-style Client Navigation Links -->
      <nav class="nav-links">
        <a href="/" class:active={page.path === '/'}>{t('nav.dashboard')}</a>
        {#if session.can('items')}<a href="/items" class:active={page.path.startsWith('/items')}>{t('nav.items')}</a>{/if}
        {#if session.can('jobs')}<a href="/jobs" class:active={page.path.startsWith('/jobs')}>{t('nav.jobs')}</a>{/if}
        {#if session.can('audit')}<a href="/audit" class:active={page.path.startsWith('/audit')}>{t('nav.audit')}</a>{/if}
        {#if session.isAuthenticated}<a href="/tenants" class:active={page.path.startsWith('/tenants')}>{t('nav.tenants')}</a>{/if}
        {#if session.can('users')}<a href="/admin" class:active={page.path.startsWith('/admin')}>{t('nav.admin')}</a>{/if}
        <!-- gen:crud nav -->
        <a href="/health" class:active={page.path.startsWith('/health')}>{t('nav.health')}</a>
        {#if session.isAuthenticated}<a href="/profile" class:active={page.path.startsWith('/profile')}>{t('nav.profile')}</a>{/if}
      </nav>
    </div>

    <div class="header-right">
      <div class="pickers">
        <StylePicker />
        <ThemePicker />
        <select aria-label={t('profile.language')} class="locale-select" value={i18n.locale} onchange={(e) => setLocale(e.currentTarget.value)}>
          {#each LOCALES as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
        </select>
      </div>

      <div class="health-badge" class:healthy={healthStatus === 'ok'} class:offline={healthStatus !== 'ok'}>
        <span class="status-dot"></span>
        API: {healthStatus}
      </div>

      {#if session.isAuthenticated}
        <div class="user-profile">
          <span class="user-email">{session.user?.email}</span>
          <span class="tenant-badge">{session.user?.tenant_id}</span>
          <button type="button" class="logout-btn" onclick={() => session.logout()}>
            {t('nav.logout')}
          </button>
        </div>
      {/if}
    </div>
  </header>

  <!-- Route Content Slot -->
  <main class="app-main">
    {#if session.isLoading}
      <div class="loading-screen">
        <p>{t('common.loading')}</p>
      </div>
    {:else if !allowed && !session.isAuthenticated}
      <div class="auth-gate-container">
        <h2>{t('auth.required')}</h2>
        <p>{t('auth.requiredBody', { path: page.path })}</p>
        <AuthModal />
      </div>
    {:else if !allowed}
      <div class="auth-gate-container">
        <h2>403</h2>
        <p>{t('auth.forbidden')}</p>
      </div>
    {:else}
      {@render children?.()}
    {/if}
  </main>

  <footer class="app-footer">
    <span>SPRR Agent-First Template • Client-Side <code>/routes</code> Architecture</span>
    <div class="footer-links">
      <a href="/docs" target="_blank" rel="noreferrer">API Docs</a>
      <a href="/openapi.json" target="_blank" rel="noreferrer">OpenAPI Spec</a>
      <a href="/api/health" target="_blank" rel="noreferrer">Health API</a>
      <a href="/docs/report.html" target="_blank" rel="noreferrer">OQ Report</a>
    </div>
  </footer>
  <ToastContainer />
</div>

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    background-color: var(--t-background, #f8fafc);
    color: var(--t-foreground, #0f172a);
  }

  .app-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.75rem 1.5rem;
    background-color: var(--t-surface, #ffffff);
    border-bottom: 1px solid var(--t-border, #e2e8f0);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.05);
    position: sticky;
    top: 0;
    z-index: 50;
  }

  .header-left {
    display: flex;
    align-items: center;
    gap: 2rem;
  }

  .logo {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    text-decoration: none;
    color: inherit;
    font-weight: 800;
    font-size: 1.25rem;
  }

  .logo-mark {
    font-size: 1.4rem;
  }

  .nav-links {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .nav-links a {
    text-decoration: none;
    padding: 0.4rem 0.85rem;
    border-radius: 6px;
    font-size: 0.9rem;
    font-weight: 500;
    color: var(--t-foreground-muted, #64748b);
    transition: all 0.15s ease;
  }

  .nav-links a:hover {
    color: var(--t-foreground, #0f172a);
    background-color: rgba(0, 0, 0, 0.04);
  }

  .nav-links a.active {
    color: var(--t-primary, #0284c7);
    background-color: rgba(2, 132, 199, 0.08);
    font-weight: 600;
  }

  .header-right {
    display: flex;
    align-items: center;
    gap: 1rem;
  }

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
    color: var(--t-foreground);
  }

  .locale-select {
    background: var(--t-surface);
    color: var(--t-foreground);
    border: 1px solid var(--t-border);
    border-radius: 6px;
    padding: 0.3rem 0.4rem;
  }

  .pickers {
    display: flex;
    gap: 0.5rem;
  }

  .health-badge {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.35rem 0.75rem;
    border-radius: 9999px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.025em;
  }

  .health-badge.healthy {
    background-color: #ecfdf5;
    color: #065f46;
    border: 1px solid #a7f3d0;
  }

  .health-badge.offline {
    background-color: #fef2f2;
    color: #991b1b;
    border: 1px solid #fecaca;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background-color: currentColor;
  }

  .user-profile {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding-left: 0.5rem;
    border-left: 1px solid var(--t-border, #e2e8f0);
  }

  .user-email {
    font-size: 0.85rem;
    font-weight: 500;
  }

  .tenant-badge {
    font-size: 0.75rem;
    background-color: rgba(0, 0, 0, 0.06);
    padding: 0.2rem 0.5rem;
    border-radius: 4px;
    font-family: monospace;
  }

  .logout-btn {
    background: none;
    border: 1px solid var(--t-border, #cbd5e1);
    padding: 0.35rem 0.75rem;
    border-radius: 6px;
    font-size: 0.8rem;
    cursor: pointer;
    font-weight: 500;
    transition: background-color 0.15s;
  }

  .logout-btn:hover {
    background-color: #fee2e2;
    color: #b91c1c;
    border-color: #fca5a5;
  }

  .app-main {
    flex: 1;
    padding: 1.5rem;
    max-width: 1300px;
    width: 100%;
    margin: 0 auto;
    box-sizing: border-box;
  }

  .loading-screen, .auth-gate-container {
    text-align: center;
    padding: 3rem 1rem;
    max-width: 500px;
    margin: 2rem auto;
  }

  .auth-gate-container h2 {
    font-size: 1.5rem;
    margin-bottom: 0.5rem;
  }

  .auth-gate-container p {
    color: var(--t-foreground-muted, #64748b);
    margin-bottom: 1.5rem;
  }

  .app-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 1rem 1.5rem;
    font-size: 0.85rem;
    color: var(--t-foreground-muted, #64748b);
    border-top: 1px solid var(--t-border, #e2e8f0);
    background-color: var(--t-surface, #ffffff);
  }

  .footer-links {
    display: flex;
    gap: 1rem;
  }

  .footer-links a {
    color: inherit;
    text-decoration: underline;
  }
</style>
