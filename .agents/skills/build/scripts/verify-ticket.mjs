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
}

// 5. Scope drift report (non-fatal, but loudly reported)
const declared = new Set(ticketFiles(ticket));
const drift = gitChangedFilesSince(baseRef).filter((f) => !declared.has(f) && !f.startsWith(".spec/"));
if (drift.length > 0) {
  warnings.push(`[SCOPE_DRIFT] Changed files outside declared scope:\n    ${drift.join("\n    ")}\n    Declare them in the ticket or justify in the PR description.`);
}

// 6. Verification commands
const timeoutMs = Number(manifest.runtime?.verifyTimeoutMs ?? 600000);
const commandResults = [];
for (const cmd of ticket.verificationCommands || []) {
  const result = runCommand(cmd, { cwd, timeout: timeoutMs });
  // A cargo test filter that matches nothing exits 0: that is "no tests", not "tests pass".
  if (result.ok && /test-with-postgres-tmpfs\.mjs(?!.*--e2e)|^cargo test\b/.test(cmd) && !/test result: ok\. [1-9]\d* passed/.test(result.output)) {
    failures.push(`[NO_TESTS] \`${cmd}\` ran 0 tests. Name the module's backend tests so they contain the filter word (e.g. <module>_ac_001_g01_...).`);
  } else if (result.ok) {
    commandResults.push({ command: cmd, status: "PASSED", outputPreview: result.output.slice(-300) });
  } else {
    failures.push(`[COMMAND_FAILED] \`${cmd}\` exited non-zero:\n${result.output.slice(-1500)}`);
  }
}

// Every acceptance criterion of the module needs a named test: `AC-004-B01` in an E2E title or
// `ac_004_b01` in a backend test name. Baseline AC-000-* and technical TAC-* are proved by the commands above.
const walkFiles = (d) => fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walkFiles(path.join(d, e.name)) : [path.join(d, e.name)]) : [];
const testText = [...walkFiles(path.join(cwd, "backend/tests")), ...walkFiles(path.join(cwd, "backend/src")).filter((f) => f.endsWith(".rs")), ...walkFiles(path.join(cwd, "frontend/e2e"))]
  .map((f) => fs.readFileSync(f, "utf8")).join("\n").toLowerCase().replace(/-/g, "_");
const acIds = (ticket.acceptanceCriteria || []).map((ac) => (typeof ac === "string" ? ac : ac.id || "")).map((s) => s.match(/AC-\d{3,}-[GBDR]\d{2,}/)?.[0]).filter((id) => id && !id.startsWith("AC-000-"));
const untested = acIds.filter((id) => !testText.includes(id.toLowerCase().replace(/-/g, "_")));
if (untested.length) failures.push(`[AC_UNTESTED] no test is named with: ${untested.join(", ")}. Add a backend test (\`<module>_ac_004_b01_...\`) or an E2E test title containing the id. If a criterion truly belongs to a later module, stop and report it; do not skip it.`);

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
ticket.lastVerifiedAt = new Date().toISOString();
ticket.fingerprintAtVerify = fingerprintFiles(ticketFiles(ticket));
saveManifest(manifestPath, manifest);

console.log(`✅ Verification Gate PASSED for ${ticketId} (${commandResults.length} verification commands succeeded).`);
console.log(JSON.stringify({ ticketId, verifiedAt: ticket.lastVerifiedAt, fingerprint: ticket.fingerprintAtVerify, commandResults, warnings }, null, 2));
