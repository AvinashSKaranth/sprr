#!/usr/bin/env node
/**
 * skills/plan/scripts/validate-plan-dag.mjs
 * Validates .spec/plan-manifest.json:
 *  1. Checks missing fields, broken ticket references and feature links.
 *  2. Synchronizes bidirectional `dependsOn` <-> `blocks` edges.
 *  3. Detects circular dependencies (Kahn's topological sort).
 *  4. Computes execution `wave` per ticket and updates manifest in place.
 *  5. Requirement -> Story -> AC -> Ticket -> Feature coverage (requires spec files; use --spec <dir> or manifest.specDir).
 *  6. Computes feature-level build order (features execute in `order`, not in wave order).
 *  7. With `--seal`, writes .spec/plan-lock.json (v2) sealing feature gates, runtime commands and ticket contracts.
 *
 * Usage:
 *   node validate-plan-dag.mjs [manifest] [--seal] [--spec <specDir>]
 */

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";

const argv = process.argv.slice(2);
const args = argv.filter((a) => !a.startsWith("--"));
const flags = argv.filter((a) => a.startsWith("--"));
const manifestPath =
  args[0] || path.join(process.cwd(), ".spec/plan-manifest.json");
const seal = flags.includes("--seal");
const specFlagIdx = argv.indexOf("--spec");
const specDirFlag = specFlagIdx !== -1 ? argv[specFlagIdx + 1] : null;

if (!fs.existsSync(manifestPath)) {
  console.error(`❌ Manifest file not found at: ${manifestPath}`);
  process.exit(1);
}

const manifest = JSON.parse(
  fs.readFileSync(manifestPath, "utf8").replace(/^\uFEFF/, ""),
);

// --------------------------------------------------------------------------
// Lock helpers — KEEP IN SYNC WITH skills/build/scripts/lib.mjs (computeLock)
// --------------------------------------------------------------------------
const normalizeAC = (ac) =>
  typeof ac === "string" ? { text: ac } : { id: ac.id || null, text: ac.text || "" };
const acId = (ac) => {
  const n = normalizeAC(ac);
  if (n.id) return n.id;
  const m = n.text.match(/\b((?:AC|TAC)-\d{3,}-\d{2,})\b/);
  return m ? m[1] : null;
};
const acText = (ac) =>
  normalizeAC(ac)
    .text.replace(/^\s*\[?(AC|TAC)-\d{3,}-\d{2,}\]?\s*[:.-]?\s*/, "")
    .trim();

const canonicalJSON = (value) => {
  if (Array.isArray(value))
    return `[${value.map(canonicalJSON).join(",")}]`;
  if (value && typeof value === "object") {
    return `{${Object.keys(value).sort().map((k) => `${JSON.stringify(k)}:${canonicalJSON(value[k])}`).join(",")}}`;
  }
  return JSON.stringify(value);
};
const sha256 = (input) =>
  crypto.createHash("sha256").update(input).digest("hex");

const computeLock = (m) => {
  const ticketLocks = {};
  for (const t of m.tickets || []) {
    ticketLocks[t.id] = sha256(
      canonicalJSON({
        id: t.id,
        featureId: t.featureId || null,
        acceptanceCriteria: (t.acceptanceCriteria || []).map((ac) => ({
          id: acId(ac),
          text: acText(ac),
        })),
        verificationCommands: t.verificationCommands || [],
      }),
    );
  }
  const featureLocks = {};
  for (const f of m.features || []) {
    featureLocks[f.id] = sha256(
      canonicalJSON({
        id: f.id,
        acceptanceCriteria: f.acceptanceCriteria || [],
        flows: f.flows || [],
        e2eCommand: f.e2eCommand || null,
        e2eReport: f.e2eReport || null,
        e2eReports: f.e2eReports || [],
        e2eAcceptanceCriteria: f.e2eAcceptanceCriteria || [],
      }),
    );
  }
  const runtimeLock = sha256(canonicalJSON(m.runtime || {}));
  return { version: 2, ticketLocks, featureLocks, runtimeLock };
};

const errors = [];
const warnings = [];
const specDir = specDirFlag || manifest.specDir || null;
const readSpec = (name) => {
  if (!specDir) return null;
  const full = path.resolve(specDir, name);
  return fs.existsSync(full) ? fs.readFileSync(full, "utf8") : null;
};

// ---------------------------------------------------------------------------
// 1. Basic structure
// ---------------------------------------------------------------------------
const tickets = Array.isArray(manifest.tickets) ? manifest.tickets : [];
if (tickets.length === 0) {
  errors.push("Manifest contains zero tickets.");
}

