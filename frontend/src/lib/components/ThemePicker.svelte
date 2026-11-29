<script lang="ts">
  import { initMultistyleUI } from 'svelte-multistyle-ui';

  const themes = [
    { value: 'default', label: 'Default Blue' },
    { value: 'ocean', label: 'Ocean Cyan' },
    { value: 'forest', label: 'Forest Green' },
    { value: 'rose', label: 'Rose Pink' },
    { value: 'midnight', label: 'Midnight Indigo' },
    { value: 'gold', label: 'Gold Amber' },
    { value: 'slate', label: 'Slate Gray' },
    { value: 'candy', label: 'Candy Bright' },
    { value: 'storm', label: 'Storm Cool Gray' },
    { value: 'royal', label: 'Royal Purple' },
  ];

  let currentTheme = $state(localStorage.getItem('sprr_theme') || 'ocean');
  let isDark = $state(
    localStorage.getItem('sprr_mode') === 'dark' ||
    (!localStorage.getItem('sprr_mode') && window.matchMedia('(prefers-color-scheme: dark)').matches)
  );

  function applyConfig(theme: string, dark: boolean) {
    currentTheme = theme;
    isDark = dark;
    localStorage.setItem('sprr_theme', theme);
    localStorage.setItem('sprr_mode', dark ? 'dark' : 'light');

    if (dark) {
      document.documentElement.classList.add('dark');
      document.documentElement.classList.remove('light');
    } else {
      document.documentElement.classList.remove('dark');
      document.documentElement.classList.add('light');
    }

    const style = localStorage.getItem('sprr_style') || 'material';
    initMultistyleUI({
      style: style as any,
      theme: theme as any,
      mode: dark ? 'dark' : 'light',
    });
  }

  function handleThemeChange(theme: string) {
    applyConfig(theme, isDark);
  }

  function toggleDarkMode() {
    applyConfig(currentTheme, !isDark);
  }
</script>

<div class="theme-picker">
  <label for="theme-select" class="picker-label">Theme:</label>
  <select
    id="theme-select"
    class="select-control"
    value={currentTheme}
    onchange={(e) => handleThemeChange((e.target as HTMLSelectElement).value)}
  >
    {#each themes as t}
      <option value={t.value}>{t.label}</option>
    {/each}
  </select>

  <button
    type="button"
    class="mode-toggle"
    onclick={toggleDarkMode}
    title={isDark ? "Switch to Light Mode" : "Switch to Dark Mode"}
  >
    {isDark ? '🌙 Dark' : '☀️ Light'}
  </button>
</div>

<style>
  .theme-picker {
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
  .mode-toggle {
    padding: 0.4rem 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.875rem;
    cursor: pointer;
    font-weight: 500;
  }
  .mode-toggle:hover {
    background: var(--t-primary, #0066cc);
    color: #fff;
  }
</style>
