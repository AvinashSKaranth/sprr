<script lang="ts">
  import { initMultistyleUI, Select } from 'svelte-multistyle-ui';

  const styles = [
    { value: 'material', label: 'Material Design' },
    { value: 'material3', label: 'Material 3' },
    { value: 'fluent', label: 'Microsoft Fluent' },
    { value: 'brutalist', label: 'Neo Brutalist' },
    { value: 'pixel', label: 'Pixel Retro' },
    { value: 'neon', label: 'Cyberpunk Neon' },
    { value: 'metro', label: 'Metro / Modern' },
    { value: 'bootstrap', label: 'Bootstrap' },
    { value: 'cartoon', label: 'Cartoon' },
    { value: 'illustration', label: 'Illustrated' },
    { value: 'carbon', label: 'IBM Carbon' },
    { value: 'liquid-glass', label: 'Liquid Glass' },
  ];

  let currentStyle = $state(localStorage.getItem('sprr_style') || 'material');

  function handleStyleChange(style: string) {
    currentStyle = style;
    localStorage.setItem('sprr_style', style);
    const theme = localStorage.getItem('sprr_theme') || 'ocean';
    const isDark = document.documentElement.classList.contains('dark');
    initMultistyleUI({
      style: style as any,
      theme: theme as any,
      mode: isDark ? 'dark' : 'light',
    });
  }
</script>

<div class="style-picker">
  <label for="style-select" class="picker-label">Style:</label>
  <select
    id="style-select"
    class="select-control"
    value={currentStyle}
    onchange={(e) => handleStyleChange((e.target as HTMLSelectElement).value)}
  >
    {#each styles as s}
      <option value={s.value}>{s.label}</option>
    {/each}
  </select>
</div>

<style>
  .style-picker {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
  }
  .picker-label {
    font-size: 0.875rem;
    font-weight: 600;
    color: var(--t-text, #333);
  }
  .select-control {
    padding: 0.4rem 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.875rem;
    cursor: pointer;
  }
</style>
