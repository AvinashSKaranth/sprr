/**
 * skills/build/scripts/lib.mjs
 * Shared helpers for build scripts (orchestrator, verify-ticket, verify-feature, verify-release, raise-pr).
 *
 * The lock computation MUST stay byte-for-byte compatible with the copy in
 * skills/plan/scripts/validate-plan-dag.mjs — change one, change both, then re-seal.
 */

import { execSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

export const toPosix = (p) => p.split(path.sep).join("/");

export const parseArgs = (argv) => {
  const args = argv.slice(2);
  const get = (flag, fallback = null) => {
    const idx = args.indexOf(flag);
    return idx !== -1 && args[idx + 1] ? args[idx + 1] : fallback;
  };
  const has = (flag) => args.includes(flag);
  return { get, has };
};

export const loadManifest = (manifestPath) => {
  const full = path.resolve(manifestPath);
  if (!fs.existsSync(full)) {
    console.error(JSON.stringify({ error: "MANIFEST_NOT_FOUND", message: `No plan manifest at ${full}. Run /plan first.` }));
    process.exit(1);
  }
  return expandModules(JSON.parse(fs.readFileSync(full, "utf8").replace(/^\uFEFF/, "")));
};

/**
 * v4 manifests list `modules`; each module is its own ticket AND its own feature gate.
 * Expose them as non-enumerable `tickets`/`features` (plus per-module `featureId`/`tickets`)
 * so every build script works unchanged and JSON.stringify still writes only `modules`.
 * KEEP IN SYNC with skills/plan/scripts/validate-plan-dag.mjs (expandModules).
 */
export const expandModules = (m) => {
  if (!Array.isArray(m.modules)) return m;
  const hidden = (obj, key, value) => Object.defineProperty(obj, key, { value, enumerable: false, configurable: true, writable: true });
  for (const mod of m.modules) {
    hidden(mod, "featureId", mod.id);
    hidden(mod, "tickets", [mod.id]);
  }
  hidden(m, "tickets", m.modules);
  hidden(m, "features", m.modules);
  return m;
};

export const saveManifest = (manifestPath, manifest) => {
  fs.writeFileSync(path.resolve(manifestPath), JSON.stringify(manifest, null, 2) + "\n", "utf8");
};

// ---------------------------------------------------------------------------
// Acceptance criteria
// ---------------------------------------------------------------------------
export const normalizeAC = (ac) =>
  typeof ac === "string" ? { id: null, text: ac } : { id: ac.id || null, text: ac.text || "" };

export const acId = (ac) => {
  const norm = normalizeAC(ac);
  if (norm.id) return norm.id;
  const match = norm.text.match(/\b((?:AC|TAC)-\d{3,}-[GBDR]?\d{2,})\b/);
  return match ? match[1] : null;
};

export const acText = (ac) => {
  const norm = normalizeAC(ac);
  // strip leading AC id if present in text
  return norm.text.replace(/^\s*\[?(AC|TAC)-\d{3,}-[GBDR]?\d{2,}\]?\s*[:.-]?\s*/, "").trim();
};

// ---------------------------------------------------------------------------
// Plan lock (.spec/plan-lock.json)
// ---------------------------------------------------------------------------
const canonicalJSON = (value) => {
  if (Array.isArray(value)) return `[${value.map(canonicalJSON).join(",")}]`;
  if (value && typeof value === "object") {
    return `{${Object.keys(value).sort().map((k) => `${JSON.stringify(k)}:${canonicalJSON(value[k])}`).join(",")}}`;
  }
  return JSON.stringify(value);
};

const sha256 = (input) => crypto.createHash("sha256").update(input).digest("hex");

export const computeLock = (manifest) => {
  const ticketLocks = {};
  for (const t of manifest.tickets || []) {
    ticketLocks[t.id] = sha256(
      canonicalJSON({
        id: t.id,
        featureId: t.featureId || null,
        acceptanceCriteria: (t.acceptanceCriteria || []).map((ac) => {
          const n = normalizeAC(ac);
          return { id: acId(ac), text: acText(ac) };
        }),
        verificationCommands: t.verificationCommands || [],
        dependsOn: t.dependsOn || [],
        design: t.design || null,
        proves: t.proves || [],
        deferredCriteria: t.deferredCriteria || [],
        oq: (manifest.oqDelta?.toAdd || []).filter((e) => e.module === t.id),
        scope: t.scope || [],
        filesToModify: t.filesToModify || [],
        contextContract: manifest.contextContract || {},
        parallel: t.parallel === true,
      }),
    );
  }
  const featureLocks = {};
  for (const f of manifest.features || []) {
    featureLocks[f.id] = sha256(
      canonicalJSON({
        id: f.id,
        acceptanceCriteria: f.acceptanceCriteria || [],
        flows: f.flows || [],
        e2eCommand: f.e2eCommand || null,
        e2eReport: f.e2eReport || null,
        e2eReports: f.e2eReports || [],
        e2eAcceptanceCriteria: f.e2eAcceptanceCriteria || [],
      }),
    );
  }
  const runtimeLock = sha256(canonicalJSON(manifest.runtime || {}));
  return { version: 2, ticketLocks, featureLocks, runtimeLock };
};

export const lockPathFor = (manifestPath) => path.join(path.dirname(path.resolve(manifestPath)), "plan-lock.json");
export const replanPathFor = (manifestPath) => path.join(path.dirname(path.resolve(manifestPath)), "replan-required");

export const loadLock = (manifestPath) => {
  const p = lockPathFor(manifestPath);
  if (!fs.existsSync(p)) return null;
  try {
    return JSON.parse(fs.readFileSync(p, "utf8").replace(/^\uFEFF/, ""));
  } catch {
    return null;
  }
};

export const sealManifest = (manifestPath, manifest, previousSealedAt) => {
  const computed = computeLock(manifest);
  const contextHash = sha256(canonicalJSON(manifest.contextContract || {}));
  const lock = {
    ...computed,
    sealedAt: new Date().toISOString(),
    contextHash,
    planHash: sha256(canonicalJSON({ ticketLocks: computed.ticketLocks, featureLocks: computed.featureLocks, runtimeLock: computed.runtimeLock, contextHash })),
  };
  const p = lockPathFor(manifestPath);
  fs.writeFileSync(p, JSON.stringify(lock, null, 2) + "\n", "utf8");
  return lock;
};

/**
 * Verify that sealed tickets/features have not been edited.
 * @returns {{ok: boolean, changes: string[], reason?: string}}
 */
export const checkLock = (manifestPath, manifest) => {
  const lock = loadLock(manifestPath);
  if (!lock) {
    return { ok: false, reason: "NO_LOCK", changes: [".spec/plan-lock.json is missing. Re-approve the plan with: node validate-plan-dag.mjs <manifest> --seal"] };
  }
  const computed = computeLock(manifest);
  const changes = [];
  const sealedTicketIds = new Set(Object.keys(lock.ticketLocks || {}));
  for (const t of manifest.tickets || []) {
    const id = t.id;
    const sealed = (lock.ticketLocks || {})[id];
    if (!sealed) {
      if (t.status === "DONE") changes.push(`${id}: DONE ticket is not present in the sealed lock (plan was rewritten).`);
      continue;
    }
    if (sealed !== computed.ticketLocks[id] && t.status === "DONE") {
      changes.push(`${id}: acceptance criteria or verification commands changed after seal on a DONE ticket.`);
    } else if (sealed !== computed.ticketLocks[id] && t.status === "IN_PROGRESS") {
      changes.push(`${id}: acceptance criteria or verification commands changed while the ticket is IN_PROGRESS.`);
    }
  }
  for (const f of manifest.features || []) {
    const sealed = (lock.featureLocks || {})[f.id];
    if (sealed && sealed !== computed.featureLocks[f.id] && (f.status === "DONE" || f.verifiedAt)) {
      changes.push(`${f.id}: feature acceptance criteria/e2e command changed after the feature was verified.`);
    }
  }
  if (lock.runtimeLock && lock.runtimeLock !== computed.runtimeLock && (manifest.features || []).some((f) => f.verifiedAt)) {
    changes.push("runtime commands (seed/start/readyUrl/fullE2eCommand) changed after a feature was verified.");
  }
  if (sealedTicketIds.size === 0 && Object.keys(computed.ticketLocks).length > 0) {
    changes.push("Sealed lock contains no tickets.");
  }
  return { ok: changes.length === 0, changes };
};

// ---------------------------------------------------------------------------
// Touched files & fingerprinting
// ---------------------------------------------------------------------------
// Glob -> RegExp for module `scope` entries: `**` spans directories, `*` stays inside one segment.
const globToRegExp = (glob) =>
  new RegExp(
    "^" +
      toPosix(glob)
        .split("**")
        .map((part) => part.split("*").map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join("[^/]*"))
        .join(".*") +
      "$",
  );

/** Declared files: explicit lists plus every tracked/untracked file matching the module's `scope` globs. */
export const ticketFiles = (t) => {
  const explicit = [...(t.filesToCreate || []), ...(t.filesToModify || []), ...(t.filesToDelete || [])].map(toPosix);
  if (!t.scope?.length) return explicit;
  // Shared helper homes are open to every module, so reusing code is easier than copying it.
  const patterns = [...t.scope, "backend/src/util.rs", "frontend/src/lib/**"].map(globToRegExp);
  const listed = (git("ls-files -co --exclude-standard") || "").split("\n").filter(Boolean);
  return [...new Set([...explicit, ...listed.filter((f) => patterns.some((re) => re.test(f)))])];
};

export const fingerprintFiles = (files) => {
  const h = crypto.createHash("sha256");
  for (const rel of [...files].sort()) {
    const full = path.resolve(rel);
    h.update(rel);
    if (fs.existsSync(full) && fs.statSync(full).isFile()) {
      h.update(fs.readFileSync(full));
    } else {
      h.update("<missing>");
    }
  }
  return h.digest("hex");
};

export const git = (args) => {
  try {
    return execSync(`git ${args}`, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 20000 }).trim();
  } catch {
    return null;
  }
};

