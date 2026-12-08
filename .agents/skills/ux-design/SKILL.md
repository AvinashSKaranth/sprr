---
name: ux-design
description: SaaS UX/UI rules for SPRR screens - one outcome per page, tabs/separate pages/modals instead of inline hide/show forms, Material Symbols icons (no emojis), minimal required inputs, Stepper workflows, no raw IDs, `--t-*` tokens only. Use whenever designing, building, or reviewing any frontend page, form, modal, navigation flow or wireframe. For component props load svelte-multistyle-ui (Svelte app) or multistyle-ui (HTML wireframe).
---

# SaaS UX & UI Design Principles (SPRR)

Design and build clean, professional, low-friction B2B SaaS interfaces on top of **Svelte 5** and **`svelte-multistyle-ui`**. Every screen should feel calm, purposeful, and immediately understandable without overwhelming the user.

---

## 1. One Outcome Per Page or Tab (No Inline Hide/Show Clutter)

- **Single Purpose:** Every route, tab, or modal must have **one well-defined outcome** the user can execute (e.g., *List & search workspaces*, *Assign roles to a member*, *Edit role permissions*, *Register an SSO provider*).
- **Separate Add/Edit from List Pages:**
  - Do **not** embed collapsible/hide-show creation forms inside list pages.
  - Put Add/Create/Edit flows in one of:
    1. **A separate route** (e.g., `/admin/roles/[id]`, `/login`) for rich editors or workflows.
    2. **A dedicated tab** (`<Tabs>`) when a workspace area has 2–3 distinct sub-tasks (e.g., *Members* / *Invites* / *Roles* on `/admin`).
    3. **A `<Modal>` or `<Drawer>`** for focused, short tasks (e.g., assigning roles to one user).
    4. **`<CrudView>` subpages** (`editPage` / `viewPage` snippets) for standard CRUD resources.
- **Navigation & Shell Layout:**
  - Platform configuration & operations (**Jobs**, **Audit Trail**, **API Keys**, **Team & Roles**, **Identity Providers**, **Health**, **Profile**) live in the tabbed `/settings` page, reachable from the topbar **Settings** link.
  - The default sidebar only shows **Dashboard** and **Tenants** for **Superadmin**. **Tenant Admins** have no sidebar by default unless product modules add routes at `// gen:crud nav`.

---

## 2. Material Icons Only (No Random Emoticons)

- **Never use emojis/emoticons** (`🚀`, `📦`, `🔑`, `✏️`, `🔒`, `🗑`, `👁`, `🔄`, `🏢`, `📜`) in buttons, headings, cards, table cells, or menus.
- Always use **Material Symbols Outlined** via `iconClass` from `svelte-multistyle-ui`:
  ```svelte
  <script>
    import { iconClass } from 'svelte-multistyle-ui';
  </script>
  <i class={iconClass} aria-hidden="true">add</i>
  ```
- Common mappings:
  - Create / Add: `add`
  - Edit: `edit`
  - View: `visibility`
  - Delete: `delete`
  - Archive / Restore: `archive` / `unarchive`
  - Lock / Unlock: `lock` / `lock_open`
  - Search / Filter: `search` / `filter_list`
  - Switch workspace: `swap_horiz`
  - Security / Passkey / MFA: `key`, `passkey`, `qr_code_2`, `verified_user`
  - Audit / Jobs / Items: `history`, `work_history`, `inventory_2`

---

## 3. Reduce Cognitive Load (Collect Only What Is Required)

Working memory is limited. Minimize **Hick's Law** decision fatigue and **form friction**:

- **Ask Only for Required Information:**
  - On initial creation (e.g., creating a workspace or inviting a user), ask only for the **1–3 essential fields** (such as Workspace Name).
  - Defer optional/secondary metadata (such as billing address, tax ID, or advanced configuration) to the **Edit** view or an optional **Advanced** section.
  - **Open Edit View After Partial Create:** Whenever an item or workspace is created with partial/minimal initial data, immediately open the **Edit** page of that newly created CRUD item so the user can optionally fill in secondary details without hunting for it in the list.
- **Multi-Step Workflows (`<Stepper>`) for Complex Data:**
  - Whenever a task must collect many fields (onboarding, compliance intake, multi-part provisioning, SSO setup), **do not** render a long monolithic form.
  - Build a dedicated **workflow route** using `svelte-multistyle-ui`'s `<Stepper>`:
    1. **One logical concept per step** (e.g., *1. Basics → 2. Configuration → 3. Review & Confirm*).
    2. **3–5 interactive fields max per step.**
    3. **Preserve state on Back/Next** so users never lose entered values.
    4. **Validate inline on blur/step-advance** with clear, human-readable messages.
    5. **End with a Review step** summarizing inputs before final submission.
