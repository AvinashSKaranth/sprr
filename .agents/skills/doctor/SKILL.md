---
name: doctor
description: Checks the workspace has the tools a SPRR skill needs (research/web search, playwright, cargo, rtk, codegraph, ctx7, skills, MCP config) before grill, plan, or build starts. Use at the start of those skills or when a tool seems missing.
user-invocable: true
---

# `doctor` — Workspace Readiness Check

Run from the repository root:

```bash
node .agents/skills/doctor/scripts/doctor.mjs --need <grill|plan|build|all> [--has-websearch] [--json]
```

- Pass `--has-websearch` when your harness has a native web search tool (Claude `WebSearch`, opencode `websearch`, Codex web search). A script cannot detect that tool itself.
- Exit `1` means a **required** capability is missing. Stop and show the user the printed install hint.
- `WARN` rows are recommended or optional. Continue in reduced mode and tell the user what is degraded.
- `--need` defaults to `all`. `pnpm run doctor -- --need build` is the same command.
- The script never installs anything. Do not install a missing tool yourself; show the hint and let the user decide.

| Capability | Required for | Notes |
|---|---|---|
| node, git | all | |
| research | grill | At least one of: harness web search, `tinyfish` CLI (recommended, npm `@tiny-fish/cli`), `firecrawl` CLI (npm `firecrawl-cli`) |
| playwright | grill, build | `frontend/node_modules/@playwright/test` or PATH, plus Chromium installed |
| cargo, pnpm/npm | build | |
| docker | required (build) | Postgres + Redis for local dev (`pnpm run dev`) and the test database/Redis (`docker-compose.test.yml`) |
| gh | optional (plan, build) | GitHub ticket sync and PRs |
| rtk, codegraph, ctx7, locked skills | recommended | Token savings, code navigation, library docs |
| MCP config | info | Lists configured servers by name; does not test connectivity. Prefer CLIs: they behave the same in every harness |
