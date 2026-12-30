#!/usr/bin/env node
/**
 * Deterministic diff pre-filter for SPRR adversarial review.
 * Scans git diff (default: `git diff HEAD`, or `--base <ref> [--head <ref>]`) for
 * high-signal security, OQ, defensive-default, dbmr, and frontend invariants before
 * handing off to an AI reviewer (Claude, Codex, AGY, OpenCode, Pi, etc.).
 *
 * Usage:
 *   node .agents/skills/adversarial-review/scripts/prefilter-diff.mjs [--base origin/main] [--head HEAD] [--json]
 */

import { execSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const args = process.argv.slice(2);
const baseIdx = args.indexOf('--base');
const baseRef = baseIdx !== -1 ? args[baseIdx + 1] : null;
const headIdx = args.indexOf('--head');
const headRef = headIdx !== -1 ? args[headIdx + 1] : 'HEAD';
const asJson = args.includes('--json');

function git(cmd) {
  try {
    return execSync(cmd, { encoding: 'utf8', maxBuffer: 20 * 1024 * 1024, stdio: ['pipe', 'pipe', 'ignore'] }).trimEnd();
  } catch {
    return '';
  }
}

const diffTarget = baseRef ? `${baseRef}...${headRef}` : 'HEAD';
const changedFilesRaw = git(`git diff --name-only ${diffTarget}`);
const untrackedRaw = baseRef ? '' : git('git ls-files --others --exclude-standard');
const changedFiles = Array.from(
  new Set([
    ...changedFilesRaw.split(/\r?\n/).filter(Boolean),
    ...untrackedRaw.split(/\r?\n/).filter(Boolean),
  ]),
);

const diffText = git(`git diff -U3 ${diffTarget}`);

const findings = [];
const seenKeys = new Set();
function isSuppressed(rule, file, line) {
  if (!line || line <= 0) return false;
  const text = readTargetFile(file);
  if (!text) return false;
  const lines = text.split(/\r?\n/);
  const target = lines[line - 1] || '';
  const prev = line >= 2 ? lines[line - 2] || '' : '';
  const allowRe = new RegExp(`(?:\\/\\/|\\/\\*|<!--|--)\\s*allow\\s+${rule.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*:\\s*\\S+`, 'i');
  return allowRe.test(target) || allowRe.test(prev);
}
function addFinding(severity, rule, file, line, message) {
  if (isSuppressed(rule, file, line)) return;
  const key = `${rule}|${file}|${line}`;
  if (seenKeys.has(key)) return;
  seenKeys.add(key);
  findings.push({ severity, rule, file, line, message });
}

// Read file contents at target ref (or working tree) for context-aware checks.
const fileCache = new Map();
function readTargetFile(relPath) {
  if (fileCache.has(relPath)) return fileCache.get(relPath);
  let text = '';
  if (baseRef) {
    text = git(`git show ${headRef}:"${relPath}"`);
  } else if (existsSync(relPath)) {
    try {
      text = readFileSync(relPath, 'utf8');
    } catch {
      text = '';
    }
  }
  fileCache.set(relPath, text);
  return text;
}

// Find the line where `#[cfg(test)]` begins in a Rust file (1-indexed, Infinity if absent).
const testSectionCache = new Map();
function getRustTestStartLine(relPath) {
  if (testSectionCache.has(relPath)) return testSectionCache.get(relPath);
  const text = readTargetFile(relPath);
  const lines = text.split(/\r?\n/);
  let start = Infinity;
  for (let i = 0; i < lines.length; i++) {
    if (/^\s*#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]/.test(lines[i])) {
      start = i + 1;
      break;
    }
  }
  testSectionCache.set(relPath, start);
  return start;
}

// Build table -> Set<column> map from migrations/up/*.sql (best effort).
function loadMigrationSchema() {
  const schema = new Map();
  let sqlFiles = [];
  if (baseRef) {
    sqlFiles = git(`git ls-tree -r --name-only ${headRef} migrations/up`)
      .split(/\r?\n/)
      .filter((f) => f.endsWith('.sql'));
  } else if (existsSync('migrations/up')) {
    try {
      sqlFiles = readdirSync('migrations/up')
        .filter((f) => f.endsWith('.sql'))
        .map((f) => join('migrations/up', f));
    } catch {
      sqlFiles = [];
    }
  }
  const addCol = (table, col) => {
    const t = table.toLowerCase();
    const c = col.toLowerCase();
    if (!schema.has(t)) schema.set(t, new Set());
    schema.get(t).add(c);
  };
  for (const f of sqlFiles) {
    const sql = readTargetFile(f);
    if (!sql) continue;
    // CREATE TABLE [IF NOT EXISTS] name ( ... );
    const createRe = /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?(?:public\.)?([a-z_][a-z0-9_]*)\s*\(([\s\S]*?)\)\s*;/gi;
    let m;
    while ((m = createRe.exec(sql)) !== null) {
      const table = m[1];
      const body = m[2];
      for (const raw of body.split(/,(?![^(]*\))/)) {
        const line = raw.replace(/--.*$/gm, '').trim();
        if (!line) continue;
        if (/^(?:PRIMARY|FOREIGN|UNIQUE|CHECK|CONSTRAINT)\b/i.test(line)) continue;
        const colMatch = /^([a-z_][a-z0-9_]*)\s+/i.exec(line);
        if (colMatch) addCol(table, colMatch[1]);
      }
    }
    // ALTER TABLE name ADD [COLUMN] [IF NOT EXISTS] col ...
    const alterRe = /ALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?(?:public\.)?([a-z_][a-z0-9_]*)\s+ADD\s+(?:COLUMN\s+)?(?:IF\s+NOT\s+EXISTS\s+)?([a-z_][a-z0-9_]*)\b/gi;
    while ((m = alterRe.exec(sql)) !== null) {
      if (!/^(?:CONSTRAINT|PRIMARY|UNIQUE|FOREIGN|CHECK)$/i.test(m[2])) {
        addCol(m[1], m[2]);
      }
    }
  }
  return schema;
}

const migrationSchema = loadMigrationSchema();

// Safe local SQL-clause placeholder names for format!() checks (plus ALL_CAPS SQL constants).
const SAFE_SQL_CLAUSE_VAR = /^(?:[A-Z][A-Z0-9_]*|base|base_sql|cols|columns|select|select_sql|from|from_sql|where|where_sql|order|order_sql|group|group_sql|join|join_sql|filter|filter_sql|limit|offset|placeholders|table|pk|pk_col|clause|cond|conds)$/;

function isRustTestFile(relPath) {
  return /(?:^|\/)(?:tests\.rs|[^/]+_tests\.rs)$/.test(relPath);
}

// Track functions using a pool query after `db.begin()` and before `.commit()`.
function checkPoolInTransaction(relPath, addedLines) {
  const text = readTargetFile(relPath);
  if (!text || !/\.begin\s*\(/.test(text)) return;
  const lines = text.split(/\r?\n/);
  const addedSet = new Set(addedLines.map((x) => x.lineNo));
  let txVar = null;
  let poolName = null;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const lineNo = i + 1;
    if (/^\s*\/\//.test(line)) continue;
    const beginM = /let\s+(?:mut\s+)?(\w+)\s*=\s*([\w.]+)\.begin\s*\(\s*\)/.exec(line);
    if (beginM) {
      txVar = beginM[1];
      poolName = beginM[2];
      continue;
    }
    if (txVar && new RegExp(`\\b${txVar}\\.commit\\s*\\(`).test(line)) {
      txVar = null;
      poolName = null;
      continue;
    }
    if (txVar && poolName && addedSet.has(lineNo)) {
      const escapedPool = poolName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      if (new RegExp(`\\b${escapedPool}\\.(?:query|exec|begin)\\s*\\(`).test(line)) {
        addFinding('HIGH', 'pool-in-transaction', relPath, lineNo, `Calls \`${poolName}.query/exec/begin\` while transaction \`${txVar}\` is open; use \`${txVar}\` to avoid pool exhaustion/deadlock.`);
      }
    }
    // Reset on new top-level fn boundary
    if (/^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+/.test(line)) {
      txVar = null;
      poolName = null;
    }
  }
}

// Parse unified diff into added lines per file
let currentFile = null;
let currentNewLine = 0;
const addedLinesByFile = new Map();

for (const rawLine of diffText.split(/\r?\n/)) {
  if (rawLine.startsWith('+++ b/')) {
    currentFile = rawLine.slice(6).trim();
    if (!addedLinesByFile.has(currentFile)) addedLinesByFile.set(currentFile, []);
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
    addedLinesByFile.get(currentFile).push({ lineNo, code });

    // --- Backend Rust checks ---
    if (currentFile.startsWith('backend/src/') && currentFile.endsWith('.rs')) {
      const inTest = isRustTestFile(currentFile) || lineNo >= getRustTestStartLine(currentFile);
      const isComment = /^\s*\/\//.test(code);

      if (!isComment && inTest) {
        if (/\bis_client_error\s*\(\s*\)/.test(code)) {
          addFinding('MEDIUM', 'test-any-refusal', currentFile, lineNo, 'Test asserts generic `is_client_error()` (any 4xx); assert the exact status code (and error code if any).');
        }
        if (/\bassert_ne!\s*\(\s*\w+\[\s*"[^"]+"\s*\]|\bassert!\s*\(\s*\w+(?:\[\s*"[^"]+"\s*\])+\s*!=/.test(code)) {
          addFinding('MEDIUM', 'test-field-not-there', currentFile, lineNo, 'Negative assertion on JSON field passes if the field is missing; assert expected value or existence first.');
        }
      }

      if (!isComment && !inTest) {
        // Comma-to-dot decimal hack corrupts thousands separators (e.g. "1,000" -> 1).
        if (/\.replace\(\s*['"],['"]\s*,\s*['"]\.['"]\s*\)/.test(code)) {
          addFinding('HIGH', 'comma-decimal', currentFile, lineNo, 'Ad-hoc `.replace(",", ".")` decimal parsing turns `"1,000"` into `1`; use a single locale-aware parser.');
        }
        // Raw SQL string interpolation (skip safe clause-only vars like {base}, {where_sql}, {placeholders}, and db.ts() helper).
        if (/\bformat!\s*\(\s*"(?:SELECT|INSERT|UPDATE|DELETE)\b/i.test(code)) {
          const codeNoTs = code.replace(/\b(?:st\.)?(?:db|m)\.ts\(\)/g, 'placeholders');
          const matches = [...codeNoTs.matchAll(/\{([a-zA-Z0-9_]+)(?::[^}]*)?\}/g)].map((x) => x[1]);
          const unsafe = matches.filter((v) => !SAFE_SQL_CLAUSE_VAR.test(v));
          const isOnlySafePositional = /\{\}/.test(codeNoTs) && /,\s*(?:st\.)?(?:db|m)\.ts\(\)/.test(code);
          if (!isOnlySafePositional && (unsafe.length > 0 || (/\{[^}]*\}/.test(codeNoTs) && matches.length === 0))) {
            addFinding('CRITICAL', 'raw-sql-interpolation', currentFile, lineNo, 'Potential raw SQL string interpolation in format!(); verify parameterized `?` bindings.');
          }
        }

        // ctx.user["user_id"] is a JSON number, not a string; .as_str() silently returns None (fail-open!).
        if (/ctx\.user\.get\(\s*["']user_id["']\s*\)[\s\S]{0,40}\.as_str\s*\(\)/.test(code)) {
          addFinding('CRITICAL', 'ctx-user-id-as-str', currentFile, lineNo, '`ctx.user["user_id"]` is a JSON number, not a string; `.as_str()` always returns `None` (use `util::ctx_user_id` or `.as_i64()`).');
        }

        // Stripping "version" inside before_save breaks optimistic locking on PATCH/PUT.
        if (/\.(?:remove|shift_remove)\(\s*["']version["']\s*\)/.test(code)) {
          const fullLines = readTargetFile(currentFile).split(/\r?\n/);
          const win = fullLines.slice(Math.max(0, lineNo - 30), Math.min(fullLines.length, lineNo + 5)).join('\n');
          if (/before_save/.test(win)) {
            addFinding('HIGH', 'strip-version-before-save', currentFile, lineNo, 'Stripping `version` inside `before_save` breaks optimistic locking on PATCH/PUT.');
          }
        }

        // Required NOT NULL boolean declared nullable in dbmr rules -> explicit null PATCH hits 500.
        if (/boolean\s*\|\s*nullable/i.test(code)) {
          addFinding('HIGH', 'boolean-nullable-rule', currentFile, lineNo, '`boolean|nullable` rule allows explicit `null` PATCH to hit Postgres NOT NULL (500); remove `nullable` or normalize before save.');
        }

        // Direct adapter().query("... ? ...") breaks on Postgres (expects $n).
        if (/\.adapter\(\)\.query\s*\(/.test(code) && /\?/.test(code)) {
          addFinding('HIGH', 'raw-adapter-qmark', currentFile, lineNo, 'Direct adapter().query() with `?` placeholder; Postgres expects `$n` — route through Db::query().');
        }

        if (/Arc::new\s*\(\s*(?:db|PostgresAdapter)/.test(code)) {
          addFinding('HIGH', 'double-arc-db', currentFile, lineNo, 'Do not wrap db/adapter in Arc::new; connect() already returns Arc<Self>.');
        }

        if (currentFile.startsWith('backend/src/modules/') && /\.(?:unwrap|expect)\s*\(/.test(code) && !/\.unwrap_or/.test(code)) {
          addFinding('HIGH', 'panic-in-handler', currentFile, lineNo, 'Direct unwrap()/expect() in module code; return an ApiResult error or safe default instead.');
        }

        if (/unwrap_or\s*\(\s*true\s*\)/.test(code) && /(?:allow|can_|is_admin|is_superadmin|enabled|verified|comments_enabled|is_hidden)/.test(code)) {
          addFinding('HIGH', 'fail-open-default', currentFile, lineNo, 'Boolean security/permission check defaults to `true`; verify fail-closed default (`false`).');
        }

        if (/get_bool\s*\([^)]*["'](?:comments_enabled|is_members_only|is_hidden|moderator_hidden|held_for_review)["']/.test(code) && /unwrap_or\s*\(\s*true\s*\)/.test(code)) {
          addFinding('HIGH', 'fail-open-default', currentFile, lineNo, 'Gating/moderation boolean defaults to `true`; fail closed instead.');
        }

        if (/"(?:password_hash|totp_secret|totp_recovery_codes|client_secret_enc)"/.test(code) && /json!\s*\(/.test(code)) {
          addFinding('CRITICAL', 'secret-in-json', currentFile, lineNo, 'Sensitive secret column referenced inside json!() response payload.');
        }

        // Swallowed errors on side-effect/state transition helpers or DB queries/execs.
        if (
          currentFile.startsWith('backend/src/modules/') &&
          (/\blet\s+_\s*=\s*(?:init_|revoke_|audit|update_|delete_)/.test(code) || /\blet\s+_\s*=\s*.*\.(?:query|exec)\s*\(/.test(code))
        ) {
          addFinding('MEDIUM', 'swallowed-transition-error', currentFile, lineNo, 'Ignored Result (`let _ =`) on a state-transition, audit, or DB write call; propagate or log explicitly.');
        }

        // Blind version + 1 fallback near RETURNING updates.
        if (/\.unwrap_or\(\s*[a-z_.]*version\s*\+\s*1\s*\)/.test(code)) {
          addFinding('MEDIUM', 'blind-version-fallback', currentFile, lineNo, 'Fallback to `version + 1` hides a 0-row concurrent UPDATE; return 409 and skip audit.');
        }

        // Unchecked CAST(? AS INTEGER) — Postgres int4 overflow returns 500 on huge input.
        if (/CAST\s*\(\s*\?\s+AS\s+INTEGER\s*\)/i.test(code)) {
          const fullLines = readTargetFile(currentFile).split(/\r?\n/);
          const windowText = fullLines.slice(Math.max(0, lineNo - 25), Math.min(fullLines.length, lineNo + 5)).join('\n');
          if (!/(?:i32::MAX|parse_filter_int|saturating_|clamp\s*\(|validate_int4)/.test(windowText)) {
            addFinding('HIGH', 'unchecked-cast-int', currentFile, lineNo, 'SQL `CAST(? AS INTEGER)` without nearby int4 range check; huge client numbers 500 on Postgres.');
          }
        }

        // Lightweight schema check: UPDATE <table> SET <col> = ... where col is absent from all migrations.
        const updMatch = /UPDATE\s+(?:public\.)?([a-z_][a-z0-9_]*)\s+SET\s+([^"';]+)/i.exec(code);
        if (updMatch && migrationSchema.size > 0) {
          const table = updMatch[1].toLowerCase();
          const cols = migrationSchema.get(table);
          if (cols && cols.size > 0) {
            const setClause = updMatch[2];
            for (const part of setClause.split(',')) {
              const colM = /^\s*([a-z_][a-z0-9_]*)\s*=/i.exec(part);
              if (colM) {
                const col = colM[1].toLowerCase();
                if (!cols.has(col)) {
                  addFinding('HIGH', 'missing-migration-column', currentFile, lineNo, `Column \`${table}.${col}\` not found in any migration under migrations/up/.`);
                }
              }
            }
          }
        }
      }
    }

    // --- Frontend Svelte/TS checks ---
    if (currentFile.startsWith('frontend/src/') && (currentFile.endsWith('.svelte') || currentFile.endsWith('.ts'))) {
      const isComment = /^\s*\/\//.test(code);

      if (!isComment && !currentFile.startsWith('frontend/src/lib/api/') && /\bfetch\s*\(/.test(code)) {
        addFinding('HIGH', 'raw-fetch', currentFile, lineNo, 'Raw fetch() used outside $lib/api; use typed api.* client instead.');
      }

      if (!isComment && currentFile.endsWith('.svelte') && /\{@html\s+([^}]+)\}/.test(code)) {
        const expr = /\{@html\s+([^}]+)\}/.exec(code)[1];
        if (!/(?:sanitize|DOMPurify|dompurify|highlight|escapeHtml)/i.test(expr)) {
          addFinding('HIGH', 'unsafe-html', currentFile, lineNo, `Unverified \`{@html ${expr.trim()}}\` in Svelte template; sanitize or render as plain text.`);
        }
      }

      if (!isComment && !/\.(?:test|spec)\.ts$/.test(currentFile) && /\b(?:window\.)?(?:confirm|alert|prompt)\s*\(/.test(code)) {
        addFinding('LOW', 'native-dialog', currentFile, lineNo, 'Native confirm()/alert()/prompt() used; use the app Modal component instead.');
      }

      // dbmr models use <singular>_id primary keys; filtering `id=in(...)` fails with 422.
      if (!isComment && currentFile.startsWith('frontend/src/lib/') && (/(?:^|[^\w.])query\.id\s*=\s*/.test(code) || /["']id=in\(/.test(code))) {
        addFinding('HIGH', 'dbmr-id-filter', currentFile, lineNo, 'Filter uses `id=...` on a dbmr query; most models use `<table_singular>_id` (e.g., `story_id`).');
      }

      if (currentFile.endsWith('.svelte') && /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u.test(code)) {
        addFinding('MEDIUM', 'emoji-in-ui', currentFile, lineNo, 'Emoji detected in Svelte UI; use Material Symbols (iconClass) per ux skill.');
      }

      if (currentFile.endsWith('.svelte') && /\{[^}]*\.(?:tenant_id|audit_log_id|job_id)\s*\}/.test(code) && !/(?:value=|key=|bind:|===|!==|\?\.|find\()/.test(code)) {
        addFinding('MEDIUM', 'internal-id-in-ui', currentFile, lineNo, 'Possible raw internal ID rendered in UI; display name/slug instead.');
      }

      if (currentFile.endsWith('.svelte') && /:\s*#[0-9a-fA-F]{3,6}\b/.test(code) && !/var\(--t-/.test(code) && !/^\s*--t-/.test(code)) {
        addFinding('MEDIUM', 'hardcoded-hex-color', currentFile, lineNo, 'Hardcoded hex color without --t-* CSS token fallback.');
      }

      // S1: {#each ...} keyed by text/message/template/self (skip inline literal arrays).
      if (!isComment && currentFile.endsWith('.svelte') && /\{#each\s/.test(code) && !/\{#each\s*\[/.test(code)) {
        if (/\{#each\s[^}]*?\(\s*(?:[\w.]+\.)?(?:label|text|message|title|line|msg|words|reason)\s*\)\}|\{#each\s[^}]*?\(\s*`[^`]*`\s*\)\}|\{#each\s+[^}]*?\bas\s+(\w+)(?:,\s*\w+)?\s*\(\s*\1\s*\)\}/.test(code)) {
          addFinding('HIGH', 'each-text-key', currentFile, lineNo, '`{#each}` keyed by text/message/template string crashes on duplicates; use a stable record ID or index `(i)`.');
        }
      }

      // S2: Ad-hoc comma-to-dot replacement ("1,000" -> 1).
      if (!isComment && /\.replace\(\s*['"],['"]\s*,\s*['"]\.['"]\s*\)/.test(code)) {
        addFinding('HIGH', 'comma-decimal', currentFile, lineNo, 'Ad-hoc `.replace(",", ".")` turns `"1,000"` into `1`; use a single locale-aware parser in `$lib`.');
      }

      // S9: Silent catch / swallowed promise rejection.
      if (!isComment && !/\.(?:test|spec)\.ts$/.test(currentFile) && /\bcatch\s*(?:\(\s*\w*\s*\))?\s*\{\s*(?:\/\/[^\n]*\s*|\/\*.*?\*\/\s*)?\}|\.catch\(\s*\(\s*\w*\s*\)\s*=>\s*(?:\{\s*\}|null|undefined|\[\]|\(\{\}\))\s*\)/.test(code)) {
        addFinding('MEDIUM', 'silent-catch', currentFile, lineNo, 'Silent `catch` swallows errors; handle/report the error or document why with `// allow silent-catch: <reason>`.');
      }

      // S11: Raw internal database ID rendered with `#`.
      if (!isComment && currentFile.endsWith('.svelte') && /#\{\s*[\w.?]*(?:_id|Id)\s*\}/.test(code)) {
        addFinding('MEDIUM', 'raw-number', currentFile, lineNo, 'Raw database ID (`#{..._id}`) shown in UI; display a human-readable code or name instead.');
      }

      // S16: Browser-locale decimal `<input type="number" step="any">`.
      if (!isComment && currentFile.endsWith('.svelte') && /<input\b[^>]*type=["']number["'][^>]*step=["']any["']|<input\b[^>]*step=["']any["'][^>]*type=["']number["']/.test(code)) {
        addFinding('HIGH', 'typed-number', currentFile, lineNo, '`<input type="number" step="any">` follows browser locale, not app locale; use `inputmode="decimal"` with the shared decimal parser.');
      }

      // S17: Plain Set/Map inside Svelte 5 $state().
      if (!isComment && /\$state\s*\(\s*new\s+(?:Set|Map)\b/.test(code)) {
        addFinding('MEDIUM', 'plain-set-in-state', currentFile, lineNo, 'Plain `Set`/`Map` in `$state()` is not deeply reactive; use `SvelteSet`/`SvelteMap` from `svelte/reactivity`.');
      }
    }

    // --- Backend test checks ---
    if (currentFile.startsWith('backend/tests/') && currentFile.endsWith('.rs')) {
      const isComment = /^\s*\/\//.test(code);
      if (!isComment && /\bassert!\s*\(\s*true\s*(?:,|\))/.test(code)) {
        addFinding('HIGH', 'stub-test-assert-true', currentFile, lineNo, 'Stubbed `assert!(true)` test found; assert real status/state/side-effects instead.');
      }
      if (!isComment && /\bis_client_error\s*\(\s*\)/.test(code)) {
        addFinding('MEDIUM', 'test-any-refusal', currentFile, lineNo, 'Test asserts generic `is_client_error()` (any 4xx); assert the exact status code (and error code if any).');
      }
      if (!isComment && /\bassert_ne!\s*\(\s*\w+\[\s*"[^"]+"\s*\]|\bassert!\s*\(\s*\w+(?:\[\s*"[^"]+"\s*\])+\s*!=/.test(code)) {
        addFinding('MEDIUM', 'test-field-not-there', currentFile, lineNo, 'Negative assertion on JSON field passes if the field is missing; assert expected value or existence first.');
      }
    }

    // --- Migration checks ---
    if (currentFile.startsWith('migrations/down/') && currentFile.endsWith('.sql')) {
      const isComment = /^\s*--/.test(code);
      if (!isComment && /\b(?:DELETE\s+FROM|DROP\s+COLUMN)\b/i.test(code)) {
        const sqlLines = readTargetFile(currentFile).split(/\r?\n/);
        const above = sqlLines.slice(Math.max(0, lineNo - 6), lineNo).join('\n');
        if (!/--\s*Loses:/i.test(above)) {
          addFinding('HIGH', 'down-deletes', currentFile, lineNo, 'Rollback migration deletes rows or drops a column without a `-- Loses: <what>` comment above it.');
        }
      }
    }

    if (currentFile.startsWith('migrations/up/') && currentFile.endsWith('.sql')) {
      if (/INSERT\s+INTO\s+(?:public\.)?(?:modules|role_permissions)\b/i.test(code)) {
        const sqlText = readTargetFile(currentFile);
        const lines = sqlText.split(/\r?\n/);
        const stmtWindow = lines.slice(Math.max(0, lineNo - 1), Math.min(lines.length, lineNo + 12)).join(' ');
        if (!/ON\s+CONFLICT/i.test(stmtWindow)) {
          addFinding('LOW', 'migration-seed-no-conflict', currentFile, lineNo, 'Migration INSERT into modules/role_permissions without `ON CONFLICT`; re-applying may fail.');
        }
      }
    }
  } else if (!rawLine.startsWith('-')) {
    currentNewLine++;
  }
}

// --- File-level checks on changed files ---
for (const f of changedFiles) {
  // S13: Pool query inside an open transaction in modified Rust files.
  if (f.startsWith('backend/src/') && f.endsWith('.rs') && !isRustTestFile(f) && addedLinesByFile.has(f)) {
    checkPoolInTransaction(f, addedLinesByFile.get(f));
  }

  // S18: Success message set, then `await`, then form field cleared (loses fast user input).
  if (f.startsWith('frontend/src/') && f.endsWith('.svelte') && addedLinesByFile.has(f)) {
    const added = addedLinesByFile.get(f);
    const fullLines = readTargetFile(f).split(/\r?\n/);
    for (const { lineNo, code } of added) {
      if (/\b(?:success|saved|toast\.success|statusMsg)\b/.test(code) && /(?:=|call|\()/.test(code) && !/['"]\s*['"]|null|false/.test(code)) {
        const after = fullLines.slice(lineNo, Math.min(fullLines.length, lineNo + 12)).join('\n');
        if (/\bawait\b[\s\S]*?(?:=\s*['"]\s*['"]|=\s*null\b)/.test(after)) {
          addFinding('MEDIUM', 'saved-before-ready', f, lineNo, 'Success message appears before an `await` that clears fields; clear fields first so input typed in between is not lost.');
        }
      }
    }
  }

  // Duplicate initial fetch: onMount(load) + $effect calling load().
  if (f.startsWith('frontend/src/') && f.endsWith('.svelte') && addedLinesByFile.has(f)) {
    const text = readTargetFile(f);
    const hasOnMountLoad = /onMount\s*\(\s*(?:load\b|\(\s*\)\s*=>\s*\{[^}]*\bload\s*\()/.test(text);
    const hasEffectLoad = /\$effect\s*\(\s*\(\s*\)\s*=>\s*\{[\s\S]{0,400}?\bload\s*\(/.test(text);
    if (hasOnMountLoad && hasEffectLoad) {
      addFinding('LOW', 'duplicate-mount-load', f, 0, 'Both `onMount` and `$effect` call `load()`; this often double-fetches on initial mount.');
    }

    // Client-side filter on page-1 listAuditLogs().
    if (/listAuditLogs\s*\([^)]*\)[\s\S]{0,250}?\.filter\s*\(/.test(text)) {
      addFinding('MEDIUM', 'client-side-audit-filter', f, 0, 'Client-side `.filter()` on `listAuditLogs()`; use server-side resource/resource_id params instead.');
    }
  }

  // Missing paired down migration.
  if (f.startsWith('migrations/up/') && f.endsWith('.sql') && (baseRef || existsSync(f))) {
    const down = f.replace('migrations/up/', 'migrations/down/');
    const downExists = baseRef ? git(`git cat-file -e ${headRef}:"${down}" && echo yes`) === 'yes' : existsSync(down);
    if (!downExists) {
      addFinding('HIGH', 'missing-down-migration', f, 0, `Missing paired rollback migration: ${down}`);
    }
  }
}

// Collapse committed Playwright .webm videos into a single summary finding.
const trackedVideos = changedFiles.filter((f) => f.endsWith('.webm') && /(?:test-results|playwright-report)\//.test(f));
if (trackedVideos.length > 0) {
  addFinding('LOW', 'tracked-video-evidence', trackedVideos[0], 0, `${trackedVideos.length} Playwright \`.webm\` video(s) committed to git; use \`video: "retain-on-failure"\` and keep JUnit XML.`);
}

// --- Cross-file invariant checks ---
const backendRouteChanged = changedFiles.some((f) => f.startsWith('backend/src/modules/'));
const openApiChanged = changedFiles.includes('frontend/openapi.json') || changedFiles.includes('frontend/src/lib/api/schema.d.ts');
if (backendRouteChanged && !openApiChanged) {
  addFinding('MEDIUM', 'openapi-sync', 'frontend/openapi.json', 0, 'Backend module files changed without regenerating OpenAPI client (`npm run gen:api`).');
}

// --- Additional checks: migration missing FKs & OQ test-name mismatches ---
for (const f of changedFiles) {
  if (f.startsWith('migrations/up/') && f.endsWith('.sql')) {
    const sql = readTargetFile(f);
    if (!sql) continue;
    const createRe = /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?(?:public\.)?([a-z_][a-z0-9_]*)\s*\(([\s\S]*?)\)\s*;/gi;
    let m;
    while ((m = createRe.exec(sql)) !== null) {
      const table = m[1].toLowerCase();
      const singular = table.endsWith('s') ? table.slice(0, -1) : table;
      const body = m[2];
      // Collect columns covered by table-level FOREIGN KEY (...) constraints.
      const fkCols = new Set();
      const fkRe = /FOREIGN\s+KEY\s*\(\s*([a-z_][a-z0-9_]*)\s*\)/gi;
      let fm;
      while ((fm = fkRe.exec(body)) !== null) fkCols.add(fm[1].toLowerCase());
      for (const raw of body.split(/,(?![^(]*\))/)) {
        const line = raw.replace(/--.*$/gm, '').trim();
        if (!line || /^(?:PRIMARY|FOREIGN|UNIQUE|CHECK|CONSTRAINT)\b/i.test(line)) continue;
        const colM = /^([a-z_][a-z0-9_]*_id)\s+(?:BIGINT|INTEGER|INT|SERIAL|BIGSERIAL|TEXT|UUID)\b/i.exec(line);
        if (!colM) continue;
        const col = colM[1].toLowerCase();
        if (col === 'tenant_id' || col === 'created_by' || col === 'modified_by' || col === `${singular}_id` || col === `${table}_id`) continue;
        if (/PRIMARY\s+KEY|REFERENCES\b/i.test(line) || fkCols.has(col)) continue;
        addFinding('MEDIUM', 'migration-missing-fk', f, 0, `Column \`${table}.${col}\` looks like a foreign key but has no \`REFERENCES\` constraint.`);
      }
    }

    // S15: Append-only table trigger guarding UPDATE/DELETE without TRUNCATE protection.
    const trigRe = /CREATE\s+TRIGGER\s+\w+\s+BEFORE\s+(?:UPDATE|DELETE)[^;]*?\bON\s+(?:public\.)?([a-z_][a-z0-9_]*)/gi;
    const guardedTables = new Set();
    let trM;
    while ((trM = trigRe.exec(sql)) !== null) guardedTables.add(trM[1].toLowerCase());
    for (const tbl of guardedTables) {
      const hasTruncate = new RegExp(`CREATE\\s+TRIGGER\\s+\\w+\\s+BEFORE\\s+(?:[^;]*\\bOR\\s+)?TRUNCATE\\b[^;]*?\\bON\\s+(?:public\\.)?${tbl}\\b`, 'i').test(sql);
      if (!hasTruncate) {
        addFinding('MEDIUM', 'append-only-truncate', f, 0, `Table \`${tbl}\` has an UPDATE/DELETE guard trigger but no \`BEFORE TRUNCATE\` guard trigger.`);
      }
    }
  }
}

if (changedFiles.includes('scripts/run-full-suite.mjs')) {
  const suiteSrc = readTargetFile('scripts/run-full-suite.mjs');
  const oqMatch = /OQ_DEFINITIONS\s*=\s*\[([\s\S]*?)\n\];/.exec(suiteSrc);
  if (oqMatch) {
    const testSrc = readTargetFile('backend/tests/integration_tests.rs');
    const definedFns = new Set([...testSrc.matchAll(/\bfn\s+([a-zA-Z0-9_]+)\s*\(/g)].map((x) => x[1]));
    if (definedFns.size > 0) {
      const testListRe = /tests\s*:\s*\[([\s\S]*?)\]/g;
      let tm;
      while ((tm = testListRe.exec(oqMatch[1])) !== null) {
        const nameRe = /['"]([a-zA-Z0-9_]+)['"]/g;
        let nm;
        while ((nm = nameRe.exec(tm[1])) !== null) {
          const fnName = nm[1];
          if (!definedFns.has(fnName)) {
            addFinding('HIGH', 'oq-test-name-mismatch', 'scripts/run-full-suite.mjs', 0, `OQ test \`${fnName}\` not found as \`fn ${fnName}\` in backend/tests/integration_tests.rs.`);
          }
        }
      }
    }
  }
}

// --- Module-level backend invariants (new/modified module files) ---
for (const f of changedFiles) {
  if (!f.startsWith('backend/src/modules/') || !f.endsWith('.rs') || !addedLinesByFile.has(f)) continue;
  const src = readTargetFile(f);
  if (!src) continue;

  // safe_delete model with create/update audit hooks but no after_delete hook.
  if (
    /safe_delete\s*\(/.test(src) &&
    /(?:after_create|after_update)\s*\(/.test(src) &&
    !/after_delete\s*\(/.test(src)
  ) {
    addFinding('HIGH', 'missing-after-delete-audit', f, 0, '`safe_delete` model registers `after_create`/`after_update` hooks without `after_delete`; deletes/revokes will not be audited.');
  }

  // Custom PATCH handler with RBAC/validation alongside generated dbmr router (PUT/bulk bypass risk).
  if (
    /\.patch\s*\(/.test(src) &&
    /create_model_router_with\s*\(/.test(src) &&
    !/disable_update|read_only|without_update/.test(src)
  ) {
    addFinding('MEDIUM', 'put-bulk-bypasses-custom-patch', f, 0, 'Module mounts a custom `.patch()` handler alongside `create_model_router_with()`; ensure generated `PUT`/bulk update cannot bypass its guards.');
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
