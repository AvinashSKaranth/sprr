<script lang="ts">
  import AuthModal from '$lib/components/AuthModal.svelte';
  import { page, goto } from '$lib/router/index.svelte';
  import { session } from '$lib/session.svelte';

  const initialMode = $derived(page.query.mode === 'register' ? 'register' : 'login');
  const verifyEmail = $derived(page.query.verify_email === '1');

  $effect(() => {
    if (!verifyEmail && !session.isLoading && session.isAuthenticated) {
      goto('/', { replace: true });
    }
  });
</script>

<div class="login-page">
  <div class="login-header">
    <h1>Sign in to SPRR</h1>
    <p>Access your multi-tenant workspace or create a new organization.</p>
  </div>
  {#if verifyEmail}
    <p role="status">Check your inbox for a link to verify your email address and finish signing in.</p>
  {/if}
  <AuthModal {initialMode} />
</div>

<style>
  .login-page {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 2rem 1rem 3rem;
    gap: 1.5rem;
  }

  .login-header {
    text-align: center;
    max-width: 460px;
  }

  .login-header h1 {
    margin: 0;
    font-size: 1.85rem;
    font-weight: 700;
  }

  .login-header p {
    margin: 0.45rem 0 0;
    color: var(--t-text-hint);
    font-size: 0.95rem;
  }
</style>
