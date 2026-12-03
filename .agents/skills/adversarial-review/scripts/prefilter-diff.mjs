#!/usr/bin/env node
/**
 * Deterministic diff pre-filter for SPRR adversarial review.
 * Scans git diff (default: `git diff HEAD`, or `--base <ref>`) for high-signal
 * security, OQ, defensive-default, dbmr, and frontend invariants before
 * handing off to an AI reviewer (Claude, Codex, AGY, OpenCode, Pi, etc.).
 *
 * Usage:
 *   node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs [--base origin/main] [--json]
 */

import { execSync } from 'node:child_process';
import { existsSync } from 'node:fs';

const args = process.argv.slice(2);
const baseIdx = args.indexOf('--base');
const baseRef = baseIdx !== -1 ? args[baseIdx + 1] : null;
const asJson = args.includes('--json');

function git(cmd) {
  try {
    return execSync(cmd, { encoding: 'utf8', maxBuffer: 20 * 1024 * 1024, stdio: ['pipe', 'pipe', 'ignore'] }).trimEnd();
  } catch {
    return '';
  }
}

const diffTarget = baseRef ? `${baseRef}...HEAD` : 'HEAD';
const changedFilesRaw = git(`git diff --name-only ${diffTarget}`);
const untrackedRaw = git('git ls-files --others --exclude-standard');
const changedFiles = Array.from(
  new Set([
    ...changedFilesRaw.split(/\r?\n/).filter(Boolean),
    ...untrackedRaw.split(/\r?\n/).filter(Boolean),
  ]),
);

const diffText = git(`git diff -U3 ${diffTarget}`);

const findings = [];
function addFinding(severity, rule, file, line, message) {
  findings.push({ severity, rule, file, line, message });
}

// Parse unified diff into added lines per file
let currentFile = null;
let currentNewLine = 0;

