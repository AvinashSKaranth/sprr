<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type AuditLog } from '$lib/api';
  import { session } from '$lib/session.svelte';

  let logs = $state<AuditLog[]>([]);
  let isLoading = $state(true);
  let errorMsg = $state<string | null>(null);

  async function fetchAuditLogs() {
    if (!session.token) return;
    isLoading = true;
    errorMsg = null;
    try {
      const res = await api.listAuditLogs(session.token);
      logs = res.data || [];
    } catch (err: any) {
      errorMsg = err.message || 'Failed to fetch audit records.';
    } finally {
      isLoading = false;
    }
  }

  onMount(() => {
    fetchAuditLogs();
  });
</script>

<div class="audit-page">
  <div class="page-header">
    <div>
      <h2>Immutable Audit Trail</h2>
      <p class="subtitle">GxP / ALCOA+ Attributable, Contemporaneous & Legible mutation logs.</p>
    </div>
    <button class="refresh-btn" onclick={fetchAuditLogs} disabled={isLoading}>
      {isLoading ? 'Refreshing...' : '🔄 Refresh Log'}
    </button>
  </div>

  {#if errorMsg}
    <div class="alert danger">{errorMsg}</div>
  {/if}

  {#if isLoading}
    <div class="loading">Loading audit events...</div>
  {:else if logs.length === 0}
    <div class="empty-state">No audit logs recorded for active tenant context.</div>
  {:else}
    <div class="table-container">
      <table class="audit-table">
        <thead>
          <tr>
            <th>ID</th>
            <th>Action</th>
            <th>Resource</th>
            <th>Resource ID</th>
            <th>Actor (User)</th>
            <th>Timestamp (UTC)</th>
            <th>Details</th>
          </tr>
        </thead>
        <tbody>
          {#each logs as log}
            <tr>
              <td><code>#{log.audit_log_id}</code></td>
              <td><span class="action-badge {log.action.toLowerCase()}">{log.action}</span></td>
              <td><strong>{log.resource}</strong></td>
              <td><code>{log.resource_id}</code></td>
              <td>{log.user_id}</td>
              <td class="timestamp">{log.created_at || 'N/A'}</td>
              <td>
                {#if log.details}
                  <pre class="details-json">{JSON.stringify(log.details)}</pre>
                {:else}
                  <span class="muted">-</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .audit-page {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }

  .page-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .page-header h2 {
    font-size: 1.5rem;
    font-weight: 700;
  }

  .subtitle {
    color: var(--t-foreground-muted, #64748b);
    font-size: 0.9rem;
  }

  .refresh-btn {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #cbd5e1);
    padding: 0.5rem 1rem;
    border-radius: 6px;
    font-size: 0.85rem;
    cursor: pointer;
    font-weight: 600;
  }

  .refresh-btn:hover {
    background: rgba(0, 0, 0, 0.04);
  }

  .table-container {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
    overflow-x: auto;
  }

  .audit-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.875rem;
  }

  th, td {
    padding: 0.75rem 1rem;
    text-align: left;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
  }

  th {
    background: rgba(0, 0, 0, 0.02);
    font-weight: 600;
    color: var(--t-foreground-muted, #64748b);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .action-badge {
    display: inline-block;
    padding: 0.2rem 0.5rem;
    border-radius: 4px;
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }

  .action-badge.register, .action-badge.login {
    background: #e0f2fe;
    color: #0369a1;
  }

  .action-badge.create {
    background: #dcfce7;
    color: #15803d;
  }

  .action-badge.update, .action-badge.switch_tenant {
    background: #fef9c3;
    color: #854d0e;
  }

  .action-badge.delete {
    background: #fee2e2;
    color: #b91c1c;
  }

  .timestamp {
    font-family: monospace;
    font-size: 0.8rem;
    color: var(--t-foreground-muted, #64748b);
  }

  .details-json {
    font-family: monospace;
    font-size: 0.75rem;
    max-width: 250px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    background: rgba(0, 0, 0, 0.03);
    padding: 0.2rem 0.4rem;
    border-radius: 4px;
  }

  .loading, .empty-state {
    padding: 3rem;
    text-align: center;
    color: var(--t-foreground-muted, #64748b);
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
  }

  .alert.danger {
    padding: 0.75rem 1rem;
    background: #fef2f2;
    color: #991b1b;
    border: 1px solid #fecaca;
    border-radius: 6px;
    font-size: 0.875rem;
  }
</style>
