---
name: ux
description: The single SPRR UX skill — build, audit, and redesign any screen, flow, form, list, detail view or prototype. Contains SPRR stack rules (tokens, Material icons, Stepper, CrudView, component selection), universal design rules and a good-design checklist (journey/friction, capture-first, progressive disclosure, context preservation, five states, Critical Four feedback/control/prevention/recovery, consistency, responsive/touch, WCAG-AA, anti-slop), plus an evidence-based audit process (evidence intake with confidence ceilings, journey/state walks, Nielsen heuristics, severity 0-4 findings with builder directives) and the audit→fix→re-verify redesign loop. Use whenever designing, building, reviewing, critiquing, auditing or fixing UI/UX — or asked why users drop off or get confused. For component props pair with svelte-multistyle-ui (Svelte app) or multistyle-ui (HTML wireframe).
user-invocable: true
---

# UX — Build, Audit and Redesign (SPRR + Universal)

One skill, three modes. Every rule below is a *practice*, not a product requirement: if a spec or user decision conflicts with a rule, the spec/decision wins and the deviation is noted, never silently overridden.

| Mode | When | Output |
|---|---|---|
| **BUILD** | Creating new screens/flows/wireframes | Screens built to §§1–3, self-checked against §4 before moving on |
| **AUDIT** | Reviewing/critiquing/diagnosing existing UI | Evidence-based report (§5): severity findings with builder directives |
| **REDESIGN** | "Review and fix", redesign, improve this UI | Audit first (§5), then implement directives smallest-first, re-verify (§6) |

**Gate first (state it in AUDIT/REDESIGN reports):** intent (build vs audit vs redesign), scope (one screen · one flow · whole product · one dimension — never silently widen), platform (web/mobile/desktop — changes what counts as a defect), audience & stakes (expert/mainstream/mixed; high-stakes domains raise the bar), evidence available (§5). "Review and fix" = write the report first, then implement.

---

## 1. SPRR stack rules (apply on top of §2; wireframes use `ms-icon` spans, the Svelte app uses `iconClass`)

