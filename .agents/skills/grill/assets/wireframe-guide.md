# Build the interactive wireframe

1. Read the requirement's `brief.md`, `brd.md`, `stories.md`, and relevant linked OQs. Map each user-facing journey to its entry point, roles, screens, actions, success destination, and failure or empty states. Check the existing app's shell and shared components if they are in scope. Record discrepancies or design assumptions for review.
2. Read the installed [`multistyle-ui` skill](../../multistyle-ui/SKILL.md) and its references for the components used. If it is missing, install it from the repository root with `npx skills add https://github.com/AvinashSKaranth/multistyle-ui --agent codex --skill multistyle-ui --yes`. Use `svelte-multistyle-ui` to interpret the application's Svelte component choices. Use `multistyle-ui` for the standalone HTML implementation.
3. Start with [`wireframe-shell.html`](wireframe-shell.html). Use semantic HTML and the library's documented controls first. Add layout CSS using library tokens. Apply `style-*`, `theme-*`, and `mode-*` to `body`. Load MultiStyle before Alpine and use in-memory state for demo data and interactions. Keep each screen traceable with `data-flow` or `data-story` set to the corresponding spec IDs.
4. Keep demo controls separate from product controls. Use sample data to exercise permissions and failure states. Open the prototype in a browser and exercise every mapped journey at desktop and narrow widths. Check entry and destination screens, keyboard operation, roles, and recovery from errors.
5. When the user asks for an independent build, delegate to [`wireframe-builder`](../../../agents/wireframe-builder.md) with this guide, the scaffold, and the requirement folder. For a requirements-only build, give the agent the named spec documents and keep implementation and prior prototypes out of its inputs.

Prefer the library's CrudView for standard lists. Use a library-styled native dialog when a story needs an explicit edit or recovery sequence the standard view cannot express. Verify focus when switching dialog modes and confirm the browser preserves any draft that the story requires.

For a wireframe-only iteration, check the HTML structure with:

```bash
node .agents/skills/grill/scripts/validate-grill-output.mjs ".spec/REQ-001-BaseApp" --wireframe-only
```

Run the full discovery validator before handing the requirement off to `/plan`.
