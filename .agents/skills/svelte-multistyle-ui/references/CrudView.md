# CrudView

Source: `src/lib/components/CrudView.svelte` · styles: `crudview-styles.css` · utils: `src/lib/utils/filter.js`, `src/lib/utils/dbmr.js`

Full CRUD list, filter, sort, pagination, bulk-actions, detail/edit view, and hierarchical child-resource scaffold. Works client-side or `serverSide` with `dbmr` v0.0.3 or any custom API.

## Props

| Prop | Type | Default | Notes |
|---|---|---|---|
| `title` | string | `"Items"` | header title |
| `subtitle` | string | `""` | header subtitle |
| `data` / `items` | array \| null (bindable) | `null` | dataset rows |
| `columns` | array | `[]` | `[{ key, label, type, options, primary, sortable, width, render }]` |
| `primaryKey` | string | `""` | column key triggering `titleAction` on click |
| `titleAction` | string | `"edit"` | `"edit"` \| `"view"` |
| `filterFields` | array | `[]` | overrides auto-inferred/discovered filter fields |
| `discovery` | object \| array \| null | `null` | `dbmr` `DISCOVER` payload (`{ columns }`) or custom array/object |
| `filters` | array (bindable) | `[]` | active filter rules |
| `search` | string (bindable) | `""` | quick search string |
| `conjunction` | string (bindable) | `"and"` | `"and"` \| `"or"` |
| `serverSide` | boolean | `false` | disables client-side filter/sort/slice; `onchange` fires once on mount to request the first page |
| `totalCount` | number \| null | `null` | server total match count for pagination when `serverSide` is true |
| `currentPage` | number (bindable) | `1` | 1-based page index |
| `perPage` | number (bindable) | `10` | rows per page |
| `perPageOptions` | array | `[5, 10, 25, 50]` | — |
| `sortKey` / `sortDirection` | string (bindable) | `""` / `"asc"` | `"asc"` \| `"desc"` |
| `mode` | string (bindable) | `"list"` | `"list"` \| `"view"` \| `"edit"` |
| `detailMode` | string | `"page"` | `"page"` \| `"drawer"` \| `"modal"` |
| `activeItem` | object \| null (bindable) | `null` | active row |
| `selectable` / `selected` | boolean / array (bindable) | `true` / `[]` | row selection |
| `allowCreate` / `allowView` / `allowEdit` / `allowDelete` / `allowArchive` / `allowAdd` / `allowExport` / `allowImport` | boolean | `true` | capability toggles (can be mapped from `OPTIONS` via `mapOptionsToCrudProps`) |
| `iconClass` / `icons` / `labels` | string / object / object | Material Icons / `{}` / `{}` | customize icon font class, icon names/SVGs, and UI labels |
| `actions` / `globalActions` | array \| fn / array | `null` | custom row actions (array or `(row) => [...]`) and toolbar actions |
| `showHeader` / `showCountBadge` / `showFilterBar` / `showSearch` / `enableSavedViews` / `allowAddView` | boolean | `true` | toggle header, count badge, filter bar (auto-hidden when no filterable columns), search, saved views |
| `drawerPosition` / `modalSize` / `searchKeys` | string / string / array | `"right"` / `"medium"` / `[]` | overlay & client search customization |
| `breadcrumbs` | array (bindable) | `[]` | hierarchical breadcrumbs |
| `childResource` / `childResources` | object / array | `null` / `[]` | nested child resources |
| `onchange` | function | — | `({ page, perPage, sortKey, sortDirection, filters, search, conjunction, activeView }) => void` |
| `onfiltersearch` | function \| null | `null` | `async (fieldKey, query, field) => Array` for searchable filter values |
| `onsave` | function | — | `async (draft, initial, { isNew }) => savedRecord \| false \| void` (throws to show error) |
| `ondelete` / `onbulkdelete` | function | — | `async (item \| items) => false \| void` (throws to show error) |
| `onexport` / `onimport` / `onarchive` / `oncreate` / `onview` / `onedit` | function | — | action callbacks |
| `children[].onadd` | function | — | `(parentItem) => void`; the child tab shows its Add button only when this is set |
| `filterBar` | snippet | — | custom filter bar snippet (replaces default `FilterBar`) |

## dbmr & Custom Backend Helpers

```js
import {
  createDbmrClient,
  normalizeDiscovery,
  mapOptionsToCrudProps,
  serializeDbmrQuery,
  buildDbmrFilterAst,
  serializeDbmrQueryBody
} from "svelte-multistyle-ui";
```

- `createDbmrClient(baseUrl, opts)` — provides `list()`, `discover()`, `options()`, `create()`, `update()`, `remove()`, `bulkRemove()`, `exportUrl()`, and `crudHandlers()` for spreading onto `<CrudView>`.
- `normalizeDiscovery(discovery)` — normalizes either `dbmr` `DISCOVER` (`{ columns }`) or custom arrays/objects into `FilterBar`/`CrudView` fields.
- `mapOptionsToCrudProps(optionsRes)` — maps `dbmr` `OPTIONS` methods to `allowCreate`, `allowView`, `allowEdit`, `allowDelete`, `allowExport`.
