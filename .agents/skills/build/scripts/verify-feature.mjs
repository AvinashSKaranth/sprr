#!/usr/bin/env node
/**
 * skills/build/scripts/verify-feature.mjs
 * THE reconciliation gate. A feature is DONE only when this passes.
 *
 * Steps:
 *  1. Plan integrity (.spec/plan-lock.json) & replan sentinel check.
 *  2. All tickets in the feature must be DONE and verified (verify-ticket passed).
 *  3. Build + seed + start the app (runtime.seedCommand, runtime.startCommand, runtime.readyUrl).
 *  4. Run THIS feature's e2eCommand, plus every previously VERIFIED feature's e2eCommand (regression).
 *  5. Parse JUnit report(s) from e2eReport/e2eReports. Require:
 *       - every e2eAcceptanceCriteria id has at least one PASSING test whose name contains the id,
 *       - every FLOW-xx id in feature.flows has at least one PASSING test whose name contains it.
 *  6. Collect evidence (JUnit reports, Playwright videos/traces/screenshots, app log) into
 *     .spec/evidence/<FEAT-ID>/ and write feature-acceptance-<FEAT-ID>.md.
 *  7. Mark feature verifiedAt/status=VERIFIED in the manifest.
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
  runCommand,
  withApp,
  expandReports,
  collectJUnit,
  acStatus,
  acId,
  baseUrlFrom,
  toPosix,
} from "./lib.mjs";

const { get } = parseArgs(process.argv);
const manifestPath = path.resolve(get("--manifest", ".spec/plan-manifest.json"));
const evidenceRoot = path.resolve(get("--evidence-root", path.join(path.dirname(manifestPath), "evidence")));

const manifest = loadManifest(manifestPath);
const features = Array.isArray(manifest.features) ? [...manifest.features].sort((a, b) => (a.order ?? 0) - (b.order ?? 0)) : [];
const featureId = get("--feature") || (features.find((f) => !f.verifiedAt)?.id ?? null);

if (!featureId) {
  console.error("❌ No --feature specified and no unverified feature found.");
  process.exit(1);
}
const feature = features.find((f) => f.id === featureId);
if (!feature) {
  console.error(`❌ Feature ${featureId} not found in ${manifestPath}`);
  process.exit(1);
}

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

// 2. Tickets done & verified
const failures = [];
const tickets = manifest.tickets || [];
for (const id of feature.tickets || []) {
  const t = tickets.find((x) => x.id === id);
  if (!t) failures.push(`Feature references non-existent ticket ${id}.`);
  else if (t.status !== "DONE") failures.push(`${id} is not DONE (status=${t.status || "TODO"}).`);
  else if (!t.lastVerifiedAt) failures.push(`${id} is DONE but verify-ticket never passed.`);
}
if (failures.length > 0) {
  console.error(`❌ Feature ${feature.id} gate FAILED (pre-conditions):\n` + failures.map((f) => `  - ${f}`).join("\n"));
  process.exit(1);
}

const runtime = manifest.runtime || {};
if (!feature.e2eCommand) {
  console.error(`❌ ${feature.id} is missing e2eCommand.`);
  process.exit(1);
}

// Evidence directory (archive any previous run instead of destroying it)
const evDir = path.join(evidenceRoot, feature.id);
if (fs.existsSync(evDir)) {
  const archive = path.join(evidenceRoot, ".archive", `${feature.id}-${Date.now()}`);
  fs.mkdirSync(path.dirname(archive), { recursive: true });
  fs.renameSync(evDir, archive);
  console.log(`ℹ️ Archived previous evidence to ${toPosix(path.relative(process.cwd(), archive))}`);
}
fs.mkdirSync(evDir, { recursive: true });
const appLogPath = path.join(evDir, "app.log");

const copyIfExists = (srcRel, destName) => {
  const src = path.resolve(srcRel);
  if (!fs.existsSync(src)) return false;
  const dest = path.join(evDir, destName);
  try {
    fs.cpSync(src, dest, { recursive: true });
    return true;
  } catch (err) {
    console.error(`⚠️ Could not copy ${srcRel}: ${err.message}`);
    return false;
  }
};

const skipRegression = feature.type === "qualification" || process.argv.includes("--skip-regression");
// --union: one Playwright invocation for this module's spec AND every earlier module's, so the
// ~15-18s stack boot (compose up/wait + createdb + backend + Vite) is paid once, not N times.
const union = process.argv.includes("--union");
if (skipRegression) console.log(`ℹ️ Regression re-runs skipped (${feature.type === "qualification" ? "qualification runs the full suite itself" : "--skip-regression"}).`);
const previousFeatures = skipRegression ? [] : features.filter((f) => (f.order ?? 0) < (feature.order ?? 0) && f.verifiedAt);
const allE2e = [feature, ...previousFeatures];
const e2eFailures = [];
const e2eReports = [];

// "node scripts/test.mjs --e2e e2e/profiles.spec.ts --reporter=junit" -> "e2e/profiles.spec.ts"
const specArgOf = (f) => (String(f.e2eCommand || "").match(/--e2e\s+(\S+)/) || [])[1] || null;

const runFeatureE2e = (feat, isRegression) => {
  const report = feat.e2eReport || (Array.isArray(feat.e2eReports) ? feat.e2eReports[0] : null) || path.join(".spec", "evidence", feat.id, "results.xml");
  const reportsList = Array.isArray(feat.e2eReports) && feat.e2eReports.length > 0 ? feat.e2eReports : [feat.e2eReport || report];
  const env = {
    E2E_BASE_URL: baseUrlFrom(runtime),
    // Absolute: Playwright runs from frontend/, the report path is relative to the repo root.
    PLAYWRIGHT_JUNIT_OUTPUT_NAME: path.resolve(report),
    PLAYWRIGHT_JUNIT_OUTPUT_FILE: path.resolve(report),
  };
  fs.mkdirSync(path.dirname(path.resolve(report)), { recursive: true });
  console.log(`\n▶️  ${isRegression ? "Regression" : "Feature"} E2E — ${feat.id}: ${feat.e2eCommand}`);
  const result = runCommand(feat.e2eCommand, { timeout: Number(runtime.e2eTimeoutMs ?? 900000), env });
  const logFile = path.join(evDir, isRegression ? `${feat.id}-regression.log` : `${feat.id}-e2e.log`);
  fs.writeFileSync(logFile, result.output || "(no output)", "utf8");
  // Collect reports into evidence dir
  const collected = [];
  for (const r of reportsList) {
    const resolved = path.resolve(r);
    if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
      const dest = path.join(evDir, `${feat.id}${isRegression ? "-regression" : ""}-${path.basename(r)}`);
      fs.copyFileSync(resolved, dest);
      collected.push(dest);
    } else {
      // Glob directory support (e.g. test-results/*.xml)
      for (const f of expandReports(r)) {
        const dest = path.join(evDir, `${feat.id}${isRegression ? "-regression" : ""}-${path.basename(f)}`);
        try { fs.copyFileSync(f, dest); collected.push(dest); } catch {}
      }
    }
  }
  e2eReports.push(...collected);
  return { ok: result.ok, output: result.output, reports: collected };
};

(async () => {
  let appResult;
  try {
    appResult = await withApp({ ...runtime, appLogPath }, async () => {
      if (!union || previousFeatures.length === 0) {
        const results = [runFeatureE2e(feature, false)];
        for (const prev of previousFeatures) results.push(runFeatureE2e(prev, true));
        return results;
      }
      const specs = [feature, ...previousFeatures].map(specArgOf).filter(Boolean);
      const report = feature.e2eReport || (Array.isArray(feature.e2eReports) ? feature.e2eReports[0] : null) || path.join(".spec", "evidence", feature.id, "results.xml");
      fs.mkdirSync(path.dirname(path.resolve(report)), { recursive: true });
      console.log(`\n▶️  Union E2E — ${feature.id} + ${previousFeatures.length} earlier module(s), one invocation: ${specs.join(" ")}`);
      const result = runCommand(
        `node scripts/test.mjs --e2e ${specs.map((s) => JSON.stringify(s)).join(" ")} --reporter=junit`,
        {
          timeout: Number(runtime.e2eTimeoutMs ?? 900000),
          env: {
            E2E_BASE_URL: baseUrlFrom(runtime),
            PLAYWRIGHT_JUNIT_OUTPUT_NAME: path.resolve(report),
            PLAYWRIGHT_JUNIT_OUTPUT_FILE: path.resolve(report),
          },
        },
      );
      fs.writeFileSync(path.join(evDir, `${feature.id}-union-e2e.log`), result.output || "(no output)", "utf8");
      const collected = [];
      if (fs.existsSync(path.resolve(report))) {
        const dest = path.join(evDir, `${feature.id}-union-${path.basename(report)}`);
        fs.copyFileSync(path.resolve(report), dest);
        collected.push(dest);
      }
      e2eReports.push(...collected);
      return [{ ok: result.ok, output: result.output, reports: collected }];
    });
  } catch (err) {
    console.error(`❌ Feature ${feature.id} gate FAILED:\n${err.message}`);
    process.exit(1);
  }

  for (const r of appResult) {
    if (!r.ok) e2eFailures.push("E2E command exited non-zero (see per-feature logs in evidence dir).");
  }

  // Parse reports and verify acceptance criteria & flows
  const allReports = appResult.flatMap((r) => r.reports);
  const tests = collectJUnit(allReports);
  const acResults = [];
  for (const id of feature.e2eAcceptanceCriteria || []) {
    const status = acStatus(tests, id);
    acResults.push({ id, status });
    if (status !== "PASSED") e2eFailures.push(`Acceptance criterion ${id}: no passing test named with the ID (status=${status}).`);
  }
  const flowResults = [];
  for (const flowId of feature.flows || []) {
    const status = acStatus(tests, flowId); // FLOW ids must appear in test names, same rule as AC ids
    flowResults.push({ id: flowId, status });
    if (status !== "PASSED") e2eFailures.push(`Flow ${flowId}: no passing test named with the flow ID (status=${status}).`);
  }

  // Qualification gate: every proves[] id must be machine-proven here —
  // FLOW/e2eAC ids by a passing E2E test in this run, backend ACs by a named test
  // in the sources (+ the full commands already passed in verify-ticket), OQ ids by
  // registration in OQ_DEFINITIONS with their tests present.
  if (feature.type === "qualification") {
    const walkFiles = (d) => fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walkFiles(path.join(d, e.name)) : [path.join(d, e.name)]) : [];
    const testText = [...walkFiles(path.join(process.cwd(), "backend/tests")), ...walkFiles(path.join(process.cwd(), "backend/src")).filter((f) => f.endsWith(".rs")), ...walkFiles(path.join(process.cwd(), "frontend/e2e")), ...walkFiles(path.join(process.cwd(), "frontend/src")).filter((f) => f.endsWith(".test.ts"))]
      .map((f) => fs.readFileSync(f, "utf8")).join("\n").toLowerCase().replace(/-/g, "_");
    const suitePath = path.join(process.cwd(), "scripts/run-full-suite.mjs");
    const suiteText = fs.existsSync(suitePath) ? fs.readFileSync(suitePath, "utf8") : "";
    const e2eUnion = new Set(features.flatMap((f) => f.e2eAcceptanceCriteria || []));
    const qcIds = (feature.acceptanceCriteria || []).map((ac) => acId(ac) || ac).filter((id) => /^QC-/.test(String(id)));
    if (qcIds.length !== (feature.qualification?.requires || []).length) e2eFailures.push(`Qualification: ${qcIds.length} QC criteria but ${(feature.qualification?.requires || []).length} requires entries — one QC per required run.`);
    for (const id of feature.proves || []) {
      if (/^OQ-\d+$/.test(id)) {
        if (!suiteText.includes(id)) e2eFailures.push(`Qualification proves ${id}, but it is not registered in OQ_DEFINITIONS (scripts/run-full-suite.mjs).`);
        const entry = (manifest.oqDelta?.toAdd || []).find((e) => e.id === id);
        for (const t of entry?.tests || []) if (!testText.includes(t.toLowerCase().replace(/-/g, "_"))) e2eFailures.push(`Qualification proves ${id}, but its test ${t} is not in the test sources.`);
      } else if (id.startsWith("FLOW-") || e2eUnion.has(id)) {
        if (acStatus(tests, id) !== "PASSED") e2eFailures.push(`Qualification proves ${id}, but no passing E2E test is named with it in this run.`);
      } else if (!testText.includes(id.toLowerCase().replace(/-/g, "_"))) {
        e2eFailures.push(`Qualification proves ${id}, but no backend/E2E test is named with it in the sources.`);
      }
    }
    // The OQ report from the full-suite run (verify-ticket's `pnpm run test`) must show
    // every registered OQ QUALIFIED — a FAILED badge or a missing row fails qualification.
    const reportPath = path.join(process.cwd(), "docs/report.html");
    if (!fs.existsSync(reportPath)) {
      e2eFailures.push(`Qualification: docs/report.html missing — run the full suite (pnpm run test) via this module's verificationCommands first.`);
    } else {
      const html = fs.readFileSync(reportPath, "utf8");
      const defIds = [...new Set([...suiteText.matchAll(/id:\s*['"](OQ-\d+)['"]/g)].map((m) => m[1]))];
      for (const oid of defIds) {
        const at = html.indexOf(oid);
        if (at === -1) { e2eFailures.push(`Qualification: OQ report is missing a row for ${oid} (registered in OQ_DEFINITIONS).`); continue; }
        const rowEnd = html.indexOf("</tr>", at);
        const win = html.slice(at, rowEnd === -1 ? at + 2000 : rowEnd);
        if (win.includes("FAILED") || win.includes("badge fail")) e2eFailures.push(`Qualification: OQ ${oid} is FAILED in docs/report.html — every OQ must be QUALIFIED.`);
        else if (!win.includes("QUALIFIED")) e2eFailures.push(`Qualification: OQ ${oid} row in docs/report.html shows no QUALIFIED status.`);
      }
    }
  }

  // Evidence completeness: videos/traces for UI features (any ticket with wireframeView)
  const uiFeature = (feature.tickets || []).some((id) => { const t = tickets.find((x) => x.id === id); return t?.wireframeView || t?.screens?.length; });
  copyIfExists("test-results", "test-results") || copyIfExists("frontend/test-results", "test-results");
  copyIfExists("playwright-report", "playwright-report") || copyIfExists("frontend/playwright-report", "playwright-report");
  const hasVideoOrTrace = ["test-results", "playwright-report"].some((d) => fs.existsSync(path.join(evDir, d)));
  if (uiFeature && !hasVideoOrTrace) {
    e2eFailures.push("UI feature but no Playwright video/trace artifacts found. Configure playwright.config.ts with use: { video: 'on', trace: 'on-first-retry' } and re-run.");
  }

  // Acceptance criteria roll-up (all ACs of the feature, incl. technical ones — technical are proved by ticket gates)
  const acRollup = (feature.acceptanceCriteria || []).map((raw) => {
    const id = acId(raw) || String(raw);
    if (id.startsWith("TAC-")) {
      const t = tickets.find((t) => (t.acceptanceCriteria || []).some((ac) => acId(ac) === id));
      return { id, status: t?.lastVerifiedAt ? "PASSED (ticket gate)" : "UNVERIFIED" };
    }
    return acResults.find((r) => r.id === id) || { id, status: "NOT_IN_E2E_GATE" };
  });

  const commit = (() => { try { return execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim(); } catch { return "unknown"; } })();

  // Write feature acceptance report
  const reportMd = [
    `# Feature Acceptance Report — ${feature.id}: ${feature.title}`,
    ``,
    `- **Date:** ${new Date().toISOString()}`,
    `- **Commit:** ${commit}`,
    `- **Tickets:** ${(feature.tickets || []).join(", ")}`,
    `- **Flows:** ${(feature.flows || []).join(", ") || "none"}`,
    `- **Result:** ${e2eFailures.length === 0 ? "✅ PASSED" : "❌ FAILED"}`,
    ``,
    `## Acceptance Criteria`,
    ``,
    `| ID | Status |`,
    `| :-- | :----- |`,
    ...acRollup.map((r) => `| \`${r.id}\` | ${r.status} |`),
    ``,
    `## Flows`,
    ``,
    `| Flow | Status |`,
    `| :--- | :----- |`,
    ...flowResults.map((r) => `| \`${r.id}\` | ${r.status} |`),
    ``,
    `## Tests (${tests.length})`,
    ``,
    `| Test | Class | Status |`,
    `| :--- | :---- | :----- |`,
    ...tests.slice(0, 500).map((t) => `| ${t.name.replace(/\|/g, "/")} | ${t.classname.replace(/\|/g, "/")} | ${t.status} |`),
    ``,
    `## Evidence`,
    `- Directory: \`${toPosix(path.relative(process.cwd(), evDir))}\``,
    `- App log: \`app.log\``,
    `- JUnit: ${allReports.length} report file(s)`,
    uiFeature ? `- UI artifacts: test-results/ & playwright-report/ (video/trace)` : `- Non-UI feature: command transcripts in *.log`,
    ``,
  ].join("\n");
  fs.writeFileSync(path.join(evDir, "feature-acceptance-report.md"), reportMd, "utf8");

  if (e2eFailures.length > 0) {
    console.error(`❌ Feature ${feature.id} gate FAILED:\n` + e2eFailures.map((f) => `  - ${f}`).join("\n"));
    console.error(`📄 Evidence (failed run) preserved at ${toPosix(path.relative(process.cwd(), evDir))}`);
    process.exit(1);
  }

  // 7. Mark verified
  feature.verifiedAt = new Date().toISOString();
  // v3: the module is its own ticket, whose status must stay DONE for dependency and release checks; verifiedAt marks the gate.
  if (!Array.isArray(manifest.modules)) feature.status = "VERIFIED";
  feature.evidenceDir = toPosix(path.relative(path.dirname(manifestPath), evDir));
  saveManifest(manifestPath, manifest);

  console.log(`✅ Feature ${feature.id} VERIFIED.`);
  console.log(JSON.stringify({ featureId: feature.id, verifiedAt: feature.verifiedAt, acceptanceCriteria: acRollup, flows: flowResults, testsRun: tests.length, evidenceDir: feature.evidenceDir }, null, 2));
})().catch((err) => {
  console.error(`❌ Feature gate crashed: ${err.message}`);
  process.exit(1);
});