- **One outcome per page/tab/modal.** Every route, tab or modal has one well-defined user outcome. Separate Add/Edit from lists: dedicated route, tab (2–3 sub-tasks), modal/drawer (short focused task), or `CrudView` subpage (`editPage`/`viewPage`) — never collapsible hide/show forms inside a list page.
- **Shell facts:** platform config lives in the tabbed `/settings` page (Jobs, Audit Trail, API Keys, Team & Roles, Identity Providers, Health, Profile), reachable from the topbar Settings link. Default sidebar: Dashboard + Tenants for Superadmin only; Tenant Admins get sidebar routes only from product modules.
- **Material icons only — never emoji/emoticons**, in buttons, headings, cards, cells or menus. Svelte: `<i class={iconClass} aria-hidden="true">add</i>` (import `iconClass` from `svelte-multistyle-ui`); wireframes: `<span class="ms-icon">add</span>`. Common mappings: add `add`, edit `edit`, view `visibility`, delete `delete`, archive/restore `archive`/`unarchive`, lock `lock`/`lock_open`, search/filter `search`/`filter_list`, switch workspace `swap_horiz`, security `key`/`passkey`/`qr_code_2`/`verified_user`, audit/jobs `history`/`work_history`/`inventory_2`, view switch list/board/calendar `view_list`/`view_column`/`calendar_month`, assign `person_add`, priority urgent `campaign`. Icon-only buttons always carry an accessible label (`aria-label`/`title`).
- **Icons over text; row affordances act in place:** compact, repeated or universally-recognised controls are **icon-only** (accessible label required), never text labels: add **`add`** (+) not "Add", edit **`edit`** (pencil) not "Edit", delete **`delete`** (trash) not "Delete", view **`visibility`**, close **`close`**, overflow **`more_vert`**. The same applies to state/view controls: **List/Board/Calendar are an icon segmented switcher** (`view_list`/`view_column`/`calendar_month`), never text buttons or a `<select>`; **priority is an icon** — signal bars (low 1, medium 2, high 3) + `campaign` when urgent, click cycles — never a text badge or row `<select>`. On lists, frequent actions live **on the row**: complete toggle, inline-editable name, priority click-cycle, assignee picker button (opens without opening detail); row/name click opens the detail — **no per-row "Details" link/button**. **Keep words** where an icon would be ambiguous or the action is primary/confirmed: page primary CTA, dialog confirm/cancel, destructive confirmation (scope named), bulk-action bars, and form submits keep text (an icon may accompany, never replace, the label there).
- **Minimal required inputs:** initial creation asks only the 1–3 essential fields; optional/secondary metadata goes to Edit or an optional Advanced section. After partial create, **open the new record's Edit view** immediately. Smart defaults for the 80% case.
- **Multi-step = `<Stepper>`** (one logical concept per step; 3–5 fields max per step; state preserved on Back/Next; inline validation with human messages; final Review step before submit). Never a long monolithic form.
- **Hierarchy & actions:** at most **one primary action per view** (`variant="filled"`; `variant="contained"` is invalid — do not copy it); secondary = outlined/text; destructive = distinct + confirmed. Button labels concise (`Add`, not `Add 2FA Device`); scoped/sidebar add actions are `add` (`+`) icon-only buttons with aria-labels (see icon rule above). **No duplicate CTAs or copy** on one surface (if Add is in the header, don't repeat it in the empty state).
- **Never show internal IDs/GUIDs** (`tenant_id`, `#123`, `job_id`) — human-readable names/slugs only.
- **Tokens & components:** `svelte-multistyle-ui` components (`CrudView`, `Tabs`, `Modal`, `Drawer`, `Stepper`, `Input`, `Select`, `Textarea`, `Checkbox`, `Button`, `Alert`, `Card` — props in the svelte-multistyle-ui skill; read the component reference before using it). **Never hardcode hex**; use `--t-surface`, `--t-surface-bg`, `--t-card-surface`, `--t-text`, `--t-text-muted`, `--t-text-hint`, `--t-primary`, `--t-border`, `--t-success`, `--t-warning`, `--t-error`. Text `--t-text` (secondary `--t-text-muted`/`--t-text-hint`) on `--t-surface`; never pure black on grey. Library-first: check the component catalog before hand-building any widget.
- **Component routing is library-first (editor / upload / navigation):** rich or long-form text uses the library text editor (Svelte `<TextEditor>`; wireframes `data-ms-editor` + Quill per the multistyle-ui skill) — never a bare `<Textarea>` for a rich-text field. File/image fields use the library upload/dropzone (Svelte `<FileUpload>`; wireframes `.dropzone`, generic forms `type: 'file'`) — never a text input holding a filename. Navigation follows audience: reader/public-facing products put primary nav in the **top navbar** (no left sidebar); admin/workspace consoles with deep module trees may use a sidebar. Check the multistyle-ui catalog (`references/`) before hand-building any of these; a stand-in control is a defect, not a simplification.
- **Lists that grow** use `<CrudView>` (search, `FilterBar`, sort, pagination, CSV). Contextual/bulk actions appear only when relevant (selection, permissions).
- **Select choice:** bounded static single-choice ≤15–20 options → `<Select>`. Unbounded/server-searched single-choice → app `QueryableSelect` (`$lib/components/QueryableSelect.svelte`, `onQuery` backend search `?q=...&limit=...`; never load all rows into a native select). Medium multi → `<MultiSelect searchable>`; unbounded multi → `<QueryableSelect multiple>`.

## 2. Universal build rules

### Journey first
- Name the **user goal and next action** per surface before laying it out; a screen with no single next action is a dashboard-shaped smell.
- Trace the **default path entry → completion** like a first-time user (browser/screenshots, not code intentions), **per role**. **Count friction**: intermediate screens adding no decision, re-asked inputs, forced mode switches are toll-booths — eliminate or shortcut them.

### Capture before organisation
- First action on list/landing surfaces is **capture** with fewest inputs (title-only); organisation (categories, relations, metadata) deferred to detail/later. Secondary metadata never blocks capture or the primary action.

### Progressive disclosure & density
- Simple path by default; power (advanced fields, bulk tools, settings) revealed at moment of need (selection, hover, popover, secondary tab). Density is deliberate per surface: compact for scan-and-triage, airy for reading/deciding.

### Preserve context (capture → inspect → complete)
- Inspecting a record must not destroy place: scroll, filters, selection, sort survive open/close; origin row/card highlighted while detail is open; completion returns to a sensible next state — never a dead end or full reset.
- Pattern per job (spec wins over defaults):

| Job | Default pattern |
|---|---|
| Short create / confirm / pick | Modal dialog |
| Long multi-part create | Wizard/stepper (§1 Stepper rules) |
| Inspect/edit one record from a list | **Right drawer (slide-over)** over the host; in-flow split only when the spec settles it |
| Record with several facets | Tabs inside the detail surface |
| Browse + inspect simultaneously | Master–detail split |
| Focused short task | Drawer or dedicated page by depth |

### Five states, always designed
- **Empty** — what it is, why empty, one next action. A blank panel is a bug.
- **Loading** — skeleton/spinner preserving layout; never a blank flash that shifts content.
- **Error** — human message (never codes/jargon), what happened, how to recover (retry/fix/back).
- **Disabled** — visibly inactive **with reason discoverable** next to the control.
- **Success** — confirmation + where to see it; changed state visible, toast alone is weak.

### Critical Four: feedback · control · prevention · recovery
- **Feedback:** immediate visible result; pending state while async.
- **Control:** undo for destructive; cancel/back always; drafts preserved on failed saves; no irreversible action without confirmation (scope named: "3 items will move to…").
- **Prevention:** inline validation before submit; bounded choices as selects, not free text.
- **Recovery:** errors explain + offer path back; conflicts offer reload/overwrite explicitly — never silent overwrite, never lost input.

## 3. Consistency, responsive, accessibility, clarity

- Design-system tokens/components only — drift between similar elements (buttons, inputs, cards) is a defect. Every control has default/hover/**visible focus**/active/disabled designed. One primary action per view (§1).
- **Responsive/touch:** mobile designed deliberately (nav adapts to drawer/tabs); tables/boards scroll inside their own containers — the page never scrolls horizontally; targets ≥44×44px (≥48px touch ideal); hover-only affordances get a tap equivalent.
- **WCAG 2.2 AA floor:** semantic HTML first, ARIA only where semantics fall short; labels on every input/icon-button; full keyboard operability (logical order, Esc closes overlays, focus restored on close); contrast ≥4.5:1 text (3:1 large); meaning never by colour alone; live-region announcements for async outcomes where supported.
- **Anti-slop / clarity:** no explanatory prose explaining the UI (titles/placeholders/icons/layout carry meaning; body text = consequences, guards, empty-state guidance); no dashboard clutter (every widget earns its place by the surface's one outcome); labels in the user's words, never schema words. Flag templated defaults regardless of subject — identical rounded-card soup, gradient washes, ALL-CAPS eyebrows, big-number heroes, emoji icons, purple-on-black chosen by default — the fix is always a deliberate choice for this product.

---

## 4. The good-design checklist (BUILD pre-flight + AUDIT dimensions)

**Pre-flight (BUILD self-check; AUDIT scores against it):**
- [ ] One clear goal + next action per surface; default path traced end-to-end, per role; friction counted, no toll-booths
- [ ] Capture ≤ required fields; organisation deferred; partial create opens detail
- [ ] Context preserved (pattern per job, origin highlighted, return path intact)
- [ ] Five states designed with recovery; disabled carries its reason
- [ ] Feedback immediate; destructive confirmed; drafts preserved; errors human-readable
- [ ] SPRR stack: tokens/components only, Material icons, Stepper/CrudView/Select-choice rules (§1); no internal IDs; one primary action
- [ ] Icon-over-text + row affordances: `add`/`edit`/`delete`, view-switcher and priority icons (not text); in-row complete/edit/priority-cycle/assign; no per-row Details links; words only on primary/confirm/destructive
- [ ] Library components used where they exist; custom components only for product-specific widgets
- [ ] Responsive: no page h-scroll, targets ≥44px, mobile nav works
- [ ] Accessibility: semantics, labels, keyboard + visible focus, AA contrast, colour never alone
- [ ] No emoji icons, no duplicate CTAs/copy, no explanatory prose

**Audit dimensions (load the subset for scoped audits):** usability/heuristics + journey (steps, dead ends, returns) · information architecture (findability, labels, grouping, nav order) · forms & input (field count, validation timing, error text) · states & feedback · error prevention & recovery · content/microcopy · visual hierarchy (primary action obvious in ~3s) · design-system consistency (token/component drift) · data display (alignment, truncation, units) · accessibility (WCAG 2.2 AA) · responsive/touch · trust & dark patterns · anti-slop.

**Nielsen's ten — failure signals on a screen:** 1 visibility of status (silent saves, no pending/done) · 2 real-world match (jargon/schema words/codes) · 3 control & freedom (no undo/cancel/back, trapped flows, unconfirmed destructive) · 4 consistency & standards (same action differs per screen) · 5 error prevention (free text where bounded choice exists, irreversible unguarded) · 6 recognition over recall (remembered IDs/prior-screen values/hidden gestures) · 7 flexibility & efficiency (no shortcuts/bulk/keyboard for repeat users) · 8 minimalist design (competing focal points, decorative clutter, explanatory prose) · 9 error recovery (fix not named, input lost on failure) · 10 help at point of need (inline cues over manuals).

---

## 5. AUDIT mode — evidence-based review

**Governing rules:** evidence or it didn't happen (unseen = `Hypothesis`, phrased as a question) · consequence or it's taste (ungradeable observations listed once, ungraded) · primary path before polish · states are where defects live (walk hover/focus/disabled/loading/empty/error/success) · severity = consequence × frequency · no padding (state what was not reviewed).

**Evidence intake (confidence ceilings):**

| # | Evidence | Ceiling |
|---|---|---|
| 1 | Live product driven in a browser (Playwright screenshots 360px + 1440px, per state) | Observed (rendered) |
| 2 | Design files (intended pixels/tokens/copy) | Observed for intent; Inferred for runtime |
| 3 | Screenshots/recordings supplied | Observed in frame; Inferred outside |
| 4 | Source code (components, routes, tokens) | Observed (code); Inferred for rendering |
| 5 | Verbal description only | Hypothesis — never higher |

Capture evidence *before* opinions: screenshot + viewport + selector/component (or file:line) for everything cited. Partial coverage is stated in Scope, never filled by inference.

**Process:** 1) fix user + task in one sentence (assumptions visible) → 2) capture per surface × viewport × state (+ spec/code locations) → 3) walk the primary path first: step/decision/re-ask/recall count (**friction count**), eliminate toll-booths → 4) walk every control state on the path → 5) heuristic + platform pass (§4 checklist, touch targets, platform conventions) → 6) write findings ranked by severity then path position; lead with severity ≥3; close with not-reviewed + what only user testing can settle.