- **Smart Defaults:** Pre-select the 80% default (e.g., `billing_plan = 'free'`, sensible presets for Google/Microsoft/Okta).

---

## 4. Visual Hierarchy & Design Token Discipline

- **One Primary Action Per View:** Show at most one primary button per screen/card: `<Button>` with the default `variant="filled"`. Secondary actions use `variant="outlined"` or `variant="text"`; destructive actions require confirmation. `variant="contained"` is not a valid value (no CSS matches it); do not copy it from older pages.
- **Contextual Labels & Icon Placement:** Inside a scoped section, keep button labels concise (`Add` rather than repeating the section noun like `Add 2FA Device`) and place the `+` / `add` icon on the right (`Add <i class={iconClass}>add</i>`).
- **No Duplicate Copy or Redundant CTAs:** Never repeat the same sentence, explanation, or action button in multiple places on the same view (e.g., if `Add` is already in the section header, do not duplicate it in the empty state).
- **Never Show Internal IDs or GUIDs:** Never display raw database IDs, GUIDs, or random identifiers (such as `tenant_id`, `#123`, `job_id`, `audit_log_id`) in the UI; always display human-readable names or slugs.
- **Use `svelte-multistyle-ui` Components & `--t-*` Tokens:**
  - Use `CrudView`, `Tabs`, `Modal`, `Drawer`, `Stepper`, `Input`, `Select`, `Textarea`, `Checkbox`, `Button`, `Alert`, `Card`. Props and the full component list are in the [svelte-multistyle-ui](../svelte-multistyle-ui/SKILL.md) skill; read the component's reference page before using it.
  - Never hardcode hex colors in page `<style>` blocks—use `--t-surface`, `--t-surface-bg`, `--t-card-surface`, `--t-text`, `--t-text-hint`, `--t-primary`, `--t-border`, `--t-success`, `--t-warning`, `--t-error`.
  - Text uses `--t-text` (secondary text `--t-text-muted` / `--t-text-hint`) on `--t-surface`; never pure black on grey.
- **Tables & Lists:**
  - Use `<CrudView>` (with search, `FilterBar`, sorting, pagination, and CSV export) for any list that grows over time (items, audit logs, workspaces, generated CRUD resources).
  - Show contextual/bulk actions only when relevant (e.g., when rows are selected or based on permissions).
- **Selecting the Right Select Component (`Select` vs `QueryableSelect` vs `MultiSelect`):**
  - **Regular `<Select>`:** Use only for small, bounded, static/low-cardinality single-choice lists (<= 15–20 options, e.g. status, billing plan, visual style, theme, font).
  - **Searchable / Queryable Single Select (`<QueryableSelect>`, the app component `import QueryableSelect from '$lib/components/QueryableSelect.svelte'`, not a library export; server search via its `onQuery` prop):** Use for any single-choice list that can grow large (> 15–20 items, e.g. workspace switcher with hundreds/thousands of workspaces). It **must** query a backend search/limit endpoint (`?q=...&limit=...`) rather than loading all rows into a native `<select>`.
  - **Searchable Multi-Select:** `<MultiSelect searchable>` (library; filters the `options` already loaded) for medium lists; `<QueryableSelect multiple>` with `onQuery` when the dataset is unbounded/server-paginated.

---

## 5. Pre-Flight UX Checklist (Verify Before Finishing)

- [ ] **Single Outcome:** Does each page/tab/modal focus on one clear user goal?
- [ ] **No Inline Toggle Forms:** Are Add/Edit flows in a separate page, tab, modal, or `CrudView` subpage instead of hide/show blocks inside a list?
- [ ] **Material Icons Only:** Are all icons rendered with `iconClass` (Material Symbols) with zero emojis/emoticons?
- [ ] **Minimal Friction:** Are only essential fields requested upfront, with multi-field flows broken into a `<Stepper>` workflow?
- [ ] **Token & Component Compliance:** Do all inputs, buttons, modals, and tables use `svelte-multistyle-ui` components and `--t-*` CSS tokens?
- [ ] **Accessibility:** Are labels explicit, contrast WCAG AA compliant, and keyboard/focus states preserved?