for (const rawLine of diffText.split(/\r?\n/)) {
  if (rawLine.startsWith('+++ b/')) {
    currentFile = rawLine.slice(6).trim();
    continue;
  }
  if (rawLine.startsWith('@@ ')) {
    const m = /\+(\d+)/.exec(rawLine);
    currentNewLine = m ? Number(m[1]) : 0;
    continue;
  }
  if (!currentFile) continue;

  if (rawLine.startsWith('+') && !rawLine.startsWith('+++')) {
    const code = rawLine.slice(1);
    const lineNo = currentNewLine++;

    // --- Backend Rust checks ---
    if (currentFile.startsWith('backend/src/') && currentFile.endsWith('.rs')) {
      if (/\bformat!\s*\(\s*"(?:SELECT|INSERT|UPDATE|DELETE)\b/i.test(code) && /\{[^}]*\}/.test(code) && !/placeholders/.test(code)) {
        addFinding('CRITICAL', 'raw-sql-interpolation', currentFile, lineNo, 'Potential raw SQL string interpolation in format!(); verify parameterized `?` bindings.');
      }
      if (/Arc::new\s*\(\s*(?:db|SqliteAdapter|PostgresAdapter)/.test(code)) {
        addFinding('HIGH', 'double-arc-db', currentFile, lineNo, 'Do not wrap db/adapter in Arc::new; connect() already returns Arc<Self>.');
      }
      if (currentFile.startsWith('backend/src/modules/') && /\.(?:unwrap|expect)\s*\(/.test(code) && !/\.unwrap_or/.test(code)) {
        addFinding('HIGH', 'panic-in-handler', currentFile, lineNo, 'Direct unwrap()/expect() in module code; return an ApiResult error or safe default instead.');
      }
      if (/unwrap_or\s*\(\s*true\s*\)/.test(code) && /(?:allow|can_|is_admin|is_superadmin|enabled|verified)/.test(code)) {
        addFinding('HIGH', 'fail-open-default', currentFile, lineNo, 'Boolean security/permission check defaults to `true`; verify fail-closed default (`false`).');
      }
      if (/"(?:password_hash|totp_secret|client_secret_enc)"/.test(code) && /json!\s*\(/.test(code)) {
        addFinding('CRITICAL', 'secret-in-json', currentFile, lineNo, 'Sensitive secret column referenced inside json!() response payload.');
      }
    }

    // --- Frontend Svelte/TS checks ---
    if (currentFile.startsWith('frontend/src/') && (currentFile.endsWith('.svelte') || currentFile.endsWith('.ts'))) {
      if (!currentFile.startsWith('frontend/src/lib/api/') && /\bfetch\s*\(/.test(code)) {
        addFinding('HIGH', 'raw-fetch', currentFile, lineNo, 'Raw fetch() used outside $lib/api; use typed api.* client instead.');
      }
      if (currentFile.endsWith('.svelte') && /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u.test(code)) {
        addFinding('MEDIUM', 'emoji-in-ui', currentFile, lineNo, 'Emoji detected in Svelte UI; use Material Symbols (iconClass) per ux-design skill.');
      }
      if (currentFile.endsWith('.svelte') && /\{[^}]*\.(?:tenant_id|audit_log_id|job_id)\s*\}/.test(code) && !/(?:value=|key=|bind:|===|!==|\?\.|find\()/.test(code)) {
        addFinding('MEDIUM', 'internal-id-in-ui', currentFile, lineNo, 'Possible raw internal ID rendered in UI; display name/slug instead.');
      }
      if (currentFile.endsWith('.svelte') && /:\s*#[0-9a-fA-F]{3,6}\b/.test(code) && !/var\(--t-/.test(code) && !/^\s*--t-/.test(code)) {
        addFinding('MEDIUM', 'hardcoded-hex-color', currentFile, lineNo, 'Hardcoded hex color without --t-* CSS token fallback.');
      }
    }
  } else if (!rawLine.startsWith('-')) {
    currentNewLine++;
  }
}

// --- Cross-file invariant checks ---
const backendRouteChanged = changedFiles.some((f) => f.startsWith('backend/src/modules/'));
const openApiChanged = changedFiles.includes('frontend/openapi.json') || changedFiles.includes('frontend/src/lib/api/schema.d.ts');
if (backendRouteChanged && !openApiChanged) {
  addFinding('MEDIUM', 'openapi-sync', 'frontend/openapi.json', 0, 'Backend module files changed without regenerating OpenAPI client (`npm run gen:api`).');
}

for (const f of changedFiles) {
  if (f.startsWith('migrations/up/') && f.endsWith('.sql') && existsSync(f)) {
    const down = f.replace('migrations/up/', 'migrations/down/');
    if (!existsSync(down)) {
      addFinding('HIGH', 'missing-down-migration', f, 0, `Missing paired rollback migration: ${down}`);
    }
  }
}

const grouped = {
  backend: changedFiles.filter((f) => f.startsWith('backend/')),
  frontend: changedFiles.filter((f) => f.startsWith('frontend/')),
  migrations: changedFiles.filter((f) => f.startsWith('migrations/')),
  other: changedFiles.filter((f) => !f.startsWith('backend/') && !f.startsWith('frontend/') && !f.startsWith('migrations/')),
};

if (asJson) {
  console.log(JSON.stringify({ diffTarget, changedFiles: grouped, findings }, null, 2));
} else {
  console.log(`=== SPRR Deterministic Diff Pre-Filter (${diffTarget}) ===`);
  console.log(`Changed files: ${changedFiles.length} (backend: ${grouped.backend.length}, frontend: ${grouped.frontend.length}, migrations: ${grouped.migrations.length}, other: ${grouped.other.length})`);
  if (findings.length === 0) {
    console.log('No deterministic red flags detected.');
  } else {
    console.log(`\nFindings (${findings.length}):`);
    for (const f of findings) {
      const loc = f.line > 0 ? `${f.file}:${f.line}` : f.file;
      console.log(`- [${f.severity}] (${f.rule}) ${loc} — ${f.message}`);
    }
  }
}

const hasBlocking = findings.some((f) => f.severity === 'CRITICAL' || f.severity === 'HIGH');
process.exit(hasBlocking ? 2 : 0);
