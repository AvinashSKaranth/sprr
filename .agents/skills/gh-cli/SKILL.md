---
name: gh-cli
description: GitHub CLI (gh) operational guide for SPRR — authentication, issues & labels, pull requests, CI/Actions run logs, releases, and secrets/variables. Use whenever interacting with GitHub issues, PRs, CI workflows, or repo metadata via gh.
---

# GitHub CLI (`gh`) Guide (SPRR)

Operational reference for using the **GitHub CLI (`gh`)** in SPRR for ticketing, PR workflows, CI debugging, and releases.

---

## 1. Authentication & Repo Verification

```bash
gh auth status                    # Verify active GitHub login and scopes
gh repo view --json nameWithOwner,defaultBranchRef
```

In SPRR, `plan` and `build` automatically check `gh` connectivity via:
```bash
node .agents/skills/plan/scripts/check-ticketing.mjs [.spec/<REQ-dir>]
```

---

## 2. Issues & Labels (Ticketing)

```bash
# List / inspect issues
gh issue list --state open --limit 30
gh issue view <number> --json title,state,labels,assignees,body

# Create / update / comment / close
#   (plan tickets are created by .agents/skills/plan/scripts/sync-tickets.mjs; do not create them by hand)
#   --label fails on a label that does not exist: run `gh label create <name> --force` first
gh issue create --title "<title>" --body "<markdown>" --label "plan,P1"
gh issue edit <number> --add-label "in-progress" --remove-label "blocked"
gh issue comment <number> --body "Status update"
gh issue close <number> --comment "Verified and merged"

# Ensure label exists idempotently
gh label create "in-progress" --force
```

---

## 3. Pull Requests & Code Review

```bash
# Create PR by hand. Inside the build skill, do not: it runs .agents/skills/build/scripts/raise-pr.mjs after verify-release.mjs
gh pr create --title "feat: ..." --body-file pr_body.md --base main

# Inspect PR, diff, and CI status
gh pr status
gh pr view <number> --json title,state,mergeable,reviewDecision,statusCheckRollup
gh pr diff <number>
gh pr checks <number> --watch

# Review & merge (only after CI + adversarial review pass)
gh pr comment <number> --body-file review.md
gh pr merge <number> --squash --delete-branch
```

---

## 4. GitHub Actions CI & Logs

```bash
# List recent workflow runs (e.g. .github/workflows/ci.yml)
gh run list --limit 10

# Inspect failing step logs without opening a browser
gh run view <run-id> --log-failed

# Watch an active run until completion
gh run watch <run-id> --exit-status

# Re-run failed jobs
gh run rerun <run-id> --failed
```

---

## 5. Releases, Variables & Secrets

```bash
gh release list
gh release create v1.0.0 --generate-notes

gh variable list
gh secret list
```

---

## 6. Agent Safety & Non-Interactive Rules

1. **Always pass explicit flags** (`--title`, `--body` / `--body-file`, `--base`, `--json`, `--jq`) so `gh` never blocks on interactive prompts.
2. **Never echo or commit GitHub tokens** (`ghp_*`, `gho_*`, `ghu_*`, `ghs_*`, `ghr_*`).
3. **Use `gh pr checks` / `gh run view --log-failed`** to verify CI before merging, and never force-merge past failing OQ, security, or adversarial review gates.
