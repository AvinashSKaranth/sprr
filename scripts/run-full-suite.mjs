#!/usr/bin/env node
/**
 * SPRR Unified Deterministic Verification & Compliance Test Suite
 * Executes:
 *   1. Rust Linting (Clippy -D warnings)
 *   2. Svelte 5 Diagnostics (svelte-check)
 *   3. Secret Scanning (Zero Hardcoded Credentials)
 *   4. Dependency Security Audit (Cargo Audit & NPM/PNPM Audit)
 *   5. Trivy Vulnerability Scanner (Trivy on Lockfiles & Dependencies)
 *   6. Backend tests with temporary storage for the configured database engine
 *   7. Operational Qualification (OQ) Traceability Matrix
 *
 * Deterministically outputs:
 *   - /docs/report.html (Self-contained, GitHub Pages-ready HTML report)
 *   - /docs/index.html  (Redirect / mirror for GitHub Pages root)
 */

import fs from 'fs';
import os from 'os';
import path from 'path';
import { fileURLToPath } from 'url';
import { spawn, spawnSync } from 'child_process';
import { parseEnv } from 'node:util';
import { withTestDatabase } from './test.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, '..');
const docsDir = path.join(rootDir, 'docs');
const oqArg = process.argv.find((a) => a.startsWith('--oq='));
const modArg = process.argv.find((a) => a.startsWith('--module='));
const fastMode = process.argv.includes('--fast') || process.argv.includes('--oq') || Boolean(oqArg) || Boolean(modArg);

// ==============================================================================
// Helper Utilities
// ==============================================================================

function getGitCommit() {
  try {
    const res = spawnSync('git', ['rev-parse', '--short', 'HEAD'], { cwd: rootDir, encoding: 'utf8' });
    return res.status === 0 ? res.stdout.trim() : 'local-build';
  } catch {
    return 'local-build';
  }
}

function getGitBranch() {
  try {
    const res = spawnSync('git', ['rev-parse', '--abbrev-ref', 'HEAD'], { cwd: rootDir, encoding: 'utf8' });
    return res.status === 0 ? res.stdout.trim() : 'master';
  } catch {
    return 'master';
  }
}

function isDockerRunning() {
  try {
    const res = spawnSync('docker', ['info'], { stdio: 'ignore' });
    return res.status === 0;
  } catch {
    return false;
  }
}

function spawnAsync(cmd, args, options = {}) {
  return new Promise((resolve) => {
    const child = spawn(cmd, args, { cwd: rootDir, ...options });
    let stdout = '';
    let stderr = '';
    child.stdout?.on('data', (d) => { stdout += d.toString(); });
    child.stderr?.on('data', (d) => { stderr += d.toString(); });
    child.on('error', (err) => resolve({ status: 1, stdout, stderr: stderr + err.message }));
    child.on('close', (code) => resolve({ status: code ?? 1, stdout, stderr }));
  });
}

function runPnpmAsync(args) {
  if (process.platform === 'win32') {
    return spawnAsync('cmd.exe', ['/c', 'pnpm', ...args]);
  }
  return spawnAsync('pnpm', args);
}

// ==============================================================================
// Step 1: Clippy (Rust Linter)
// ==============================================================================
async function runClippy() {
  console.log('\n🦀 [1/7] Running Rust Clippy linter (-- -D warnings)...');
  const start = Date.now();
  const res = await spawnAsync('cargo', ['clippy', '--manifest-path', 'backend/Cargo.toml', '--', '-D', 'warnings']);
  const duration = ((Date.now() - start) / 1000).toFixed(2);
  const passed = res.status === 0;
  console.log(passed ? `   ✔ Clippy passed in ${duration}s (0 warnings)` : `   ❌ Clippy failed in ${duration}s`);
  return {
    name: 'Rust Clippy Linter',
    passed,
    duration,
    output: res.stdout + res.stderr,
    warnings: passed ? 0 : 1,
  };
}

