<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import { page } from '$lib/router/index.svelte';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';

  let msg = $state(t('common.loading'));
  onMount(async () => {
    try {
      await api.confirmVerification(page.query.token ?? '');
      msg = t('auth.verified');
      session.checkAuth();
    } catch (err: any) {
      msg = err.message;
    }
  });
</script>

<div class="token-form"><h2>{msg}</h2><a href="/">{t('nav.dashboard')}</a></div>
