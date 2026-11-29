<script lang="ts">
  import { page } from '$lib/router/index.svelte';
</script>

<div class="error-page">
  <div class="error-code">404</div>
  <h2>Route Not Found</h2>
  <p class="error-msg">
    The path <code>{page.path}</code> could not be located in this application.
  </p>
  <a href="/" class="home-btn">&larr; Return to Dashboard</a>
</div>

<style>
  .error-page {
    text-align: center;
    padding: 5rem 1rem;
    max-width: 500px;
    margin: 0 auto;
  }

  .error-code {
    font-size: 5rem;
    font-weight: 900;
    line-height: 1;
    color: var(--t-primary, #0284c7);
    margin-bottom: 1rem;
  }

  h2 {
    font-size: 1.75rem;
    margin-bottom: 0.5rem;
  }

  .error-msg {
    color: var(--t-foreground-muted, #64748b);
    margin-bottom: 2rem;
  }

  code {
    background: rgba(0, 0, 0, 0.05);
    padding: 0.2rem 0.4rem;
    border-radius: 4px;
    font-family: monospace;
  }

  .home-btn {
    display: inline-block;
    background: var(--t-primary, #0284c7);
    color: #fff;
    padding: 0.75rem 1.5rem;
    border-radius: 8px;
    text-decoration: none;
    font-weight: 600;
  }

  .home-btn:hover {
    opacity: 0.9;
  }
</style>
