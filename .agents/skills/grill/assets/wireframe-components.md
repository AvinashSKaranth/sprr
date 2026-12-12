# Wireframe component catalog — workflow patterns and custom widgets

Copy a pattern, adapt it to the module's entities, and keep it working: every control must do something (open, filter, transition, close-and-return). Patterns assume the shell engine (`list`, `find`, `name`, `human`, `tone`, `can`, `transitionsFor`, `blocked`, `auditFor`, `openForm`, `toast`, `go`) and the shell pattern CSS (`wf-pane`, `wf-pane-backdrop`, `wf-tabs`, `wf-stats`/`wf-stat`, `wf-chart`/`wf-chart-bar`, `wf-progress`, `wf-avatar`, `wf-wizard-nav`, `wf-split`, `wf-board`, `wf-feed`, `wf-kv`, `wf-empty`). Product-specific widgets beyond these belong in the module file as `wf-`-prefixed markup + `<style>` — build them, reuse them across the module's screens, and keep colours on `--ms-c-*` tokens.

Pick the pattern from `screens.md` (each SCR declares its Pattern and host). The defaults: **detail → slide-over**, **short create → modal** (shared `openForm`), **long create → wizard**, **facets of one record → tabs**, **browse+inspect at once → split**, **destination you stay in → page**.

---

## 1. Slide-over detail (host: the list/board/calendar section)

The host section owns the open state; the detail section (`data-screen` on the pane) lives inside it and has **no route**. Closing returns to the host exactly as it was — filters, scroll, selection untouched. Flow steps: click the row → `see` the detail → click Close (`data-test="close-pane"`) → `see` the host heading again.

```html
<section data-screen="SCR-01" data-story="US-001" x-show="is('SCR-01')" x-data="{ paneId: null }">
  <div class="wf-head"><h1>Tasks</h1><button data-test="new-task" @click="openForm('task')">New task</button></div>
  <!-- list rows open the pane instead of navigating -->
  <tr @click="paneId = t.id" :data-test="'task-' + t.id">…</tr>

  <template x-if="paneId">
    <div data-screen="SCR-04" x-data="{ get t() { return find('task', paneId) || {} } }">
      <div class="wf-pane-backdrop" @click="paneId = null"></div>
      <aside class="wf-pane" aria-label="Task detail">
        <div class="wf-head">
          <h2 x-text="t.title"></h2>
          <button class="outline" data-test="close-pane" @click="paneId = null">Close</button>
        </div>
        <dl class="wf-kv">…fields…</dl>
        <template x-for="tr in transitionsFor('task', t)" :key="tr.id">
          <button :data-action="tr.id" :disabled="!!blocked(tr, t)" @click="transition(tr.id, t)" x-text="tr.label"></button>
        </template>
        <button class="outline" x-show="can('update','task',t)" @click="openForm('task', t)">Edit</button>
        <ul class="wf-feed"><template x-for="a in auditFor('task', t.id)" :key="a.id"><li><span x-text="a.at"></span> · <strong x-text="a.who"></strong> <span x-text="a.what"></span></li></template></ul>
      </aside>
    </div>
  </template>
</section>
```

## 2. Master–detail split (browse and inspect without losing place)

Host section with `x-data="{ sel: null }"`; left column a compact list (`list(entity)`), right column the selected record (`find(entity, sel) || {}`). Row click sets `sel`; on mobile the grid stacks (`.wf-split` already collapses under 860px).

**Landing-page variant (My Tasks-style):** reuse the *same slide-over pane* (§1) docked instead of overlaying — pane gets `.wf-pane-split` (fixed right, `width:min(38rem,45vw)`, no backdrop, lower z-index), the host section gets `.wf-split-host` (`padding-right:min(38rem,45vw)`, collapsing to 0 under 860px where the pane goes full-width), and `openPane(id)` records the host (`paneHost = screen === 'SCR-14' ? 'my' : 'other'`; backdrop renders only when not split). Pattern per surface context: project views → overlay slide-over; landing/My Tasks → in-flow split, list stays interactive. The origin row carries the selected highlight whenever its pane is open.