const features = Array.isArray(manifest.features) ? manifest.features : [];
const featureMap = new Map();
for (const f of features) {
  if (!f.id || !/^FEAT-\d{3,}$/.test(f.id)) {
    errors.push(`Invalid or missing feature ID: ${JSON.stringify(f.id)} (expected FEAT-001 format)`);
  }
  if (featureMap.has(f.id)) errors.push(`Duplicate feature ID detected: ${f.id}`);
  featureMap.set(f.id, f);
  if (!f.title) errors.push(`${f.id}: feature is missing a title.`);
  if (!Number.isInteger(f.order)) errors.push(`${f.id}: feature is missing an integer 'order'.`);
  f.tickets = Array.isArray(f.tickets) ? [...new Set(f.tickets)] : [];
  f.flows = Array.isArray(f.flows) ? [...new Set(f.flows)] : [];
  f.commands = Array.isArray(f.commands) ? f.commands : [];
  f.acceptanceCriteria = Array.isArray(f.acceptanceCriteria) ? f.acceptanceCriteria : [];
  // Default e2eReport to a single canonical report file if only e2eReports given
  if (!f.e2eReport && Array.isArray(f.e2eReports) && f.e2eReports.length === 1) {
    f.e2eReport = f.e2eReports[0];
  }
  if (manifest.runtime && !f.e2eCommand) {
    errors.push(`${f.id}: feature is missing 'e2eCommand' (required when runtime.app is declared).`);
  }
  if (!Array.isArray(f.reports) && !f.e2eReport && !Array.isArray(f.e2eReports)) {
    // not an error; verify-feature will fail at runtime with a clear message
  }
}

const ticketMap = new Map();
for (const t of tickets) {
  if (!t.id || !/^TCK-\d{3,}$/.test(t.id)) {
    errors.push(`Invalid or missing ticket ID: ${JSON.stringify(t.id)} (expected TCK-001 format)`);
  }
  if (ticketMap.has(t.id)) {
    errors.push(`Duplicate ticket ID detected: ${t.id}`);
  }
  t.dependsOn = Array.isArray(t.dependsOn) ? [...new Set(t.dependsOn)] : [];
  t.blocks = Array.isArray(t.blocks) ? [...new Set(t.blocks)] : [];
  t.blockedByOQ = Array.isArray(t.blockedByOQ) ? [...new Set(t.blockedByOQ)] : [];
  ticketMap.set(t.id, t);
}

// ---------------------------------------------------------------------------
// 2. Feature <-> ticket wiring
// ---------------------------------------------------------------------------
const ticketFeatures = new Map();
for (const f of features) {
  for (const tid of f.tickets) {
    const t = ticketMap.get(tid);
    if (!t) {
      errors.push(`${f.id}: references non-existent ticket ${tid}.`);
      continue;
    }
    if (ticketFeatures.has(tid)) {
      errors.push(`${tid} belongs to both ${ticketFeatures.get(tid)} and ${f.id}. A ticket can only belong to one feature.`);
    }
    ticketFeatures.set(tid, f.id);
    if (t.featureId && t.featureId !== f.id) {
      errors.push(`${tid}: featureId is '${t.featureId}' but it is listed in ${f.id}.tickets.`);
    }
    t.featureId = f.id;
  }
}
for (const t of tickets) {
  if (features.length > 0 && !ticketFeatures.has(t.id)) {
    errors.push(`${t.id}: ticket is not assigned to any feature (features are mandatory once any feature exists).`);
  } else if (features.length === 0) {
    warnings.push(`${t.id}: no features defined in manifest. Feature-level gating is disabled.`);
  }
  if (!t.context || typeof t.context !== "object" || Object.keys(t.context).length === 0) {
    errors.push(`${t.id}: missing 'context' pack (self-contained ticket contract). See plan-templates.md FILE 3.`);
  }
  if (!Array.isArray(t.acceptanceCriteria) || t.acceptanceCriteria.length === 0) {
    errors.push(`${t.id}: no acceptanceCriteria. Slice requirements into AC-xxx-xx IDs.`);
  } else {
    const acs = t.acceptanceCriteria.map((ac) => {
      if (typeof ac === "string") return { id: acId(ac), text: acText(ac) };
      return { id: ac.id || acId(ac), text: ac.text || "" };
    });
    const bad = acs.filter((a) => !a.id);
    if (bad.length > 0) {
      errors.push(`${t.id}: acceptance criteria are missing AC/TAC ids: ${bad.map((b) => JSON.stringify(b.text.slice(0, 60))).join(", ")}`);
    }
    const seen = new Set();
    for (const a of acs) {
      if (!a.id) continue;
      if (seen.has(a.id)) errors.push(`${t.id}: duplicate acceptance criterion id ${a.id}.`);
      seen.add(a.id);
    }
    t.acceptanceCriteria = acs;
  }
  if (!Array.isArray(t.verificationCommands) || t.verificationCommands.length === 0) {
    errors.push(`${t.id}: verificationCommands is empty. A ticket cannot be sealed without a verification contract.`);
  }
}

