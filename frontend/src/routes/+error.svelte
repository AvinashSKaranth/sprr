<script lang="ts">
  import { iconClass } from 'svelte-multistyle-ui';
  import { page } from '$lib/router/index.svelte';
</script>

<div class="error-page">
  <div class="error-card">
    <i class="{iconClass} error-icon" aria-hidden="true">search_off</i>
    <div class="error-code">404</div>
    <h2>Page Not Found</h2>
    <p class="error-msg">
      The path <code>{page.path}</code> does not exist in this workspace.
    </p>
    <a href="/" class="home-btn">
      <i class={iconClass} aria-hidden="true">arrow_back</i>
      <span>Return to Home</span>
    </a>
  </div>
</div>

<style>
  .error-page {
    display: flex;
    justify-content: center;
    padding: 4rem 1rem;
  }

  .error-card {
    text-align: center;
    max-width: 460px;
    width: 100%;
    padding: 2.5rem 2rem;
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    box-shadow: var(--t-shadow-xs);
  }

  .error-icon {
    font-size: 2.75rem;
    color: var(--t-primary);
    margin-bottom: 0.5rem;
  }

  .error-code {
    font-size: 4.5rem;
    font-weight: 800;
    line-height: 1;
    color: var(--t-primary);
    margin-bottom: 0.75rem;
  }

  h2 {
    margin: 0 0 0.5rem;
    font-size: 1.5rem;
  }

  .error-msg {
    color: var(--t-text-hint);
    margin: 0 0 1.75rem;
    line-height: 1.5;
  }

  code {
    background: var(--t-card-surface);
    border: 1px solid var(--t-border);
    padding: 0.15rem 0.4rem;
    border-radius: 4px;
    font-family: monospace;
  }

  .home-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    background: var(--t-primary);
    color: var(--t-text-on-primary, #ffffff);
    padding: 0.65rem 1.25rem;
    border-radius: var(--t-btn-radius, 8px);
    text-decoration: none;
    font-weight: 600;
  }

  .home-btn:hover {
    opacity: 0.92;
  }
</style>
