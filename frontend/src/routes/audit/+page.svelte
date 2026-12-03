<script lang="ts">
  import { onMount } from 'svelte';
  import { CrudView } from 'svelte-multistyle-ui';
  import { dbmr } from '$lib/api/dbmr';
  import { api } from '$lib/api';
  import { toast } from '$lib/toast.svelte';

  type Row = Record<string, any>;
  type Params = {
    page: number;
    perPage: number;
    sortKey: string;
    sortDirection: string;
    filters: any[];
    search: string;
    conjunction: string;
  };

  const client = dbmr('/api/audit', 'audit_log_id');

  const columns = [
    { key: 'action', label: 'Action', type: 'badge', primary: true },
    { key: 'resource', label: 'Resource' },
    { key: 'resource_id', label: 'Resource' },
    { key: 'user_id', label: 'Actor' },
    { key: 'created_at', label: 'Timestamp (UTC)' },
    { key: 'details', label: 'Details' },
  ];

  let rows = $state<Row[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let discovery = $state<any>(null);
  let tenantName = $state('');
  let params = $state<Params>({
    page: 1,
    perPage: 10,
    sortKey: 'audit_log_id',
    sortDirection: 'desc',
    filters: [],
    search: '',
    conjunction: 'and',
  });

  async function load(p: Partial<Params> = {}) {
    params = { ...params, ...p };
    loading = true;
    try {
      const res = await client.list(params);
      rows = res.data ?? [];
      total = res.count ?? rows.length;
    } catch (e: any) {
      toast.error(e.message || 'Failed to fetch audit records.');
    } finally {
      loading = false;
    }
  }

  onMount(async () => {
    const [disc, tRes] = await Promise.all([
      client.discover().catch(() => null),
      api.currentTenant().catch(() => null),
    ]);
    discovery = disc;
    tenantName = tRes?.name ?? '';
  });
</script>

<CrudView
  title="Immutable Audit Trail"
  subtitle={tenantName ? `ALCOA+ hash-chained log for ${tenantName}` : 'ALCOA+ hash-chained log'}
  bind:data={rows}
  bind:sortKey={params.sortKey}
  bind:sortDirection={params.sortDirection}
  {columns}
  {discovery}
  {loading}
  serverSide
  totalCount={total}
  idField="audit_log_id"
  primaryKey="action"
  titleAction="view"
  searchPlaceholder="Search action, resource, or actor…"
  allowCreate={false}
  allowAdd={false}
  allowEdit={false}
  allowDelete={false}
  allowArchive={false}
  allowImport={false}
  allowExport={true}
  selectable={false}
  onchange={(p: Params) => load(p)}
  onfiltersearch={(key: string, q: string) => client.discover(key, q)}
  onexport={() => window.open(client.exportUrl(params, 'csv'), '_blank')}
>
  {#snippet cell({ item, column }: { item: Row; column: any })}
    {#if column.key === 'action'}
      <span class="action-badge">{item.action}</span>
    {:else if column.key === 'resource_id'}
      <code>{item.resource_id}</code>
    {:else if column.key === 'details'}
      {#if item.details}
        <code class="details-code">{typeof item.details === 'string' ? item.details : JSON.stringify(item.details)}</code>
      {:else}
        <span class="muted">—</span>
      {/if}
    {:else}
      {item[column.key] ?? '—'}
    {/if}
  {/snippet}
</CrudView>

<style>
  .action-badge {
    display: inline-block;
    font-size: 0.72rem;
    font-weight: 700;
    padding: 0.18rem 0.45rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--t-primary) 12%, transparent);
    color: var(--t-primary);
  }

  .details-code {
    display: inline-block;
    max-width: 280px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.75rem;
    color: var(--t-text-hint);
  }

  .muted {
    color: var(--t-text-hint);
  }
</style>
