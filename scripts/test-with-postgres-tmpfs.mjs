#!/usr/bin/env node
/**
 * SPRR Ephemeral PostgreSQL on tmpfs Test Runner (Cross-Platform)
 * Mounts PostgreSQL /var/lib/postgresql/data on tmpfs (RAM) with fsync=off.
 * Zero disk persistence, zero I/O contention, ultra-fast test execution.
 */

import { execSync, spawn, spawnSync } from 'child_process';

const CONTAINER_NAME = 'sprr-postgres-test';
const TEST_PORT = '5433';
const POSTGRES_DB = 'sprr_test';
const POSTGRES_USER = 'postgres';
const POSTGRES_PASSWORD = 'postgrespassword';

function isDockerRunning() {
  try {
    const res = spawnSync('docker', ['info'], { stdio: 'ignore' });
    return res.status === 0;
  } catch {
    return false;
  }
}

function stopContainer() {
  try {
    spawnSync('docker', ['rm', '-f', CONTAINER_NAME], { stdio: 'ignore' });
  } catch {
    // Ignore error
  }
}

async function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitForPostgres(maxAttempts = 30) {
  for (let i = 0; i < maxAttempts; i++) {
    const res = spawnSync(
      'docker',
      ['exec', CONTAINER_NAME, 'pg_isready', '-U', POSTGRES_USER, '-d', POSTGRES_DB],
      { stdio: 'ignore' }
    );
    if (res.status === 0) {
      return true;
    }
    await sleep(500);
  }
  return false;
}

async function main() {
  const args = process.argv.slice(2);
  const strict = process.env.STRICT_POSTGRES === '1' || process.env.REQUIRE_POSTGRES === '1';

  if (!isDockerRunning()) {
    if (strict) {
      console.error('❌ [Postgres tmpfs] Docker daemon is not running and STRICT_POSTGRES=1 is set.');
      process.exit(1);
    }
    console.log('⚠️  [Postgres tmpfs] Docker daemon not reachable; falling back to in-memory SQLite store.');
    const cargo = spawnSync('cargo', ['test', '--manifest-path', 'backend/Cargo.toml', ...args], {
      stdio: 'inherit',
    });
    process.exit(cargo.status ?? 0);
  }

  console.log('⚡ [Postgres tmpfs] Launching ephemeral PostgreSQL on tmpfs (RAM, size=512m)...');
  stopContainer();

  const runArgs = [
    'run',
    '-d',
    '--rm',
    '--name',
    CONTAINER_NAME,
    '--tmpfs',
    '/var/lib/postgresql/data:rw,noexec,nosuid,size=512m',
    '-e',
    `POSTGRES_USER=${POSTGRES_USER}`,
    '-e',
    `POSTGRES_PASSWORD=${POSTGRES_PASSWORD}`,
    '-e',
    `POSTGRES_DB=${POSTGRES_DB}`,
    '-p',
    `${TEST_PORT}:5432`,
    'postgres:16-alpine',
    'postgres',
    '-c',
    'fsync=off',
    '-c',
    'synchronous_commit=off',
    '-c',
    'full_page_writes=off',
  ];

  const dockerRun = spawnSync('docker', runArgs, { stdio: 'ignore' });
  if (dockerRun.status !== 0) {
    console.error('❌ [Postgres tmpfs] Failed to start Docker container.');
    process.exit(1);
  }

  // Register cleanup handlers
  process.on('SIGINT', () => {
    stopContainer();
    process.exit(130);
  });
  process.on('SIGTERM', () => {
    stopContainer();
    process.exit(143);
  });

  console.log('⏳ [Postgres tmpfs] Waiting for in-memory PostgreSQL to be ready...');
  const ready = await waitForPostgres();
  if (!ready) {
    console.error('❌ [Postgres tmpfs] Database did not become ready in time.');
    stopContainer();
    process.exit(1);
  }

  console.log(`✔ [Postgres tmpfs] Database ready on port ${TEST_PORT} (in-memory tmpfs).`);
  console.log('🧪 Running backend test suite against PostgreSQL on tmpfs...');

  const env = {
    ...process.env,
    DATABASE_TYPE: 'postgres',
    DATABASE_URL: `postgres://${POSTGRES_USER}:${POSTGRES_PASSWORD}@127.0.0.1:${TEST_PORT}/${POSTGRES_DB}`,
  };

  try {
    const cargo = spawnSync(
      'cargo',
      ['test', '--manifest-path', 'backend/Cargo.toml', '--', '--test-threads=1', ...args],
      {
        stdio: 'inherit',
        env,
      }
    );
    stopContainer();
    process.exit(cargo.status ?? 0);
  } catch (err) {
    stopContainer();
    console.error(err);
    process.exit(1);
  }
}

main();
