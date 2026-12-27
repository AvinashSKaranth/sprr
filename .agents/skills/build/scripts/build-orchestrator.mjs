#!/usr/bin/env node
/**
 * skills/build/scripts/build-orchestrator.mjs
 * Deterministic DAG + Feature-gate state machine for build.
 *
 * Commands:
 *   node build-orchestrator.mjs next     [--manifest .spec/plan-manifest.json] [--target TCK-002] [--pipeline]
 *   node build-orchestrator.mjs start    --ticket TCK-001 [--manifest .spec/plan-manifest.json] [--pipeline]
 *   node build-orchestrator.mjs ready-for-review --ticket TCK-001 [--branch feat/TCK-001] [--manifest .spec/plan-manifest.json]
 *   node build-orchestrator.mjs complete --ticket TCK-001 [--manifest .spec/plan-manifest.json]
 *   node build-orchestrator.mjs block    --ticket TCK-001 --reason "Missing API key"
 *   node build-orchestrator.mjs unblock  --ticket TCK-001
 *   node build-orchestrator.mjs stage    --ticket TCK-001   (prints safe `git add` of declared files only)
 *   node build-orchestrator.mjs status   (compact JSON progress incl. feature gates)
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import {
  loadManifest,
  saveManifest,
  parseArgs,
  checkLock,
  replanPathFor,
  ticketFiles,
  fingerprintFiles,
} from "./lib.mjs";

const [subcommand = "next", ...restArgs] = process.argv.slice(2);
const argText = restArgs.join(" ");
const getArg = (flag, fallback = null) => {
  const idx = restArgs.indexOf(flag);
  return idx !== -1 && restArgs[idx + 1] ? restArgs[idx + 1] : fallback;
};

const manifestPath = path.resolve(getArg("--manifest", ".spec/plan-manifest.json"));
const ticketId = getArg("--ticket", getArg("--target", null));
const reason = getArg("--reason", "");
const branchArg = getArg("--branch", null);
const pipelineMode = restArgs.includes("--pipeline");

const manifest = loadManifest(manifestPath);
const tickets = manifest.tickets || [];
const ticketMap = new Map(tickets.map((t) => [t.id, t]));
const features = Array.isArray(manifest.features) ? [...manifest.features].sort((a, b) => (a.order ?? 0) - (b.order ?? 0)) : [];
const hasFeatureGating = features.length > 0;

// ---------------------------------------------------------------------------
// Feature gate helpers
// ---------------------------------------------------------------------------
const featureOf = (t) => features.find((f) => (f.tickets || []).includes(t.id)) || null;

const featureDoneTickets = (f) => (f.tickets || []).filter((id) => ticketMap.get(id)?.status === "DONE").length;
const featureVerified = (f) => Boolean(f.verifiedAt);

/** First feature (by order) that is not yet verified — the active build scope. */
const activeFeature = () => {
  if (!hasFeatureGating) return null;
  return features.find((f) => !featureVerified(f)) || null;
};

const evaluateReadiness = (t, opts = { pipeline: pipelineMode }) => {
  const isQualification = t.type === "qualification";
  const unmetDeps = (t.dependsOn || []).filter((depId) => {
    const dep = ticketMap.get(depId);
    if (!dep) return true;
    // In --pipeline mode, non-qualification modules may begin building in a worktree
    // once a dependency has passed 4a and been handed off to the review lane (IN_REVIEW).
    // Qualification and strict mode always require DONE + VERIFIED.
    if (opts.pipeline && !isQualification && dep.status === "IN_REVIEW") return false;
    return dep.status !== "DONE" || !dep.verifiedAt;
  });
  const oqBlockers = t.blockedByOQ || [];
  const feat = featureOf(t);
  const featureBlocked = hasFeatureGating && feat ? !featureVerified(feat) && activeFeature() !== feat : false;
  // Modules flagged `parallel: true` (or eligible in --pipeline mode, excluding qualification)
  // may start once their dependencies satisfy the rule above even while an earlier feature is in review.
  const laterFeatureLocked =
    hasFeatureGating && feat
      ? features.indexOf(feat) > features.findIndex((f) => f === activeFeature()) &&
        t.parallel !== true &&
        !(opts.pipeline && !isQualification)
      : false;

  return {
    ready:
      t.status !== "DONE" &&
      t.status !== "IN_REVIEW" &&
      t.status !== "BLOCKED" &&
      unmetDeps.length === 0 &&
      oqBlockers.length === 0 &&
      !laterFeatureLocked,
    status: t.status || "TODO",
    unmetDependencies: unmetDeps,
    oqBlockers,
    featureId: feat?.id || null,
    featureBlocked,
    laterFeatureLocked,
  };
};