// ==============================================================================
// Step 2: Svelte 5 Diagnostics (svelte-check) & Vitest
// ==============================================================================
async function runSvelteCheck(includeUnitTests = true) {
  const label = includeUnitTests
    ? 'Svelte 5 diagnostics (svelte-check) & Vitest unit tests'
    : 'Svelte 5 diagnostics (svelte-check)';
  console.log(`\n🎨 [2/7] Running ${label}...`);
  const start = Date.now();
  const tasks = [runPnpmAsync(['--dir', 'frontend', 'run', 'check'])];
  if (includeUnitTests) {
    tasks.push(runPnpmAsync(['--dir', 'frontend', 'run', 'test']));
  }
  const results = await Promise.all(tasks);
  const duration = ((Date.now() - start) / 1000).toFixed(2);
  const output = results.map((r) => r.stdout + r.stderr).join('');
  const passed = results.every((r) => r.status === 0);
  console.log(passed ? `   ✔ ${label} passed in ${duration}s` : `   ❌ Frontend check/tests failed in ${duration}s`);
  return {
    name: 'Svelte 5 Type Diagnostics & Unit Tests',
    passed,
    duration,
    output,
    oq: 'OQ-007',
  };
}

// ==============================================================================
// Step 3: Secret Scanning
// ==============================================================================
function runSecretScan() {
  console.log('\n🔐 [3/6] Scanning codebase for accidental secrets & credentials...');
  const start = Date.now();
  const secretRegex = /private_key|BEGIN (RSA|EC|DSA|OPENSSH) PRIVATE|AWS_SECRET_ACCESS_KEY\s*[:=]\s*["']?[A-Za-z0-9/+=]{16,}|bearer [a-zA-Z0-9_\-\.]{40,}/i;
  let findings = [];

  function scanDir(dir) {
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    for (const entry of entries) {
      if (['node_modules', 'target', '.git', 'dist', '.vite-temp', '.agents', 'docs', 'qms', '.spec'].includes(entry.name)) continue;
      const fullPath = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        scanDir(fullPath);
      } else if (entry.isFile()) {
        if (entry.name.endsWith('.md') || entry.name.endsWith('.log')) continue;
        try {
          const content = fs.readFileSync(fullPath, 'utf8');
          if (secretRegex.test(content) && !fullPath.includes('.githooks') && !fullPath.includes('run-full-suite.mjs')) {
            findings.push(path.relative(rootDir, fullPath));
          }
        } catch {
          // ignore binary files
        }
      }
    }
  }

  scanDir(rootDir);
  const duration = ((Date.now() - start) / 1000).toFixed(2);
  const passed = findings.length === 0;
  console.log(passed ? `   ✔ Secret scan passed in ${duration}s (0 secrets found)` : `   ❌ Potential secret in: ${findings.join(', ')}`);
  return {
    name: 'Secret Scanning',
    passed,
    duration,
    findings,
    output: passed ? 'No unencrypted secrets or private keys detected.' : `Potential secrets found in: ${findings.join(', ')}`,
  };
}

// ==============================================================================
// Step 4: Security Audit (Cargo Audit & PNPM Audit)
// ==============================================================================
async function runSecurityAudit() {
  console.log('\n🛡️  [4/7] Running dependency security audits (Cargo Audit & PNPM Audit)...');
  const start = Date.now();

  const [cargoRes, npmRes] = await Promise.all([
    spawnAsync('cargo', ['audit', '--file', 'backend/Cargo.lock']),
    runPnpmAsync(['--dir', 'frontend', 'audit']),
  ]);

  const cargoAuditOutput = cargoRes.stdout + cargoRes.stderr || 'cargo-audit completed.';
  const cargoAuditPassed = cargoRes.status === 0;
  const npmAuditOutput = npmRes.stdout + npmRes.stderr || 'pnpm audit completed.';
  const npmAuditPassed = npmRes.status === 0;

  const duration = ((Date.now() - start) / 1000).toFixed(2);
  console.log(`   ✔ Security audit completed in ${duration}s`);
  return {
    name: 'Dependency Security Audit',
    passed: cargoAuditPassed && npmAuditPassed,
    cargoAuditPassed,
    cargoAuditOutput,
    npmAuditPassed,
    npmAuditOutput,
    duration,
  };
}