**Pane anatomy (header):** icon toolbar (assignee avatars · due date · ♥ count · 🏷 · ⛓ subtasks · 📎 · 🗑 · ✕), privacy strip with action when private, title row = circle complete toggle (`.wf-complete-circle`, bound `:data-action` to the complete/reopen transition, disabled with the `wf-why` guard reason visible) + large title text, then tabs. Comment composer is a **sticky pane footer** (avatar + textarea + followers/follow + Post), visible without switching tabs. Circles (`.wf-complete-circle`, `.done` filled with ✓) replace square checkboxes for completion in rows and pane alike; bulk selection stays a hover checkbox (§11).

## 3. Wizard create (long/multi-part forms)

Local step state on the section; final step submits through the shared form machinery so validation, hooks, and toasts behave identically:

```html
<section … x-data="{ step: 0, draft: {} }">
  <ol class="wf-steps">
    <li :class="step === 0 ? 'wf-now' : step > 0 ? 'wf-done' : ''">Basics</li>
    <li :class="step === 1 ? 'wf-now' : step > 1 ? 'wf-done' : ''">People & dates</li>
    <li :class="step === 2 ? 'wf-now' : ''">Review</li>
  </ol>
  <div x-show="step === 0"><label>Title <input x-model="draft.title"></label></div>
  <div x-show="step === 1"><label>Assignee <select x-model="draft.assignee_id">…</select></label></div>
  <div x-show="step === 2"><dl class="wf-kv"><dt>Title</dt><dd x-text="draft.title"></dd></dl></div>
  <div class="wf-wizard-nav">
    <button class="outline" x-show="step > 0" @click="step--">Back</button>
    <span></span>
    <button x-show="step < 2" @click="step++">Continue</button>
    <button x-show="step === 2" data-test="save" @click="formEntity = 'task'; errors = {}; draft = { ...draft }; submitForm(); step = 0">Create task</button>
  </div>
</section>
```

Only required inputs per step (ux skill §1); validate with a `rule`-style message before advancing when a step's field is mandatory.

## 4. Tabs detail (facets of one record)

```html
<section … x-data="{ tab: 'overview' }">
  <div class="wf-tabs" role="tablist">
    <button role="tab" :aria-selected="tab === 'overview'" @click="tab = 'overview'">Overview</button>
    <button role="tab" :aria-selected="tab === 'activity'" @click="tab = 'activity'">Activity</button>
  </div>
  <div x-show="tab === 'overview'">…</div>
  <div x-show="tab === 'activity'">…feed…</div>
</section>
```

## 5. Dashboard: stat cards + chart (computed, never hard-coded)

```html
<div class="wf-stats">
  <article class="card wf-stat"><p class="wf-stat-n" x-text="list('task').length"></p><small>Open tasks</small></article>
  <article class="card wf-stat"><p class="wf-stat-n" x-text="list('task', { status: 'todo' }).length"></p><small>To do</small></article>
</div>
<h3>By status</h3>
<div class="wf-chart">
  <template x-for="s in states.task" :key="s">
    <div class="wf-chart-bar" :style="{ height: (8 + list('task', { status: s }).length * 14) + 'px' }" :title="human(s)"></div>
  </template>
</div>
<div style="display:flex;gap:.35rem"><template x-for="s in states.task" :key="s"><small style="flex:1;text-align:center" x-text="human(s)"></small></template></div>
```

Bind the **whole** style object (height *and* background if you override it) — never mix a static `style` attribute with `:style`; Alpine replaces the attribute and the bar renders at 0×0. `.wf-chart-bar` already carries background/radius, so binding height alone is safe.

## 6. Progress + people (headers, cards, overview bands)

```html
<div class="wf-progress" role="progressbar" :aria-valuenow="pct" aria-valuemin="0" aria-valuemax="100">
  <span :style="{ width: pct + '%' }"></span>
</div>
<span class="wf-avatar" :title="name('user', u.id)" x-text="(name('user', u.id) || '?').split(' ').map(w => w[0]).slice(0,2).join('')"></span>
```

## 7. Calendar grid (month with spans)

Seven-column grid (`.wf-board` with an inline `grid-template-columns:repeat(7,1fr)` — static style only, no `:style` competition). Day cell: date number + chips for tasks where `due_date === day`, plus a span chip when `start_date && start_date <= day && day < due_date`; milestone tasks get a diamond marker; `x-show` zero counts; click a chip opens the host's slide-over (pattern 1), drag a chip onto another day to reschedule (`@drop` like the board). Assignee filter + "show milestones" toggle in `.wf-bar`.

## 8. Rich board card

