<script lang="ts">
  import { iconClass } from 'svelte-multistyle-ui';

  export interface QueryableOption {
    value: string;
    label: string;
    hint?: string;
    disabled?: boolean;
  }

  let {
    value = $bindable(''),
    selected = $bindable<string[]>([]),
    multiple = false,
    options = [],
    selectedLabel = '',
    onQuery,
    onSelect,
    placeholder = 'Select...',
    searchPlaceholder = 'Search...',
    ariaLabel = 'Select',
    disabled = false,
    compact = false,
  }: {
    value?: string;
    selected?: string[];
    multiple?: boolean;
    options?: QueryableOption[];
    selectedLabel?: string;
    onQuery?: (query: string) => Promise<QueryableOption[]>;
    onSelect?: (value: string, option: QueryableOption) => void;
    placeholder?: string;
    searchPlaceholder?: string;
    ariaLabel?: string;
    disabled?: boolean;
    compact?: boolean;
  } = $props();

  let open = $state(false);
  let searchQuery = $state('');
  let remoteOptions = $state<QueryableOption[] | null>(null);
  let searching = $state(false);
  let activeIndex = $state(-1);
  let rootEl = $state<HTMLDivElement | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let querySeq = 0;

  const activeOptions = $derived(remoteOptions ?? options);

  const filteredOptions = $derived.by(() => {
    if (onQuery) return activeOptions;
    const q = searchQuery.trim().toLowerCase();
    if (!q) return activeOptions;
    return activeOptions.filter(
      (o) =>
        o.label.toLowerCase().includes(q) ||
        (o.hint && o.hint.toLowerCase().includes(q)),
    );
  });

  const displayText = $derived.by(() => {
    if (multiple) {
      if (selected.length === 0) return placeholder;
      if (selected.length === 1) {
        return activeOptions.find((o) => o.value === selected[0])?.label ?? selectedLabel ?? '1 selected';
      }
      return `${selected.length} selected`;
    }
    const found =
      activeOptions.find((o) => o.value === value) ??
      options.find((o) => o.value === value);
    return found?.label ?? (selectedLabel || placeholder);
  });

  async function runQuery(q: string) {
    if (!onQuery) return;
    const seq = ++querySeq;
    searching = true;
    try {
      const res = await onQuery(q);
      if (seq === querySeq) {
        remoteOptions = res;
        activeIndex = res.length > 0 ? 0 : -1;
      }
    } catch {
      if (seq === querySeq) {
        remoteOptions = [];
      }
    } finally {
      if (seq === querySeq) {
        searching = false;
      }
    }
  }

  function handleSearchInput(e: Event) {
    const q = (e.currentTarget as HTMLInputElement).value;
    searchQuery = q;
    activeIndex = 0;
    if (!onQuery) return;
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      runQuery(q);
    }, 200);
  }

  function toggleOpen() {
    if (disabled) return;
    open = !open;
    if (open) {
      searchQuery = '';
      activeIndex = -1;
      if (onQuery && remoteOptions === null) {
        runQuery('');
      }
      queueMicrotask(() => searchInputEl?.focus());
    }
  }

  function choose(opt: QueryableOption) {
    if (opt.disabled) return;
    if (multiple) {
      if (selected.includes(opt.value)) {
        selected = selected.filter((v) => v !== opt.value);
      } else {
        selected = [...selected, opt.value];
      }
      onSelect?.(opt.value, opt);
    } else {
      value = opt.value;
      open = false;
      onSelect?.(opt.value, opt);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      open = false;
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (filteredOptions.length > 0) {
        activeIndex = (activeIndex + 1) % filteredOptions.length;
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (filteredOptions.length > 0) {
        activeIndex = (activeIndex - 1 + filteredOptions.length) % filteredOptions.length;
      }
    } else if (e.key === 'Enter' && activeIndex >= 0 && activeIndex < filteredOptions.length) {
      e.preventDefault();
      choose(filteredOptions[activeIndex]);
    }
  }

  $effect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (rootEl && !rootEl.contains(e.target as Node)) {
        open = false;
      }
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  });
</script>

<svelte:window onkeydown={open ? handleKeydown : undefined} />

