<script lang="ts">
  import { Tabs, iconClass } from 'svelte-multistyle-ui';
  import { session } from '$lib/session.svelte';
  import { page } from '$lib/router/index.svelte';
  import { t } from '$lib/i18n.svelte';

  import JobsPage from '../jobs/+page.svelte';
  import AuditPage from '../audit/+page.svelte';
  import ApiKeysPage from '../api-keys/+page.svelte';
  import ProvidersPage from '../admin/providers/+page.svelte';
  import HealthPage from '../health/+page.svelte';
  import ProfilePage from '../profile/+page.svelte';
  import AdminPage from '../admin/+page.svelte';

  const tabItems = $derived([
    ...(session.can('jobs') ? [{ id: 'jobs', label: t('nav.jobs') }] : []),
    ...(session.can('audit') ? [{ id: 'audit', label: t('nav.audit') }] : []),
    ...(session.can('api_keys') ? [{ id: 'api-keys', label: t('profile.apiKeys') }] : []),
    ...(session.can('users') ? [{ id: 'team', label: t('nav.admin') }] : []),
    ...(session.user?.is_superadmin ? [{ id: 'providers', label: 'Identity Providers' }] : []),
    { id: 'health', label: t('nav.health') },
    ...(session.isAuthenticated ? [{ id: 'profile', label: t('nav.profile') }] : []),
  ]);

  let activeTab = $state<string>(page.query.tab || 'jobs');

  $effect(() => {
    const qTab = page.query.tab;
    if (qTab && tabItems.some((item) => item.id === qTab)) {
      activeTab = qTab;
    } else if (!tabItems.some((item) => item.id === activeTab) && tabItems.length > 0) {
      activeTab = tabItems[0].id;
    }
  });
</script>

<div class="settings-page">
  <header class="page-head">
    <div>
      <h1><i class={iconClass} aria-hidden="true">settings</i> Settings</h1>
      <p class="subtitle">Workspace configuration, security, background jobs, system health, and your profile.</p>
    </div>
  </header>

  <Tabs tabs={tabItems} bind:active={activeTab} />

  <div class="tab-panel">
    {#if activeTab === 'jobs' && session.can('jobs')}
      <JobsPage />
    {:else if activeTab === 'audit' && session.can('audit')}
      <AuditPage />
    {:else if activeTab === 'api-keys' && session.can('api_keys')}
      <ApiKeysPage />
    {:else if activeTab === 'team' && session.can('users')}
      <AdminPage />
    {:else if activeTab === 'providers' && session.user?.is_superadmin}
      <ProvidersPage />
    {:else if activeTab === 'health'}
      <HealthPage />
    {:else if activeTab === 'profile' && session.isAuthenticated}
      <ProfilePage />
    {/if}
  </div>
</div>

<style>
  .settings-page {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .page-head h1 {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 1.5rem;
    font-weight: 600;
    color: var(--t-text);
  }

  .subtitle {
    margin: 0.25rem 0 0;
    font-size: 0.9rem;
    color: var(--t-text-muted);
  }

  .tab-panel {
    margin-top: 0.5rem;
  }
</style>
