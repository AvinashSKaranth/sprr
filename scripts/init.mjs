#!/usr/bin/env node
import { existsSync, copyFileSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, resolve } from 'node:path';
import { execSync } from 'node:child_process';

const root = process.cwd();
const rawName = process.argv[2] || basename(root);
const slug = rawName
  .toLowerCase()
  .replace(/[^a-z0-9-_]+/g, '-')
  .replace(/^-+|-+$/g, '') || 'my-sprr-app';

function run(cmd, cwd = root) {
  console.log(`> ${cmd}`);
  execSync(cmd, { cwd, stdio: 'inherit' });
}

function hasCommand(cmd) {
  try {
    execSync(`${cmd} --version`, { stdio: 'ignore' });
    return true;
  } catch {
    return false;
  }
}

console.log(`\nInitializing SPRR project "${slug}" in ${root}\n`);

// 1. Copy .env.example -> .env if missing
const envExample = resolve(root, '.env.example');
const envFile = resolve(root, '.env');
if (existsSync(envExample) && !existsSync(envFile)) {
  copyFileSync(envExample, envFile);
  console.log('Created .env from .env.example');
}

// 2. Update package.json names if still template defaults
const rootPkgPath = resolve(root, 'package.json');
if (existsSync(rootPkgPath)) {
  const pkg = JSON.parse(readFileSync(rootPkgPath, 'utf8'));
  if (pkg.name === 'sprr') {
    pkg.name = slug;
    writeFileSync(rootPkgPath, JSON.stringify(pkg, null, 2) + '\n');
    console.log(`Updated package.json name -> "${slug}"`);
  }
}

const fePkgPath = resolve(root, 'frontend/package.json');
if (existsSync(fePkgPath)) {
  const fePkg = JSON.parse(readFileSync(fePkgPath, 'utf8'));
  if (fePkg.name === 'sprr-frontend' || fePkg.name === 'frontend') {
    fePkg.name = `${slug}-frontend`;
    writeFileSync(fePkgPath, JSON.stringify(fePkg, null, 2) + '\n');
    console.log(`Updated frontend/package.json name -> "${slug}-frontend"`);
  }
}

// 3. Configure git hooks if inside a git repository
if (existsSync(resolve(root, '.git')) && existsSync(resolve(root, '.githooks'))) {
  try {
    run('git config core.hooksPath .githooks');
  } catch {
    console.warn('Could not configure git hooksPath automatically.');
  }
}

// 4. Install JS dependencies (prefer pnpm if available, fallback to npm)
const pm = hasCommand('pnpm') ? 'pnpm' : 'npm';
run(`${pm} install`, root);
run(`${pm} install`, resolve(root, 'frontend'));

console.log(`
Done! Next steps:
  npm run dev     # Start Rust backend (SQLite + Memory) & Svelte 5 frontend
  npm test        # Run full verification suite (Clippy, svelte-check, audits, Postgres tmpfs)
`);