<div class="qselect" class:compact bind:this={rootEl}>
  <button
    type="button"
    class="qselect-trigger"
    aria-label={ariaLabel}
    aria-expanded={open}
    aria-haspopup="listbox"
    {disabled}
    onclick={toggleOpen}
  >
    <span class="qselect-value">{displayText}</span>
    <i class="{iconClass} qselect-chevron" aria-hidden="true">unfold_more</i>
  </button>

  {#if open}
    <div class="qselect-menu" role="listbox" aria-multiselectable={multiple}>
      <div class="qselect-search-wrap">
        <i class="{iconClass} qselect-search-icon" aria-hidden="true">search</i>
        <input
          bind:this={searchInputEl}
          type="text"
          class="qselect-search"
          placeholder={searchPlaceholder}
          value={searchQuery}
          oninput={handleSearchInput}
        />
        {#if searchQuery}
          <button
            type="button"
            class="qselect-clear"
            aria-label="Clear search"
            onclick={() => {
              searchQuery = '';
              if (onQuery) runQuery('');
              searchInputEl?.focus();
            }}
          >
            <i class={iconClass} aria-hidden="true">close</i>
          </button>
        {/if}
      </div>

      <div class="qselect-list">
        {#if searching}
          <div class="qselect-empty">Searching…</div>
        {:else if filteredOptions.length === 0}
          <div class="qselect-empty">No matches found</div>
        {:else}
          {#each filteredOptions as opt, idx (opt.value)}
            {@const isSelected = multiple ? selected.includes(opt.value) : value === opt.value}
            <button
              type="button"
              role="option"
              aria-selected={isSelected}
              disabled={opt.disabled}
              class="qselect-option"
              class:selected={isSelected}
              class:active={idx === activeIndex}
              onclick={() => choose(opt)}
            >
              <span class="qselect-opt-main">
                <span class="qselect-opt-label">{opt.label}</span>
                {#if opt.hint}
                  <span class="qselect-opt-hint">{opt.hint}</span>
                {/if}
              </span>
              {#if isSelected}
                <i class="{iconClass} qselect-check" aria-hidden="true">check</i>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .qselect {
    position: relative;
    display: inline-block;
    min-width: 210px;
  }

  .qselect.compact {
    min-width: 190px;
    max-width: 260px;
  }

  .qselect-trigger {
    width: 100%;
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
    padding: 0.42rem 0.65rem;
    border: 1px solid var(--t-border);
    border-radius: var(--t-control-radius, 6px);
    background: var(--t-surface);
    color: var(--t-text);
    font: inherit;
    font-size: 0.85rem;
    font-weight: 500;
    cursor: pointer;
    text-align: left;
  }

  .qselect.compact .qselect-trigger {
    padding: 0.3rem 0.55rem;
    font-size: 0.82rem;
  }

  .qselect-trigger:hover:not(:disabled) {
    border-color: var(--t-primary);
  }

  .qselect-trigger:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  .qselect-value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qselect-chevron {
    font-size: 1rem;
    color: var(--t-text-hint);
    flex-shrink: 0;
  }

  .qselect-menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    min-width: 100%;
    width: 260px;
    z-index: 60;
    background: var(--t-surface);
    border: 1px solid var(--t-border);
    border-radius: var(--t-control-radius, 8px);
    box-shadow: var(--t-shadow-md, 0 8px 24px rgba(15, 23, 42, 0.14));
    overflow: hidden;
  }

  .qselect-search-wrap {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.45rem 0.6rem;
    border-bottom: 1px solid var(--t-border);
    background: var(--t-surface-bg);
  }

  .qselect-search-icon {
    font-size: 1rem;
    color: var(--t-text-hint);
  }

  .qselect-search {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--t-text);
    font: inherit;
    font-size: 0.84rem;
  }

  .qselect-clear {
    border: none;
    background: transparent;
    color: var(--t-text-hint);
    cursor: pointer;
    padding: 0;
    display: inline-flex;
    align-items: center;
  }

  .qselect-clear i {
    font-size: 0.95rem;
  }

  .qselect-list {
    max-height: 260px;
    overflow-y: auto;
    padding: 0.25rem;
  }

  .qselect-option {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.6rem;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--t-text);
    font: inherit;
    font-size: 0.84rem;
    text-align: left;
    cursor: pointer;
  }

  .qselect-option:hover:not(:disabled),
  .qselect-option.active:not(:disabled) {
    background: color-mix(in srgb, var(--t-primary) 10%, transparent);
  }

  .qselect-option.selected {
    color: var(--t-primary);
    font-weight: 600;
  }

  .qselect-option:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .qselect-opt-main {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
    flex: 1;
  }

  .qselect-opt-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qselect-opt-hint {
    font-size: 0.72rem;
    color: var(--t-text-hint);
    flex-shrink: 0;
  }

  .qselect-check {
    font-size: 1rem;
    color: var(--t-primary);
    flex-shrink: 0;
  }

  .qselect-empty {
    padding: 0.75rem;
    text-align: center;
    font-size: 0.82rem;
    color: var(--t-text-hint);
  }
</style>
