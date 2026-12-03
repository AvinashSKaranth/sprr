<script lang="ts">
  import type { Component } from 'svelte';
  import {
    page,
    matchRoute,
    getLayoutLoader,
    getErrorLoader,
    initClientRouter,
  } from './index.svelte';

  let LayoutComp = $state<Component<any> | null>(null);
  let PageComp = $state<Component<any> | null>(null);
  let isRouting = $state(true);

  // Initialize router event listeners
  initClientRouter();

  $effect(() => {
    const currentPath = page.path;
    let active = true;

    async function load() {
      // 1. Load Root Layout
      if (!LayoutComp) {
        const layoutLoader = getLayoutLoader();
        if (layoutLoader) {
          const mod = await layoutLoader();
          if (active) LayoutComp = mod.default;
        }
      }

      // 2. Match Route
      const match = matchRoute(currentPath);
      if (match) {
        page.params = match.params;
        const mod = await match.entry.loadPage();
        if (active) {
          PageComp = mod.default;
          isRouting = false;
        }
      } else {
        const errorLoader = getErrorLoader();
        if (errorLoader) {
          const mod = await errorLoader();
          if (active) {
            PageComp = mod.default;
            isRouting = false;
          }
        } else {
          if (active) {
            PageComp = null;
            isRouting = false;
          }
        }
      }
    }

    load();

    return () => {
      active = false;
    };
  });
</script>

{#if LayoutComp}
  <LayoutComp>
    {#if PageComp}
      <PageComp params={page.params} />
    {:else if !isRouting}
      <div class="not-found-container">
        <h2>404 - Page Not Found</h2>
        <p>The requested path <code>{page.path}</code> does not exist in this application.</p>
        <a href="/" class="return-link">← Return to Dashboard</a>
      </div>
    {/if}
  </LayoutComp>
{:else if PageComp}
  <PageComp params={page.params} />
{/if}

<style>
  .not-found-container {
    padding: 4rem 2rem;
    text-align: center;
    max-width: 600px;
    margin: 2rem auto;
    background: var(--t-surface, #1e293b);
    border: 1px solid var(--t-border, #334155);
    border-radius: 12px;
  }
  .not-found-container h2 {
    font-size: 2rem;
    color: var(--t-error, #ef4444);
    margin-bottom: 1rem;
  }
  .not-found-container p {
    color: var(--t-text-muted, #94a3b8);
    margin-bottom: 1.5rem;
  }
  .not-found-container code {
    background: rgba(0, 0, 0, 0.3);
    padding: 0.2rem 0.5rem;
    border-radius: 4px;
    color: var(--t-secondary, #38bdf8);
  }
  .return-link {
    display: inline-block;
    padding: 0.6rem 1.25rem;
    background: var(--t-primary, #38bdf8);
    color: #fff;
    border-radius: 8px;
    text-decoration: none;
    font-weight: 600;
  }
</style>
