#!/usr/bin/env node
/**
 * Auto-restarting backend runner for local development (nodemon-style).
 * Uses `cargo-watch` if installed; otherwise falls back to Node `fs.watch`
 * on `backend/src`, `backend/Cargo.toml`, and `migrations/`.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

const hasCargoWatch =
  spawnSync('cargo', ['watch', '--version'], { cwd: root, stdio: 'ignore' }).status === 0;

if (hasCargoWatch) {
  const child = spawn(
    'cargo',
    [
      'watch',
      '-w',
      'backend/src',
      '-w',
      'backend/Cargo.toml',
      '-w',
      'migrations',
      '-x',
      'run --manifest-path backend/Cargo.toml',
    ],
    { cwd: root, stdio: 'inherit' },
  );
  child.on('exit', (code) => process.exit(code ?? 0));
} else {
  let child = null;
  let timer = null;
  let stopping = false;

  const killChild = () =>
    new Promise((resolve) => {
      if (!child || child.exitCode !== null) {
        child = null;
        return resolve();
      }
      const proc = child;
      proc.once('exit', () => {
        if (child === proc) child = null;
        resolve();
      });
      if (process.platform === 'win32') {
        spawnSync('taskkill', ['/pid', String(proc.pid), '/T', '/F'], { stdio: 'ignore' });
      } else {
        proc.kill('SIGTERM');
      }
    });

  const start = async () => {
    await killChild();
    if (stopping) return;
    console.log('\x1b[33m[dev:backend] starting cargo run...\x1b[0m');
    child = spawn('cargo', ['run', '--manifest-path', 'backend/Cargo.toml'], {
      cwd: root,
      stdio: 'inherit',
    });
  };

  const scheduleRestart = (filename) => {
    if (filename && !/\.(rs|toml|sql)$/i.test(filename)) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      console.log(`\x1b[33m[dev:backend] change detected (${filename || 'file'}), restarting...\x1b[0m`);
      start();
    }, 250);
  };

  for (const target of ['backend/src', 'migrations']) {
    const abs = path.join(root, target);
    if (fs.existsSync(abs)) {
      fs.watch(abs, { recursive: true }, (_ev, file) => scheduleRestart(file));
    }
  }
  const cargoToml = path.join(root, 'backend/Cargo.toml');
  if (fs.existsSync(cargoToml)) {
    fs.watch(cargoToml, () => scheduleRestart('Cargo.toml'));
  }

  for (const sig of ['SIGINT', 'SIGTERM']) {
    process.on(sig, async () => {
      stopping = true;
      await killChild();
      process.exit(0);
    });
  }

  start();
}