export const gitChangedFilesSince = (ref) => {
  if (!ref) return [];
  const out = git(`diff --name-only ${ref} HEAD`);
  const staged = git(`diff --cached --name-only ${ref}`);
  const untracked = git(`ls-files --others --exclude-standard`);
  const files = new Set();
  for (const blob of [out, staged, untracked]) {
    if (!blob) continue;
    for (const line of blob.split(/\r?\n/)) {
      const f = line.trim();
      if (f) files.add(toPosix(f));
    }
  }
  return [...files];
};

/** Content added since `ref` (or the whole file if no ref), for placeholder scanning of modified files. */
export const addedContentSince = (ref, file) => {
  if (!ref) {
    const full = path.resolve(file);
    return fs.existsSync(full) && fs.statSync(full).isFile() ? fs.readFileSync(full, "utf8") : "";
  }
  const out = git(`diff ${ref} -- "${file}"`);
  if (!out) {
    // untracked file -> whole content is new
    const full = path.resolve(file);
    return fs.existsSync(full) && fs.statSync(full).isFile() ? fs.readFileSync(full, "utf8") : "";
  }
  return out
    .split(/\r?\n/)
    .filter((l) => l.startsWith("+") && !l.startsWith("+++"))
    .map((l) => l.slice(1))
    .join("\n");
};