**Finding schema (every finding, no exceptions):**
```
ID            DIM-## (e.g. NAV-03, A11Y-07, FORM-02)
Dimension     primary (+ others touched)
Severity      0 cosmetic · 1 minor · 2 noticeable · 3 major · 4 catastrophic
Confidence    Observed (source) | Inferred | Hypothesis — source named precisely
Location      screen/flow step + selector/component or file:line
Evidence      quoted label / described state / screenshot ref
Consequence   cost to the named user, plain words (never "violates rule X")
Rule          heuristic/dimension citation (trailing, never the justification)
Builder directive  smallest concrete change removing the cost
Acceptance    screenshot/state/behaviour that proves the fix
Effort        S | M | L
```
Severity: **4** core task cannot complete / irreversible loss possible · **3** major friction or failure risk on a core path (incl. AA failures on primary content) · **2** noticeable quality loss · **1** cosmetic · **0** not a problem (don't report). Label **Defect** (assert) / **Opportunity** / **Taste** (never grade taste above 1). Respect deliberate trade-offs: name the trade-off, audit its execution. A medium defect on a daily screen outranks a high on a rare settings page.

**Modes:** `quick` (Critical Four + states, ≤~10 findings, says how many more seen) · `flow` (one journey, per-step findings + friction count + shorter-path proposal) · `full` (all dimensions) · `a11y` (WCAG-keyed) · `tokens` (consistency-only drift inventory).

**Report (always a file; chat summarises, never substitutes):** `<req>/ux-review.md` (or `ux-review-<scope>-<date>.md` beside the artifact): 1 scope & evidence base + gate reading · 2 executive summary (3–5 sentences, top 3 matters) · 3 scorecard per dimension 1–5, one-line justification each (no fake composite unless every dimension scored) · 4 quick wins · 5 findings by severity (schema above) · 6 prioritised backlog · 7 what's working and deliberately left alone · 8 open questions needing analytics/user tests (expert review finds likely problems; only users settle them).

## 6. REDESIGN mode — audit → fix → re-verify

1. **Audit first** (§5; report file before touching UI). 2. **Order by severity × primary-path position**; quick wins (high impact/low effort) may jump the queue, standalone. 3. **Apply the builder directive** — smallest change removing the cost; no palette/component regeneration, no scope widening (out-of-scope root causes flagged with what they would change). Spec/user decisions that conflict with a rule win — note the deviation. Under grill there is no post-build questioning: practice defects are fixed directly, and stakeholder-class findings are decided as recorded Agent Decisions for the developer/PM (grill Phase 7b). 4. **Re-verify each fix** against its Acceptance check (re-screenshot the state; re-walk the path at desktop + mobile widths, per role where relevant). 5. **Re-audit residuals**: remaining ≤2 findings listed with the state-coverage table (empty/loading/error/disabled/success per surface); severity ≥3 remaining blocks handoff — say so plainly. 6. Handoff names: findings fixed (IDs), remaining backlog, what was deliberately left alone, mock/tool limits.
- **Wireframe-builder use:** BUILD per §§1–4 while composing; AUDIT (quick per module, flow/full at requirement level) before handoff; REDESIGN-fix severity ≥3, write `<req>/ux-review.md`, fix before handoff. A module whose flows replay but whose journeys strand the user is not done.

## 7. Boundaries

- **Always:** evidence per finding (audit), severity with consequence, state coverage stated, what-was-not-reviewed stated (audit), pre-flight self-check (build).
- **Ask first:** applying fixes in audit-only work; creating new components a report recommends; widening scope.
- **Never:** fabricate screens/labels/states; grade taste as defect; regenerate a team's palette (smallest AA-clearing change, not a rebrand); claim validation from expert review alone.

## Sources distilled

- escapeboy/claude-code-kit `ui-ux-review` + dev-ik/ai-design-rules `ux-reviewer` + mcpmarket `ux-reviewer` listings (journey/friction tracing, toll-booth elimination, context preservation, state coverage, Critical Four, finding schema, severity gate)
- GuidanceStudio `uxui-audit` (13-dimension screenshot audit, 0–4 severity) · paulunemoon `ux-audit-skill` (evidence/confidence ceilings, audit gate) · greenblacked/AI `ui-ux-review` (primary-path-first, taste-vs-defect) · uxuiprinciples/agent-skills (heuristic/smell taxonomy)
- Anthropic official `frontend-design` (anti-slop: generic defaults vs deliberate choices) · Material Design 3 via Context7 (touch-target sizes, density/accessibility floor)
- Pre-existing SPRR `ux-design` skill (§1 stack rules: Stepper, CrudView, Select-choice thresholds, token discipline)
