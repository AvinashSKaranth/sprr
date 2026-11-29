<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { api, type HealthReport } from '$lib/api';

  let report = $state<HealthReport | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let autoRefresh = $state(true);
  let timer: ReturnType<typeof setInterval> | null = null;

  async function fetchHealth() {
    loading = true;
    error = null;
    try {
      report = await api.getHealth();
    } catch (e: any) {
      error = e.message || 'Failed to fetch /api/health';
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    fetchHealth();
    timer = setInterval(() => {
      if (autoRefresh) {
        fetchHealth();
      }
    }, 5000);
  });

  onDestroy(() => {
    if (timer) clearInterval(timer);
  });
</script>

<section class="page-header">
  <div>
    <h1>System Health &amp; Telemetry</h1>
    <p class="subtitle">Live status from <code>GET /api/health</code> for APIs, database, async jobs, and Prometheus metrics.</p>
  </div>
  <div class="header-actions">
    <label class="toggle">
      <input type="checkbox" bind:checked={autoRefresh} />
      <span>Auto-refresh (5s)</span>
    </label>
    <button type="button" class="btn-secondary" onclick={fetchHealth} disabled={loading}>
      {loading ? 'Refreshing...' : 'Refresh Now'}
    </button>
  </div>
</section>

{#if error}
  <div class="card error-banner">
    <strong>Backend Unreachable:</strong> {error}
  </div>
{/if}

{#if report}
  <div class="summary-banner card">
    <div class="summary-item">
      <span class="label">Overall Status</span>
      <span class="pill" class:pill-ok={report.status === 'ok'} class:pill-bad={report.status !== 'ok'}>
        {report.status.toUpperCase()}
      </span>
    </div>
    <div class="summary-item">
      <span class="label">Version</span>
      <strong>v{report.version}</strong>
    </div>
    <div class="summary-item">
      <span class="label">Uptime</span>
      <strong>{report.uptime_seconds}s</strong>
    </div>
    <div class="summary-item">
      <span class="label">Last Checked</span>
      <span>{new Date(report.timestamp).toLocaleTimeString()}</span>
    </div>
  </div>

  <div class="health-grid">
    <!-- APIs -->
    <div class="card">
      <h2>APIs</h2>
      <div class="kv-list">
        {#each Object.entries(report.apis) as [name, status] (name)}
          <div class="kv-row">
            <code>/api/{name}</code>
            <span class="pill" class:pill-ok={status === 'up'} class:pill-bad={status !== 'up'}>
              {status}
            </span>
          </div>
        {/each}
      </div>
    </div>

    <!-- Database & Session Store -->
    <div class="card">
      <h2>Database &amp; Session Store</h2>
      <div class="kv-list">
        <div class="kv-row">
          <span>Database Engine</span>
          <code>{report.database.type}</code>
        </div>
        <div class="kv-row">
          <span>Database Status</span>
          <span class="pill" class:pill-ok={report.database.status === 'up'} class:pill-bad={report.database.status !== 'up'}>
            {report.database.status}
          </span>
        </div>
        <div class="kv-row">
          <span>Probe Latency</span>
          <strong>{report.database.latency_ms} ms</strong>
        </div>
        <div class="kv-row">
          <span>Session Store</span>
          <code>{report.session_store.type} ({report.session_store.status})</code>
        </div>
      </div>
    </div>

    <!-- Async Jobs -->
    <div class="card">
      <h2>Async Jobs Queue</h2>
      <div class="stats-grid">
        <div class="stat-box">
          <span class="stat-val">{report.jobs.total}</span>
          <span class="stat-lbl">Total</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.jobs.pending}</span>
          <span class="stat-lbl">Pending</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.jobs.processing}</span>
          <span class="stat-lbl">Processing</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.jobs.waiting}</span>
          <span class="stat-lbl">Waiting</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.jobs.completed}</span>
          <span class="stat-lbl">Completed</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.jobs.dead}</span>
          <span class="stat-lbl">Dead</span>
        </div>
      </div>
    </div>

    <!-- Prometheus Metrics -->
    <div class="card">
      <div class="card-head">
        <h2>Prometheus Metrics</h2>
        <a href="/api/health/metrics" target="_blank" rel="noreferrer" class="raw-link">
          /api/health/metrics
        </a>
      </div>
      <div class="stats-grid">
        <div class="stat-box">
          <span class="stat-val">{report.prometheus.requests_total}</span>
          <span class="stat-lbl">Requests</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.prometheus.requests_2xx}</span>
          <span class="stat-lbl">2xx</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.prometheus.requests_4xx}</span>
          <span class="stat-lbl">4xx</span>
        </div>
        <div class="stat-box">
          <span class="stat-val">{report.prometheus.requests_5xx}</span>
          <span class="stat-lbl">5xx</span>
        </div>
      </div>
    </div>
  </div>

  <div class="card">
    <h2>Prometheus Exposition (<code>text/plain; version=0.0.4</code>)</h2>
    <pre class="prom-raw">{report.prometheus.raw}</pre>
  </div>
{/if}

