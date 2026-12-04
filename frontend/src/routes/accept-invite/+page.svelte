<script lang="ts">
  import { api } from '$lib/api';
  import { page, goto } from '$lib/router/index.svelte';
  import { session } from '$lib/session.svelte';
  import { t } from '$lib/i18n.svelte';
  import { toast } from '$lib/toast.svelte';

  // New users choose a password; existing users must be signed in as the invited email.
  let pw = $state('');
  async function submit(e: Event) {
    e.preventDefault();
    try {
      const r = await api.acceptInvite(page.query.token ?? '', pw || undefined);
      session.setUser(r.user);
      goto('/');
    } catch (err: any) {
      toast.error(err.message);
    }
  }
</script>

<form class="token-form" onsubmit={submit}>
  <h2>{t('auth.acceptInvite')}</h2>
  {#if !session.isAuthenticated}
    <input type="password" autocomplete="new-password" minlength="8" placeholder={t('auth.newPassword')} bind:value={pw} />
  {/if}
  <button>{t('auth.acceptInvite')}</button>
</form>
