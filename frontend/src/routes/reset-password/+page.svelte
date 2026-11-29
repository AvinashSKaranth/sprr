<script lang="ts">
  import { api } from '$lib/api';
  import { page, goto } from '$lib/router/index.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  let pw = $state('');
  async function submit(e: Event) {
    e.preventDefault();
    try {
      await api.resetPassword(page.query.token ?? '', pw);
      toast.success(t('auth.resetDone'));
      goto('/');
    } catch (err: any) {
      toast.error(err.message);
    }
  }
</script>

<form class="token-form" onsubmit={submit}>
  <h2>{t('auth.newPassword')}</h2>
  <input type="password" autocomplete="new-password" minlength="8" required bind:value={pw} />
  <button>{t('common.save')}</button>
</form>