<style>
  .page-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 1rem;
    margin-bottom: 1.25rem;
  }

  .subtitle {
    color: var(--t-muted-foreground, #64748b);
    margin: 0.25rem 0 0;
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.875rem;
    cursor: pointer;
  }

  .btn-secondary {
    padding: 0.45rem 0.85rem;
    border-radius: var(--t-radius, 6px);
    border: 1px solid var(--t-border, #cbd5e1);
    background: transparent;
    color: var(--t-foreground, #0f172a);
    font-weight: 600;
    cursor: pointer;
  }

  .card {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: var(--t-radius, 10px);
    padding: 1.15rem;
    margin-bottom: 1.15rem;
  }

  .card h2 {
    margin: 0 0 0.85rem;
    font-size: 1.05rem;
  }

  .card-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.85rem;
  }

  .card-head h2 {
    margin: 0;
  }

  .raw-link {
    font-size: 0.8rem;
    color: var(--t-primary, #2563eb);
    text-decoration: none;
  }

  .error-banner {
    border-color: var(--t-danger, #dc2626);
    color: var(--t-danger, #b91c1c);
  }

  .summary-banner {
    display: flex;
    flex-wrap: wrap;
    gap: 2rem;
    align-items: center;
  }

  .summary-item {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .summary-item .label {
    font-size: 0.75rem;
    color: var(--t-muted-foreground, #64748b);
    text-transform: uppercase;
  }

  .health-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    gap: 1.15rem;
  }

  .kv-list {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }

  .kv-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-bottom: 0.45rem;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
    font-size: 0.875rem;
  }

  .stats-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(90px, 1fr));
    gap: 0.65rem;
  }

  .stat-box {
    background: var(--t-background, #f8fafc);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: var(--t-radius, 8px);
    padding: 0.7rem;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .stat-val {
    font-size: 1.25rem;
    font-weight: 700;
  }

  .stat-lbl {
    font-size: 0.75rem;
    color: var(--t-muted-foreground, #64748b);
  }

  .pill {
    display: inline-block;
    padding: 0.15rem 0.5rem;
    border-radius: 999px;
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }

  .pill-ok {
    background: rgba(22, 163, 74, 0.15);
    color: var(--t-success, #15803d);
  }

  .pill-bad {
    background: rgba(220, 38, 38, 0.15);
    color: var(--t-danger, #b91c1c);
  }

  .prom-raw {
    margin: 0;
    padding: 0.85rem;
    border-radius: var(--t-radius, 8px);
    background: var(--t-background, #0f172a);
    color: var(--t-foreground, #e2e8f0);
    font-size: 0.78rem;
    overflow-x: auto;
    line-height: 1.45;
  }
</style>
