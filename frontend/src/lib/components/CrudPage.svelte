<!-- Generic list/create/edit/delete page for a dbmr resource. Used by `npm run gen:crud` pages. -->
<script lang="ts" module>
  export interface Field {
    name: string;
    type: 'string' | 'text' | 'integer' | 'numeric' | 'boolean' | 'datetime';
    required?: boolean;
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { crud } from '../api';
  import { EditStore } from '../edit.svelte';
  import { session } from '../session.svelte';
  import { t } from '../i18n.svelte';
  import { toast } from '../toast.svelte';

  type Row = Record<string, any> & { version?: number };

  let { title, resource, module, pk, fields }: { title: string; resource: string; module: string; pk: string; fields: Field[] } =
    $props();

  const api = $derived(crud<Row>(resource));
  let rows = $state<Row[]>([]);
  let search = $state('');
  let creating = $state<Row | null>(null);
  const editor = new EditStore<Row>(
    (cur) => api.get(cur[pk]),
    (cur, body) => api.update(cur[pk], body),
  );

  async function load() {
    try {
      rows = (await api.list(search)).data;
    } catch (e: any) {
      toast.error(e.message);
    }
  }
  onMount(load);

  /** Drops empty inputs and coerces numbers. */
  function clean(r: Row): Row {
    const out: Row = {};
    for (const f of fields) {
      const v = r[f.name];
      if (v === '' || v === undefined) continue;
      out[f.name] = f.type === 'integer' || f.type === 'numeric' ? Number(v) : v;
    }
    return out;
  }

  async function create(e: Event) {
    e.preventDefault();
    try {
      await api.create(clean(creating!));
      creating = null;
      load();
    } catch (err: any) {
      toast.error(err.message);
    }
  }

  async function save(e: Event) {
    e.preventDefault();
    editor.draft = clean(editor.draft as Row);
    if (await editor.save()) load();
  }

  async function remove(r: Row) {
    if (!confirm(`${t('common.delete')} #${r[pk]}?`)) return;
    try {
      await api.remove(r[pk]);
      load();
    } catch (err: any) {
      toast.error(err.message);
    }
  }
</script>

{#snippet inputs(target: Row)}
  {#each fields as f (f.name)}
    <label>
      <span>{f.name}{f.required ? ' *' : ''}</span>
      {#if f.type === 'boolean'}
        <input type="checkbox" bind:checked={target[f.name]} />
      {:else if f.type === 'text'}
        <textarea rows="3" required={f.required} bind:value={target[f.name]}></textarea>
      {:else}
        <input
          type={f.type === 'integer' || f.type === 'numeric' ? 'number' : 'text'}
          step={f.type === 'numeric' ? 'any' : undefined}
          placeholder={f.type === 'datetime' ? '2026-01-31T09:00:00Z' : undefined}
          required={f.required}
          bind:value={target[f.name]}
        />
      {/if}
    </label>
  {/each}
{/snippet}

<div class="crud">
  <div class="bar">
    <h2>{title}</h2>
    <input type="search" placeholder="Search…" bind:value={search} onchange={load} />
    {#if session.can(module, 'write')}
      <button class="primary" onclick={() => (creating = {})}>+ {t('common.create')}</button>
    {/if}
  </div>

  {#if creating}
    <form class="panel" onsubmit={create}>
      {@render inputs(creating)}
      <div class="row">
        <button type="button" onclick={() => (creating = null)}>{t('common.cancel')}</button>
        <button class="primary">{t('common.create')}</button>
      </div>
    </form>
  {/if}

  {#if editor.base}
    <form class="panel" onsubmit={save}>
      {#if editor.conflict}
        <p class="warn">{t('common.conflict')}</p>
        <div class="row">
          <button type="button" onclick={() => editor.reload()}>{t('common.reload')}</button>
          <button type="button" onclick={async () => { if (await editor.overwrite()) load(); }}>{t('common.overwrite')}</button>
        </div>
      {/if}
      {#if editor.error}<p class="warn">{editor.error}</p>{/if}
      {@render inputs(editor.draft as Row)}
      <div class="row">
        <button type="button" onclick={() => editor.close()}>{t('common.cancel')}</button>
        <button class="primary" disabled={editor.saving || !!editor.conflict}>{t('common.save')}</button>
      </div>
    </form>
  {/if}

  <table>
    <thead>
      <tr><th>#</th>{#each fields as f (f.name)}<th>{f.name}</th>{/each}<th></th></tr>
    </thead>
    <tbody>
      {#each rows as r (r[pk])}
        <tr>
          <td>{r[pk]}</td>
          {#each fields as f (f.name)}<td>{r[f.name] ?? ''}</td>{/each}
          <td class="actions">
            {#if session.can(module, 'update')}
              <button onclick={() => editor.open(r, fields.map((f) => f.name))}>Edit</button>
            {/if}
            {#if session.can(module, 'delete')}
              <button class="danger" onclick={() => remove(r)}>{t('common.delete')}</button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .crud { display: flex; flex-direction: column; gap: 1rem; }
  .bar { display: flex; gap: 0.75rem; align-items: center; flex-wrap: wrap; }
  .bar h2 { margin: 0; flex: 1; }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: 10px;
    padding: 1rem;
  }
  label { display: flex; flex-direction: column; gap: 0.2rem; }
  .row { display: flex; gap: 0.5rem; justify-content: flex-end; }
  input:not([type='checkbox']), textarea {
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-background);
    color: var(--t-foreground);
  }
  button {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-surface);
    color: var(--t-foreground);
    cursor: pointer;
  }
  button.primary { background: var(--t-primary); color: var(--t-primary-foreground); border-color: var(--t-primary); }
  button.danger { color: var(--t-danger); border-color: var(--t-danger); }
  .warn { color: var(--t-danger); }
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: 0.45rem; border-bottom: 1px solid var(--t-border); text-align: left; font-size: 0.9rem; }
  .actions { white-space: nowrap; text-align: right; }
</style>