const WIRING_FILES = new Set(["backend/src/modules/mod.rs", "backend/src/lib.rs", "backend/src/openapi.rs", "backend/src/modules/rbac/mod.rs", "backend/tests/integration_tests.rs", "frontend/src/routes/+layout.svelte", "frontend/src/lib/router/index.svelte.ts", "frontend/src/lib/api/schema.d.ts", "frontend/src/lib/api/index.ts", "frontend/openapi.json"]);
const computeParallelGroups = (readyList) => {
  // Same disjointness notion as the plan validator: explicit declared files minus the
  // wiring set merged serially by the integrator. (ticketFiles() would add scope-wide
  // matches + shared homes like util.rs/frontend/src/lib/** and make every batch size 1.)
  const parallelSafe = [];
  const claimedFiles = new Set();
  for (const t of readyList) {
    const touched = [...(t.filesToCreate || []), ...(t.filesToModify || []), ...(t.filesToDelete || [])].map((f) => f.split("\\").join("/")).filter((f) => !WIRING_FILES.has(f));
    const hasOverlap = touched.some((f) => claimedFiles.has(f));
    if (!hasOverlap) {
      parallelSafe.push(t.id);
      touched.forEach((f) => claimedFiles.add(f));
    }
  }
  return parallelSafe;
};

const execQuiet = (bin, binArgs) => {
  try {
    execFileSync(bin, binArgs, { stdio: ["ignore", "pipe", "pipe"], timeout: 15000 });
    return true;
  } catch {
    return false;
  }
};

const pendingStatusUpdatesPath = path.join(path.dirname(manifestPath), "pending-tracker-updates.json");
const queueTrackerUpdate = (ticket, status, note) => {
  let queue = [];
  if (fs.existsSync(pendingStatusUpdatesPath)) {
    try { queue = JSON.parse(fs.readFileSync(pendingStatusUpdatesPath, "utf8")); } catch { queue = []; }
  }
  queue.push({ ticketId: ticket.id, remoteIssueNumber: ticket.remoteIssueNumber || null, status, note, at: new Date().toISOString() });
  fs.writeFileSync(pendingStatusUpdatesPath, JSON.stringify(queue, null, 2) + "\n", "utf8");
};

