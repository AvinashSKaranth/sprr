---
name: rtk
description: >
  Use, verify, install and troubleshoot RTK (Rust Token Killer), the CLI proxy
  that compacts shell-command output for AI coding agents. Use when shell output
  is too verbose, when `rtk` seems missing or broken, when the wrong `rtk`
  package is installed, or when wiring `rtk init` for Claude Code, Codex,
  Gemini CLI, Cursor, Copilot, Windsurf, Cline or OpenCode. Triggers: rtk,
  rust token killer, rtk init, rtk gain.
allowed-tools: Bash Read Write Edit Glob Grep WebFetch
license: MIT
metadata:
  tags: rtk, rust-token-killer, token-optimization, claude-code, codex, gemini, opencode, cursor, copilot, shell-hooks
  version: "1.0"
  source: https://github.com/akillness/rtk
---

# rtk - Rust Token Killer

RTK wraps a shell command and prints a compact version of its output. Run all paths below from the repository root. The helper scripts are bash (on Windows use Git Bash).

## 1. Use it

```bash
rtk git status
rtk git diff
rtk cargo test --manifest-path backend/Cargo.toml
rtk cargo clippy --manifest-path backend/Cargo.toml
rtk pnpm --dir frontend check
rtk read backend/src/lib.rs
rtk grep "pattern" backend/src
rtk err <any command>        # errors and warnings only
rtk test <any test command>  # failures only
rtk gain                     # token savings so far
```

- `rtk proxy <cmd>` or `RTK_DISABLED=1 <cmd>` runs one command unfiltered when you need the full output.
- A hook (see step 4) rewrites shell commands automatically. Built-in file tools (`Read`, `Grep`, `Glob`) never pass through it; call `rtk read` / `rtk grep` yourself if you want them compacted.
- More commands and config: [references/commands-and-config.md](references/commands-and-config.md).

## 2. Verify before reinstalling

```bash
bash .agents/skills/rtk/scripts/check-status.sh --show
```

1. `rtk gain` works: the correct RTK is installed. Stop here.
2. `rtk --version` works but `rtk gain` fails: the wrong package is installed (usually Rust Type Kit from `cargo install rtk`). Go to step 3 with `--force-uninstall-wrong`.
3. `rtk` not found: ask the user before installing, then go to step 3.

Details: [references/install-and-verify.md](references/install-and-verify.md).

## 3. Install or repair (only when the user agrees)

```bash
bash .agents/skills/rtk/scripts/install.sh                          # auto: Homebrew on macOS, else release script, else Cargo
bash .agents/skills/rtk/scripts/install.sh --method brew|script|cargo
bash .agents/skills/rtk/scripts/install.sh --force-uninstall-wrong  # remove the wrong `rtk` first
```

- Never run `cargo install rtk`: that is a different crate.
- Always confirm with `rtk gain` afterwards.

## 4. Wire the agent (`rtk init`)

```bash
bash .agents/skills/rtk/scripts/init-agent.sh --agent <agent> --global   # or --local
bash .agents/skills/rtk/scripts/init-agent.sh --agent claude --show      # show current state
```

| Agent | Flags |
|---|---|
| Claude Code | `--agent claude --global` (add `--auto-patch` to patch settings without a prompt) |
| Codex | `--agent codex --global` or `--local` |
| Gemini CLI | `--agent gemini --global` |
| Cursor | `--agent cursor --global` |
| Copilot | `--agent copilot --global` |
| OpenCode | `--agent opencode --global` |
| Windsurf | `--agent windsurf --local` |
| Cline / Roo Code | `--agent cline --local` |

Codex, Windsurf and Cline get instructions only, no hook: keep typing `rtk` yourself. Hook types, scopes and uninstall: [references/platform-init.md](references/platform-init.md).

## 5. Troubleshoot

Run step 2 first, then:

- Wrong binary: step 3 with `--force-uninstall-wrong`.
- Output still verbose: the command went through a built-in tool, or the hook is missing. Re-run step 4, then `rtk init --show`.
- `rtk` not found after install: put `$HOME/.local/bin` or `$HOME/.cargo/bin` on `PATH`.
- After an RTK upgrade: re-run step 4 (hook files can change between releases).

Full matrix: [references/troubleshooting.md](references/troubleshooting.md).