// ---------------------------------------------------------------------------
// Command execution & JUnit
// ---------------------------------------------------------------------------
export const runCommand = (cmd, { cwd = process.cwd(), timeout = 600000, env = {} } = {}) => {
  try {
    const out = execSync(cmd, {
      cwd,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      timeout,
      maxBuffer: 64 * 1024 * 1024,
      env: { ...process.env, ...env },
    });
    return { ok: true, output: (out || "").toString() };
  } catch (err) {
    const out = `${err.stdout ? err.stdout.toString() : ""}\n${err.stderr ? err.stderr.toString() : ""}`.trim();
    return { ok: false, output: out || err.message };
  }
};

export const attr = (s, name) => new RegExp(`(?:^|\\s)${name}="([^"]*)"`).exec(s)?.[1] ?? "";

export const parseJUnit = (xml) => {
  const tests = [];
  const re = /<testcase\b([^>]*?)(\/>|>([\s\S]*?)<\/testcase>)/g;
  let m;
  while ((m = re.exec(xml))) {
    const attrsRaw = m[1];
    const body = m[3] || "";
    const failed = /<(failure|error)\b/.test(body);
    const skipped = /<skipped\b/.test(body);
    tests.push({
      classname: attr(attrsRaw, "classname"),
      name: attr(attrsRaw, "name"),
      status: skipped ? "SKIPPED" : failed ? "FAILED" : "PASSED",
    });
  }
  return tests;
};

export const collectJUnit = (reports) => {
  const tests = [];
  const seen = new Set();
  for (const report of reports) {
    const files = expandReports(report);
    for (const file of files) {
      if (seen.has(file)) continue;
      seen.add(file);
      try {
        tests.push(...parseJUnit(fs.readFileSync(file, "utf8")).map((t) => ({ ...t, report: toPosix(path.relative(process.cwd(), file)) })));
      } catch (err) {
        console.error(`⚠️ Could not parse JUnit report ${file}: ${err.message}`);
      }
    }
  }
  return tests;
};

