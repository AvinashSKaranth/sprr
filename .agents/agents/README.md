# Antigravity Custom Agents (`.agents/agents/`)

This directory houses first-class **Custom Agents** for Google Antigravity 2.0 and the Antigravity CLI (`agy`), following the official Antigravity specification ([Introducing Custom Agents](https://antigravity.google/blog/introducing-custom-agents/)).

---

## 1. Custom Agents vs. Skills

| Concept | Location | Purpose | Execution |
|---|---|---|---|
| **Custom Agents** | `.agents/agents/<name>.md` | Specialized AI personas with dedicated system prompts, execution flags, and curated skill sets. | Launched directly via `agy --agent <name>` (`mainAgent: true`) or spawned as background subagents (`subagent: true`). |
| **Skills** | `.agents/skills/<name>/SKILL.md` | On-demand procedural workflows, reference manuals, CLI scripts, and checklists. | Loaded progressively into an active agent's context window only when needed. |

---

## 2. Available Custom Agents in SPRR

| Agent | File | Role | Curated Skills |
|---|---|---|---|
| **`fullstack-agent`** | [`fullstack-agent.md`](./fullstack-agent.md) | Universal Full-Stack Specialist for Rust `dbmr` + Svelte 5 + dual persistence. | `dbmr`, `svelte-multistyle-ui`, `grill`, `plan`, `build` |
| **`wireframe-builder`** | [`wireframe-builder.md`](./wireframe-builder.md) | Builds and browser-tests standalone requirement prototypes. | `grill`, `multistyle-ui`, `ux-design` |
| **`grill-agent`** | [`grill-agent.md`](./grill-agent.md) | Requirements interrogation, BRD formulation, and edge-case probing. | `grill` |
| **`plan-agent`** | [`plan-agent.md`](./plan-agent.md) | Architecture decomposition, data modeling, RFCs, and DAG task breakdown. | `plan`, `dbmr`, `svelte-multistyle-ui` |
| **`build-agent`** | [`build-agent.md`](./build-agent.md) | TDD code synthesis, >95% test coverage, and pre-push quality enforcement. | `build`, `dbmr`, `svelte-multistyle-ui` |

---

## 3. How to Invoke Custom Agents

### Via Antigravity CLI (`agy`)
Due to **Execution Symmetry** (`mainAgent: true`), you can start an interactive session directly under any agent persona:
```bash
# Launch interactive session as the full-stack specialist
agy --agent fullstack-agent

# Launch interactive requirements interrogation session
agy --agent grill-agent

# Launch architectural planning session
agy --agent plan-agent

# Launch TDD implementation session
agy --agent build-agent
```

### In Antigravity IDE / GUI
Select the agent from the agent persona dropdown in the chat panel.

### Via Subagent Delegation (`subagent: true`)
A coordinator or parent agent can dynamically delegate specialized work:
```json
{
  "TypeName": "fullstack-agent",
  "Role": "Full Stack Specialist",
  "Prompt": "Implement the new workspace quota check in backend/src/modules/tenants/"
}
```
