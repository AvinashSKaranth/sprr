#!/usr/bin/env node
/**
 * Full release build pipeline:
 * 1. Runs fast lint + OQ smoke tests (`run-full-suite.mjs --fast`)
 * 2. Builds production Docker images (backend + frontend)
 * 3. Tags & pushes images to CONTAINER_REGISTRY (ghcr.io, Docker Hub, AWS ECR, etc.) if configured
 */
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { parseEnv } from 'node:util';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const skipTests = args.includes('--skip-tests');
const argValue = (prefix) => args.find((a) => a.startsWith(prefix))?.slice(prefix.length);

const envPath = resolve(root, '.env');
const fileEnv = existsSync(envPath) ? parseEnv(readFileSync(envPath, 'utf8')) : {};
const cfg = { ...fileEnv, ...process.env };

function run(cmd, cmdArgs, options = {}) {
  console.log(`> ${cmd} ${cmdArgs.join(' ')}`);
  const res = spawnSync(cmd, cmdArgs, { cwd: root, stdio: 'inherit', ...options });
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
}

function getGitSha() {
  const res = spawnSync('git', ['rev-parse', '--short', 'HEAD'], { cwd: root, encoding: 'utf8' });
  return res.status === 0 ? res.stdout.trim() : 'latest';
}

function getProjectName() {
  try {
    const pkg = JSON.parse(readFileSync(resolve(root, 'package.json'), 'utf8'));
    return cfg.IMAGE_NAME || pkg.name || 'sprr';
  } catch {
    return cfg.IMAGE_NAME || 'sprr';
  }
}

// 1. Fast lint + OQ smoke test of landed tickets
if (!skipTests) {
  run('node', ['scripts/run-full-suite.mjs', '--fast']);
} else {
  console.log('[build] Skipping smoke tests (--skip-tests).');
}

const registry = (argValue('--registry=') ?? cfg.CONTAINER_REGISTRY ?? '').replace(/\/+$/, '');
const imageName = getProjectName();
const tag = argValue('--tag=') ?? cfg.IMAGE_TAG ?? getGitSha();

// 2. Build production Docker images
if (!registry) {
  console.log('\n[build] Building Docker Compose images locally (set CONTAINER_REGISTRY to push)...');
  run('docker', ['compose', 'build']);
  console.log('\n[build] Local Docker images built. Set CONTAINER_REGISTRY in .env or pass --registry=<url> to push.');
  process.exit(0);
}

// 3. Authenticate with AWS ECR automatically when targeting an ECR registry
const ecrMatch = registry.match(/\.dkr\.ecr\.([a-z0-9-]+)\.amazonaws\.com$/);
if (ecrMatch) {
  const region = cfg.AWS_REGION || ecrMatch[1];
  console.log(`\n[build] Logging in to AWS ECR (${region})...`);
  const pw = spawnSync('aws', ['ecr', 'get-login-password', '--region', region], {
    cwd: root,
    encoding: 'utf8',
  });
  if (pw.status !== 0) {
    console.error('Failed to get AWS ECR login password. Ensure AWS CLI is configured.');
    process.exit(pw.status ?? 1);
  }
  const login = spawnSync('docker', ['login', '--username', 'AWS', '--password-stdin', registry], {
    cwd: root,
    input: pw.stdout,
    stdio: ['pipe', 'inherit', 'inherit'],
  });
  if (login.status !== 0) process.exit(login.status ?? 1);
}

const targets = [
  { name: 'backend', dockerfile: 'backend/Dockerfile', context: '.' },
  { name: 'frontend', dockerfile: 'frontend/Dockerfile', context: 'frontend' },
];

for (const t of targets) {
  const repo = `${registry}/${imageName}-${t.name}`;
  const versionTag = `${repo}:${tag}`;
  const latestTag = `${repo}:latest`;
  console.log(`\n[build] Building & pushing ${versionTag}...`);
  run('docker', ['build', '-f', t.dockerfile, '-t', versionTag, '-t', latestTag, t.context]);
  run('docker', ['push', versionTag]);
  if (tag !== 'latest') {
    run('docker', ['push', latestTag]);
  }
}

console.log(`\n[build] Built and pushed ${imageName}-{backend,frontend}:${tag} to ${registry}.`);
