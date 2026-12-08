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
| **`fullstack-agent`** | [`fullstack-agent.md`](./fullstack-agent.md) | Full-stack specialist for Rust `dbmr` + Svelte 5 + dual persistence. | All skills except `multistyle-ui` (see the `skills:` list in the file) |
| **`wireframe-builder`** | [`wireframe-builder.md`](./wireframe-builder.md) | Builds and browser-tests standalone requirement prototypes. Codex copy: `.codex/agents/wireframe-builder.toml`. | `grill`, `multistyle-ui`, `ux-design` |

Each agent file needs frontmatter `name`, `description`, `model`, `mainAgent`, `subagent`, and `skills` (paths to `.agents/skills/<name>`). Agents must not restate skill content; they point to the root [`AGENTS.md`](../../AGENTS.md) and the skills.

---

## 3. How to Invoke Custom Agents

### Via Antigravity CLI (`agy`)
Due to **Execution Symmetry** (`mainAgent: true`), you can start an interactive session directly under any agent persona:
```bash
# Launch interactive session as the full-stack specialist
agy --agent fullstack-agent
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
