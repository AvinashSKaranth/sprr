#!/usr/bin/env node
/**
 * scripts/test.mjs — the single test tool.
 *
 * Library half (imported by run-full-suite.mjs): withTestDatabase(run) provisions an
 * isolated tmpfs-PostgreSQL database + Redis (docker-compose.test.yml, 127.0.0.1:5433 & 6380),
 * injects DATABASE_URL + CACHE_STORE=redis + REDIS_URL, runs the callback, drops the DB.
 *
 * CLI half (node scripts/test.mjs [--e2e] [filter...]):
 *  - backend: cargo test (--test-threads=1) with the filter args after `--`
 *  - --e2e:   Playwright CLI in frontend/ (SPRR_E2E=1, throwaway STORAGE_DIR)
 * `test-with-postgres-tmpfs.mjs` and `test-database.mjs` remain as compatibility
 * shims re-exporting/running this file.
 */
import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));

// --- library: isolated test database provisioning -------------------------------
function compose(args) {
  const result = spawnSync("docker", ["compose", "-f", "docker-compose.test.yml", ...args], {
    cwd: root,
    stdio: "inherit",
  });
  if (result.status !== 0) {
    throw new Error(result.error?.message ?? `Test Postgres: docker compose ${args[0]} failed`);
  }
}

export async function withTestDatabase(run) {
  const env = { ...process.env, CACHE_STORE: "redis", REDIS_URL: "redis://127.0.0.1:6380", NODE_ENV: "development" };
  compose(["up", "--wait", "--wait-timeout", "60"]);
  compose(["exec", "-T", "redis-test", "redis-cli", "FLUSHALL"]);
  const name = `sprr_test_${randomUUID().replaceAll("-", "")}`;
  const command = ["exec", "-T", "postgres-test"];
  compose([...command, "createdb", "-U", "postgres", name]);
  try {
    return await run({
      ...env,
      DATABASE_URL: `postgres://postgres:postgrespassword@127.0.0.1:5433/${name}`,
    });
  } finally {
    compose([...command, "dropdb", "-U", "postgres", "--if-exists", "--force", name]);
  }
}

// --- CLI: backend / E2E runner ----------------------------------------------------
export async function runMain() {
  const frontend = fileURLToPath(new URL("../frontend/", import.meta.url));
  const args = process.argv.slice(2);
  const e2e = args.includes("--e2e");
  const testArgs = args.filter((arg) => arg !== "--e2e");

  function run(env) {
    if (!e2e) {
      return spawnSync("cargo", ["test", "--manifest-path", "backend/Cargo.toml", "--", "--test-threads=1", ...testArgs], {
        cwd: root, env, stdio: "inherit",
      });
    }
    const requireFrontend = createRequire(new URL("../frontend/package.json", import.meta.url));
    const playwright = requireFrontend.resolve("@playwright/test/cli");
    const storage = mkdtempSync(join(tmpdir(), "sprr-e2e-"));
    try {
      return spawnSync(process.execPath, [playwright, "test", ...testArgs], {
        cwd: frontend,
        env: { ...env, SPRR_E2E: "1", STORAGE_DIR: storage },
        stdio: "inherit",
      });
    } finally {
      rmSync(storage, { recursive: true, force: true });
    }
  }

  try {
    const result = await withTestDatabase(run);
    if (result.error) throw result.error;
    process.exitCode = result.status ?? 1;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await runMain();
}
