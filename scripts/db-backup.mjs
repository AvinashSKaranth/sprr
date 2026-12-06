#!/usr/bin/env node
/**
 * Postgres backup / restore.
 *
 *   node scripts/db-backup.mjs backup                    # → backups/sprr-<UTC timestamp>.dump
 *   node scripts/db-backup.mjs restore -- backups/x.dump # restores into DATABASE_URL (asks to confirm)
 *
 * Uses DATABASE_URL (from env or .env) with local pg_dump/pg_restore. When those
 * aren't installed, or with --compose, runs them inside the compose `postgres`
 * service instead. Dumps are custom format (compressed, selective restore).
 * Uploaded files are not in the database: back up STORAGE_DIR / the S3 bucket too.
 */
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline/promises';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const mode = args[0];
const file = args.find((a, i) => i > 0 && !a.startsWith('--'));
const yes = args.includes('--yes');

function env(key) {
  if (process.env[key]) return process.env[key];
  const p = path.join(root, '.env');
  if (!fs.existsSync(p)) return undefined;
  const line = fs.readFileSync(p, 'utf8').split(/\r?\n/).find((l) => l.startsWith(`${key}=`));
  return line?.slice(key.length + 1).trim();
}

const has = (bin) => spawnSync(bin, ['--version'], { stdio: 'ignore' }).status === 0;
const useCompose = args.includes('--compose') || !has('pg_dump');

function run(bin, binArgs, opts = {}) {
  if (!useCompose) return execFileSync(bin, binArgs, { stdio: ['inherit', 'inherit', 'inherit'], ...opts });
  // Inside the compose service the server is local; credentials come from its env.
  // PG_CONTAINER targets a plain `docker run` container instead of the compose service.
  const user = env('POSTGRES_USER') ?? 'postgres';
  const target = env('PG_CONTAINER') ? ['exec', '-i', env('PG_CONTAINER')] : ['compose', 'exec', '-T', 'postgres'];
  return execFileSync('docker', [...target, bin, '-U', user, ...binArgs], {
    stdio: ['pipe', 'pipe', 'inherit'],
    ...opts,
  });
}

if (mode === 'backup') {
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..+/, '');
  const out = file ?? path.join(root, 'backups', `sprr-${stamp}.dump`);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  if (useCompose) {
    const db = env('POSTGRES_DB') ?? 'sprr_db';
    fs.writeFileSync(out, run('pg_dump', ['--format=custom', '--no-owner', db], { maxBuffer: 1 << 30 }));
  } else {
    const url = env('DATABASE_URL');
    if (!url?.startsWith('postgres')) throw new Error('DATABASE_URL must be a postgres:// URL (SQLite: copy the .db file).');
    run('pg_dump', ['--format=custom', '--no-owner', `--file=${out}`, url]);
  }
  console.log(`✔ Backup written to ${path.relative(root, out)} (${fs.statSync(out).size} bytes)`);
} else if (mode === 'restore') {
  if (!file || !fs.existsSync(file)) throw new Error('Usage: node scripts/db-backup.mjs restore -- <file.dump> [--yes] [--compose]');
  const target = useCompose ? `${env('PG_CONTAINER') ?? 'compose postgres'}/${env('POSTGRES_DB') ?? 'sprr_db'}` : env('DATABASE_URL')?.replace(/:[^:@/]+@/, ':***@');
  if (!yes) {
    const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
    const answer = await rl.question(`This REPLACES every table in ${target} with ${file}. Type "restore" to continue: `);
    rl.close();
    if (answer.trim() !== 'restore') process.exit(1);
  }
  // --clean --if-exists drops objects first; --single-transaction makes it all-or-nothing.
  const flags = ['--clean', '--if-exists', '--no-owner', '--single-transaction'];
  if (useCompose) {
    run('pg_restore', [...flags, '-d', env('POSTGRES_DB') ?? 'sprr_db'], { input: fs.readFileSync(file) });
  } else {
    run('pg_restore', [...flags, `--dbname=${env('DATABASE_URL')}`, file]);
  }
  console.log(`✔ Restored ${file} into ${target}`);
} else {
  console.error('Usage: node scripts/db-backup.mjs backup [file] | restore <file> [--yes] [--compose]');
  process.exit(1);
}
