# Build the interactive wireframe

The wireframe must let a reviewer click through **every screen, every CRUD action, every lifecycle transition, and every flow** in `screens.md`, `domain.md`, and `brd.md`. A pretty shell with three screens is a failed wireframe.

## Inputs

`domain.md`, `screens.md`, `stories.md`, `brd.md`, `brief.md` (ADR UI direction). Read the [`multistyle-ui` skill](../../multistyle-ui/SKILL.md) and the references for the components you use (CrudView, table, filter-bar, modal, drawer, tabs, stepper, toast). If the skill is missing, install it with `npx skills add https://github.com/AvinashSKaranth/multistyle-ui --skill multistyle-ui --yes`.

## Build order

1. **Shell.** Copy [`wireframe-shell.html`](wireframe-shell.html). Apply `style-*`, `theme-*`, and `mode-*` from the brief to `body`. Add navigation grouped by module, plus a separate **demo bar** with role switcher and failure toggles (simulate 403, 409, validation error, empty data).
2. **Fixtures.** In the root `wireframe()` factory, create realistic seed data for every `ENT-xx`: 5–15 rows each, with real-looking values and every lifecycle state represented. Use field names from `domain.md`. Relations must line up.
3. **Module by module.** For each module, build all its `SCR-xx` views before moving on, then run the smoke test:
   - **List screens:** the columns, filters, search, sort, and bulk actions from `screens.md`. Empty state when the data is empty.
   - **Forms:** every editable field from the entity's field table, with matching input types (`date`, `number`, `select` for enums and relations) and inline validation messages for the declared rules.
   - **Detail screens:** all fields, related records, activity/audit list, and the transition buttons allowed for the current state and role.
   - **Transitions:** one button per `TR-xx`, with `data-action="TR-xx"`. It changes state in memory, applies the guard (disabled with a reason when blocked), and shows the side effect (toast, notification badge, audit row).
   - **Board, calendar, and dashboard views** when `screens.md` declares them. Dashboards compute from fixtures, never from hard-coded numbers.
4. **Flows.** Make sure each `FLOW-xx` can be completed by clicking, from its start screen to its success screen.

## Traceability attributes (validated)

| Attribute | On | Example |
|---|---|---|
| `data-screen="SCR-03"` | The section rendering that screen | `<section data-screen="SCR-03" x-show="view==='SCR-03'">` |
| `data-action="TR-02"` | The button performing that transition | `<button data-action="TR-02" @click="transition(order,'TR-02')">Accept</button>` |
| `data-story="US-004 US-005"` | Screen sections (space-separated list) | |
| `data-flow="FLOW-01"` | Start screen or step of a flow | |

Form field labels must use the domain field names, humanised: `due_date` becomes "Due date". The validator matches labels against field names.

## Alpine and MultiStyle rules

- Load MultiStyle before Alpine. Define `wireframe()` as a classic script before deferred Alpine runs. Declare every property and handler up front, with null-safe defaults.
- Use `x-if` for content that depends on data that is absent at startup. `x-show` still evaluates its bindings.
- Keep all fixtures and mutations in the root component. Give each tab, dialog, or selection one owner. Run `$nextTick` before initialising DOM-dependent controls.
- Use semantic HTML, real labels, and native dialogs with Escape handling and focus restoration. Wide tables scroll inside their own container, and the page never overflows the viewport at 390 px.

## Check after each module and at the end

```bash
node .agents/skills/grill/scripts/smoke-wireframe.mjs "<req>/wireframe.html"
node .agents/skills/grill/scripts/validate-grill-output.mjs "<req>" --wireframe-only
```

Fix the first JavaScript error before touching individual bindings: a cascade of missing-property errors usually means the root factory is broken. Write to a staging file and replace `wireframe.html` only after it passes.

To have the wireframe built independently, delegate to [`wireframe-builder`](../../../agents/wireframe-builder.md) with this guide and the requirement folder.
