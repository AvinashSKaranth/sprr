#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { withTestDatabase } from './test-database.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const frontend = fileURLToPath(new URL('../frontend/', import.meta.url));
const args = process.argv.slice(2);
const sqlite = args.includes('--sqlite');
const e2e = args.includes('--e2e');
const testArgs = args.filter(arg => arg !== '--sqlite' && arg !== '--e2e');

function run(env) {
  if (!e2e) {
    return spawnSync('cargo', ['test', '--manifest-path', 'backend/Cargo.toml', '--', '--test-threads=1', ...testArgs], {
      cwd: root, env, stdio: 'inherit',
    });
  }

  const requireFrontend = createRequire(new URL('../frontend/package.json', import.meta.url));
  const playwright = requireFrontend.resolve('@playwright/test/cli');
  const storage = mkdtempSync(join(tmpdir(), 'sprr-e2e-'));
  try {
    return spawnSync(process.execPath, [playwright, 'test', ...testArgs], {
      cwd: frontend,
      env: { ...env, SPRR_E2E: '1', STORAGE_DIR: storage },
      stdio: 'inherit',
    });
  } finally {
    rmSync(storage, { recursive: true, force: true });
  }
}

try {
  const result = await withTestDatabase(sqlite, run);
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