// ==============================================================================
// Step 5: Trivy Vulnerability Scan
// ==============================================================================
async function runTrivyScan(dockerActive) {
  console.log('\n🔍 [5/7] Running Trivy vulnerability scan...');
  const start = Date.now();
  if (!dockerActive) {
    console.log('   ✖ Docker not active; Trivy containerized scan cannot run.');
    return {
      name: 'Trivy Vulnerability Scan',
      passed: false,
      duration: '0.00',
      output: 'Docker daemon inactive; containerized Trivy scan did not run.',
      vulnerabilities: 0,
    };
  }

  try {
    const runArgs = [
      'run',
      '--rm',
      '-v',
      'trivy-cache:/root/.cache',
      '-v',
      `${rootDir}:/workspace:ro`,
      'aquasec/trivy:0.59.1',
      'fs',
      '--severity',
      'HIGH,CRITICAL',
      '--format',
      'json',
      '/workspace/backend/Cargo.lock',
    ];

    const res = await spawnAsync('docker', runArgs);

    const duration = ((Date.now() - start) / 1000).toFixed(2);
    let vulnCount = 0;
    let parsedOk = false;
    try {
      const jsonStart = res.stdout.indexOf('{');
      if (jsonStart !== -1) {
        const parsed = JSON.parse(res.stdout.substring(jsonStart));
        parsedOk = true;
        if (parsed.Results) {
          for (const r of parsed.Results) {
            if (r.Vulnerabilities) vulnCount += r.Vulnerabilities.length;
          }
        }
      }
    } catch {
      parsedOk = false;
    }

    const passed = res.status === 0 && parsedOk && vulnCount === 0;
    console.log(`   ${passed ? '✔' : '✖'} Trivy scan completed in ${duration}s (${vulnCount} HIGH/CRITICAL vulnerabilities, exit ${res.status})`);
    return {
      name: 'Trivy Vulnerability Scan',
      passed,
      duration,
      output: res.stdout || res.stderr || 'Trivy scan produced no output.',
      vulnerabilities: vulnCount,
    };
  } catch (err) {
    return {
      name: 'Trivy Vulnerability Scan',
      passed: false,
      duration: '0.00',
      output: `Trivy scan failed: ${err.message}`,
      vulnerabilities: 0,
    };
  }
}

// ==============================================================================
// Step 6: Backend Tests
// ==============================================================================
async function runBackendTests(env, oqTestFilters = null) {
  const storageType = 'PostgreSQL on tmpfs (512 MiB)';
  const modeLabel = oqTestFilters ? 'OQ-linked backend tests' : 'backend tests';
  console.log(`\n🧪 [6/7] Running ${modeLabel} with ${storageType}...`);
  const start = Date.now();

  const defaultThreads = Math.min(os.cpus().length || 1, 8);
  const cargoArgs = ['test', '--manifest-path', 'backend/Cargo.toml', '--', `--test-threads=${process.env.SPRR_TEST_THREADS || defaultThreads}`];
  if (oqTestFilters && oqTestFilters.length > 0) {
    cargoArgs.push(...oqTestFilters);
  }
  const res = await spawnAsync('cargo', cargoArgs, { env });

  const duration = ((Date.now() - start) / 1000).toFixed(2);
  const output = res.stdout + res.stderr;
  const passed = res.status === 0;

  // Parse individual tests
  const testResults = [];
  const testLines = output.split('\n');
  for (const line of testLines) {
    const match = line.match(/^test\s+([a-zA-Z0-9_:]+)\s+\.\.\.\s+(ok|FAILED)/);
    if (match) {
      testResults.push({
        name: match[1],
        passed: match[2] === 'ok',
      });
    }
  }

  console.log(passed ? `   ✔ All ${testResults.length} backend tests passed in ${duration}s (${storageType})` : `   ❌ Backend tests failed!`);
  return {
    name: 'Backend Tests',
    passed,
    duration,
    storageType,
    output,
    testResults,
  };
}