```html
<article class="wf-card compact" draggable="true" @click="paneId = t.id">
  <strong x-text="t.title"></strong>
  <div><span class="badge" :class="tone(t.status)" x-text="human(t.status)"></span>
       <button class="wf-prio-bars" :data-level="t.priority || 'none'" :aria-label="'Priority ' + (t.priority || 'none') + '. Click to change priority.'" title="Priority — click to cycle" @click.stop="cyclePriority(t)"><span></span><span></span><span></span><span class="ms-icon" x-show="t.priority === 'urgent'">campaign</span></button>
       <button class="ghost sm wf-assign-btn" :aria-label="'Assign people for ' + t.title" title="Assign" @click.stop="toggleRowAssign(t.id)"><span class="wf-avatar" x-text="initials(t.assignee)"></span><span class="ms-icon" x-show="!t.assignee">person_add</span></button></div>
  <small><span x-text="name('user', t.assignee)"></span> · <span x-text="t.due_date || 'no date'"></span></small>
  <small x-show="subtasks(t.id).length" x-text="subtasks(t.id).length + ' subtasks'"></small>
</article>
```

Show secondary facts only when present — no permanent "0 subtasks" noise, no button per card when drag + click already do the job. Priority and assignee on cards are the §11 in-row icon affordances (`wf-prio-bars` click-cycle, `wf-assign-btn` picker) — never text badges or plain-text assignees.

## 9. Empty state with the next action

`<article class="wf-empty"><p>{{copy from screens.md}}</p><button data-test="new-task" @click="openForm('task')">Create the first task</button></article>` — an empty surface always offers the primary action, gated by `can()`.

## 10. Bulk action bar

Local `selected` object on the host section; bar `x-show="Object.keys(selected).length"` with Count + actions (Assign, Complete, Delete) that loop `transition`/`remove` over `list(entity).filter(r => selected[r.id])` — real effects, not decoration.

---

**Anti-patterns the validator/smoke now reject or flag:** a route for an overlay-pattern SCR; system fields (`version`, `tenant_id`, `*_at`) as inputs or columns; `<details>` spec/schema dumps in product screens; statics `style` mixed with `:style`; chart bars at 0×0 or transparent; a detail page where `screens.md` declared slide-over.

---

## 11. Compact list row (inline name, hover select, struck completed, drag)

The dense list users expect. Module `<style>`:

```css
.wf-table td, .wf-table th { padding: .35rem .5rem; }
.wf-table select { min-width: 6.5rem; }
.wf-row-sel { opacity: 0; } tr:hover .wf-row-sel { opacity: 1; }
.wf-row-sel:has(input:checked) { opacity: 1; }
tr.wf-sel-on td { background: color-mix(in oklch, var(--ms-c-primary, #36c) 12%, transparent); }
.wf-task-done .wf-task-name { text-decoration: line-through; opacity: .55; }
.wf-dim { opacity: .5; } tr:hover .wf-dim { opacity: 1; }
.wf-prio-bars { display:inline-flex; align-items:flex-end; gap:2px; background:none; border:0; padding:.2rem; cursor:pointer; vertical-align:middle }
.wf-prio-bars span { width:3px; background:currentColor; opacity:.3 }
.wf-prio-bars span:nth-child(1) { height:5px } .wf-prio-bars span:nth-child(2) { height:9px } .wf-prio-bars span:nth-child(3) { height:13px }
.wf-prio-bars[data-level="low"] span:nth-child(1), .wf-prio-bars[data-level="medium"] span:nth-child(-n+2), .wf-prio-bars[data-level="high"] span, .wf-prio-bars[data-level="urgent"] span { opacity:1 }
.wf-prio-bars .ms-icon { font-size:1rem; opacity:1 }
.wf-assign-btn { opacity:.65 } tr:hover .wf-assign-btn { opacity:1 }
```

Row (host section carries `x-data="{ hideDone: false, sel: {} }"`; completed tasks filter out only when `hideDone`):

