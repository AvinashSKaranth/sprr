<script lang="ts">
  import { toast } from '$lib/toast.svelte';
</script>

{#if toast.items.length > 0}
  <div class="toast-stack" role="status" aria-live="polite">
    {#each toast.items as item (item.id)}
      <div class="toast-card toast-{item.kind}">
        <span class="toast-msg">{item.message}</span>
        <button
          type="button"
          class="toast-close"
          aria-label="Dismiss notification"
          onclick={() => toast.dismiss(item.id)}
        >
          ×
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toast-stack {
    position: fixed;
    right: 1.25rem;
    bottom: 1.25rem;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    max-width: 24rem;
  }

  .toast-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-radius: var(--t-radius, 8px);
    background-color: var(--t-surface, #ffffff);
    color: var(--t-foreground, #0f172a);
    border: 1px solid var(--t-border, #e2e8f0);
    border-left: 4px solid var(--t-primary, #2563eb);
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.12);
    font-size: 0.875rem;
  }

  .toast-success {
    border-left-color: var(--t-success, #16a34a);
  }

  .toast-danger {
    border-left-color: var(--t-danger, #dc2626);
  }

  .toast-warning {
    border-left-color: var(--t-warning, #d97706);
  }

  .toast-msg {
    flex: 1;
    line-height: 1.35;
  }

  .toast-close {
    background: transparent;
    border: none;
    color: var(--t-muted-foreground, #64748b);
    font-size: 1.15rem;
    cursor: pointer;
    padding: 0 0.2rem;
    line-height: 1;
  }
</style>
