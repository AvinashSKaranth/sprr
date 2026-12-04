# FilterBar

Search bar + structured filter chips, AND/OR conjunction, saved views, and `dbmr` query/AST serialization.

## Declarative
```html
<div data-ms-filter-bar data-ms-config='{
  "fields": [
    {"key":"name","label":"Name","type":"text"},
    {"key":"status","label":"Status","type":"select","options":["active","draft","archived"]},
    {"key":"score","label":"Score","type":"number"}
  ]
}'></div>
```

## JS API
```js
const fb = MS.filterBar('#filters', {
  fields: [...],
  data: items, // optional client-side array
  onfilter: ({ filters, conjunction, search, filteredData }) => {},
});
```
- Events: `ms:filter` (`detail: { filters, conjunction, search, filteredData }`), `ms:search` (`detail: { search }`).
- Utilities on `MS.filter`: `filterItems`, `getOperatorsForType`, `isUnaryOperator`, `evaluateCondition`, `serializeDbmrQuery`, `buildDbmrFilterAst`, `serializeDbmrQueryBody`.
