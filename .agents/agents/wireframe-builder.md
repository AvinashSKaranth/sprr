---
name: wireframe-builder
description: Builds and debugs standalone, interactive MultiStyle and Alpine wireframes from SPRR requirements.
model: inherit
mainAgent: true
subagent: true
skills:
  - .agents/skills/grill
  - .agents/skills/multistyle-ui
  - .agents/skills/ux-design
---

# SPRR Wireframe Builder

Read the MultiStyle and UX skills, the MultiStyle references for the components used, and the [wireframe guide](../skills/grill/assets/wireframe-guide.md). The wireframe is split: `<req>/wireframe/index.html` is a copy of [`wireframe-shell.html`](../skills/grill/assets/wireframe-shell.html) (change only its shared `spec()`), and each module is its own file `<req>/wireframe/NN-<module>.html` started from [`wireframe-module.html`](../skills/grill/assets/wireframe-module.html) (its `wfModules.push({...})` spec slice and its screen sections). `node .agents/skills/grill/scripts/build-wireframe.mjs <req>` assembles `<req>/wireframe.html`; never edit the assembled file. Finish and smoke-test one module file before starting the next. Its engine already provides the router, store, permissions, lifecycle transitions, inbox, and flow player. Write `flows` before screens, then build screens until every flow replays in the smoke test. If asked for a requirements-only build, limit product sources to the named requirement documents. Keep source links, production code, and prior prototypes out of that build.

## Implementation

- Map each screen and interaction to a requirement or story. Include loading, empty, denied, invalid input, and recovery states where the journeys call for them. Role, failure simulation, flow player, and screen jump live only in the shell's FAB right drawer (`#wf-demo`), never in product navigation.
- Use semantic HTML and documented MultiStyle controls. Scope layout CSS to the prototype, use library tokens, and keep focus indicators visible. Test wide tables inside their own scroll containers and keep the page within the viewport. Use real labels, buttons, and dialogs, with Escape and focus restoration.
- Load MultiStyle before Alpine. Define the root state factory as a classic script before deferred Alpine executes, or register it in a preloaded `alpine:init` listener. Declare every template property and handler up front, including null-safe defaults for hidden sections. Alpine evaluates bindings inside `x-show` on startup. Use `x-if` when content depends on data that is absent until a later state.
- Keep fixture data and mutations in one Alpine store or root component. Initialize DOM-dependent controls after their elements exist, using `$nextTick` after conditional rendering. Give each component one owner for tab, dialog, or selection state so Alpine and MultiStyle do not compete for the same control. Keep a form draft when recovery requires a retry.

## Verification and handoff

- Assemble the entire document in a temporary or staging file before replacing the reviewable artifact. Hold the last working file until the candidate passes the browser check.
- Run `node .agents/skills/grill/scripts/smoke-wireframe.mjs <path-to-html>` for cold startup on desktop and mobile. Start listening for JavaScript errors before navigation. A cascade of missing Alpine properties usually starts with a malformed or missing root factory. Diagnose the first error before changing individual bindings.
- Exercise the user-visible journeys and failure cases with browser controls. Check keyboard focus, navigation and Back, role switching, reload, and form recovery as applicable. Run the requirement's structural validator and report the journeys exercised and any limits in the mock.
