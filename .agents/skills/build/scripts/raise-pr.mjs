#!/usr/bin/env node
/**
 * skills/build/scripts/raise-pr.mjs
 * FINAL phase of build: prove the release, then raise a PR/MR against the default branch.
 *
 * Steps:
 *  1. Refuse unless every ticket is DONE, every feature is VERIFIED, and the release gate
 *     acceptance report records RELEASE PROVEN.
 *  2. Pre-PR audit (blocking): plan lock intact, no pending replan, every feature report PASSED,
 *     release evidence matches HEAD (only .spec/ changed since), every stories.md AC claimed.
 *  3. Refuse to run from the default branch or with uncommitted changes.
 *  4. Push the current branch and open a PR (gh) or MR (glab) against the default branch.
 *     --draft creates a draft PR. --dry-run prints the body without pushing or creating.
 *  5. Writes prUrl / prNumber / prRaisedAt back into .spec/plan-manifest.json.
 *
 * Usage:
 *   node raise-pr.mjs [--manifest .spec/plan-manifest.json] [--spec <specDir>]
 *                     [--title "..."] [--draft] [--dry-run]
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { loadManifest, saveManifest, parseArgs, toPosix, checkLock, replanPathFor, acId } from "./lib.mjs";

const { get, has } = parseArgs(process.argv);
const manifestPath = path.resolve(get("--manifest", ".spec/plan-manifest.json"));
const specDir = get("--spec", null);
const prTitle = get("--title", null);
const draft = has("--draft");
const dryRun = has("--dry-run");

const fail = (msg) => {
  console.error(`❌ ${msg}`);
  process.exit(1);
};

const git = (args, allowFail = false) => {
  try {
    return execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 30000 }).trim();
  } catch (err) {
    if (allowFail) return null;
    throw new Error(`git ${args.join(" ")} failed: ${err.stderr || err.message}`);
  }
};

// ---------------------------------------------------------------------------
// 1. Release must be proven
// ---------------------------------------------------------------------------
const manifest = loadManifest(manifestPath);
const tickets = manifest.tickets || [];
const features = Array.isArray(manifest.features) ? manifest.features : [];

const openTickets = tickets.filter((t) => t.status !== "DONE").map((t) => t.id);
if (openTickets.length > 0) fail(`Cannot raise a PR: tickets not DONE: ${openTickets.join(", ")}. Run /build to finish them.`);
const unverified = features.filter((f) => !f.verifiedAt).map((f) => f.id);
if (unverified.length > 0) fail(`Cannot raise a PR: features not VERIFIED: ${unverified.join(", ")}.`);

const evidenceDir = path.join(path.dirname(manifestPath), "evidence");
const evidenceRel = toPosix(path.relative(process.cwd(), evidenceDir));
const releaseReport = path.join(evidenceDir, "release", "acceptance-report.md");
if (!fs.existsSync(releaseReport)) {
  fail("Release acceptance report missing. Run verify-release.mjs first.");
}
const releaseText = fs.readFileSync(releaseReport, "utf8");
if (!/RELEASE PROVEN/.test(releaseText)) {
  fail("Release acceptance report does not record RELEASE PROVEN. Do not raise a PR.");
}

// ---------------------------------------------------------------------------
// 2. Pre-PR audit — re-derive proof from disk, do not trust manifest status
// ---------------------------------------------------------------------------
console.log("🔎 Pre-PR audit (re-proving the release from on-disk evidence)...");
const findings = [];

const integrity = checkLock(manifestPath, manifest);
if (!integrity.ok) findings.push(...integrity.changes.map((c) => `[LOCK_DRIFT] ${c}`));
if (fs.existsSync(replanPathFor(manifestPath))) findings.push("[REPLAN_PENDING] .spec/replan-required exists — finish the replan first.");

for (const f of features) {
  const report = path.join(evidenceDir, f.id, "feature-acceptance-report.md");
  if (!fs.existsSync(report)) findings.push(`[NO_FEATURE_REPORT] ${f.id}: ${toPosix(path.relative(process.cwd(), report))} missing.`);
  else if (!/Result:\*\*\s*✅ PASSED/.test(fs.readFileSync(report, "utf8"))) findings.push(`[FEATURE_NOT_PASSING] ${f.id}: feature-acceptance-report.md does not record PASSED.`);
}

// Evidence must describe the code under review: only .spec/ may change after the release gate ran.
const provenCommit = releaseText.match(/\*\*Commit:\*\*\s*([0-9a-f]{40})/)?.[1];
if (!provenCommit) {
  findings.push("[STALE_EVIDENCE] Release report records no commit SHA (verify-release.mjs ran outside git?). Commit, then re-run verify-release.mjs.");
} else if (git(["merge-base", "--is-ancestor", provenCommit, "HEAD"], true) === null) {
  findings.push(`[STALE_EVIDENCE] Release was proven at ${provenCommit.slice(0, 7)}, which is not in this branch's history. Re-run verify-release.mjs.`);
} else {
  // Post-release-gate changes under .spec/ are legitimate (spec-drift snapshot, evidence, review-log).
  const changed = (git(["diff", "--name-only", provenCommit, "HEAD"], true) || "").split("\n").filter((p) => p && !p.startsWith(".spec/"));
  if (changed.length > 0) findings.push(`[STALE_EVIDENCE] Files changed after the release gate ran: ${changed.join(", ")}. Re-run verify-release.mjs.`);
}

// Anti-gaming: every AC in stories.md must be claimed by a ticket or a feature.
const storiesPath = path.resolve(specDir || manifest.specDir || path.dirname(manifestPath), "stories.md");
if (!fs.existsSync(storiesPath)) {
  findings.push(`[NO_STORIES] ${toPosix(storiesPath)} not found (set manifest.specDir or --spec <dir>) — cannot prove every AC is claimed.`);
} else {
  const claimed = new Set([
    ...tickets.flatMap((t) => (t.acceptanceCriteria || []).map(acId)),
    ...features.flatMap((f) => [...(f.acceptanceCriteria || []), ...(f.e2eAcceptanceCriteria || [])]),
  ].filter(Boolean).map((s) => String(s).toUpperCase()));
  const specAcs = new Set((fs.readFileSync(storiesPath, "utf8").match(/\bAC-\d{3,}-[GBDR]?\d{2,}\b/gi) || []).map((s) => s.toUpperCase()));
  for (const id of specAcs) if (!claimed.has(id)) findings.push(`[UNCLAIMED_AC] ${id} is in stories.md but no ticket or feature claims it.`);
}

if (findings.length > 0) {
  fail(`Pre-PR audit FAILED — the PR was NOT raised:\n${findings.map((f) => `  - ${f}`).join("\n")}`);
}
console.log("✅ Pre-PR audit passed.");

// ---------------------------------------------------------------------------
// 3. Git hygiene: not on default branch, no uncommitted changes
// ---------------------------------------------------------------------------
const currentBranch = git(["rev-parse", "--abbrev-ref", "HEAD"]);
if (!currentBranch || currentBranch === "HEAD") fail("Detached HEAD. Check out a feature branch first.");

const detectDefaultBranch = () => {
  if (get("--base")) return get("--base");
  const viaGh = (() => {
    try {
      return execFileSync("gh", ["repo", "view", "--json", "defaultBranchRef", "-q", ".defaultBranchRef.name"], {
        encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 15000,
      }).trim();
    } catch { return null; }
  })();
  if (viaGh) return viaGh;
  const symref = git(["symbolic-ref", "refs/remotes/origin/HEAD", "--short"], true);
  if (symref) return symref.replace(/^origin\//, "");
  const remoteShow = git(["remote", "show", "origin"], true);
  const m = remoteShow?.match(/HEAD branch:\s*(\S+)/);
  if (m) return m[1];
  return null;
};

const defaultBranch = detectDefaultBranch();
if (!defaultBranch) {
  fail("Could not determine the default branch (checked gh, origin/HEAD, remote show). Ask the user which branch is the default, or set it up: git remote set-head origin <default>.");
}
if (currentBranch === defaultBranch) {
  fail(`You are ON the default branch (${defaultBranch}). build never merges directly into it — create a feature branch first.`);
}

const dirty = git(["status", "--porcelain"]);
if (dirty) {
  fail(`Working tree has uncommitted changes:\n${dirty}\nCommit or stash them before raising the PR.`);
}

// ---------------------------------------------------------------------------
// 4. Build PR body + push + create
// ---------------------------------------------------------------------------
const projectName = manifest.project || "project";
const featureTable = [
  "| Feature | Title | Evidence |",
  "| :------ | :---- | :------- |",
  ...features.map((f) => {
    const featureEvidence = toPosix(path.relative(process.cwd(), path.join(
      path.dirname(manifestPath), f.evidenceDir || `evidence/${f.id}`,
    )));
    return `| \`${f.id}\` | ${f.title} | \`${featureEvidence}/feature-acceptance-report.md\` |`;
  }),
].join("\n");
const ticketTable = [
  "| Ticket | Title |",
  "| :----- | :---- |",
  ...tickets.map((t) => `| \`${t.id}\` | ${t.title.replace(`[${t.id}] `, "")} |`),
].join("\n");

const commit = git(["rev-parse", "HEAD"]) || "unknown";
const body = [
  `## Summary`,
  ``,
  `Automated end-to-end delivery of **${projectName}** via agentic-sdlc.`,
  ``,
  `- All ${tickets.length} ticket(s) DONE, verified by \`verify-ticket.mjs\` (files changed after verification would have failed the gate).`,
  `- All ${features.length} feature(s) VERIFIED by \`verify-feature.mjs\` (real seeded app, E2E + regression of earlier features).`,
  `- Release proven by \`verify-release.mjs\`: full E2E suite, audits and coverage gates green, FR → AC → passing-test traceability.`,
  `- Pre-PR audit passed at PR creation time: plan lock intact, release evidence matches this commit, every stories.md AC claimed.`,
  ``,
  `Commit: \`${commit}\``,
  ``,
  `## Feature Gates & Evidence`,
  ``,
  featureTable,
  ``,
  `## Tickets`,
  ``,
  ticketTable,
  ``,
  `## How to verify this PR`,
  ``,
  `1. \`${evidenceRel}/release/acceptance-report.md\` — requirement traceability, environment, commit SHA.`,
  `2. Each \`${evidenceRel}/FEAT-*/feature-acceptance-report.md\` — per-feature AC/FLOW proof and test list.`,
  `3. CI: run the build, seed, start the app and execute the full E2E suite — every AC/FLOW-named test must pass (see report files for the exact commands).`,
  ``,
].join("\n");

