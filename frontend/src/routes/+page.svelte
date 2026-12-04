<script lang="ts">
  import { onMount } from 'svelte';
  import { iconClass } from 'svelte-multistyle-ui';
  import { api } from '$lib/api';
  import { session } from '$lib/session.svelte';

  let allowSelfRegistration = $state(true);
  let activeWorkspaceName = $state('');
  onMount(async () => {
    try {
      const res = await api.getAuthProviders();
      allowSelfRegistration = res.allow_self_registration ?? true;
    } catch {
      allowSelfRegistration = true;
    }
  });
  $effect(() => {
    if (session.isAuthenticated) {
      api
        .currentTenant()
        .then((t) => {
          activeWorkspaceName = t?.name ?? '';
        })
        .catch(() => {
          activeWorkspaceName = '';
        });
    } else {
      activeWorkspaceName = '';
    }
  });
</script>

<div class="dashboard-page">
  {#if !session.isAuthenticated}
    <section class="landing-hero">
      <span class="hero-badge">Svelte 5 &bull; Postgres/SQLite &bull; Rust Axum &bull; Redis/Cookie</span>
      <h1>SPRR Full-Stack Template</h1>
      <p class="hero-subtitle">
        An Agent-First web application architecture engineered with Svelte 5 runes,
        client-side <code>/routes</code>, <code>svelte-multistyle-ui</code>,
        Rust Axum with <code>dbmr</code>, and dual-mode persistence.
      </p>
      <div class="hero-actions">
        <a href="/login" class="cta-primary">Sign In</a>
        {#if allowSelfRegistration}
          <a href="/login?mode=register" class="cta-secondary">Create Workspace</a>
        {/if}
        <a href="/health" class="cta-ghost">System Health</a>
      </div>
    </section>

    <section class="landing-grid">
      <div class="landing-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">dns</i></div>
        <h3>Rust + Axum + dbmr</h3>
        <p>Schema-driven REST routers, optimistic locking, soft deletes, OpenAPI 3.1 generation, and typed client codegen.</p>
      </div>
      <div class="landing-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">apartment</i></div>
        <h3>Multi-Tenant &amp; RBAC</h3>
        <p>Row-level tenant isolation, custom role permission matrices, token-based invites, MFA, and workspace billing &amp; locking.</p>
      </div>
      <div class="landing-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">history</i></div>
        <h3>ALCOA+ Audit &amp; Jobs</h3>
        <p>Append-only hash-chained audit logs, durable async job queue with cron schedules, and object-storage uploads.</p>
      </div>
      <div class="landing-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">palette</i></div>
        <h3>Svelte 5 &amp; MultiStyle UI</h3>
        <p>Client-side <code>/routes</code> router, 13 visual styles, 10 color themes, and full-featured <code>CrudView</code> tables.</p>
      </div>
    </section>
  {:else}
    <div class="welcome-banner">
      <div>
        <h2>Welcome back, <span class="highlight">{session.user?.email}</span></h2>
        <p class="tenant-info">
          Active Workspace: <strong>{activeWorkspaceName || 'Workspace'}</strong> &bull; Role: <strong>{session.user?.roles.map((r) => r.name).join(', ')}</strong>
        </p>
      </div>
    </div>

    <!-- Quick Navigation Hub -->
    <div class="cards-grid">
      <a href="/jobs" class="dashboard-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">work_history</i></div>
        <div class="card-body">
          <h3>Background Jobs &amp; Cron</h3>
          <p>Durable async job queue with checkpointing, retry backoff, dead-letter recovery, and cron schedules.</p>
        </div>
        <div class="card-action">Go to Jobs &rarr;</div>
      </a>

      <a href="/audit" class="dashboard-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">history</i></div>
        <div class="card-body">
          <h3>Audit Trail</h3>
          <p>Immutable GxP and ALCOA+ audit logs recording all data mutations, user identity, and timestamped actions.</p>
        </div>
        <div class="card-action">View Audit Logs &rarr;</div>
      </a>

      <a href="/tenants" class="dashboard-card">
        <div class="card-icon"><i class={iconClass} aria-hidden="true">apartment</i></div>
        <div class="card-body">
          <h3>Tenants & Workspaces</h3>
          <p>Switch between multi-tenant environments dynamically and provision new workspace organizations.</p>
        </div>
        <div class="card-action">Manage Tenants &rarr;</div>
      </a>
    </div>

    <!-- Architecture & Features Callout -->
    <div class="features-section">
      <h3><i class={iconClass} aria-hidden="true">rocket_launch</i> Architecture Capabilities</h3>
      <div class="features-list">
        <div class="feature-item">
          <strong>Client-Side <code>/routes</code> Architecture:</strong>
          SvelteKit file structure (<code>+layout.svelte</code>, <code>+page.svelte</code>) with 100% client-side routing.
        </div>
        <div class="feature-item">
          <strong>Multi-Style Design System:</strong>
          13 visual styles (Material, Fluent, Brutalist, Liquid Glass, etc.) and 10 themes with CSS tokens.
        </div>
        <div class="feature-item">
          <strong>Postgres on tmpfs Testing:</strong>
          Integration tests execute against in-memory RAM disk with zero SSD wear and ~1 second execution.
        </div>
        <div class="feature-item">
          <strong>GxP / ALCOA+ Compliance:</strong>
          Traceable OQs, automated secret scanning, Trivy vulnerability audits, and HTML compliance reports.
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .dashboard-page {
    display: flex;
    flex-direction: column;
    gap: 2rem;
  }

  .landing-hero {
    text-align: center;
    padding: 3.5rem 1.5rem 2rem;
    max-width: 760px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1rem;
  }

  .hero-badge {
    display: inline-block;
    padding: 0.3rem 0.85rem;
    border-radius: 999px;
    font-size: 0.78rem;
    font-weight: 600;
    background: color-mix(in srgb, var(--t-primary) 10%, transparent);
    color: var(--t-primary);
    border: 1px solid color-mix(in srgb, var(--t-primary) 22%, transparent);
  }

  .landing-hero h1 {
    margin: 0;
    font-size: 2.5rem;
    font-weight: 800;
    letter-spacing: -0.025em;
  }

  .hero-subtitle {
    margin: 0;
    font-size: 1.08rem;
    color: var(--t-text-hint);
    line-height: 1.65;
  }

  .hero-actions {
    display: flex;
    gap: 0.75rem;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 0.5rem;
  }

  .cta-primary,
  .cta-secondary,
  .cta-ghost {
    padding: 0.65rem 1.35rem;
    border-radius: var(--t-btn-radius, 8px);
    font-weight: 600;
    font-size: 0.95rem;
    text-decoration: none;
    transition: transform 0.15s ease, box-shadow 0.15s ease;
  }

  .cta-primary {
    background: var(--t-primary);
    color: var(--t-text-on-primary, #ffffff);
    box-shadow: var(--t-shadow-sm);
  }

  .cta-secondary {
    background: var(--t-surface);
    color: var(--t-primary);
    border: 1px solid color-mix(in srgb, var(--t-primary) 35%, transparent);
  }

  .cta-ghost {
    background: transparent;
    color: var(--t-text-hint);
    border: 1px solid var(--t-border);
  }

  .cta-primary:hover,
  .cta-secondary:hover,
  .cta-ghost:hover {
    transform: translateY(-1px);
  }

  .landing-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 1.25rem;
  }

  .landing-card {
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-card-radius, 12px);
    padding: 1.35rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    box-shadow: var(--t-shadow-xs);
  }

  .landing-card h3 {
    margin: 0;
    font-size: 1.05rem;
  }

  .landing-card p {
    margin: 0;
    font-size: 0.9rem;
    color: var(--t-text-hint);
    line-height: 1.5;
  }

  .welcome-banner {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
    padding: 1.5rem 2rem;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .welcome-banner h2 {
    font-size: 1.4rem;
    font-weight: 700;
    margin-bottom: 0.25rem;
  }

  .highlight {
    color: var(--t-primary, #0284c7);
  }

  .tenant-info {
    font-size: 0.9rem;
    color: var(--t-text-hint, #64748b);
  }

  .cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 1.5rem;
  }

  .dashboard-card {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
    padding: 1.5rem;
    text-decoration: none;
    color: inherit;
    display: flex;
    flex-direction: column;
    transition: transform 0.15s, box-shadow 0.15s, border-color 0.15s;
  }

  .dashboard-card:hover {
    transform: translateY(-2px);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.06);
    border-color: var(--t-primary, #0284c7);
  }

  .card-icon {
    font-size: 2rem;
    margin-bottom: 1rem;
  }

  .card-body h3 {
    font-size: 1.15rem;
    font-weight: 600;
    margin-bottom: 0.5rem;
  }

  .card-body p {
    font-size: 0.9rem;
    color: var(--t-text-hint, #64748b);
    line-height: 1.5;
  }

  .card-action {
    margin-top: 1.5rem;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--t-primary, #0284c7);
  }

  .features-section {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: 12px;
    padding: 1.5rem 2rem;
  }

  .features-section h3 {
    font-size: 1.1rem;
    margin-bottom: 1rem;
  }

  .features-list {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 1rem;
  }

  .feature-item {
    font-size: 0.85rem;
    color: var(--t-text-hint, #64748b);
    line-height: 1.5;
  }

  .feature-item strong {
    color: var(--t-text, #0f172a);
    display: block;
    margin-bottom: 0.25rem;
  }
</style>
