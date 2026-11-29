<script lang="ts">
  import { session } from '$lib/session.svelte';
  import AuthModal from '$lib/components/AuthModal.svelte';
</script>

<div class="dashboard-page">
  {#if !session.isAuthenticated}
    <div class="welcome-hero">
      <h1>SPRR Full-Stack Template</h1>
      <p class="hero-subtitle">
        An Agent-First web application architecture engineered with Svelte 5 runes,
        client-side <code>/routes</code> architecture, <code>svelte-multistyle-ui</code>,
        Rust Axum with <code>dbmr</code>, and dual-mode persistence.
      </p>
    </div>
    <AuthModal />
  {:else}
    <div class="welcome-banner">
      <div>
        <h2>Welcome back, <span class="highlight">{session.user?.email}</span></h2>
        <p class="tenant-info">
          Active Workspace: <strong>{session.user?.tenant_id}</strong> &bull; Role: <strong>{session.user?.roles.map((r) => r.name).join(', ')}</strong>
        </p>
      </div>
    </div>

    <!-- Quick Navigation Hub -->
    <div class="cards-grid">
      <a href="/items" class="dashboard-card">
        <div class="card-icon">📦</div>
        <div class="card-body">
          <h3>Scoped Items CRUD</h3>
          <p>Tenant-isolated task items with optimistic locking (ETag), version conflict protection, and soft deletion.</p>
        </div>
        <div class="card-action">Go to Items &rarr;</div>
      </a>

      <a href="/audit" class="dashboard-card">
        <div class="card-icon">📜</div>
        <div class="card-body">
          <h3>Audit Trail</h3>
          <p>Immutable GxP and ALCOA+ audit logs recording all data mutations, user identity, and timestamped actions.</p>
        </div>
        <div class="card-action">View Audit Logs &rarr;</div>
      </a>

      <a href="/tenants" class="dashboard-card">
        <div class="card-icon">🏢</div>
        <div class="card-body">
          <h3>Tenants & Workspaces</h3>
          <p>Switch between multi-tenant environments dynamically and provision new workspace organizations.</p>
        </div>
        <div class="card-action">Manage Tenants &rarr;</div>
      </a>
    </div>

    <!-- Architecture & Features Callout -->
    <div class="features-section">
      <h3>🚀 Architecture Capabilities</h3>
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

  .welcome-hero {
    text-align: center;
    padding: 3rem 1rem 1rem 1rem;
    max-width: 700px;
    margin: 0 auto;
  }

  .welcome-hero h1 {
    font-size: 2.25rem;
    font-weight: 800;
    letter-spacing: -0.025em;
    margin-bottom: 0.75rem;
  }

  .hero-subtitle {
    font-size: 1.1rem;
    color: var(--t-foreground-muted, #64748b);
    line-height: 1.6;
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
    color: var(--t-foreground-muted, #64748b);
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
    color: var(--t-foreground-muted, #64748b);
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
    color: var(--t-foreground-muted, #64748b);
    line-height: 1.5;
  }

  .feature-item strong {
    color: var(--t-foreground, #0f172a);
    display: block;
    margin-bottom: 0.25rem;
  }
</style>