// Feature ordering guard: a ticket must not depend on a later feature's ticket
const featureOrder = new Map(features.map((f) => [f.id, f.order ?? 0]));
for (const t of tickets) {
  const tFeat = ticketFeatures.get(t.id);
  if (!tFeat) continue;
  const tOrder = featureOrder.get(tFeat);
  for (const depId of t.dependsOn) {
    const depFeat = ticketFeatures.get(depId);
    if (depFeat && featureOrder.get(depFeat) > tOrder) {
      errors.push(`${t.id} (${tFeat}, order ${tOrder}) depends on ${depId} (${depFeat}, order ${featureOrder.get(depFeat)}), which belongs to a LATER feature. Feature gates would starve. Move the dependency or re-order features.`);
    }
  }
}

// ---------------------------------------------------------------------------
// 3. Edges & waves
// ---------------------------------------------------------------------------
for (const t of tickets) {
  for (const depId of t.dependsOn) {
    if (depId === t.id) {
      errors.push(`${t.id} cannot depend on itself.`);
      continue;
    }
    const upstream = ticketMap.get(depId);
    if (!upstream) {
      errors.push(`${t.id} dependsOn non-existent ticket ${depId}.`);
      continue;
    }
    if (!upstream.blocks.includes(t.id)) upstream.blocks.push(t.id);
  }

  for (const blockedId of t.blocks) {
    const downstream = ticketMap.get(blockedId);
    if (!downstream) {
      errors.push(`${t.id} blocks non-existent ticket ${blockedId}.`);
      continue;
    }
    if (!downstream.dependsOn.includes(t.id)) downstream.dependsOn.push(t.id);
  }
}

const inDegree = new Map();
const waveMap = new Map();
for (const t of tickets) {
  inDegree.set(t.id, t.dependsOn.length);
  waveMap.set(t.id, 0);
}
const queue = [];
for (const [id, deg] of inDegree.entries()) if (deg === 0) queue.push(id);
let visitedCount = 0;
while (queue.length > 0) {
  const currentId = queue.shift();
  visitedCount++;
  const currentTicket = ticketMap.get(currentId);
  const currentWave = waveMap.get(currentId);
  currentTicket.wave = currentWave;
  for (const downstreamId of currentTicket.blocks) {
    if (!ticketMap.has(downstreamId)) continue;
    const nextWave = Math.max(waveMap.get(downstreamId), currentWave + 1);
    waveMap.set(downstreamId, nextWave);
    const newDeg = inDegree.get(downstreamId) - 1;
    inDegree.set(downstreamId, newDeg);
    if (newDeg === 0) queue.push(downstreamId);
  }
}
if (visitedCount !== tickets.length) {
  const cycleNodes = tickets
    .filter((t) => inDegree.get(t.id) > 0)
    .map((t) => t.id);
  errors.push(`Circular dependency detected in DAG involving tickets: ${cycleNodes.join(" <-> ")}`);
}

// ---------------------------------------------------------------------------
// 4. OQ delta consistency
// ---------------------------------------------------------------------------
const oqsToDelete = new Set((manifest.oqDelta?.toDelete || []).map((o) => o.id));
for (const t of tickets) {
  for (const oqId of t.blockedByOQ) {
    if (oqsToDelete.has(oqId)) {
      errors.push(`Ticket ${t.id} is marked blockedByOQ "${oqId}", but "${oqId}" is marked for deletion in oqDelta.toDelete.`);
    }
  }
}

// ---------------------------------------------------------------------------
// 5. Coverage: BRD -> Stories -> ACs -> Tickets -> Features
// ---------------------------------------------------------------------------
const extractIds = (text, re) =>
  text ? [...new Set((text.match(re) || []).map((s) => s.toUpperCase()))] : [];

const brd = readSpec("brd.md");
const stories = readSpec("stories.md");
const frIds = extractIds(brd, /FR-\d{3,}/gi);
const usIds = extractIds(stories, /US-\d{3,}/gi);
const flowIds = extractIds(brd, /FLOW-\d{3,}/gi);

const ticketStoryLinks = new Set();
const ticketFrLinks = new Set();
const claimedAcs = new Set();
for (const t of tickets) {
  for (const s of t.linkedStories || []) ticketStoryLinks.add(String(s).toUpperCase());
  for (const r of t.linkedRequirements || []) ticketFrLinks.add(String(r).toUpperCase());
  for (const ac of t.acceptanceCriteria || []) {
    const id = acId(ac);
    if (id) claimedAcs.add(id);
  }
}
for (const f of features) {
  for (const ac of f.acceptanceCriteria || []) claimedAcs.add(String(ac).toUpperCase());
  for (const flow of f.flows || []) {
    if (!flowIds.includes(flow) && flowIds.length > 0) {
      errors.push(`${f.id}: flow ${flow} is not defined in brd.md (known flows: ${flowIds.join(", ") || "none"}).`);
    }
  }
}