// Sync ticket status transitions to the active remote issue tracker
const syncRemoteTransition = (ticket, newStatus, note = "") => {
  const provider = (manifest.ticketingProvider || "local").toLowerCase();
  const num = ticket.remoteIssueNumber;
  if (!num || provider === "local") return;

  if (provider === "github") {
    if (newStatus === "IN_PROGRESS") {
      execQuiet("gh", ["label", "create", "in-progress", "--force"]);
      execQuiet("gh", ["issue", "edit", String(num), "--add-label", "in-progress"]);
      execQuiet("gh", ["issue", "comment", String(num), "--body", `🚀 \`build\` started implementation for \`${ticket.id}\` (Feature ${featureOf(ticket)?.id ?? "n/a"}).`]);
    } else if (newStatus === "DONE") {
      execQuiet("gh", ["issue", "edit", String(num), "--remove-label", "in-progress"]);
      execQuiet("gh", [
        "issue",
        "close",
        String(num),
        "--comment",
        `✅ \`build\` verified and completed \`${ticket.id}\`.\n- All acceptance criteria & verification gates passed.\n${note}`,
      ]);
    } else if (newStatus === "BLOCKED") {
      execQuiet("gh", ["label", "create", "blocked", "--force"]);
      execQuiet("gh", ["issue", "edit", String(num), "--add-label", "blocked"]);
      execQuiet("gh", ["issue", "comment", String(num), "--body", `⛔ \`build\` marked \`${ticket.id}\` as BLOCKED: ${note}`]);
    }
    return;
  }
  if (provider === "gitlab" && newStatus === "DONE") {
    execQuiet("glab", ["issue", "close", String(num)]);
    return;
  }
  if (provider === "beads") {
    if (newStatus === "IN_PROGRESS") execQuiet("bd", ["update", String(num), "--status", "in_progress"]);
    if (newStatus === "DONE") execQuiet("bd", ["close", String(num), "--reason", "Verified by build"]);
    if (newStatus === "BLOCKED") execQuiet("bd", ["update", String(num), "--status", "blocked"]);
    return;
  }
  // All other providers: queue for MCP-driven update by the agent (see build SKILL.md)
  queueTrackerUpdate(ticket, newStatus, note);
  console.log(JSON.stringify({
    mcpTrackerUpdateQueued: true,
    provider,
    ticketId: ticket.id,
    remoteIssueNumber: num,
    newStatus,
    note,
    instruction: `This provider has no CLI adapter in build-orchestrator. Apply the transition to issue ${num} via the ${provider} MCP tools, then delete the entry from .spec/pending-tracker-updates.json.`,
  }));
};

// ---------------------------------------------------------------------------
// Hard guards for state-changing commands
// ---------------------------------------------------------------------------
const assertPlanIntegrity = () => {
  const lockResult = checkLock(manifestPath, manifest);
  if (!lockResult.ok) {
    console.error(JSON.stringify({ error: "PLAN_INTEGRITY_FAILED", changes: lockResult.changes }, null, 2));
    process.exit(1);
  }
  if (fs.existsSync(replanPathFor(manifestPath))) {
    console.error(JSON.stringify({ error: "REPLAN_REQUIRED", message: ".spec/replan-required exists. Accomplish the replan via /plan (delta mode), then delete the sentinel and re-seal." }, null, 2));
    process.exit(1);
  }
};

