# Config — `initMultistyleUI`

Source: `src/lib/config.js` (re-exports `src/lib/config.svelte.js`).

## `initMultistyleUI(options)`

```js
import { initMultistyleUI } from 'svelte-multistyle-ui';
initMultistyleUI({ style, theme, mode });
```

| Param | Type | Default | Purpose |
|---|---|---|---|
| `style` | string | `"material"` | global default visual style applied to every component |
| `theme` | string | `"default"` | global default color theme |
| `mode` | string | `"system"` | color mode: `"system"` (follow OS), `"light"`, or `"dark"` |

Call once near the root of the app (e.g. `+layout.svelte`, root `App.svelte`). In the browser it updates the shared reactive `defaults = $state({ style, theme, mode, systemDark })` object, which every component reads — so a later call, or `defaults.theme = "ocean"`, restyles the whole app. During SSR each request gets its own config object, so requests never share state. **Mutate properties, don't reassign.**

Per-component `style` / `theme` props always override the global default.

## `defaults`

The reactive `$state` object backing the globals. Importable for advanced use:

```js
import { defaults } from 'svelte-multistyle-ui';
// defaults.style, defaults.theme, defaults.mode, defaults.systemDark
```

`getMultistyleDefaults()` is also exported: call it during component init to get the config object the library components use (handy for your own style-aware components).

`systemDark` reads `matchMedia('(prefers-color-scheme: dark)')` live and updates when the OS preference changes, so `"system"` mode can resolve at runtime.

## `iconClass`

```js
import { iconClass } from 'svelte-multistyle-ui'; // "material-symbols-outlined"
```

The icon font class used by `Button`, `IconButton`, `Input` (`iconStart`/`iconEnd`), `Alert`, `Toast` to render named icons. Change it to match your icon library — e.g. set to `"material-icons"`, `"fas"`, etc. Components render `<i class="{iconClass}">{name}</i>` from the `icon` prop (where supported).

## Dark/light mode

`initMultistyleUI` applies the `dark`/`light` class to `<html>` for you and, in `mode: "system"`, re-applies it when the OS preference changes. Calling it again later (event handler, effect) switches style, theme and mode at runtime. If you never call `initMultistyleUI`, set the class yourself; two common patterns:

**Follow OS (mode: "system"):**
```svelte
<script>
  import { onMount } from 'svelte';
  onMount(() => {
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const apply = () => document.documentElement.classList.toggle('dark', mq.matches);
    apply();
    mq.addEventListener('change', apply);
  });
</script>
```

**Manual toggle:**
```svelte
<script>
  let dark = $state(false);
  $effect(() => document.documentElement.classList.toggle('dark', dark));
</script>
<Toggle bind:checked={dark} label="Dark mode" />
```

See `theme-system.md` for how `html.dark .theme-*` overrides work.