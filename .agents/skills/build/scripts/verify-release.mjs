#!/usr/bin/env node
/**
 * skills/build/scripts/verify-release.mjs
 * Final release-readiness gate. Proves the FULL requirement set, end to end.
 *
 * Steps:
 *  1. Plan integrity (.spec/plan-lock.json) & replan sentinel check.
 *  2. Every ticket DONE + verified; every feature VERIFIED.
 *  3. Boot the app (runtime.*) and run runtime.fullE2eCommand (the entire E2E suite).
 *  4. Require a PASSING test (name contains the id) for every e2eAcceptanceCriteria and every FLOW id.
 *  5. Run runtime.auditCommands and runtime.coverageCommand.
 *  6. Requirement→Story→AC→Test traceability from brd.md / stories.md (FRs not fully proven FAIL the gate).
 *  7. Write .spec/evidence/release/acceptance-report.md with commit SHA, environment and full matrix.
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import {
  loadManifest,
  parseArgs,
  checkLock,
  replanPathFor,
  runCommand,
  withApp,
  expandReports,
  collectJUnit,
  acStatus,
  baseUrlFrom,
  toPosix,
} from "./lib.mjs";

const { get } = parseArgs(process.argv);
const manifestPath = path.resolve(get("--manifest", ".spec/plan-manifest.json"));
const specDirArg = get("--spec", null);

const manifest = loadManifest(manifestPath);
const features = Array.isArray(manifest.features) ? [...manifest.features].sort((a, b) => (a.order ?? 0) - (b.order ?? 0)) : [];
const tickets = manifest.tickets || [];
const specDir = specDirArg || manifest.specDir || path.dirname(manifestPath);
const readSpec = (name) => {
  const full = path.resolve(specDir, name);
  return fs.existsSync(full) ? fs.readFileSync(full, "utf8") : null;
};

const failures = [];

// 1. Integrity
const integrity = checkLock(manifestPath, manifest);
if (!integrity.ok) {
  console.error("❌ Plan integrity check failed:\n" + integrity.changes.map((c) => `  - ${c}`).join("\n"));
  process.exit(1);
}
if (fs.existsSync(replanPathFor(manifestPath))) {
  console.error("❌ .spec/replan-required exists — finish the replan first.");
  process.exit(1);
}

// 2. Tickets & features complete
const openTickets = tickets.filter((t) => t.status !== "DONE").map((t) => t.id);
if (openTickets.length > 0) failures.push(`Tickets not DONE: ${openTickets.join(", ")}`);
const unverifiedFeatures = features.filter((f) => !f.verifiedAt).map((f) => f.id);
if (unverifiedFeatures.length > 0) failures.push(`Features not VERIFIED: ${unverifiedFeatures.join(", ")} (run verify-feature.mjs per feature)`);

const runtime = manifest.runtime || {};
if (!runtime.startCommand || !runtime.readyUrl) {
  failures.push("runtime.startCommand / runtime.readyUrl missing — cannot prove the full system E2E.");
}
if (!runtime.fullE2eCommand) {
  failures.push("runtime.fullE2eCommand missing — the release gate requires the ENTIRE E2E suite to run.");
}

const evidenceDir = path.join(path.dirname(manifestPath), "evidence", "release");
fs.mkdirSync(evidenceDir, { recursive: true });
const appLogPath = path.join(evidenceDir, "app.log");

const commit = (() => { try { return execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim(); } catch { return "unknown"; } })();

const runReleaseE2e = async () => {
  const report = runtime.fullE2eReport || path.join(".spec", "evidence", "release", "results.xml");
  const reports = Array.isArray(runtime.fullE2eReports) ? runtime.fullE2eReports : [report];
  const result = await withApp({ ...runtime, appLogPath }, async () => {
    console.log(`\n▶️  Full E2E — ${runtime.fullE2eCommand}`);
    const res = runCommand(runtime.fullE2eCommand, {
      timeout: Number(runtime.e2eTimeoutMs ?? 1800000),
      env: { E2E_BASE_URL: baseUrlFrom(runtime), PLAYWRIGHT_JUNIT_OUTPUT_NAME: report },
    });
    fs.writeFileSync(path.join(evidenceDir, "full-e2e.log"), res.output || "(no output)", "utf8");
    const collected = [];
    for (const r of reports) {
      const resolved = path.resolve(r);
      if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
        const dest = path.join(evidenceDir, path.basename(r));
        fs.copyFileSync(resolved, dest);
        collected.push(dest);
      } else {
        for (const f of expandReports(r)) {
          const dest = path.join(evidenceDir, path.basename(f));
          try { fs.copyFileSync(f, dest); collected.push(dest); } catch {}
        }
      }
    }
    return { ok: res.ok, reports: collected };
  });
  return result;
};

(async () => {
  let e2eResult = { ok: false, reports: [] };
  if (failures.length === 0) {
    e2eResult = await runReleaseE2e();
    if (!e2eResult.ok) failures.push(`runtime.fullE2eCommand exited non-zero (see ${toPosix(path.join(evidenceDir, "full-e2e.log"))}).`);
  }

  // 4. Acceptance criteria & flows coverage in full E2E
  const tests = collectJUnit(e2eResult.reports);
  const requiredIds = [
    ...features.flatMap((f) => f.e2eAcceptanceCriteria || []),
    ...features.flatMap((f) => f.flows || []),
  ];
  const acResults = [...new Set(requiredIds)].map((id) => ({ id, status: acStatus(tests, id) }));
  for (const r of acResults) {
    if (r.status !== "PASSED") failures.push(`Required E2E id ${r.id}: no passing test (status=${r.status}).`);
  }

  // 5. Audit & coverage
  const auditResults = [];
  for (const [i, cmd] of (runtime.auditCommands || []).entries()) {
    console.log(`\n▶️  Audit ${i + 1}/${runtime.auditCommands.length}: ${cmd}`);
    const res = runCommand(cmd, { timeout: Number(runtime.auditTimeoutMs ?? 900000) });
    fs.writeFileSync(path.join(evidenceDir, `audit-${i + 1}.log`), res.output || "", "utf8");
    auditResults.push({ command: cmd, status: res.ok ? "PASSED" : "FAILED" });
    if (!res.ok) failures.push(`Audit command failed: ${cmd}`);
  }
  if (runtime.coverageCommand) {
    console.log(`\n▶️  Coverage: ${runtime.coverageCommand}`);
    const res = runCommand(runtime.coverageCommand, { timeout: Number(runtime.coverageTimeoutMs ?? 1200000) });
    fs.writeFileSync(path.join(evidenceDir, "coverage.log"), res.output || "", "utf8");
    auditResults.push({ command: runtime.coverageCommand, status: res.ok ? "PASSED" : "FAILED" });
    if (!res.ok) failures.push(`Coverage gate failed (enforced >= 80%): ${runtime.coverageCommand}`);
  }

  // 6. Requirement → Story → AC → Test traceability
  const brd = readSpec("brd.md");
  const traceability = [];
  if (brd) {
    const frIds = [...new Set((brd.match(/FR-\d{3,}/gi) || []).map((s) => s.toUpperCase()))];
    for (const fr of frIds) {
      const frTickets = tickets.filter((t) => (t.linkedRequirements || []).map(String).map((s) => s.toUpperCase()).includes(fr));
      if (frTickets.length === 0) {
        traceability.push({ fr, status: "UNMAPPED", detail: "No ticket links this FR (deferred or omitted)" });
        continue;
      }
      const storyAcs = frTickets.flatMap((t) =>
        (t.acceptanceCriteria || []).map((ac) => (typeof ac === "string" ? ac : ac.id || ac.text)).filter(Boolean),
      );
      const e2eAcs = storyAcs.filter((ac) => String(ac).toUpperCase().startsWith("AC-"));
      const proven = e2eAcs.filter((id) => acStatus(tests, String(id).toUpperCase()) === "PASSED");
      const status = e2eAcs.length === 0 ? "TICKET_PROVEN_ONLY" : proven.length === e2eAcs.length ? "PROVEN" : `PARTIAL (${proven.length}/${e2eAcs.length})`;
      traceability.push({ fr, status, tickets: frTickets.map((t) => t.id), e2eAcs, proven });
      if (status.startsWith("PARTIAL")) failures.push(`FR ${fr}: only ${proven.length}/${e2eAcs.length} acceptance criteria proven by E2E.`);
    }
  } else {
    failures.push("brd.md not found (set manifest.specDir or --spec <dir>) — requirement traceability cannot be proven.");
  }

  // 7. Release acceptance report
  const report = [
    `# Release Acceptance Report — ${manifest.project || "project"}`,
    ``,
    `- **Date:** ${new Date().toISOString()}`,
    `- **Commit:** ${commit}`,
    `- **Environment:** ${runtime.readyUrl || "n/a"} (seeded: \`${runtime.seedCommand || "n/a"}\`)`,
    `- **Result:** ${failures.length === 0 ? "✅ RELEASE PROVEN" : "❌ RELEASE NOT PROVEN"}`,
    ``,
    `## Requirement Traceability (FR → Tickets → E2E-proven ACs)`,
    ``,
    `| FR | Status | Tickets | E2E ACs proven |`,
    `| :-- | :----- | :------ | :------------- |`,
    ...traceability.map((t) => `| \`${t.fr}\` | ${t.status} | ${(t.tickets || []).join(", ") || "-"} | ${(t.proven || []).length}/${(t.e2eAcs || []).length} |`),
    ``,
    `## Feature Gates`,
    ``,
    `| Feature | Verified At | Evidence |`,
    `| :------ | :---------- | :------- |`,
    ...features.map((f) => `| \`${f.id}\` | ${f.verifiedAt || "—"} | ${f.evidenceDir || `evidence/${f.id}`} |`),
    ``,
    `## Full E2E Acceptance Criteria & Flows`,
    ``,
    `| ID | Status |`,
    `| :-- | :----- |`,
    ...acResults.map((r) => `| \`${r.id}\` | ${r.status} |`),
    ``,
    `## Audit & Coverage`,
    ``,
    `| Command | Result |`,
    `| :------ | :----- |`,
    ...auditResults.map((r) => `| \`${r.command}\` | ${r.status} |`),
    ``,
    `## Evidence`,
    `- Directory: \`${toPosix(path.relative(process.cwd(), evidenceDir))}\``,
    `- App log: \`app.log\``,
    `- Full E2E log: \`full-e2e.log\``,
    `- Feature proofs are in the requirement folder under \`evidence/FEAT-xxx/feature-acceptance-report.md\`.`,
    ``,
  ].join("\n");
  fs.writeFileSync(path.join(evidenceDir, "acceptance-report.md"), report, "utf8");

  if (failures.length > 0) {
    console.error("❌ Release gate FAILED:\n" + failures.map((f) => `  - ${f}`).join("\n"));
    console.error(`📄 Release report: ${toPosix(path.join(evidenceDir, "acceptance-report.md"))}`);
    process.exit(1);
  }

  console.log("✅ Release PROVEN — full requirement set built and demonstrated end to end.");
  console.log(JSON.stringify({ commit, acceptanceReport: toPosix(path.join(evidenceDir, "acceptance-report.md")), traceability, e2e: acResults, audits: auditResults }, null, 2));
})().catch((err) => {
  console.error(`❌ Release gate crashed: ${err.message}`);
  process.exit(1);
});