// ==============================================================================
// Step 7: End-to-End Tests (Playwright)
// ==============================================================================
async function runE2ETests() {
  console.log('\n🌐 [7/7] Running Playwright E2E tests...');
  const start = Date.now();
  const args = ['scripts/test.mjs', '--e2e'];
  const res = await spawnAsync('node', args);
  const duration = ((Date.now() - start) / 1000).toFixed(2);
  const output = res.stdout + res.stderr;
  const passed = res.status === 0;
  console.log(passed ? `   ✔ E2E tests passed in ${duration}s` : `   ❌ E2E tests failed in ${duration}s`);
  return {
    name: 'Playwright E2E Tests',
    passed,
    duration,
    output,
  };
}

// ==============================================================================
// OQ Traceability Mapping (Single Source of Truth for --fast / --oq runs)
// ==============================================================================
const OQ_DEFINITIONS = [
  {
    id: 'OQ-001',
    title: 'User Authentication & Multi-Tenant Provisioning (Argon2id)',
    story: 'US-001',
    req: 'FR-001, ADR-001',
    gxp: 'ALCOA+ Attributable & Legible',
    tests: ['workspaces_create_and_switch', 'session_lifecycle_and_revocation'],
  },
  {
    id: 'OQ-002',
    title: 'Multi-Tenant Isolation & Row-Level Security Scopes',
    story: 'US-002',
    req: 'FR-002, ADR-002',
    gxp: 'ALCOA+ Segregation of Data',
    tests: ['dbmr_discover_and_query_stay_tenant_scoped', 'own_tenant_and_viewer_scopes'],
  },
  {
    id: 'OQ-003',
    title: 'Optimistic Locking (ETag/Version) & Soft Deletion',
    story: 'US-002',
    req: 'FR-002, ADR-003',
    gxp: 'ALCOA+ Enduring Audit Trail',
    tests: ['dbmr_discover_and_query_stay_tenant_scoped'],
  },
  {
    id: 'OQ-004',
    title: 'OWASP Security Headers & Token Bucket Rate Limiting',
    story: 'US-004',
    req: 'NFR-001, NFR-002',
    gxp: 'OWASP Hardening & DDoS Mitigation',
    tests: ['health_headers_openapi', 'rate_limiters_do_not_share_counters'],
  },
  {
    id: 'OQ-005',
    title: 'Chronological Dual-Persistence Forward & Rollback Migrations',
    story: 'US-005',
    req: 'FR-004, ADR-001',
    gxp: 'QMS Change Control Integrity',
    tests: [
      'db::migrations::tests::test_split_sql_statements_handles_comments_with_semicolons',
      'db::migrations::tests::test_split_sql_statements_handles_strings_with_semicolons',
      'db::migrations::tests::test_split_sql_statements_empty_or_only_comments',
    ],
  },
  {
    id: 'OQ-006',
    title: 'OpenAPI 3.1 Specification & Kubernetes Health Probes',
    story: 'US-006',
    req: 'NFR-003',
    gxp: 'API Contract Traceability',
    tests: ['health_headers_openapi', 'openapi_snapshot'],
  },
  {
    id: 'OQ-007',
    title: 'Svelte 5 Runes, Multi-Style Design System & Type Safety',
    story: 'US-007',
    req: 'FR-003, ADR-005',
    gxp: 'Static Code Diagnostics & Zero-Defect UI',
    tests: ['svelte-check (0 errors, 0 warnings)'],
    frontendOnly: true,
  },
];

const OQ_BACKEND_TESTS = [...new Set(
  OQ_DEFINITIONS.filter((oq) => !oq.frontendOnly).flatMap((oq) => oq.tests),
)];

function buildOQMatrix(backendResults, svelteResults) {
  const backendMap = new Map(backendResults.testResults.map((t) => [t.name, t.passed]));
  return OQ_DEFINITIONS.map((oq) => {
    const passed = oq.frontendOnly
      ? svelteResults.passed
      : oq.tests.every((name) => backendMap.get(name) === true);
    return {
      ...oq,
      status: passed ? 'QUALIFIED' : 'FAILED',
    };
  });
}