```html
<tr draggable="true" @dragstart="$event.dataTransfer.setData('text', t.id)"
    @dragover.prevent @drop.prevent="$event.stopPropagation(); dropOnTaskRow(t.id, $event.dataTransfer.getData('text'))"
    @click="if ($event.ctrlKey || $event.metaKey) { sel[t.id] = !sel[t.id]; } else if (!$event.target.closest('input,select,button,textarea,a')) openPane(t.id);"
    :class="(sel[t.id] ? 'wf-sel-on ' : '') + (t.status === 'complete' ? 'wf-task-done' : '')">
  <td><span class="wf-row-sel"><input type="checkbox" x-model="sel[t.id]"></span></td>
  <td>
    <input type="checkbox" :checked="t.status === 'complete'" @change="transition(...)">
    <button class="wf-prio-bars" :data-level="t.priority || 'none'" :aria-label="'Priority ' + (t.priority || 'none') + ' for ' + t.title + '. Click to change priority.'" title="Priority — click to cycle" @click.stop="cyclePriority(t)"><span></span><span></span><span></span><span class="ms-icon" x-show="t.priority === 'urgent'">campaign</span></button>
    <input type="text" class="wf-task-name" :value="t.name" @change="t.name = $event.target.value; saveTask(t)" style="border:0;background:transparent;font:inherit">
  </td>
  <td class="wf-dim"><button class="ghost sm wf-assign-btn" :aria-label="'Assign people for ' + t.title" title="Assign" @click.stop="toggleRowAssign(t.id)"><span class="avatar-group">…avatars…</span><span class="ms-icon" x-show="!(t.assignees || []).length">person_add</span></button></td>
  <td class="wf-dim">…due…</td>
</tr>
```

Bulk bar (host section, `x-show` on any selection): count + Complete/Delete calling helpers over `Object.keys(sel).filter(k => sel[k])`. Row affordances act in place: complete, priority click-cycle (`cyclePriority`), assignee picker (`toggleRowAssign` popover) — the guarded row click opens detail, so there is **no Details button**. Section containers accept drops too (`@drop` → `dropOnSection(secId, id)`); row drops reorder within the section's record order (splice the dragged record before the target in `db[entity]`).

## 12. Quick-add with `:` sections + explicit add-section

```js
addFromRow(p, sec, raw) {
  const name = (raw || '').trim(); if (!name) return;
  if (name.endsWith(':')) { this.addSection(p, name.slice(0, -1)); return; } // "Backlog:" → section
  /* …create the record in sec… */
},
addSection(p, name) { /* push section at max position + 1, log, toast */ }
```

Always pair it with a discoverable affordance: after the last section in List, an input + `+ Add section` button (placeholder "New section name…", hint text naming the `:` trick); at the end of every Board, a **dashed-border column** with the same input + button.

## 13. My Tasks / landing partition with quick-add and scope

Groups are a **partition**: bucket by due date first (Today / Upcoming / Later / No date), then peel a capped "Recently assigned" slice out of the Later/No-date pool — every task renders in exactly one group, never twice. Entry points: header `New task` (full modal, prefilled to the first accessible project/section) and an inline "Add a task assigned to you…" row (Enter creates it assigned to me in the first accessible project). Scope select filters by container (`All projects` / per team) before bucketing.

## 14. Sidebar project switcher + flow cards (index-copy patterns)

In the requirement's `wireframe/index.html` sidebar, under the brand: a "Projects" search input filtering accessible projects (`visibleProjects()`), click navigates to the overview; below it scope shortcuts (My Tasks · Teams · All projects). The demo drawer's **Walk a flow** entries are cards (button.card, id + title left, `→` right) — the shell ships this markup; keep it, don't regress to plain buttons.

## 15. Custom popover components (date tag + assignee search)

Yes — the skill writes custom components. Module `<style>` owns the popover shell; the pane root `x-data` owns one `pop` state (`'' | 'date' | 'assign'`) so only one popover is open at a time:

```css
.wf-popover { position: absolute; z-index: 45; top: calc(100% + .35rem); left: 0; width: 15rem; padding: .6rem; background: var(--ms-c-surface, #fff); box-shadow: 0 .75rem 2rem rgba(0,0,0,.18); }
```

**Date-as-tag selector:** a badge button showing `📅 <due date>` (the tag *is* the control) toggling a popover with a mini month grid — weekday-agnostic day cells from a `calCells(monthOffset)` helper, ‹ › month nav, today/selected day highlighted (`.wf-sel-on`), day click calls the same `setTaskDue(t, date)` the native input used, plus Clear. The pane toolbar's due-date button opens the same popover (`pop = 'date'`).

**Assignee search popover:** a button showing the avatar stack (or `Assign…`) toggling a wider popover: search input filtering `db.user` by name, one checkbox row per person (avatar + name), changes call the same `toggleAssignee(t, id)` (which notifies the added user). The pane toolbar's avatar button opens it too. Both popovers close on day-pick/Done and when another popover opens.

