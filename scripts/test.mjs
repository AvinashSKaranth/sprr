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
 */
import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus, tmpdir } from "node:os";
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
  const id = randomUUID().replaceAll("-", "");
  const name = `sprr_test_${id}`;
  const env = {
    ...process.env,
    CACHE_STORE: "redis",
    REDIS_URL: "redis://127.0.0.1:6380",
    REDIS_KEY_PREFIX: `${name}:`,
    NODE_ENV: "development",
  };
  compose(["up", "--wait", "--wait-timeout", "60"]);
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

function changedBackendFilters() {
  const status = spawnSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" });
  const diff = spawnSync("git", ["diff", "--name-only", "HEAD"], { cwd: root, encoding: "utf8" });
  const files = new Set([
    ...(status.stdout || "").split(/\r?\n/).map((l) => l.slice(3).trim().replace(/^.* -> /, "")).filter(Boolean),
    ...(diff.stdout || "").split(/\r?\n/).map((l) => l.trim()).filter(Boolean),
  ]);
  const backendFiles = [...files].filter((f) => f.startsWith("backend/"));
  if (backendFiles.length === 0) return { skip: true, filters: [] };

  const filters = new Set();
  for (const f of backendFiles) {
    const mod = f.match(/^backend\/src\/modules\/([^/]+)\//)?.[1];
    if (mod) {
      filters.add(mod);
    } else if (f === "backend/src/authz.rs" || f === "backend/src/cache.rs") {
      filters.add("authz");
      filters.add("session");
      filters.add("rbac");
    } else if (f.startsWith("backend/src/db/")) {
      filters.add("db");
    } else if (f === "backend/src/config.rs") {
      filters.add("config");
    } else if (f === "backend/src/util.rs") {
      filters.add("util");
    } else {
      // Shared entrypoint/Cargo/tests changed: run full backend suite.
      return { skip: false, filters: [] };
    }
  }
  return { skip: false, filters: [...filters] };
}

// --- CLI: backend / E2E runner ----------------------------------------------------
export async function runMain() {
  const frontend = fileURLToPath(new URL("../frontend/", import.meta.url));
  const args = process.argv.slice(2);
  const e2e = args.includes("--e2e");
  const changed = args.includes("--changed");
  const testArgs = args.filter((arg) => arg !== "--e2e" && arg !== "--changed");

  if (!e2e && changed) {
    const { skip, filters } = changedBackendFilters();
    if (skip) {
      console.log("[test] --changed: no backend files changed; skipping cargo test.");
      process.exitCode = 0;
      return;
    }
    if (filters.length > 0) {
      console.log(`[test] --changed: filtering backend tests by [${filters.join(", ")}]`);
      testArgs.push(...filters);
    }
  }

  function run(env) {
    if (!e2e) {
      const defaultThreads = String(Math.min(cpus().length || 1, 8));
      const threads = process.env.SPRR_TEST_THREADS || testArgs.find((a) => a.startsWith("--threads="))?.split("=")[1] || defaultThreads;
      const rest = testArgs.filter((a) => !a.startsWith("--threads="));
      return spawnSync("cargo", ["test", "--manifest-path", "backend/Cargo.toml", "--", `--test-threads=${threads}`, ...rest], {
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
