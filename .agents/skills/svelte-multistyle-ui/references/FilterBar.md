# FilterBar

Source: `src/lib/components/FilterBar.svelte` · styles: `filterbar-styles.css` · utils: `src/lib/utils/filter.js`, `src/lib/utils/dbmr.js`

Userflow-style filter builder with quick search, typed operator chips, saved views, and optional discovery/remote autocomplete (for `dbmr` `DISCOVER` or custom backends).

## Props

| Prop | Type | Default | Notes |
|---|---|---|---|
| `fields` | array | `[]` | `[{ key, label, type, options, mode, minSearchChars, onsearch }]` |
| `discovery` | object \| array \| null | `null` | `dbmr` `DISCOVER` payload (`{ columns }`) or custom array/object |
| `filters` | array (bindable) | `[]` | active filter rules `[{ id, field, operator, value }]` |
| `conjunction` | string (bindable) | `"and"` | `"and"` \| `"or"` |
| `search` | string (bindable) | `""` | debounced quick-search string |
| `searchPlaceholder` | string | `"Search by name..."` | — |
| `showSearch` | boolean | `true` | — |
| `views` | array (bindable) | `[]` | saved view presets `[{ id, label, filters, conjunction, search, custom }]` |
| `activeView` | string \| null (bindable) | `null` | active saved view id |
| `enableSavedViews` | boolean | `true` | — |
| `allowAddView` | boolean | `true` | — |
| `data` | array \| null | `null` | optional client-side dataset to filter |
| `filteredData` | array \| null (bindable) | `null` | filtered output when `data` is passed |
| `debounceMs` | number | `300` | search debounce in ms |
| `onsearch` | function | — | `(query) => void` |
| `onfilter` | function | — | `({ filters, conjunction, search, activeView }) => void` |
| `onfiltersearch` | function \| null | `null` | `async (fieldKey, query, field) => Array<string \| { value, label }>` |
| `onsaveview` | function | — | `(view) => void` |
| `ondeleteview` | function | — | `(viewId) => void` |
| `actions` | snippet | — | trailing toolbar actions |

Plus `style`, `theme` (optional). `...rest` spreads onto the root.

## Example

```svelte
<script>
  import { FilterBar } from "svelte-multistyle-ui";

  let filters = $state([]);
  let search = $state("");
</script>

<FilterBar
  discovery={{
    columns: [
      { name: "status", type: "string", mode: "fixed", values: ["open", "closed"] },
      { name: "email", type: "string", mode: "searchable" }
    ]
  }}
  bind:filters
  bind:search
  onfiltersearch={async (col, q) => [`${q}@example.com`]}
  onfilter={(params) => console.log(params)}
/>
```
