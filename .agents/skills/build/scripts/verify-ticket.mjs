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

for (const relPath of [...(ticket.filesToCreate || []), ...(ticket.filesToModify || [])].map(toPosix)) {
  const full = path.join(cwd, relPath);
  if (!fs.existsSync(full) || fs.statSync(full).isDirectory()) continue;
  const content = addedContentSince(baseRef, relPath);
  for (const f of FORBIDDEN) {
    if (f.re.test(content)) {
      failures.push(`[FORBIDDEN_PLACEHOLDER] "${relPath}" contains ${f.name} in newly added content.`);
    }
  }
  for (const s of SECRET_REGEXES) {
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
  if (result.ok) {
    commandResults.push({ command: cmd, status: "PASSED", outputPreview: result.output.slice(-300) });
  } else {
    failures.push(`[COMMAND_FAILED] \`${cmd}\` exited non-zero:\n${result.output.slice(-1500)}`);
  }
}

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
