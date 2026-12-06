#!/usr/bin/env node
/**
 * Local dev orchestrator:
 * 1. Ensures the configured database is reachable (starts Compose postgres if needed)
 * 2. Prints the exact frontend & backend URLs/ports to test the app
 * 3. Starts backend (with file watch) and frontend concurrently
 */
import { existsSync, readFileSync } from 'node:fs';
import { createConnection } from 'node:net';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn, spawnSync } from 'node:child_process';
import { parseEnv } from 'node:util';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const envPath = resolve(root, '.env');
const fileEnv = existsSync(envPath) ? parseEnv(readFileSync(envPath, 'utf8')) : {};
const cfg = { ...fileEnv, ...process.env };

const dbType = (cfg.DATABASE_TYPE ?? 'postgres').toLowerCase();
const dbUrl = cfg.DATABASE_URL ?? 'postgres://postgres:postgrespassword@127.0.0.1:5432/sprr_db';
const backendPort = cfg.PORT ?? '3000';
const frontendPort = cfg.FRONTEND_PORT ?? '5173';

function isTcpPortOpen(host, port, timeoutMs = 1000) {
  return new Promise((res) => {
    const socket = createConnection({ host, port: Number(port) });
    const done = (ok) => {
      socket.destroy();
      res(ok);
    };
    socket.setTimeout(timeoutMs);
    socket.once('connect', () => done(true));
    socket.once('timeout', () => done(false));
    socket.once('error', () => done(false));
  });
}

async function ensureDatabase() {
  if (dbType !== 'postgres') {
    console.log(`[dev] Using ${dbType} database (${dbUrl}).`);
    return;
  }

  let host = '127.0.0.1';
  let port = '5432';
  try {
    const parsed = new URL(dbUrl);
    host = parsed.hostname || host;
    port = parsed.port || port;
  } catch {
    // Use defaults
  }

  if (await isTcpPortOpen(host, port)) {
    console.log(`[dev] PostgreSQL is already running on ${host}:${port}.`);
    return;
  }

  if (!['127.0.0.1', 'localhost'].includes(host)) {
    throw new Error(`PostgreSQL at ${host}:${port} is not reachable.`);
  }

  console.log(`[dev] PostgreSQL not running on ${host}:${port}; starting Docker Compose postgres...`);
  const up = spawnSync('docker', ['compose', 'up', '-d', '--wait', 'postgres'], {
    cwd: root,
    stdio: 'inherit',
  });
  if (up.status !== 0) {
    throw new Error('Failed to start local PostgreSQL via `docker compose up -d postgres`.');
  }
}

await ensureDatabase();

console.log('\n==============================================================');
console.log('  SPRR Dev Environment Ready');
console.log(`  App UI (Frontend):  http://localhost:${frontendPort}`);
console.log(`  API (Backend):      http://localhost:${backendPort}`);
console.log(`  OpenAPI Docs:       http://localhost:${backendPort}/docs`);
console.log('==============================================================\n');

const pnpmCmd = process.platform === 'win32' ? 'pnpm.cmd' : 'pnpm';
const child = spawn(
  pnpmCmd,
  [
    'exec',
    'concurrently',
    '-n',
    'backend,frontend',
    '-c',
    'yellow,cyan',
    'node scripts/dev-backend.mjs',
    `pnpm --dir frontend dev --port ${frontendPort} --strictPort`,
  ],
  { cwd: root, stdio: 'inherit' },
);

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, () => {
    child.kill(sig);
  });
}
child.on('exit', (code) => process.exit(code ?? 0));
