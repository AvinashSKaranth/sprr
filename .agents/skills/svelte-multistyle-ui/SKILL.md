---
name: svelte-multistyle-ui
description: How to use, configure, and theme the svelte-multistyle-ui Svelte 5 component library. Use this skill whenever the user is working with svelte-multistyle-ui — importing components, choosing a visual style (material, material3, fluent, brutalist, pixel, neon, metro, bootstrap, cartoon, illustration, carbon, liquid-glass), choosing or creating a color theme (default, ocean, forest, rose, midnight, gold, slate, candy, storm, royal, or a custom `.theme-*` preset), wiring dark/light mode, calling `initMultistyleUI`, using the `portal` action, or asking what components/props are available. Trigger it even when the user doesn't name the library explicitly but is building a Svelte 5 UI with multi-style/multi-theme components, asks for Material/Fluent/Brutalist/Liquid-Glass style components, or wants to create a custom color theme with `--t-*` tokens. Do NOT use for general Svelte, Tailwind, or chart.js questions unrelated to this library.
---

# svelte-multistyle-ui

A Svelte 5 component library where every component renders in many visual **styles** (Material, Fluent, Brutalist, Liquid Glass, …) and many color **themes** (default, ocean, forest, …). Use this skill to help users consume the library and to write custom themes.

## How the style/theme split works

Every component accepts two props:

- **`style`** — the visual design language. Default `"material"`. Applied as class `s-<component>-<style>`.
- **`theme`** — the color palette. Default `"default"`. Applied as class `theme-<theme>`.

```svelte
<Button style="brutalist" theme="forest">Save</Button>
```

Both are optional. If omitted, the component falls back to the global defaults set by `initMultistyleUI` (see `references/config.md`). Per-component props always win over the global default.

## Quick start (consuming app)

```bash
pnpm add svelte-multistyle-ui chart.js mermaid
```

```js
// +layout.svelte or root
import 'svelte-multistyle-ui/theme.css';   // full preset set (+ dark mode overrides)
// OR, to define your own themes:
// import 'svelte-multistyle-ui/theme-base.css';  // only --t-* token defaults, no presets
```

```svelte
<script>
  import { initMultistyleUI, Button } from 'svelte-multistyle-ui';
  initMultistyleUI({ style: 'material', theme: 'ocean', mode: 'system' });
</script>

<Button>Click me</Button>
```

Dark/light mode is toggled by adding `dark` / `light` classes to `<html>`. `mode: "system"` makes the library follow the OS preference. See `references/config.md`.

## Custom Page Starter Snippet (Svelte 5 Runes)

Always import library components instead of bare HTML `<input>` / `<textarea>` / `<select>` / `<button>`, and use `--t-*` tokens (e.g. `var(--t-surface)`, `var(--t-text)`, `var(--t-border)`, `var(--t-primary)`):

```svelte
<script>
  import { Button, Input, Textarea, Select, Card, FilterBar, TextEditor, RichTextView } from 'svelte-multistyle-ui';
  let title = $state(''), category = $state('news'), body = $state(''), summary = $state('');
  let filters = $state([]), search = $state('');
  const options = [{ value: 'news', label: 'News' }, { value: 'guide', label: 'Guide' }];
</script>
<Card><Input label="Title" bind:value={title} /><Select label="Category" {options} bind:value={category} />
  <Textarea label="Summary" bind:value={summary} /><TextEditor label="Body" bind:value={body} />
  <Button variant="filled" onclick={() => {}}>Save</Button></Card>
```

> **Security:** Never render `TextEditor` / `RichTextEditor` output with raw `{@html}` without sanitizing. Use `<RichTextView html={body} />` or `sanitizeHtml(body)`.

## Available styles (13)

| Style | Notes |
|---|---|
| `material` | default — Material Design |
| `material3` | Material 3 pill buttons |
| `fluent` | Microsoft Fluent |
| `brutalist` | square corners, hard shadows |
| `pixel` | retro pixel art |
| `neon` | cyberpunk glow |
| `metro` | Windows Metro/Modern |
| `bootstrap` | Bootstrap-like |
| `cartoon` | playful cartoon |
| `illustration` | illustrated look |
| `carbon` | IBM Carbon |
| `liquid-glass` | glassmorphism blur |