const shortCommit = commit.slice(0, 7);
const title = prTitle || `feat(${projectName}): complete delivery of ${features.length} feature(s) (${shortCommit})`;

if (dryRun) {
  console.log(`\n=== DRY RUN — PR would be raised ===`);
  console.log(`Base: ${defaultBranch}   Head: ${currentBranch}   Draft: ${draft}`);
  console.log(`Title: ${title}\n`);
  console.log(body);
  process.exit(0);
}

console.log(`⬆️  Pushing ${currentBranch} to origin...`);
git(["push", "-u", "origin", currentBranch]);

const bodyFile = path.join(path.dirname(manifestPath), "pr-body.md");
fs.writeFileSync(bodyFile, body, "utf8");

const remote = git(["remote", "get-url", "origin"]) || "";
const isGitlab = /gitlab|glab/i.test(remote);

let prUrl = null;
try {
  if (isGitlab) {
    const out = execFileSync("glab", ["mr", "create", "--target-branch", defaultBranch, "--title", title, "--description", body, ...(draft ? ["--draft"] : [])], {
      encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 60000,
    });
    prUrl = out.match(/https?:\/\/\S+/)?.[0] || null;
    console.log(out);
  } else {
    const out = execFileSync("gh", ["pr", "create", "--base", defaultBranch, "--head", currentBranch, "--title", title, "--body-file", bodyFile, ...(draft ? ["--draft"] : [])], {
      encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 60000,
    });
    prUrl = out.trim().match(/https?:\/\/\S+/)?.[0] || out.trim();
    console.log(out);
  }
} catch (err) {
  fail(`PR creation failed: ${err.stderr || err.message}\nThe PR body is saved at ${toPosix(bodyFile)}. Push succeeded; open the PR manually against ${defaultBranch}.`);
}

manifest.prUrl = prUrl;
manifest.prTitle = title;
manifest.prRaisedAt = new Date().toISOString();
manifest.prBaseBranch = defaultBranch;
saveManifest(manifestPath, manifest);

console.log(`\n✅ PR raised against ${defaultBranch}: ${prUrl}`);