// ---------------------------------------------------------------------------
// next
// ---------------------------------------------------------------------------
if (subcommand === "next") {
  if (ticketId) {
    const target = ticketMap.get(ticketId);
    if (!target) {
      console.error(`❌ Ticket ${ticketId} not found in manifest.`);
      process.exit(1);
    }
    console.log(JSON.stringify({ targetTicket: target, readiness: evaluateReadiness(target) }, null, 2));
    process.exit(0);
  }

  const pending = tickets.filter((t) => t.status !== "DONE");
  if (pending.length === 0) {
    const unverifiedFeatures = features.filter((f) => !featureVerified(f)).map((f) => f.id);
    console.log(JSON.stringify({
      allTicketsDone: true,
      allCompleted: unverifiedFeatures.length === 0,
      totalTickets: tickets.length,
      featuresAwaitingGate: unverifiedFeatures,
      nextStep: unverifiedFeatures.length > 0
        ? `Tickets are all DONE but ${unverifiedFeatures.length} feature(s) are not VERIFIED yet: ${unverifiedFeatures.join(", ")}. Run the feature E2E gate (node "<path-to-skill-dir>/scripts/verify-feature.mjs" --feature <FEAT-ID>).`
        : "All features verified. Run the release gate (verify-release.mjs).",
    }, null, 2));
    process.exit(0);
  }

  const currentWave = Math.min(...pending.map((t) => t.wave ?? 0));
  const currentWaveTickets = pending.filter((t) => (t.wave ?? 0) === currentWave);
  const readyWave = currentWaveTickets.filter((t) => evaluateReadiness(t).ready);
  const blockedInWave = currentWaveTickets
    .filter((t) => !evaluateReadiness(t).ready)
    .map((t) => ({ id: t.id, title: t.title, ...evaluateReadiness(t) }));

  const active = activeFeature();
  const activeFeatureTickets = active ? pending.filter((t) => (active.tickets || []).includes(t.id)) : pending;
  const readyInFeature = activeFeatureTickets.filter((t) => evaluateReadiness(t).ready);
  const readyParallel = pending.filter(
    (t) => (t.parallel === true || pipelineMode) && evaluateReadiness(t).ready && !readyInFeature.includes(t)
  );
  if (readyParallel.length) readyInFeature.push(...readyParallel);
  const blockedInFeature = activeFeatureTickets
    .filter((t) => !evaluateReadiness(t).ready)
    .map((t) => ({ id: t.id, ...evaluateReadiness(t) }));
  const awaitingReview = tickets.filter((t) => t.status === "IN_REVIEW").map((t) => ({ id: t.id, branch: t.branch || null, reviewCommit: t.reviewCommit || null }));

  console.log(
    JSON.stringify(
      {
        allCompleted: false,
        pipelineMode,
        progress: {
          done: tickets.filter((t) => t.status === "DONE").length,
          inReview: awaitingReview.length,
          inProgress: tickets.filter((t) => t.status === "IN_PROGRESS").length,
          todo: tickets.filter((t) => !t.status || t.status === "TODO").length,
          blocked: tickets.filter((t) => t.status === "BLOCKED").length,
          total: tickets.length,
        },
        awaitingReview,
        features: features.map((f) => ({
          id: f.id,
          order: f.order ?? 0,
          title: f.title,
          doneTickets: featureDoneTickets(f),
          totalTickets: (f.tickets || []).length,
          verified: featureVerified(f),
          verifiedAt: f.verifiedAt || null,
        })),
        activeFeature: active ? { id: active.id, order: active.order, title: active.title } : null,
        activeWave: currentWave,
        readyTickets: hasFeatureGating ? readyInFeature : readyWave,
        parallelSafeSubagentBatch: computeParallelGroups(hasFeatureGating ? readyInFeature : readyWave),
        blockedTickets: hasFeatureGating ? blockedInFeature : blockedInWave,
        gatingRule: hasFeatureGating ? `Only tickets from ${active?.id} (build order ${active?.order}) are eligible. Finish its gate first.` : "Wave-based gating (no features defined).",
      },
      null,
      2
    )
  );
  process.exit(0);
}

if (subcommand === "status") {
  const active = activeFeature();
  console.log(JSON.stringify({
    progress: {
      done: tickets.filter((t) => t.status === "DONE").length,
      inReview: tickets.filter((t) => t.status === "IN_REVIEW").length,
      total: tickets.length,
    },
    features: features.map((f) => ({ id: f.id, order: f.order, verified: featureVerified(f), doneTickets: featureDoneTickets(f), totalTickets: (f.tickets || []).length })),
    activeFeature: active?.id || null,
    replanRequired: fs.existsSync(replanPathFor(manifestPath)),
  }, null, 2));
  process.exit(0);
}

if (!ticketId || !ticketMap.has(ticketId)) {
  console.error(`❌ Valid --ticket <TCK-ID> required for "${subcommand}".`);
  process.exit(1);
}

const ticket = ticketMap.get(ticketId);

if (subcommand === "stage") {
  const files = ticketFiles(ticket);
  if (files.length === 0) {
    console.log("echo 'No declared files for this ticket'");
    process.exit(0);
  }
  // Print a safe staging command; NEVER use `git add -A`
  console.log(`git add -- ${files.map((f) => JSON.stringify(f)).join(" ")}`);
  process.exit(0);
}

