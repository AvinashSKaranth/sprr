#!/usr/bin/env node
/**
 * skills/build/scripts/verify-ticket.mjs
 * Mandatory Pre-Completion Quality Gate for each ticket.
 *
 * Verifies:
 *  1. Plan integrity (.spec/plan-lock.json) — sealed tickets cannot have edited acceptanceCriteria/verificationCommands.
 *  2. Every file in `filesToCreate` exists and is non-empty.
 *  3. Every file in `filesToDelete` has been removed.
 *  4. Touched files contain none of: Lorem ipsum, [TODO]/[FIXME]/[PLACEHOLDER], or hardcoded secrets.
 *     For filesToModify, only the ADDED lines (git diff) are scanned — pre-existing debt does not block.
 *  5. Scope drift is REPORTED (changed files outside the declared set) but does not auto-fail; touch strictly declared files.
 *  6. Every command in `ticket.verificationCommands` exits 0 (timeout configurable via runtime.verifyTimeoutMs, default 600000).
 *  7. Records `lastVerifiedAt`, `fingerprintAtVerify` (hash of touched files) in .spec/plan-manifest.json.
 */

import fs from "node:fs";
import path from "node:path";
import {
  loadManifest,
  saveManifest,
  parseArgs,
  checkLock,
  ticketFiles,
  fingerprintFiles,
  gitChangedFilesSince,
  addedContentSince,
  runCommand,
  toPosix,
} from "./lib.mjs";

const { get } = parseArgs(process.argv);
const ticketId = get("--ticket");
const manifestPath = path.resolve(get("--manifest", ".spec/plan-manifest.json"));
// --quick: run every static check but only the OQ (`--fast`) verification command. Never records
// lastVerifiedAt/fingerprintAtVerify, so it cannot satisfy verify-feature.
const quick = process.argv.includes("--quick");
const noCache = process.argv.includes("--no-cache");
const cwd = process.cwd();

if (!ticketId) {
  console.error("Usage: node verify-ticket.mjs --ticket TCK-001 [--manifest .spec/plan-manifest.json]");
  process.exit(1);
}

const manifest = loadManifest(manifestPath);
const ticket = (manifest.tickets || []).find((t) => t.id === ticketId);

if (!ticket) {
  console.error(`❌ Ticket ${ticketId} not found in ${manifestPath}`);
  process.exit(1);
}

const failures = [];
const warnings = [];

// 1. Plan integrity
const integrity = checkLock(manifestPath, manifest);
if (!integrity.ok) {
  console.error("❌ Plan integrity check failed:\n" + integrity.changes.map((c) => `  - ${c}`).join("\n"));
  process.exit(1);
}

// Also honor the replan sentinel if present
const replanSentinel = path.join(path.dirname(manifestPath), "replan-required");
if (fs.existsSync(replanSentinel)) {
  console.error("❌ .spec/replan-required exists — the plan was invalidated. Complete the replan via /plan (delta mode), then re-run.");
  process.exit(1);
}

// 2/3. File existence checks
for (const relPath of ticket.filesToCreate || []) {
  const full = path.join(cwd, relPath);
  if (!fs.existsSync(full)) {
    failures.push(`[MISSING_CREATED_FILE] Expected file not found: ${relPath}`);
  } else if (fs.statSync(full).size === 0) {
    failures.push(`[EMPTY_FILE] Created file is 0 bytes: ${relPath}`);
  }
}
for (const relPath of ticket.filesToDelete || []) {
  if (fs.existsSync(path.join(cwd, relPath))) {
    failures.push(`[UNDELETED_CR_FILE] File slated for CR deletion still exists: ${relPath}`);
  }
}