## 16. Landing task list (Home = assigned-to-me by default)

The homepage is the task list itself: a scope toggle `Assigned to me | All my projects` with **Assigned to me ON by default**, team/project scope selects to widen further, and groups computed as a **disjoint partition** over the filtered pool (bucket first, peel "recent" from the remainder). Add-task lives **below the list** (inline row) plus a header modal button. Sections/tasks both get explicit ↑/↓ move buttons alongside drag (hover-revealed on rows, labelled in section headers), and the quick-add row converts to section creation on **Tab** (empty input toggles section mode with placeholder change; with text, Tab creates that section) or a trailing `:`.

## 17. FilterBar — use the library component (never hand-rolled)

MultiStyle ships a FilterBar (search bar + structured filter chips, AND/OR conjunction, saved views) usable declaratively — `<div data-ms-filter-bar data-ms-config='{ "fields": [...] }'></div>` — or via JS: `MS.filterBar(el, { fields, onfilter })`, emitting `ms:filter` with detail `{ filters: [{field, operator, value}], conjunction, search, filteredData }`. **Always check the `multistyle-ui` catalog before hand-building a widget** (filter-bar, crud-view, chart, stepper, drawer, dropdown, command, tabs…); hand-rolled popovers/selects are only for product-specific behaviour the library has no component for.

Wireframe integration (mount once per surface, map conditions onto app filters):

```html
<div id="scr07-fb" x-init="mountFilterBar('scr07-fb', 'tasks')"></div>
```
```js
mountFilterBar(elId, kind) {
  const el = document.getElementById(elId);
  if (!el || el._msFilterBar || !(window.MS && MS.filterBar)) return;
  const fields = [ /* {key,label,type:'select'|'text',options:[{value,label}|string]} from db fixtures */ ];
  MS.filterBar(el, { fields, enableSavedViews: false, allowAddView: false,
    onfilter: (d) => this.applyMsFilters(kind, d) }); // d.filters: [{field, operator, value}]
}
```

Keep view toggles that are not filters (Hide completed, Show milestones, Assigned-to-me scope) outside the FilterBar as plain controls.

**Row layout:** `[bulk-sel] [○ complete] [signal-bar priority] [name input …move] [custom fields…] [assignee button · due · tags → right-aligned]` — priority/assignees are the §11 icon affordances, never selects or text. Header mirrors it: `Task`, custom-field names, then `Assignees · Due · Tags` right-aligned. No explanatory prose anywhere — placeholders and titles hint, layout explains.

**Anti-patterns (continued):** emoji/pictograph glyphs instead of Material Symbols `ms-icon` spans (📅♥🏷📎🗑⤢⧩… — and `◆` text for milestones instead of the CSS `.wf-diamond`); a tiny link as the only way to open a record (the full row must click through, guarded around inputs); blue underlined hyperlink styling anywhere (names are inputs/plain buttons; global `a{color:inherit;text-decoration:none}`); two permanent checkboxes per row; completed tasks vanishing on complete; task name as a page `<a>` link instead of an inline input; select values showing the first option (missing `:selected`); nested `x-if` inside `x-if`; flow clicks aimed at row centres instead of the control; add inputs only in a top toolbar; an Inbox (or any surface) the spec never declared; bare native date/assignee inputs where a tag/popover component belongs; a row of filter dropdowns instead of the Filters component; helper/tip/caption prose explaining the UI; a text input pretending to be a palette trigger (use a button); uncontrolled sidebar group order; a `<textarea>` for a rich-text field or a text input for a file field (§18/§19).

## 18. Rich-text editor — use the library editor (never a textarea for rich text)

When a domain field is `rich text`/`html` (story/post body, article content, long descriptions with formatting), render the MultiStyle editor add-on: Quill via `MS.editor` (`multistyle-ui` skill, `references/add-ons/editor.md`). The shell `<head>` carries the Quill snow CSS + script (deferred, after Alpine — Quill must load before `MS.editor` is called):

