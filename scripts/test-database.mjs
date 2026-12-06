import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));

function compose(args) {
  const result = spawnSync('docker', ['compose', '-f', 'docker-compose.test.yml', ...args], {
    cwd: root,
    stdio: 'inherit',
  });
  if (result.status !== 0) {
    throw new Error(result.error?.message ?? `Test Postgres: docker compose ${args[0]} failed`);
  }
}

export async function withTestDatabase(sqlite, run) {
  const env = { ...process.env, CACHE_STORE: 'memory', NODE_ENV: 'development' };
  if (sqlite) {
    return await run({ ...env, DATABASE_TYPE: 'sqlite', DATABASE_URL: 'sqlite::memory:' });
  }

  compose(['up', '--wait', '--wait-timeout', '60']);
  const name = `sprr_test_${randomUUID().replaceAll('-', '')}`;
  const command = ['exec', '-T', 'postgres-test'];
  compose([...command, 'createdb', '-U', 'postgres', name]);
  try {
    return await run({
      ...env,
      DATABASE_TYPE: 'postgres',
      DATABASE_URL: `postgres://postgres:postgrespassword@127.0.0.1:5433/${name}`,
    });
  } finally {
    compose([...command, 'dropdb', '-U', 'postgres', '--if-exists', '--force', name]);
  }
}
