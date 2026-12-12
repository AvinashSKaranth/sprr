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

const dbUrl = cfg.DATABASE_URL ?? 'postgres://postgres:postgrespassword@127.0.0.1:5432/sprr_db';
const redisUrl = cfg.REDIS_URL ?? 'redis://:sprr-redis-change-me@127.0.0.1:6379';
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

async function ensureService(name, url, defaultHost, defaultPort, composeService) {
  let host = defaultHost;
  let port = defaultPort;
  try {
    const parsed = new URL(url);
    host = parsed.hostname || host;
    port = parsed.port || port;
  } catch {
    // Use defaults
  }

  if (await isTcpPortOpen(host, port)) {
    console.log(`[dev] ${name} is already running on ${host}:${port}.`);
    return;
  }

  if (!['127.0.0.1', 'localhost'].includes(host)) {
    throw new Error(`${name} at ${host}:${port} is not reachable.`);
  }

  console.log(`[dev] ${name} not running on ${host}:${port}; starting Docker Compose ${composeService}...`);
  const up = spawnSync('docker', ['compose', 'up', '-d', '--wait', composeService], {
    cwd: root,
    stdio: 'inherit',
  });
  if (up.status !== 0) {
    throw new Error(`Failed to start local ${name} via \`docker compose up -d ${composeService}\`.`);
  }
}

await ensureService('PostgreSQL', dbUrl, '127.0.0.1', '5432', 'postgres');
await ensureService('Redis', redisUrl, '127.0.0.1', '6379', 'redis');

// PUBLIC_BASE_URL doubles as the demo URL when a public hostname is configured
// in .env (see SPRR_DEV_HOST / SPRR_ALLOWED_HOSTS there); otherwise localhost.
const appUrl = cfg.PUBLIC_BASE_URL && !cfg.PUBLIC_BASE_URL.endsWith('/')
  ? cfg.PUBLIC_BASE_URL
  : `http://localhost:${frontendPort}`;

console.log('\n==============================================================');
console.log('  SPRR Dev Environment Ready');
console.log(`  App UI (Frontend):  ${appUrl}`);
console.log(`  API (Backend):      http://localhost:${backendPort}`);
console.log(`  OpenAPI Docs:       http://localhost:${backendPort}/docs`);
console.log('==============================================================\n');

const concurrentlyBin = resolve(root, 'node_modules/concurrently/dist/bin/concurrently.js');
// Forward demo-exposure settings from .env to the Vite child (vite.config.ts
// reads SPRR_DEV_HOST / SPRR_ALLOWED_HOSTS). Unset in .env = localhost only.
const childEnv = { ...process.env };
for (const key of ['SPRR_DEV_HOST', 'SPRR_ALLOWED_HOSTS', 'SPRR_HMR_HOST']) {
  if (cfg[key]) childEnv[key] = cfg[key];
}
const child = spawn(
  process.execPath,
  [
    concurrentlyBin,
    '-n',
    'backend,frontend',
    '-c',
    'yellow,cyan',
    'node scripts/dev-backend.mjs',
    `pnpm --dir frontend dev --port ${frontendPort} --strictPort`,
  ],
  { cwd: root, stdio: 'inherit', env: childEnv },
);

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, () => {
    child.kill(sig);
  });
}
child.on('exit', (code) => process.exit(code ?? 0));