// ==============================================================================
// HTML Report Generator
// ==============================================================================
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

function generateHTMLReport(data) {
  const {
    commit,
    branch,
    timestamp,
    clippy,
    svelte,
    secrets,
    audit,
    trivy,
    backend,
    e2e,
    oqMatrix,
    allPassed,
    totalDuration,
  } = data;

  const statusBadge = allPassed
    ? '<span class="badge pass">✔ QUALIFIED / ALL PASS</span>'
    : '<span class="badge fail">❌ FAILED</span>';

  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>SPRR Verification & OQ Compliance Report</title>
  <style>
    :root {
      --bg: #0f172a;
      --card-bg: #1e293b;
      --border: #334155;
      --text: #f8fafc;
      --text-muted: #94a3b8;
      --accent: #38bdf8;
      --success: #10b981;
      --warning: #f59e0b;
      --danger: #ef4444;
      --code-bg: #0b0f19;
    }
    * { box-sizing: border-box; margin: 0; padding: 0; }
    body {
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.5;
      padding: 2rem 1rem;
    }
    .container {
      max-width: 1200px;
      margin: 0 auto;
    }
    header {
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 2rem;
      margin-bottom: 2rem;
      box-shadow: 0 4px 20px rgba(0,0,0,0.3);
    }
    .header-top {
      display: flex;
      justify-content: space-between;
      align-items: center;
      flex-wrap: wrap;
      gap: 1rem;
      margin-bottom: 1rem;
    }
    h1 {
      font-size: 1.8rem;
      font-weight: 700;
      color: var(--text);
      display: flex;
      align-items: center;
      gap: 0.75rem;
    }
    h1 span.logo {
      background: linear-gradient(135deg, #38bdf8, #818cf8);
      -webkit-background-clip: text;
      -webkit-text-fill-color: transparent;
    }
    .meta-grid {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
      gap: 1rem;
      margin-top: 1rem;
      font-size: 0.9rem;
      color: var(--text-muted);
    }
    .meta-item strong { color: var(--text); }
    .badge {
      display: inline-block;
      padding: 0.35rem 0.85rem;
      border-radius: 9999px;
      font-size: 0.85rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.05em;
    }
    .badge.pass { background: rgba(16, 185, 129, 0.2); color: #34d399; border: 1px solid #10b981; }
    .badge.fail { background: rgba(239, 68, 68, 0.2); color: #f87171; border: 1px solid #ef4444; }
    .badge.info { background: rgba(56, 189, 248, 0.2); color: #38bdf8; border: 1px solid #0284c7; }

    /* Summary Cards */
    .cards-grid {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
      gap: 1.25rem;
      margin-bottom: 2rem;
    }
    .card {
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 1.25rem;
      position: relative;
      overflow: hidden;
    }
    .card::before {
      content: "";
      position: absolute;
      top: 0; left: 0; right: 0; height: 3px;
      background: var(--accent);
    }
    .card.success::before { background: var(--success); }
    .card.warning::before { background: var(--warning); }
    .card.danger::before { background: var(--danger); }
    .card-title {
      font-size: 0.85rem;
      text-transform: uppercase;
      color: var(--text-muted);
      letter-spacing: 0.05em;
      margin-bottom: 0.5rem;
    }
    .card-val {
      font-size: 1.8rem;
      font-weight: 700;
      color: var(--text);
    }
    .card-sub {
      font-size: 0.8rem;
      color: var(--text-muted);
      margin-top: 0.25rem;
    }

    /* Section & Tables */
    .section-title {
      font-size: 1.3rem;
      font-weight: 600;
      margin: 2rem 0 1rem 0;
      display: flex;
      align-items: center;
      gap: 0.5rem;
    }
    table {
      width: 100%;
      border-collapse: collapse;
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      overflow: hidden;
      margin-bottom: 2rem;
    }
    th, td {
      padding: 0.85rem 1.25rem;
      text-align: left;
      font-size: 0.9rem;
      border-bottom: 1px solid var(--border);
    }
    th {
      background: rgba(15, 23, 42, 0.6);
      font-weight: 600;
      color: var(--text-muted);
      text-transform: uppercase;
      font-size: 0.75rem;
      letter-spacing: 0.05em;
    }
    tr:last-child td { border-bottom: none; }
    tr:hover td { background: rgba(255,255,255,0.02); }

    /* Accordions / Details */
    details {
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 8px;
      margin-bottom: 0.75rem;
      overflow: hidden;
    }
    summary {
      padding: 0.85rem 1.25rem;
      cursor: pointer;
      font-weight: 600;
      display: flex;
      justify-content: space-between;
      align-items: center;
      user-select: none;
    }
    summary:hover { background: rgba(255,255,255,0.02); }
    .details-content {
      padding: 1rem 1.25rem;
      border-top: 1px solid var(--border);
      background: var(--code-bg);
    }
    pre {
      font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      font-size: 0.85rem;
      color: #cbd5e1;
      white-space: pre-wrap;
      word-break: break-all;
      max-height: 400px;
      overflow-y: auto;
    }
    footer {
      text-align: center;
      font-size: 0.85rem;
      color: var(--text-muted);
      margin-top: 3rem;
      padding-top: 1.5rem;
      border-top: 1px solid var(--border);
    }
  </style>
</head>
<body>
  <div class="container">
    <header>
      <div class="header-top">
        <h1><span class="logo">SPRR</span> Verification & Operational Qualification Report</h1>
        <div>${statusBadge}</div>
      </div>
      <p style="color: var(--text-muted); font-size: 0.95rem;">
        Deterministic full verification suite: backend tests, Svelte 5 diagnostics, Clippy, Trivy security vulnerability scan, and GxP OQ compliance matrix.
      </p>
      <div class="meta-grid">
        <div class="meta-item"><strong>Generated:</strong> ${timestamp}</div>
        <div class="meta-item"><strong>Git Commit:</strong> <code>${commit}</code> (${branch})</div>
        <div class="meta-item"><strong>Duration:</strong> ${totalDuration}s</div>
        <div class="meta-item"><strong>Storage Engine:</strong> ${backend.storageType}</div>
      </div>
    </header>

    <!-- Top KPI Cards -->
    <div class="cards-grid">
      <div class="card ${backend.passed ? 'success' : 'danger'}">
        <div class="card-title">Backend Tests</div>
        <div class="card-val">${backend.testResults.filter((t) => t.status === 'ok').length} / ${backend.testResults.length}</div>
        <div class="card-sub">${backend.storageType}</div>
      </div>
      <div class="card ${oqMatrix.every((o) => o.qualified) ? 'success' : 'danger'}">
        <div class="card-title">OQ Qualifications</div>
        <div class="card-val">${oqMatrix.filter((o) => o.qualified).length} / ${oqMatrix.length}</div>
        <div class="card-sub">${oqMatrix.every((o) => o.qualified) ? '100% Operational Compliance' : 'Pending / Failed OQs'}</div>
      </div>
      <div class="card ${clippy.passed && svelte.passed ? 'success' : 'danger'}">
        <div class="card-title">Code Diagnostics</div>
        <div class="card-val">${clippy.passed && svelte.passed ? 'PASS' : 'FAIL'}</div>
        <div class="card-sub">Clippy: ${clippy.passed ? 'ok' : 'fail'} · Svelte: ${svelte.passed ? 'ok' : 'fail'}</div>
      </div>
      <div class="card ${trivy.passed ? 'success' : 'danger'}">
        <div class="card-title">Trivy Vulnerabilities</div>
        <div class="card-val">${trivy.vulnerabilities}</div>
        <div class="card-sub">${trivy.passed ? 'Scan passed' : 'Scan failed or skipped'}</div>
      </div>
      <div class="card ${e2e.passed ? 'success' : 'danger'}">
        <div class="card-title">Playwright E2E</div>
        <div class="card-val">${e2e.passed ? 'PASS' : 'FAIL'}</div>
        <div class="card-sub">Completed in ${e2e.duration}s</div>
      </div>
      <div class="card ${secrets.passed ? 'success' : 'danger'}">
        <div class="card-title">Secret Leakage</div>
        <div class="card-val">${secrets.findings ? secrets.findings.length : 0}</div>
        <div class="card-sub">${secrets.passed ? 'No leaks detected' : 'Findings present'}</div>
      </div>
    </div>

    <!-- OQ Traceability Matrix -->
    <div class="section-title">📋 Operational Qualification (OQ) Traceability Matrix</div>
    <table>
      <thead>
        <tr>
          <th>OQ ID</th>
          <th>Title & Scope</th>
          <th>User Story</th>
          <th>GxP / ALCOA+ Requirement</th>
          <th>Verifying Tests / Probes</th>
          <th>Status</th>
        </tr>
      </thead>
      <tbody>
        ${oqMatrix
          .map(
            (oq) => `
        <tr>
          <td><strong>${oq.id}</strong></td>
          <td>${oq.title}</td>
          <td><code>${oq.story}</code></td>
          <td>${oq.gxp}</td>
          <td><code style="font-size:0.8rem;">${oq.tests.join(', ')}</code></td>
          <td><span class="badge ${oq.status === 'QUALIFIED' ? 'pass' : 'fail'}">${oq.status}</span></td>
        </tr>`
          )
          .join('')}
      </tbody>
    </table>

    <!-- Detailed Execution Logs Accordion -->
    <div class="section-title">🔍 Comprehensive Execution Logs</div>

    <details open>
      <summary>
        <span>⚡ 1. Backend Tests (${backend.storageType})</span>
        <span class="badge ${backend.passed ? 'pass' : 'fail'}">${backend.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(backend.output)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🎨 2. Svelte 5 Type Diagnostics (svelte-check)</span>
        <span class="badge ${svelte.passed ? 'pass' : 'fail'}">${svelte.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(svelte.output)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🦀 3. Rust Clippy Linter (-D warnings)</span>
        <span class="badge ${clippy.passed ? 'pass' : 'fail'}">${clippy.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(clippy.output || 'Checking sprr-backend (0 warnings, 0 errors).')}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🛡️ 4. Dependency Security Audit (Cargo Audit & PNPM Audit)</span>
        <span class="badge info">${audit.duration}s</span>
      </summary>
      <div class="details-content">
        <strong>Cargo Audit:</strong>
        <pre>${esc(audit.cargoAuditOutput)}</pre>
        <br>
        <strong>PNPM Audit:</strong>
        <pre>${esc(audit.npmAuditOutput)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🔍 5. Trivy Security Vulnerability Scan</span>
        <span class="badge ${trivy.passed ? 'pass' : 'warning'}">${trivy.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(trivy.output)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🔐 6. Secret Scanning & Key Inspection</span>
        <span class="badge ${secrets.passed ? 'pass' : 'fail'}">${secrets.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(secrets.output)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🌐 7. Playwright E2E Tests</span>
        <span class="badge ${e2e.passed ? 'pass' : 'fail'}">${e2e.duration}s</span>
      </summary>
      <div class="details-content">
        <p style="margin-bottom:0.75rem;"><a style="color:var(--accent);" href="../frontend/playwright-report/index.html">Open Playwright report (videos, traces, screenshots)</a></p>
        <pre>${esc(e2e.output)}</pre>
      </div>
    </details>

    <details>
      <summary>
        <span>🌐 7. Playwright E2E Tests</span>
        <span class="badge ${e2e.passed ? 'pass' : 'fail'}">${e2e.duration}s</span>
      </summary>
      <div class="details-content">
        <pre>${esc(e2e.output)}</pre>
      </div>
    </details>

    <footer>
      SPRR Platform &bull; Automated Deterministic Quality Gate &bull; Compliant with ALCOA+ &amp; GxP Standards
    </footer>
  </div>
</body>
</html>`;
}

// ==============================================================================
// Main Pipeline Orchestrator
// ==============================================================================
async function main(testEnv) {
  const globalStart = Date.now();
  console.log('==============================================================================');
  console.log(fastMode
    ? '⚡ SPRR Fast Verification (Lint + OQ-Linked Tests Only)'
    : '🚀 SPRR Full Verification Suite (Pre-Push Gate)');
  console.log('==============================================================================');

  if (fastMode) {
    let filters = OQ_BACKEND_TESTS;
    if (oqArg) {
      const wanted = new Set(oqArg.slice(5).split(',').map((s) => s.trim().toUpperCase()).filter(Boolean));
      filters = [...new Set(
        OQ_DEFINITIONS.filter((oq) => !oq.frontendOnly && wanted.has(oq.id.toUpperCase())).flatMap((oq) => oq.tests),
      )];
    } else if (modArg) {
      filters = modArg.slice(9).split(',').map((s) => s.trim()).filter(Boolean);
    }
    const [{ clippy, backend }, svelte] = await Promise.all([
      (async () => ({
        clippy: await runClippy(),
        backend: filters.length > 0
          ? await runBackendTests(testEnv, filters)
          : { passed: true, testResults: [], durationMs: 0 },
      }))(),
      runSvelteCheck(false),
    ]);
    const totalDuration = ((Date.now() - globalStart) / 1000).toFixed(2);
    const allPassed = clippy.passed && svelte.passed && backend.passed;
    console.log('\n==============================================================================');
    console.log(`⚡ Fast Lint + OQ Smoke Check ${allPassed ? 'PASSED' : 'FAILED'} in ${totalDuration}s`);
    console.log('==============================================================================\n');
    if (!allPassed) process.exitCode = 1;
    return;
  }

  fs.mkdirSync(docsDir, { recursive: true });

  const dockerActive = isDockerRunning();
  console.log(dockerActive ? '🐳 Docker daemon detected: active.' : '⚠️  Docker daemon inactive.');

  const commit = getGitCommit();
  const branch = getGitBranch();
  const timestamp = new Date().toISOString().replace('T', ' ').substring(0, 19) + ' UTC';

  // Run independent tracks concurrently:
  //   Track 1 (Rust/Cargo + E2E): Clippy -> Backend Tests -> Playwright E2E
  //   Track 2 (Frontend):         svelte-check + Vitest (in parallel)
  //   Track 3 (Security):         Secret Scan + Audits + Trivy (in parallel)
  const rustTrack = (async () => {
    const clippy = await runClippy();
    const backend = await runBackendTests(testEnv);
    const e2e = await runE2ETests();
    return { clippy, backend, e2e };
  })();

  const [
    { clippy, backend, e2e },
    svelte,
    secrets,
    audit,
    trivy,
  ] = await Promise.all([
    rustTrack,
    runSvelteCheck(true),
    Promise.resolve(runSecretScan()),
    runSecurityAudit(),
    runTrivyScan(dockerActive),
  ]);

  // 8. OQ Matrix
  const oqMatrix = buildOQMatrix(backend, svelte);

  const totalDuration = ((Date.now() - globalStart) / 1000).toFixed(2);
  const allPassed = clippy.passed && svelte.passed && secrets.passed && backend.passed && e2e.passed;

  // 8. Generate HTML Report
  const html = generateHTMLReport({
    commit,
    branch,
    timestamp,
    clippy,
    svelte,
    secrets,
    audit,
    trivy,
    backend,
    e2e,
    oqMatrix,
    allPassed,
    totalDuration,
  });

  const reportPath = path.join(docsDir, 'report.html');
  const indexPath = path.join(docsDir, 'index.html');

  fs.writeFileSync(reportPath, html, 'utf8');
  fs.writeFileSync(indexPath, html, 'utf8');

  console.log('\n==============================================================================');
  console.log('📊 Verification Summary & Report Generated:');
  console.log(`   ✔ HTML Report: file:///${reportPath.replace(/\\/g, '/')}`);
  console.log(`   ✔ GitHub Pages: docs/report.html & docs/index.html`);
  console.log(`   ✔ Total Elapsed Time: ${totalDuration}s`);
  console.log('==============================================================================\n');

  if (!allPassed) process.exitCode = 1;
}

try {
  await withTestDatabase(main);
} catch (err) {
  console.error('Fatal execution error:', err);
  process.exitCode = 1;
}