// All state-changing subcommands require plan integrity
assertPlanIntegrity();

if (subcommand === "start") {
  const check = evaluateReadiness(ticket);
  if (!check.ready) {
    console.error(
      `❌ Cannot start ${ticketId}: status=${check.status}; unmet dependencies [${check.unmetDependencies.join(", ")}]; OQs [${check.oqBlockers.join(", ")}]; featureLocked=${check.laterFeatureLocked}.`
    );
    process.exit(1);
  }
  ticket.status = "IN_PROGRESS";
  ticket.startedAt = new Date().toISOString();
  try {
    ticket.startedAtCommit = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  } catch {
    ticket.startedAtCommit = null;
  }
  ticket.fingerprintAtStart = fingerprintFiles(ticketFiles(ticket));
  syncRemoteTransition(ticket, "IN_PROGRESS");
} else if (subcommand === "ready-for-review") {
  if (ticket.status === "DONE") {
    console.error(`❌ Cannot move ${ticketId} to IN_REVIEW: ticket is already DONE.`);
    process.exit(1);
  }
  ticket.status = "IN_REVIEW";
  ticket.reviewStartedAt = new Date().toISOString();
  if (branchArg) ticket.branch = branchArg;
  try {
    ticket.reviewCommit = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  } catch {
    ticket.reviewCommit = null;
  }
} else if (subcommand === "complete") {
  if (!ticket.lastVerifiedAt) {
    console.error(`❌ Cannot complete ${ticketId} before verify-ticket.mjs passes.`);
    process.exit(1);
  }
  const currentFp = fingerprintFiles(ticketFiles(ticket));
  if (ticket.fingerprintAtVerify && ticket.fingerprintAtVerify !== currentFp) {
    console.error(`❌ Cannot complete ${ticketId}: files changed after verification (fingerprint mismatch). Re-run verify-ticket.mjs.`);
    process.exit(1);
  }
  ticket.status = "DONE";
  ticket.completedAt = new Date().toISOString();

  // Check off markdown checkboxes in the local ticket file rendered at sync time
  const localTicketFile = path.join(path.dirname(manifestPath), "tickets", `${ticket.id}.md`);
  if (fs.existsSync(localTicketFile)) {
    const updatedMd = fs
      .readFileSync(localTicketFile, "utf8")
      .replace(/\| \*\*Status\*\* \| `?[^`|\r\n]+`? \|/, "| **Status** | `DONE` |")
      .replace(/- \[ \]/g, "- [x]");
    fs.writeFileSync(localTicketFile, updatedMd, "utf8");
  }
  syncRemoteTransition(ticket, "DONE", `Verified at ${ticket.lastVerifiedAt}`);

  // If ALL tickets of the active feature are DONE, remind to run the feature gate
  const feat = featureOf(ticket);
  if (feat && (feat.tickets || []).every((id) => ticketMap.get(id)?.status === "DONE") && !featureVerified(feat)) {
    console.log(JSON.stringify({ featureGateRequired: true, featureId: feat.id, nextStep: `All tickets in ${feat.id} are DONE. Run: node "<path-to-skill-dir>/scripts/verify-feature.mjs" --feature ${feat.id} --manifest "${manifestPath}"` }));
  }
} else if (subcommand === "block") {
  ticket.status = "BLOCKED";
  ticket.blockedReason = reason || "Blocked during build execution";
  syncRemoteTransition(ticket, "BLOCKED", ticket.blockedReason);
} else if (subcommand === "unblock") {
  if (ticket.status !== "BLOCKED") {
    console.error(`❌ ${ticketId} is not BLOCKED (status=${ticket.status || "TODO"}).`);
    process.exit(1);
  }
  ticket.status = "TODO";
  delete ticket.blockedReason;
}

saveManifest(manifestPath, manifest);
console.log(JSON.stringify({ updatedTicket: ticket.id, status: ticket.status }, null, 2));
