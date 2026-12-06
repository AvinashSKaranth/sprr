#!/usr/bin/env node
import { existsSync, copyFileSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';

const __dirname = dirname(fileURLToPath(import.meta.url));
const root = process.cwd();
const args = process.argv.slice(2);

if (args.includes('--help') || args.includes('-h')) {
  console.log('Usage: pnpm run init -- [project-name] [--db=postgres|sqlite] [--registry=<url>] [--deploy=compose|ssh|ecs|eks]');
  process.exit(0);
}

const argValue = (prefix) => args.find((a) => a.startsWith(prefix))?.slice(prefix.length);
const database = argValue('--db=') ?? 'postgres';
const registry = argValue('--registry=');
const deployTarget = argValue('--deploy=') ?? 'compose';

if (!['postgres', 'sqlite'].includes(database)) {
  console.error('Invalid --db value. Use --db=postgres or --db=sqlite.');
  process.exit(1);
}
if (!['compose', 'ssh', 'ecs', 'eks'].includes(deployTarget)) {
  console.error('Invalid --deploy value. Use compose, ssh, ecs, or eks.');
  process.exit(1);
}

const rawName = args.find((a) => !a.startsWith('--')) || basename(root);
const slug = rawName
  .toLowerCase()
  .replace(/[^a-z0-9-_]+/g, '-')
  .replace(/^-+|-+$/g, '') || 'my-sprr-app';

function run(cmd, cwd = root) {
  console.log(`> ${cmd}`);
  execSync(cmd, { cwd, stdio: 'inherit' });
}

console.log(`\nInitializing SPRR project "${slug}" in ${root}\n`);

// 1. Create .env from .env.example if not already customized
const envExample = resolve(root, '.env.example');
const envFile = resolve(root, '.env');
if (existsSync(envExample) && !existsSync(envFile)) {
  let config = readFileSync(envExample, 'utf8')
    .replace(/^# SESSION_SECRET=$/m, () => `SESSION_SECRET=${randomBytes(32).toString('hex')}`)
    .replace(/^# IMAGE_NAME=.*$/m, `IMAGE_NAME=${slug}`)
    .replace(/^# DEPLOY_TARGET=.*$/m, `DEPLOY_TARGET=${deployTarget}`);

  if (database === 'sqlite') {
    config = config
      .replace(/^DATABASE_TYPE=.*$/m, 'DATABASE_TYPE=sqlite')
      .replace(/^DATABASE_URL=.*$/m, 'DATABASE_URL=sqlite://./data/app.db');
  }
  if (registry) {
    config = config.replace(/^# CONTAINER_REGISTRY=.*$/m, `CONTAINER_REGISTRY=${registry.replace(/\/+$/, '')}`);
  }
  writeFileSync(envFile, config, { flag: 'wx' });
  console.log(`Created .env (db: ${database}, deploy: ${deployTarget}${registry ? `, registry: ${registry}` : ''})`);
} else if (existsSync(envFile)) {
  console.log('.env already exists; keeping existing customization.');
}

// 2. Rename template package.json files if still defaults
for (const [relPath, defaults, nextName] of [
  ['package.json', ['sprr'], slug],
  ['frontend/package.json', ['sprr-frontend', 'frontend'], `${slug}-frontend`],
]) {
  const pkgPath = resolve(root, relPath);
  if (!existsSync(pkgPath)) continue;
  const pkg = JSON.parse(readFileSync(pkgPath, 'utf8'));
  if (defaults.includes(pkg.name)) {
    pkg.name = nextName;
    writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + '\n');
    console.log(`Updated ${relPath} name -> "${nextName}"`);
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

// 4. Generate initial migration if migrations/up has no baseline file yet
const upDir = resolve(root, 'migrations/up');
const downDir = resolve(root, 'migrations/down');
const hasMigrations =
  existsSync(upDir) && readdirSync(upDir).some((f) => f.endsWith('_create_initial_schema.sql'));

if (!hasMigrations) {
  const upTemplatePath = resolve(__dirname, 'templates/initial_up.sql');
  const downTemplatePath = resolve(__dirname, 'templates/initial_down.sql');
  if (existsSync(upTemplatePath) && existsSync(downTemplatePath)) {
    const filename = '20261121000000_create_initial_schema.sql';
    mkdirSync(upDir, { recursive: true });
    mkdirSync(downDir, { recursive: true });
    copyFileSync(upTemplatePath, resolve(upDir, filename));
    copyFileSync(downTemplatePath, resolve(downDir, filename));
    console.log(`Created initial migration: migrations/up/${filename} & migrations/down/${filename}`);
  }
}

// 5. Install JS dependencies with pnpm
run('pnpm install', root);
run('pnpm install', resolve(root, 'frontend'));

console.log(`
Done! Core commands:
  pnpm run dev     # Start DB (if needed), backend, and frontend
  pnpm run test    # Run lint, audits, unit, integration, and E2E tests
  pnpm run start   # Start full stack via Docker Compose
  pnpm run build   # Run full gate, build images, and push to registry
  pnpm run deploy  # Deploy to target (${deployTarget})
`);