if (stories) {
  for (const us of usIds) {
    if (!ticketStoryLinks.has(us)) {
      errors.push(`User story ${us} in stories.md is not linked by any ticket (linkedStories).`);
    }
  }
} else {
  warnings.push("stories.md not found (specDir not set or file missing) — user story coverage not checked.");
}
if (brd) {
  for (const fr of frIds) {
    if (!ticketFrLinks.has(fr)) {
      warnings.push(`Functional requirement ${fr} in brd.md is not linked by any ticket (linkedRequirements). Treat as deliberately deferred; otherwise link it.`);
    }
  }
} else {
  warnings.push("brd.md not found — FR coverage not checked.");
}

// Every AC id appearing in stories.md must be implemented by some ticket or feature
if (stories) {
  const storyAcIds = extractIds(stories, /AC-\d{3,}-\d{2,}/gi);
  for (const id of storyAcIds) {
    const upper = id.toUpperCase();
    if (!claimedAcs.has(upper) && !claimedAcs.has(id)) {
      errors.push(`Acceptance criterion ${id} in stories.md is not implemented by any ticket or feature.`);
    }
  }
}

// ---------------------------------------------------------------------------
// Seal computation (actual write happens AFTER the error check, only on success)
// ---------------------------------------------------------------------------
const lockPath = path.join(path.dirname(path.resolve(manifestPath)), "plan-lock.json");
const existingLock = fs.existsSync(lockPath)
  ? JSON.parse(fs.readFileSync(lockPath, "utf8").replace(/^\uFEFF/, ""))
  : null;
const computed = computeLock(manifest);

if (existingLock && seal) {
  const doneChanged = [];
  for (const t of tickets) {
    if (t.status === "DONE") {
      const before = (existingLock.ticketLocks || {})[t.id];
      if (before && before !== computed.ticketLocks[t.id]) doneChanged.push(t.id);
    }
  }
  if (doneChanged.length > 0) {
    errors.push(
      `Refusing to re-seal: DONE ticket contracts changed (${doneChanged.join(", ")}). ` +
        `DONE tickets are immutable. Split the new work into NEW tickets instead of editing completed ones.`,
    );
  }
}

// ---------------------------------------------------------------------------
// Exit on any error — BEFORE sealing or persisting
// ---------------------------------------------------------------------------
if (errors.length > 0) {
  console.error(
    "❌ plan DAG Validation Failed:\n" + errors.map((e) => `  - ${e}`).join("\n"),
  );
  if (warnings.length) {
    console.error("\nWarnings:\n" + warnings.map((w) => `  - ${w}`).join("\n"));
  }
  process.exit(1);
}

// ---------------------------------------------------------------------------
// Success: persist waves, and seal if requested
// ---------------------------------------------------------------------------
const writeSeal = () => {
  fs.writeFileSync(
    lockPath,
    JSON.stringify(
      {
        version: 2,
        sealedAt: new Date().toISOString(),
        ...computed,
        planHash: sha256(
          canonicalJSON({
            ticketLocks: computed.ticketLocks,
            featureLocks: computed.featureLocks,
            runtimeLock: computed.runtimeLock,
          }),
        ),
      },
      null,
      2,
    ) + "\n",
    "utf8",
  );
  console.log(`🔒 ${existingLock ? "Re-sealed" : "Sealed"} plan (v2) at ${lockPath}.`);
};
if (seal) writeSeal();

// Sort tickets by wave, then ID, and persist updated waves back to manifest
tickets.sort((a, b) => a.wave - b.wave || a.id.localeCompare(b.id));
const wavesSummary = {};
for (const t of tickets) {
  const key = `wave-${t.wave}`;
  if (!wavesSummary[key]) wavesSummary[key] = [];
  wavesSummary[key].push(t.id);
}
manifest.executionWaves = wavesSummary;
if (features.length > 0) {
  const forder = [...features].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  manifest.featureOrder = forder.map((f) => f.id);
}

fs.writeFileSync(
  manifestPath,
  JSON.stringify(manifest, null, 2) + "\n",
  "utf8",
);

console.log(
  "✅ DAG Validation Passed (Acyclic, Bidirectional Links Synced, Waves Computed" +
    (features.length > 0 ? ", Feature Order Resolved" : "") +
    ").",
);
console.log(
  JSON.stringify(
    {
      totalTickets: tickets.length,
      totalFeatures: features.length,
      executionWaves: wavesSummary,
      featureOrder: manifest.featureOrder || [],
      warnings,
    },
    null,
    2,
  ),
);
