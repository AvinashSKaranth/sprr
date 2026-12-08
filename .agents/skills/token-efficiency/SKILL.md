---
name: token-efficiency
description: Token-saving rules for SPRR work - compact terminal output (rtk or quiet flags), targeted code lookup instead of whole-file reads (codegraph or grep), minimal diffs (ponytail), short replies. Use whenever running verbose CLI commands, exploring the codebase, or implementing a change.
---

# Token-Saving Methods (SPRR)

This skill is the index. Details live in the [rtk](../rtk/SKILL.md), [codegraph](../codegraph/SKILL.md) and [ponytail](../ponytail/SKILL.md) skills; load one only when you need it.

## 1. Terminal output

If `rtk --version` works, prefix noisy commands with `rtk`:

```bash
rtk git status
rtk git diff
rtk cargo test --manifest-path backend/Cargo.toml
rtk cargo clippy --manifest-path backend/Cargo.toml
rtk pnpm --dir frontend check
```

If `rtk` is missing, do not install it; use quiet flags:

- `git status --short`, `git diff --stat`
- `cargo test -q`, `cargo clippy -q`
- Long logs: pipe through `tail -n 40` (bash) or `Select-Object -Last 40` (PowerShell).

The project gates (`pnpm run test -- --fast`, `pnpm run test`) already print a summary; run them as they are.

## 2. Reading code

1. Find the symbol first: `codegraph explore "<question>"` when `.codegraph/` exists, otherwise `rg -n "<symbol>" backend/src frontend/src`.
2. Read only the line range you need, not the whole file.
3. Do not re-read a file that has not changed since you last read it.
4. Before a review, run `node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs` and inspect the flagged hunks first.

## 3. Writing code

Before adding a file, abstraction or dependency:

1. Reuse what exists: `node scripts/gen-crud.mjs` for a new resource, `dbmr` models/routers, `svelte-multistyle-ui` components (`CrudView`, `Modal`, `Tabs`, `Stepper`, `Select`), `$lib/api`, helpers in `backend/src/modules/`.
2. Do not add an npm package or Cargo crate when std, Axum, `dbmr` or Svelte 5 runes already do the job.
3. Make the smallest diff that fully solves the task.

## 4. Replies

Keep replies short. Reference code as `path:line` instead of pasting large blocks back.