export const expandReports = (report) => {
  const full = path.resolve(report);
  if (fs.existsSync(full) && fs.statSync(full).isFile()) return [full];
  // Treat as directory or simple glob (supports `dir`, `dir/*.xml`, `dir/**/*.xml`)
  const globMatch = full.replace(/\*\*\/\*\.xml$/, "").replace(/\*\.xml$/, "");
  const base = globMatch.replace(/[\\/]$/, "");
  const results = [];
  const walk = (dir) => {
    if (!fs.existsSync(dir)) return;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(p);
      else if (entry.name.endsWith(".xml")) results.push(p);
    }
  };
  walk(base);
  return results;
};

export const findTestsForId = (tests, id) => tests.filter((t) => t.name.includes(id) || t.classname.includes(id));

export const acCovered = (tests, id) => findTestsForId(tests, id).some((t) => t.status === "PASSED");
export const acStatus = (tests, id) => {
  const matches = findTestsForId(tests, id);
  if (matches.length === 0) return "MISSING";
  if (matches.some((t) => t.status === "FAILED")) return "FAILED";
  if (matches.every((t) => t.status === "SKIPPED")) return "SKIPPED";
  return "PASSED";
};

// ---------------------------------------------------------------------------
// Runtime / app lifecycle
// ---------------------------------------------------------------------------
export const baseUrlFrom = (runtime) => {
  if (runtime?.appUrl) return runtime.appUrl;
  if (!runtime?.readyUrl) return "";
  try { return new URL(runtime.readyUrl).origin; } catch { return runtime?.readyUrl; }
};

import { spawn } from "node:child_process";
import http from "node:http";
import https from "node:https";

export const httpProbe = (url) =>
  new Promise((resolve) => {
    const client = url.startsWith("https:") ? https : http;
    try {
      const req = client.get(url, { timeout: 2000 }, (res) => {
        res.resume();
        resolve(true);
      });
      req.on("error", () => resolve(false));
      req.on("timeout", () => {
        req.destroy();
        resolve(false);
      });
    } catch {
      resolve(false);
    }
  });

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * Start the app, wait for readyUrl, run `fn`, then stop the app.
 * Fails if something is already responding on readyUrl (stale server) or the app never becomes ready.
 */
export const withApp = async (runtime, fn) => {
  // No startCommand: the E2E command boots the app itself (SPRR: Playwright's webServer starts backend + Vite on an isolated test DB).
  if (!runtime?.startCommand) return await fn({ appLog: () => "", appLogPath: null, appendLog: () => {} });
  if (!runtime?.readyUrl) throw new Error("runtime.readyUrl is required.");
  if (await httpProbe(runtime.readyUrl)) {
    throw new Error(`Something is already responding at ${runtime.readyUrl}. Stop the stale server first (the gate refuses to test a stale process).`);
  }
  if (runtime.seedCommand) {
    const seed = runCommand(runtime.seedCommand, { timeout: 300000 });
    if (!seed.ok) throw new Error(`Seed command failed:\n${seed.output.slice(-1500)}`);
  }
  if (!runtime.startCommand) throw new Error("runtime.startCommand is required.");
  const child = spawn(runtime.startCommand, { shell: true, detached: process.platform !== "win32", stdio: ["ignore", "pipe", "pipe"] });
  let appLog = "";
  const appLogPath = runtime.appLogPath ? path.resolve(runtime.appLogPath) : null;
  if (appLogPath) fs.mkdirSync(path.dirname(appLogPath), { recursive: true });
  child.stdout?.on("data", (d) => (appLog += d));
  child.stderr?.on("data", (d) => (appLog += d));
  const appendLog = () => {
    if (appLogPath) try { fs.writeFileSync(appLogPath, appLog, "utf8"); } catch {}
  };

  const timeoutMs = runtime.readyTimeoutMs || 120000;
  const deadline = Date.now() + timeoutMs;
  let ready = false;
  let childExited = false;
  child.on("exit", () => { childExited = true; });
  while (Date.now() < deadline) {
    if (await httpProbe(runtime.readyUrl)) { ready = true; break; }
    if (childExited) break;
    await sleep(1500);
  }
  const stop = () => {
    try {
      if (process.platform === "win32") {
        execSync(`taskkill /pid ${child.pid} /T /F`, { stdio: "ignore" });
      } else {
        try { process.kill(-child.pid, "SIGTERM"); } catch { child.kill("SIGTERM"); }
      }
    } catch {}
  };

  if (!ready) {
    stop();
    appendLog();
    throw new Error(`App did not become ready at ${runtime.readyUrl} within ${timeoutMs}ms.\nApp log tail:\n${appLog.slice(-2000)}`);
  }
  try {
    return await fn({ appLog: () => appLog, appLogPath, appendLog });
  } finally {
    stop();
    await sleep(1500);
    appendLog();
  }
};
