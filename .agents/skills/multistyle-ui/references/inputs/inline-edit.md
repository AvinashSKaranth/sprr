# InlineEdit

Click-to-edit single-line or multiline text field.

## Declarative
```html
<div data-ms-inline-edit data-ms-label="project name">multistyle-ui</div>

<div data-ms-inline-edit data-ms-multiline data-ms-rows="3"
     data-ms-label="notes" data-placeholder="Click to add notes..."></div>
```

## JS API
```js
const api = MS.inlineEdit('#title', {
  value: 'Initial',
  multiline: false,
  rows: 3,
  maxlength: 120,
  onUpdate: (next, prev) => console.log(next, prev),
});
// api.value = 'New'; api.setDisabled(true); api.edit();
```
- `Enter` (or `Ctrl/Cmd+Enter` in multiline) or blur commits and dispatches `ms:inline-edit` (`detail: { value, previousValue }`) and `change`.
- `Escape` cancels and restores focus.
