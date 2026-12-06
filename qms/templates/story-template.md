# User Story Template (QMS-TMP-001)

Every story in a requirement's `stories.md` uses this structure. The authoritative template, including the shared baseline criteria (`AC-000-Bnn`, `AC-000-Dnn`), lives in [`.agents/skills/grill/assets/templates.md`](../../.agents/skills/grill/assets/templates.md).

```markdown
### US-{{nnn}}: {{Title}}
- **Priority:** P0 · **Persona:** PER-01 · **Requirements:** FR-001
- **Screens:** SCR-01 · **Entities:** ENT-01 · **Transitions:** TR-01 · **Flow:** FLOW-01
- **Narrative:** As a {{persona}}, I want {{goal}}, so that {{value}}.
- **Acceptance criteria:**
  - `AC-{{nnn}}-G01` Given {{valid role, data, state}}, When {{action}}, Then {{2xx, persisted state, audit record}}.
  - `AC-{{nnn}}-B01` Given {{story-specific disallowed case}}, When {{action}}, Then {{4xx + recovery}}.
  - `AC-{{nnn}}-D01` Given {{omitted or unexpected input}}, When {{action}}, Then {{bounded, fail-closed fallback}}.
```

| Kind | Id | Meaning |
|---|---|---|
| Good | `AC-nnn-Gnn` | Allowed actions: valid inputs, authorised roles, expected 2xx, audit entry |
| Bad | `AC-nnn-Bnn` | Disallowed actions specific to the story. Generic 401/403/404/422/409/429 cases are the shared `AC-000-B01..B06` |
| Default | `AC-nnn-Dnn` | Defensive behaviour for unknown cases specific to the story. Generic defaults are the shared `AC-000-D01..D04` |

Every story has at least one criterion of each kind. Test names contain the AC ids they prove.