Not every component has an explicit override for every style — when a component has no `<component>-<style>` override it falls back to the style's base look. Floating-label form fields (Input/Textarea/Select) are enabled for `material`, `material3`, `fluent`, `carbon`, `bootstrap` only.

## Available themes (10 presets)

| Theme | Vibe | Dark-native? |
|---|---|---|
| `default` | corporate blue | no |
| `ocean` | blue/cyan | no |
| `forest` | green | no |
| `rose` | pink/red, rounded | no |
| `midnight` | deep indigo | **yes** |
| `gold` | amber/yellow | no |
| `slate` | neutral gray, thin border | no |
| `candy` | hot pink, very rounded | no |
| `storm` | cool gray | **yes** |
| `royal` | purple | **yes** |

Dark-native themes ship dark surfaces in both modes; the others flip to a dark palette under `html.dark`. To make your own, see `references/theme-system.md`.

## Writing a custom theme

Two paths — pick based on how much you want to override. Full guide in `references/theme-system.md`.

**Minimal:** import only the base and define a single preset class:

```css
/* your app's css, after importing theme-base.css */
.theme-brand {
  --t-primary: #ff5722;
  --t-secondary: #ff9800;
  --t-card-radius: 16px;
  --t-btn-radius: 10px;
}
html.dark .theme-brand {
  --t-surface: #1a1a1a;
  --t-text: #f5f5f5;
  /* …override dark values… */
}
```

```svelte
<Button theme="brand">Save</Button>
```

Only override the tokens you want to change — every unset token inherits the base default. Never hardcode colors inside component `<component>-styles.css`; always override `--t-*` tokens so all components stay consistent.

## Components

Each exported component has a reference page under `references/`. Open the relevant page for its props, bindings, snippets, and callbacks.

**Forms** — `references/<name>.md`:
[Input](references/Input.md) · [Button](references/Button.md) · [IconButton](references/IconButton.md) · [Textarea](references/Textarea.md) · [InlineEdit](references/InlineEdit.md) · [TextEditor (alias RichTextEditor)](references/TextEditor.md) · [CodeEditor](references/CodeEditor.md) · [Select](references/Select.md) · [MultiSelect](references/MultiSelect.md) · [Checkbox](references/Checkbox.md) · [Radio](references/Radio.md) · [Toggle](references/Toggle.md) · [Slider](references/Slider.md) · [FileUpload (alias FileDropzone)](references/FileUpload.md) · [DatePicker](references/DatePicker.md) · [DropdownMenu](references/DropdownMenu.md) · [SortableList](references/SortableList.md)

**Layout** — [Card](references/Card.md) · [Divider](references/Divider.md) · [Tabs](references/Tabs.md) · [Carousel](references/Carousel.md) · [Accordion](references/Accordion.md) · [Modal](references/Modal.md) · [Drawer](references/Drawer.md) · [CommandPalette](references/CommandPalette.md) · [Row](references/Row.md) · [Column](references/Column.md) · [Grid](references/Grid.md)

**Navigation** — [Breadcrumb](references/Breadcrumb.md) · [Pagination](references/Pagination.md) · [Stepper](references/Stepper.md)

**Data display** — [Avatar](references/Avatar.md) · [Chip](references/Chip.md) · [Tooltip](references/Tooltip.md) · [ProgressBar](references/ProgressBar.md) · [Table](references/Table.md) · [Spinner](references/Spinner.md) · [Skeleton](references/Skeleton.md) · [ButtonGroup](references/ButtonGroup.md)

**Feedback** — [Alert](references/Alert.md) · [Rating](references/Rating.md) · [Popover](references/Popover.md) · [Toast](references/Toast.md)

**Charts** (imported from `svelte-multistyle-ui/charts`; shared Chart.js props in [charts-base](references/charts-base.md)) — [BarChart](references/BarChart.md) · [LineChart](references/LineChart.md) · [PieChart](references/PieChart.md) · [DoughnutChart](references/DoughnutChart.md) · [RadarChart](references/RadarChart.md) · [PolarAreaChart](references/PolarAreaChart.md) · [ScatterChart](references/ScatterChart.md) · [BubbleChart](references/BubbleChart.md) · [StackedBarChart](references/StackedBarChart.md) · [StackedLineChart](references/StackedLineChart.md) · [ComboChart](references/ComboChart.md) · [MermaidChart for text-defined diagrams](references/MermaidChart.md)

