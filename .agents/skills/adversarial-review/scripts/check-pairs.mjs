#!/usr/bin/env node
/**
 * Generic cross-file consistency checks for SPRR repos.
 *   - C4 settings-passed-on: keys in `.env*.example` vs `docker-compose*.yml`
 *   - C1 words-in-all-languages: keys in `en.json` vs sibling locale `.json` files
 *
 * Usage:
 *   node .agents/skills/adversarial-review/scripts/check-pairs.mjs [--json]
 */

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const asJson = process.argv.includes('--json');
const findings = [];

function addFinding(severity, rule, file, message) {
  findings.push({ severity, rule, file, line: 0, message });
}

// --- C4: settings-passed-on (.env*.example vs docker-compose*.yml) ---
function checkEnvVsCompose() {
  const rootFiles = readdirSync('.').filter((f) => existsSync(f));
  const envExamples = rootFiles.filter((f) => /^\.env(?:\.[^.]+)?\.example$/.test(f));
  const composeFiles = rootFiles.filter((f) => /^docker-compose(?:\.(?!test)[^.]+)?\.ya?ml$/.test(f));
  if (envExamples.length === 0 || composeFiles.length === 0) return;

  const composeText = composeFiles.map((f) => readFileSync(f, 'utf8')).join('\n');
  for (const envFile of envExamples) {
    const lines = readFileSync(envFile, 'utf8').split(/\r?\n/);
    for (const raw of lines) {
      const line = raw.trim();
      if (!line || line.startsWith('#')) continue;
      const m = /^([A-Z][A-Z0-9_]*)\s*=/.exec(line);
      if (!m) continue;
      const key = m[1];
      if (!new RegExp(`\\b${key}\\b`).test(composeText)) {
        addFinding(
          'MEDIUM',
          'settings-passed-on',
          envFile,
          `Env var \`${key}\` is declared in ${envFile} but never referenced in ${composeFiles.join(', ')}.`,
        );
      }
    }
  }
}

// --- C1: words-in-all-languages (en.json vs sibling locale files) ---
function flattenKeys(obj, prefix = '', out = new Set()) {
  if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return out;
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) flattenKeys(v, key, out);
    else out.add(key);
  }
  return out;
}

function checkLocales() {
  const candidates = [
    'frontend/src/lib/i18n',
    'frontend/src/lib/locales',
    'frontend/src/locales',
    'frontend/src/messages',
    'locales',
    'i18n',
  ];
  for (const dir of candidates) {
    if (!existsSync(dir)) continue;
    const files = readdirSync(dir).filter((f) => f.endsWith('.json'));
    if (!files.includes('en.json') || files.length < 2) continue;

    let enKeys;
    try {
      enKeys = flattenKeys(JSON.parse(readFileSync(join(dir, 'en.json'), 'utf8')));
    } catch {
      continue;
    }

    for (const f of files) {
      if (f === 'en.json') continue;
      let otherKeys;
      try {
        otherKeys = flattenKeys(JSON.parse(readFileSync(join(dir, f), 'utf8')));
      } catch {
        continue;
      }
      const missing = [...enKeys].filter((k) => !otherKeys.has(k));
      if (missing.length > 0) {
        const preview = missing.slice(0, 5).join(', ');
        const suffix = missing.length > 5 ? ` (+${missing.length - 5} more)` : '';
        addFinding(
          'MEDIUM',
          'words-in-all-languages',
          join(dir, f),
          `Missing ${missing.length} translation key(s) present in en.json: ${preview}${suffix}.`,
        );
      }
    }
  }
}

checkEnvVsCompose();
checkLocales();

if (asJson) {
  console.log(JSON.stringify({ findings }, null, 2));
} else {
  console.log('=== SPRR Cross-File Pair Checks ===');
  if (findings.length === 0) {
    console.log('No cross-file mismatches detected.');
  } else {
    console.log(`\nFindings (${findings.length}):`);
    for (const f of findings) {
      console.log(`- [${f.severity}] (${f.rule}) ${f.file} — ${f.message}`);
    }
  }
}

const hasBlocking = findings.some((f) => f.severity === 'CRITICAL' || f.severity === 'HIGH');
process.exit(hasBlocking ? 2 : 0);