```html
<label><span>Body</span>
  <div data-ms-editor data-toolbar="full" data-name="body" data-placeholder="Start writing…"
       aria-label="Body" x-init="mountEditor($el, s)"></div>
</label>
```
```js
mountEditor(el, s) {
  const toHtml = t => String(t || '').split(/\n\s*\n/).filter(p => p.trim())
    .map(p => '<p>' + p.replace(/\n/g, '<br>') + '</p>').join('');
  let tries = 0, setting = true;
  const mount = () => {
    const q = window.MS && MS.editor ? MS.editor(el) : null;   // null until Quill arrives
    if (!q) { if (++tries < 60) setTimeout(mount, 100); return; }
    if (el.dataset.wfBound === s.id) return;
    el.dataset.wfBound = s.id;
    q.root.innerHTML = toHtml(s.body);
    q.root.setAttribute('data-test', 'story-body');           // flows fill the .ql-editor root
    if (s.status === 'submitted') q.enable(false);
    setting = false;
    q.on('text-change', () => { if (!setting) { s.body = q.getText(); this.saveDraft(s); } });
  };
  mount(); return '';
}
```

Notes: editors inside `x-show`/`x-if` sections mount hidden — the retry loop above is mandatory, a one-shot `MS.editor(el)` often returns null or a zero-size editor. Flow `fill` steps target `[data-test="story-body"]` on the `.ql-editor` root (Playwright fill works on contenteditable and fires Quill's mutation sync). Short plain-text fields (bio, notes, responses) stay `<textarea>` — the editor is for fields the domain calls rich text.

## 19. File fields — use the dropzone (never a filename text input)

Any field whose domain type is `file` (avatar, cover image, logo, header image, attachments) renders as the library dropzone (`multistyle-ui` skill, `references/inputs/dropzone.md`), with the chosen file's name feeding the record:

```html
<label class="dropzone">
  <input type="file" accept="image/*" name="cover_image" aria-label="Cover image"
         @change="s.cover_image = $event.target.files[0]?.name || s.cover_image; saveDraft(s)">
  <span class="ms-icon" aria-hidden="true">upload</span> Drop a cover image here
  <small class="files" x-show="s.cover_image" x-text="s.cover_image"></small>
</label>
```

In spec-driven generic forms, declare `{ key: 'cover_image', label: 'Cover image', type: 'file' }` — the shell form dialog renders `type: 'file'` as a dropzone automatically. A text input with placeholder "File name" for a file field is an anti-pattern the validator warns on (`[UPLOAD_GAP]`).

## 20. Top-navbar shell — reader-facing products (no left sidebar)

The shell's default left sidebar suits admin/workspace consoles. For reader/public-facing products (blogs, storefronts, portals, communities), drop the aside and put navigation in the topbar: brand, the same permission-filtered `navGroups()` routes flattened into one row, search, notifications, account. The shell CSS supports both (`.wf-topnav` rules ship in `wireframe-shell.html`); the mobile drawer dialog stays for small screens:

```html
<div class="wf-app">
  <div class="wf-main">
    <header class="wf-top">
      <button class="icon ghost wf-menu-btn" aria-label="Menu" @click="MS.open('#wf-nav')">…</button>
      <span class="wf-brand-top" x-text="appName"></span>
      <nav class="wf-topnav" aria-label="Main">
        <template x-for="g in navGroups()" :key="g.module">
          <template x-for="r in g.routes" :key="r.path">
            <button class="wf-link" :aria-current="isActive(r) ? 'page' : null" @click="go(r.path)">
              <span x-text="r.title"></span><span class="badge" x-show="r.badge && r.badge()" x-text="r.badge && r.badge()"></span>
            </button>
          </template>
        </template>
      </nav>
      <!-- search button, notifications bell, role chip as in the shell topbar -->
    </header>
```

Record the choice in the brief ADR (layout) — it follows from the product type, never copied from another product's shell. Don't duplicate a nav item the topnav already renders (e.g. a separate Settings button when Settings is a nav route).

**Topnav item rules (R03, blog golden):** Home is the **brand/product-name click** (`<button class="ghost wf-brand-top" @click="go(homeFor())">`) — never a separate Home button in the item row or the mobile drawer. Exactly **one link per destination**: if the topbar carries a bell with unread badge, filter the Notifications nav item out of the row (and drawer); a destination reachable two ways in the same bar is a defect. Universally recognised destinations render **icon-only with aria-labels** (Reading lists `bookmark`, Stats `bar_chart`, Search `search`, Notifications `notifications` bell); keep words on word-ambiguous items (My stories, Settings). Flatten the loop (`navGroups().flatMap(g => g.routes)`): nested group `x-for` templates with no wrapper element render in reverse order in Alpine — verified live (DOM order came out Settings…Home until flattened). The snippet above shows the nested form for readability of groups; flatten it in real topnav markup.