**Advanced** — [GraphEditor for flowcharts, blueprints, and subgraphs](references/GraphEditor.md) · [FAB](references/FAB.md) · [FilterBar](references/FilterBar.md) · [CrudView (with dbmr / custom discovery, `hiddenOnCreate`/`hiddenOnEdit`/`immutableOnEdit`, `richtext`/`file` fields, 409 Reload/Overwrite via `onreload`, `requireReason` actions)](references/CrudView.md)

**Config & actions** — [config (initMultistyleUI)](references/config.md) · [theme-system](references/theme-system.md) · [portal](references/portal.md) · [generator CLI](references/generator-cli.md)

## CLI generator

The library ships a YAML → Svelte page generator under `cli/`. It is exposed as the `svelte-multistyle-ui generate` command and the `pnpm gen` script.

```bash
npx svelte-multistyle-ui generate --input page.yaml --output ./src/routes/example/+page.svelte
```

The generator auto-detects three YAML input styles:

**1. Compact tree DSL (recommended)** — component names as keys, children as lists, props as inline mappings:

```yaml
Card:
  - Row:
      - Input:
          label: Username
          placeholder: Enter name
      - Button:
          label: Submit
```

You can also write a root-level list where every top-level item is its own `Card`:

```yaml
- Card:
    - Row:
        - Input:
            label: Username
- Card:
    - Row:
        - Button:
            label: Submit
```

**2. Inline shorthand** — for quick one-liners:

```yaml
Card
  Row
    Input: { label: Username }
    Button: { label: Submit }
```

**3. Verbose schema** — explicit `body` / `state` arrays for full control:

```yaml
state:
  - { name: username, type: string, default: "" }
body:
  - component: Input
    props:
      label: Username
    bind: username
```

### Generator features

- **Auto-bind** gives controls such as `Input`, `Textarea`, `InlineEdit`, and `CodeEditor` a `$state` variable and a `bind:value` directive. Use the verbose schema to initialize a `GraphEditor` binding with a graph object. [Generator binding reference](references/generator-cli.md#auto-binding)
- **Fake data**: if `options` are missing on `Select` / `MultiSelect`, or `data` is missing on `Table` / chart components, plausible defaults are injected.
- **Option conversion**: a plain string list like `options: [Apple, Banana]` is converted into `{value, label}` objects automatically; you can also write `{value, label}` objects directly.
- **Lightweight output**: generated `.svelte` files import components from `svelte-multistyle-ui`, declare `$state` vars, include an empty `onMount` stub, and emit markup — no dark/light mode effects or boilerplate.

### Generator CLI options

```bash
npx svelte-multistyle-ui generate \
  --input page.yaml \
  --output ./src/routes/page.svelte \
  --style material \
  --theme ocean \
  --mode light \
  --dry-run        # print to stdout, do not write a file
  --watch          # re-generate on YAML changes
```

When working inside the `svelte-multistyle-ui` repo, see `package.json` scripts: `pnpm gen` and `pnpm gen:sample`.

## Conventions to follow when advising users

- Every styled component takes `style` and `theme`; both optional, default to global `defaults`.
- Check the component reference for where extra attributes are forwarded. For example, `CodeEditor` forwards them to its editable textarea, and `InlineEdit` exposes an explicit `aria-label` prop.
- Two-way binding uses Svelte 5 `$bindable` props (e.g. `bind:value`, `bind:checked`, `bind:open`).
- This library uses **callback props** (`onclick`, `onclose`, `ondismiss`, per-item `onclick`), not Svelte's `createEventDispatcher`. Tell users to pass handlers as props.
- Content is rendered via Svelte 5 snippets (`{#snippet children()}…{/snippet}` and `{@render children?.()}`). For components that take a trigger + content (Popover), there is a named `content` snippet.
- Overlays (`Modal`, `Drawer`, `CommandPalette`) use the `portal` action to escape transformed ancestors.

## When working inside this repo (library dev)

If the user is editing the library itself (adding a component, a style override, or a theme preset), also read the project `CLAUDE.md` — it has the conventions for the two-prop API, class naming (`s-<component>`, `s-<component>-<style>`, `theme-<theme>`), and where styles live (`<component>-styles.css`). This skill focuses on *using* the library and *theming* it; the repo `CLAUDE.md` focuses on *extending* it.
