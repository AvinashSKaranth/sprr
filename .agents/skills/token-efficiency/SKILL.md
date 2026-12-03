---
name: token-efficiency
description: Token-saving workflow and ruleset for SPRR covering RTK (Rust Token Killer) terminal compression, CodeGraph / targeted symbol lookup, Ponytail minimality/YAGNI coding, and concise agent communication. Use whenever running verbose CLI commands, exploring the codebase, or implementing changes to minimize token burn and context bloat.
---

# Token-Saving Methods (SPRR)

Reduce AI token consumption across the three main bloat boundaries: **Terminal (`RTK`)**, **Context (`CodeGraph` + Targeted Reads)**, and **Code Generation (`Ponytail` / YAGNI)**.

---

## 1. Terminal Boundary — RTK (`rtk`) & Quiet Flags

When `rtk` (Rust Token Killer) is available on `PATH`, prefix noisy CLI commands with `rtk` so stdout/stderr is compressed before entering the context window:

```bash
rtk git status
rtk git diff
rtk cargo test --manifest-path backend/Cargo.toml
rtk cargo clippy --manifest-path backend/Cargo.toml
rtk pnpm --prefix frontend check
```

If `rtk` is not installed, use quiet/compact flags:
- `git status --short` / `git diff --stat`
- `cargo test -q` / `cargo clippy -q`
- Pipe long logs through `Select-Object -Last 40` (PowerShell) or `tail -n 40` (bash).

---

## 2. Context Boundary — CodeGraph & Targeted Reading

Avoid dumping entire files or directory trees into context:
1. **Use CodeGraph / Symbol Search First:** If a CodeGraph MCP/CLI index is configured, query call-sites and symbol definitions instead of scanning folders. Otherwise use `rg -n "<symbol>"`.
2. **Bounded Reads Only:** Always read only the needed line range (`StartLine`–`EndLine`, under ~150 lines), never whole large files.
3. **Never Re-Read Unchanged Files:** Rely on lines already in context unless the file changed.
4. **Pre-Filter Diffs Before Review:** Run `node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs` so reviewers inspect flagged hunks instead of raw multi-thousand-line diffs.

---

## 3. Code Generation Boundary — Ponytail (Minimality / YAGNI)

Before creating new abstractions, files, or dependencies, climb the minimality ladder:
1. **Reuse Existing Stack Primitives:** Check `dbmr`, `svelte-multistyle-ui` (`CrudView`, `Modal`, `Tabs`, `Stepper`, `Select`), `$lib/api`, and existing `backend/src/modules/` helpers first.
2. **No Speculative Dependencies:** Do not add npm or Cargo crates when stdlib, Axum, `dbmr`, or Svelte 5 runes already solve the task.
3. **Smallest Clean Diff:** Prefer a focused 10-line helper or parameterized table over premature multi-file factories.

---

## 4. Communication Boundary

- Keep replies concise; reference file paths with `file://` links instead of pasting large code blocks back to the user.
- For ultra-compressed responses when requested, use the `caveman` skill.