// 4. Placeholder & secret scan (added lines only for modified files)
const SECRET_REGEXES = [
  { name: "AWS Access Key", re: /AKIA[0-9A-Z]{16}/ },
  { name: "Private Key Block", re: /-----BEGIN (RSA|EC|OPENSSH|PGP )?PRIVATE KEY-----/ },
  { name: "GitHub PAT", re: /gh[pousr]_[A-Za-z0-9_]{36,}/ },
  { name: "Slack Token", re: /xox[baprs]-[0-9A-Za-z-]{10,}/ },
  { name: "Generic API Key Assignment", re: /(api[_-]?key|secret|password)\s*[:=]\s*["'][A-Za-z0-9-_]{16,}["']/i },
];
const FORBIDDEN = [
  { name: "Lorem ipsum placeholder", re: /lorem ipsum/i },
  { name: "TODO marker", re: /(^|\s)(TODO|FIXME|PLACEHOLDER|XXX)(\s|:|$)/m },
];
const baseRef = ticket.startedAtCommit || null;

for (const relPath of ticketFiles(ticket)) {
  const full = path.join(cwd, relPath);
  if (!fs.existsSync(full) || fs.statSync(full).isDirectory()) continue;
  const content = addedContentSince(baseRef, relPath);
  for (const f of FORBIDDEN) {
    if (f.re.test(content)) {
      failures.push(`[FORBIDDEN_PLACEHOLDER] "${relPath}" contains ${f.name} in newly added content.`);
    }
  }
  // Test fixtures hold throwaway credentials by design.
  for (const s of /^(frontend\/e2e|backend\/tests)\//.test(toPosix(relPath)) ? [] : SECRET_REGEXES) {
    if (s.re.test(content)) {
      failures.push(`[SECRET_LEAK] "${relPath}" matched hardcoded ${s.name} pattern.`);
    }
  }
  // Custom Svelte product pages should use svelte-multistyle-ui components, not bare HTML form controls.
  if (/^frontend\/src\/routes\/.+\.svelte$/.test(toPosix(relPath)) && !relPath.endsWith("+layout.svelte")) {
    const fullSrc = fs.readFileSync(full, "utf8");
    const bareControls = (content.match(/<(input|select|textarea|button)\b/g) || []).length;
    if (bareControls >= 2 && !/from\s+['"]svelte-multistyle-ui['"]/.test(fullSrc)) {
      warnings.push(`[UNSTYLED_HTML] "${relPath}" adds ${bareControls} bare HTML control(s) without importing svelte-multistyle-ui. Use Input/Textarea/Select/Button/TextEditor (see sprr skill).`);
    }
  }
}

// 5. Scope drift report (non-fatal, but loudly reported)
const declared = new Set(ticketFiles(ticket));
const drift = gitChangedFilesSince(baseRef).filter((f) => !declared.has(f) && !f.startsWith(".spec/"));
if (drift.length > 0) {
  warnings.push(`[SCOPE_DRIFT] Changed files outside declared scope:\n    ${drift.join("\n    ")}\n    Declare them in the ticket or justify in the PR description.`);
}

// 5b. Deterministic diff pre-filter (G1) — always run and block on CRITICAL/HIGH.
{
  const prefilterScript = path.join(cwd, ".agents/skills/adversarial-review/scripts/prefilter-diff.mjs");
  if (fs.existsSync(prefilterScript)) {
    const pfArgs = baseRef ? `--base ${baseRef} --head HEAD` : "";
    const pf = runCommand(`node "${prefilterScript}" ${pfArgs}`.trim(), { cwd, timeout: 60000 });
    if (!pf.ok) {
      failures.push(`[PREFILTER_FAILED] Deterministic diff pre-filter found blocking CRITICAL/HIGH issue(s):\n${pf.output.slice(-2000)}`);
    } else if (pf.output && /Findings \(/.test(pf.output)) {
      warnings.push(`[PREFILTER_ADVISORY]\n${pf.output.slice(-1500)}`);
    }
  }
}

// 5c. Spec drift advisory check (G8) — catch undocumented routes/tables per module.
{
  const driftScript = path.join(cwd, ".agents/skills/grill/scripts/spec-drift.mjs");
  if (fs.existsSync(driftScript) && fs.existsSync(path.join(cwd, ".spec/as-built.json"))) {
    const dr = runCommand(`node "${driftScript}"`, { cwd, timeout: 30000 });
    if (!dr.ok && dr.output) {
      warnings.push(`[SPEC_DRIFT_CHECK] Review spec drift before module completion:\n${dr.output.slice(-800)}`);
    }
  }
}

// 6. Verification commands
const timeoutMs = Number(manifest.runtime?.verifyTimeoutMs ?? 600000);
const commandResults = [];
const changedFiles = gitChangedFilesSince(baseRef);
const backendTouched = changedFiles.some((f) => f.startsWith("backend/") || f.startsWith("migrations/"));
const frontendTouched = changedFiles.some((f) => f.startsWith("frontend/"));
const cmdLayer = (c) => {
  if (/pnpm --dir frontend|vitest|svelte-check/.test(c)) return "frontend";
  if (/scripts\/test\.mjs|cargo test|cargo clippy/.test(c)) return "backend";
  return "all";
};
const layerFingerprint = (layer) => {
  const all = [...new Set([...ticketFiles(ticket), ...changedFiles])];
  const files = all.filter((f) =>
    layer === "backend" ? (f.startsWith("backend/") || f.startsWith("migrations/"))
    : layer === "frontend" ? f.startsWith("frontend/")
    : true
  );
  return fingerprintFiles(files, cwd);
};

// --quick runs only the OQ command (narrowed to this ticket's oqDelta if present) from the
// sealed set, and skips layers with no changed files — unless the diff touches shared code
// or another module's backend directory, in which case it escalates to all sealed commands.
const SHARED_RE = /^(backend\/src\/(util\.rs|lib\.rs|authz\.rs|cache\.rs|config\.rs|db\/|middleware\/)|backend\/Cargo\.toml|backend\/src\/modules\/(mod\.rs|rbac\/|outbox\/|auth\/)|frontend\/src\/lib\/)/;
const ownMods = new Set((ticket.scope || []).map((s) => s.match(/backend\/src\/modules\/([^/*]+)/)?.[1]).filter(Boolean));
const crossModTouched = changedFiles.filter((f) => {
  const m = f.match(/^backend\/src\/modules\/([^/]+)\//)?.[1];
  return m && !ownMods.has(m);
});
const sharedTouched = [...new Set([...changedFiles.filter((f) => SHARED_RE.test(f)), ...crossModTouched])];
const ticketOqs = (ticket.oqDelta?.toAdd || []).map((o) => o.id).filter(Boolean);
let commands = (ticket.verificationCommands || []).filter((c) => !quick || /pnpm run test -- --fast/.test(c));
if (quick && sharedTouched.length) {
  commands = ticket.verificationCommands || [];
  warnings.push(`[QUICK_ESCALATED] diff touches shared code (${sharedTouched.join(", ")}) — running all sealed verification commands this iteration.`);
} else if (quick) {
  if (!backendTouched && !frontendTouched && changedFiles.length > 0) {
    commands = [];
    warnings.push("[QUICK_SKIPPED] only non-code files changed — skipping test commands.");
  } else if (!backendTouched && frontendTouched) {
    commands = (ticket.verificationCommands || []).filter((c) => cmdLayer(c) === "frontend");
  } else if (ticketOqs.length > 0) {
    commands = commands.map((c) =>
      /pnpm run test -- --fast/.test(c) ? `pnpm run test -- --oq=${ticketOqs.join(",")}` : c
    );
  }
}

const cachePath = path.join(path.dirname(manifestPath), "evidence", ticketId, "verify-cache.json");
const prevCache = !quick && !noCache && fs.existsSync(cachePath)
  ? (() => { try { return JSON.parse(fs.readFileSync(cachePath, "utf8")); } catch { return {}; } })()
  : {};
const nextCache = { ...prevCache };

for (const cmd of commands) {
  const layer = cmdLayer(cmd);
  const fp = layerFingerprint(layer);
  if (!quick && !noCache && prevCache[cmd]?.fp === fp && prevCache[cmd]?.ok) {
    commandResults.push({ command: cmd, status: "CACHED_PASS", outputPreview: "(unchanged layer since last pass)" });
    continue;
  }
  const result = runCommand(cmd, { cwd, timeout: timeoutMs });
  // A cargo test filter that matches nothing exits 0: that is "no tests", not "tests pass".
  if (result.ok && /scripts\/test\.mjs(?!.*--e2e)|^cargo test\b/.test(cmd) && !/test result: ok\. [1-9]\d* passed/.test(result.output)) {
    failures.push(`[NO_TESTS] \`${cmd}\` ran 0 tests. Name the module's backend tests so they contain the filter word (e.g. <module>_ac_001_g01_...).`);
    delete nextCache[cmd];
  } else if (result.ok) {
    commandResults.push({ command: cmd, status: "PASSED", outputPreview: result.output.slice(-300) });
    nextCache[cmd] = { fp, ok: true };
  } else {
    failures.push(`[COMMAND_FAILED] \`${cmd}\` exited non-zero:\n${result.output.slice(-1500)}`);
    delete nextCache[cmd];
  }
}
if (!quick) {
  fs.mkdirSync(path.dirname(cachePath), { recursive: true });
  fs.writeFileSync(cachePath, JSON.stringify(nextCache, null, 2) + "\n");
}

// Every acceptance criterion of the module needs a named test: `AC-004-B01` in an E2E title or
// `ac_004_b01` in a backend test name. Baseline AC-000-* and technical TAC-* are proved by the commands above.
const walkFiles = (d) => fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walkFiles(path.join(d, e.name)) : [path.join(d, e.name)]) : [];
const testText = [...walkFiles(path.join(cwd, "backend/tests")), ...walkFiles(path.join(cwd, "backend/src")).filter((f) => f.endsWith(".rs")), ...walkFiles(path.join(cwd, "frontend/e2e")), ...walkFiles(path.join(cwd, "frontend/src")).filter((f) => f.endsWith(".test.ts"))]
  .map((f) => fs.readFileSync(f, "utf8")).join("\n").toLowerCase().replace(/-/g, "_");
const acIds = (ticket.acceptanceCriteria || []).map((ac) => (typeof ac === "string" ? ac : ac.id || "")).map((s) => s.match(/AC-\d{3,}-[GBDR]\d{2,}/)?.[0]).filter((id) => id && !id.startsWith("AC-000-"));
const deferredIds = new Set((ticket.deferredCriteria || []).map((d) => d.id));
const untested = acIds.filter((id) => !deferredIds.has(id) && !testText.includes(id.toLowerCase().replace(/-/g, "_")));
if (deferredIds.size) warnings.push(`[DEFERRED_AC] ${[...deferredIds].join(", ")} proved later (deferredCriteria) — enforced at the qualification gate, not here.`);
if (untested.length) failures.push(`[AC_UNTESTED] no test is named with: ${untested.join(", ")}. Add a backend test (\`<module>_ac_004_b01_...\`) or an E2E test title containing the id. If a criterion truly belongs to a later module, stop and report it; do not skip it.`);

// OQ registration: this module's oqDelta entries must be registered in OQ_DEFINITIONS
// (scripts/run-full-suite.mjs) with their planned test names present in the sources —
// otherwise --fast and the qualification ticket silently skip them.
{
  const suitePath = path.join(cwd, "scripts/run-full-suite.mjs");
  const suiteText = fs.existsSync(suitePath) ? fs.readFileSync(suitePath, "utf8") : "";
  const deferredNorm = [...deferredIds].map((d) => d.toLowerCase().replace(/-/g, "_"));
  const oqDocs = fs.existsSync(path.join(cwd, "qms/OQs")) ? fs.readdirSync(path.join(cwd, "qms/OQs")) : [];
  for (const e of (manifest.oqDelta?.toAdd || []).filter((x) => x.module === ticket.id)) {
    if (!oqDocs.some((f) => f.startsWith(e.id + "-"))) failures.push(`[OQ_DOC_MISSING] ${e.id} has no doc in qms/OQs/ — Plan raises OQ docs via CR before Build starts; if this branch lacks them, the CR is not merged yet.`);
    if (!suiteText.includes(e.id)) failures.push(`[OQ_NOT_REGISTERED] ${e.id} (${e.title}) is defined in the plan's oqDelta but not in OQ_DEFINITIONS (scripts/run-full-suite.mjs). Register it at build or the fast suite and qualification will skip it.`);
    else {
      const segs = suiteText.split(/(?=id:\s*['"]OQ-)/g);
      const seg = segs.find((s) => new RegExp(`id:\\s*['"]${e.id}['"]`).test(s)) || "";
      for (const t of e.tests || []) if (!seg.includes(t)) failures.push(`[OQ_TESTS_NOT_IN_ENTRY] ${e.id} is registered but its tests[] in OQ_DEFINITIONS does not list ${t}.`);
    }
    const missing = [];
    for (const t of e.tests || []) {
      const norm = t.toLowerCase().replace(/-/g, "_");
      const deferred = deferredNorm.some((d) => norm.includes(d));
      if (testText.includes(norm)) continue;
      missing.push(t);
      // A registered test that does not exist must never sit under a QUALIFIED doc. Deferred ACs are
      // proved at qualification, but the OQ doc must stay PLANNED until its test lands (B-09).
      if (deferred) warnings.push(`[OQ_TEST_DEFERRED] ${e.id} test ${t} is registered but not written yet — keep qms/OQs/${e.id}-*.md at PLANNED until it lands.`);
      else failures.push(`[OQ_TEST_MISSING] ${e.id} test ${t} not found in backend/frontend test sources.`);
    }
    if (missing.length) {
      const docName = oqDocs.find((f) => f.startsWith(e.id + "-"));
      const docText = docName ? fs.readFileSync(path.join(cwd, "qms/OQs", docName), "utf8") : "";
      if (/status:\s*"?QUALIFIED"?/.test(docText)) failures.push(`[OQ_QUALIFIED_WITH_MISSING_TESTS] ${e.id} doc is QUALIFIED but ${missing.length} registered test(s) are absent (${missing.join(", ")}). Flip the doc back to PLANNED until its tests land.`);
    }
  }
}

// A helper copied from another module (or one util.rs already has) must be shared, not written again.
const rustFns = (file) => {
  const src = fs.readFileSync(file, "utf8").split(/^#\[cfg\(test\)\]/m)[0], out = [];
  for (const m of src.matchAll(/^\s*(pub(?:\([a-z]+\))? )?(?:async )?fn (\w+)[^{;]*\{/gm)) {
    let i = m.index + m[0].length, depth = 1;
    while (depth && i < src.length) { if (src[i] === "{") depth++; else if (src[i] === "}") depth--; i++; }
    out.push({ file: toPosix(path.relative(cwd, file)), name: m[2], pub: !!m[1], body: src.slice(m.index + m[0].length, i).replace(/\s+/g, " ").trim() });
  }
  return out;
};
const allFns = [...walkFiles(path.join(cwd, "backend/src/modules")), path.join(cwd, "backend/src/util.rs")].filter((f) => f.endsWith(".rs") && fs.existsSync(f)).flatMap(rustFns);
const mine = new Set(ticketFiles(ticket).filter((f) => f.startsWith("backend/src/modules/")));
const utilFns = new Set(allFns.filter((f) => f.file === "backend/src/util.rs").map((f) => f.name));
// Same body anywhere, or a small private non-handler function with the same name in another module.
const isHelper = (f) => !f.pub && f.body.length > 60 && f.body.length < 600 && !/State\(|Json\(/.test(f.body);
const copies = allFns.filter((f) => mine.has(f.file)).flatMap((f) => {
  if (utilFns.has(f.name)) return [`${f.file} fn ${f.name}: util.rs already has ${f.name}()`];
  const twin = allFns.find((o) => o.file !== f.file && f.body.length > 60 && (o.body === f.body || (o.name === f.name && isHelper(f) && isHelper(o))));
  return twin ? [`${f.file} fn ${f.name}: same helper as ${twin.file} fn ${twin.name}`] : [];
});
if (copies.length) failures.push(`[DUPLICATE_HELPER] move each to backend/src/util.rs (or make the existing one \`pub\`) and call it from both modules:\n    ${copies.join("\n    ")}`);

if (failures.length > 0) {
  console.error(`❌ Verification Gate FAILED for ${ticketId}:\n` + failures.map((f) => `  - ${f}`).join("\n"));
  if (warnings.length) console.error("\nWarnings:\n" + warnings.map((w) => `  - ${w}`).join("\n"));
  process.exit(1);
}

// 7. Record verification proof
if (quick) {
  console.log(`✅ Quick checks PASSED for ${ticketId} (${commandResults.length} OQ command(s)); run the full gate before committing.`);
  process.exit(0);
}
ticket.lastVerifiedAt = new Date().toISOString();
ticket.fingerprintAtVerify = fingerprintFiles(ticketFiles(ticket));
saveManifest(manifestPath, manifest);

console.log(`✅ Verification Gate PASSED for ${ticketId} (${commandResults.length} verification commands succeeded).`);
console.log(JSON.stringify({ ticketId, verifiedAt: ticket.lastVerifiedAt, fingerprint: ticket.fingerprintAtVerify, commandResults, warnings }, null, 2));
