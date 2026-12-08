#!/usr/bin/env node
/**
 * skills/plan/scripts/validate-plan-dag.mjs
 * Validates a v3 module plan (plan-manifest.json with `modules`):
 *  1. Module structure: ids, order, scope globs, ACs, verification commands, e2e gate.
 *  2. Dependencies exist, are acyclic, and point only at earlier modules (gates run in `order`).
 *  3. Spec coverage: every US, non-baseline AC, FLOW, ENT, and SCR from the requirement folder
 *     is owned by a module; module references point at ids that exist.
 *  4. Coverage gate in brief.md matches runtime.coverageCommand.
 *  5. With `--seal`, writes plan-lock.json beside the manifest (refuses to change DONE modules).
 *
 * Usage: node validate-plan-dag.mjs <manifest> [--seal] [--spec <specDir>]
 */
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";

const argv = process.argv.slice(2);
const manifestPath = argv.find((a) => !a.startsWith("--") && argv[argv.indexOf(a) - 1] !== "--spec") || ".spec/plan-manifest.json";
const seal = argv.includes("--seal");
const specDirFlag = argv.includes("--spec") ? argv[argv.indexOf("--spec") + 1] : null;

if (!fs.existsSync(manifestPath)) {
  console.error(`❌ Manifest file not found at: ${manifestPath}`);
  process.exit(1);
}
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8").replace(/^﻿/, ""));

// ---------------------------------------------------------------------------
// KEEP IN SYNC with skills/build/scripts/lib.mjs (expandModules, acId, acText, computeLock)
// ---------------------------------------------------------------------------
const expandModules = (m) => {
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
const AC_RE = /\b((?:AC|TAC)-\d{3,}-[GBDR]?\d{2,})\b/;
const normalizeAC = (ac) => (typeof ac === "string" ? { text: ac } : { id: ac.id || null, text: ac.text || "" });
const acId = (ac) => normalizeAC(ac).id || normalizeAC(ac).text.match(AC_RE)?.[1] || null;
const acText = (ac) => normalizeAC(ac).text.replace(/^\s*\[?(AC|TAC)-\d{3,}-[GBDR]?\d{2,}\]?\s*[:.-]?\s*/, "").trim();
const canonicalJSON = (v) =>
  Array.isArray(v)
    ? `[${v.map(canonicalJSON).join(",")}]`
    : v && typeof v === "object"
      ? `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${canonicalJSON(v[k])}`).join(",")}}`
      : JSON.stringify(v);
const sha256 = (s) => crypto.createHash("sha256").update(s).digest("hex");
const computeLock = (m) => {
  const ticketLocks = {};
  for (const t of m.tickets || []) {
    ticketLocks[t.id] = sha256(canonicalJSON({
      id: t.id,
      featureId: t.featureId || null,
      acceptanceCriteria: (t.acceptanceCriteria || []).map((ac) => ({ id: acId(ac), text: acText(ac) })),
      verificationCommands: t.verificationCommands || [],
    }));
  }
  const featureLocks = {};
  for (const f of m.features || []) {
    featureLocks[f.id] = sha256(canonicalJSON({
      id: f.id,
      acceptanceCriteria: f.acceptanceCriteria || [],
      flows: f.flows || [],
      e2eCommand: f.e2eCommand || null,
      e2eReport: f.e2eReport || null,
      e2eReports: f.e2eReports || [],
      e2eAcceptanceCriteria: f.e2eAcceptanceCriteria || [],
    }));
  }
  return { version: 2, ticketLocks, featureLocks, runtimeLock: sha256(canonicalJSON(m.runtime || {})) };
};

expandModules(manifest);
const errors = [];
const warnings = [];
const modules = Array.isArray(manifest.modules) ? manifest.modules : [];
const byId = new Map(modules.map((m) => [m.id, m]));

// ---------------------------------------------------------------------------
// 1. Module structure
// ---------------------------------------------------------------------------
if (manifest.version !== 3) errors.push(`Manifest version must be 3 (module plan); got ${manifest.version}.`);
if (modules.length === 0) errors.push("Manifest contains zero modules.");
if (modules.length > 12) warnings.push(`${modules.length} modules: tickets are meant to be module-sized (typically 3–8). Merge small ones.`);

const orders = new Set();
const acOwner = new Map();
for (const m of modules) {
  const tag = m.id || "(no id)";
  if (!/^MOD-\d{3}$/.test(m.id || "")) errors.push(`Invalid module id ${JSON.stringify(m.id)} (expected MOD-001).`);
  if (modules.filter((x) => x.id === m.id).length > 1) errors.push(`Duplicate module id ${tag}.`);
  if (!m.title) errors.push(`${tag}: missing title.`);
  if (!Number.isInteger(m.order)) errors.push(`${tag}: missing integer 'order'.`);
  else if (orders.has(m.order)) errors.push(`${tag}: order ${m.order} is used by another module.`);
  else orders.add(m.order);
  if (!["foundation", "module", "integration"].includes(m.type)) errors.push(`${tag}: type must be foundation | module | integration.`);
  if (m.type === "module" && !(m.linkedStories || []).length) errors.push(`${tag}: a business module must link at least one story.`);
  if (!Array.isArray(m.buildsOn) || m.buildsOn.length === 0) errors.push(`${tag}: 'buildsOn' must name the existing code this module calls (platform pieces, earlier modules' entities or endpoints).`);
  if (!Array.isArray(m.scope) || m.scope.length === 0) errors.push(`${tag}: 'scope' must list path globs (e.g. backend/src/modules/<name>/**).`);
  if (!(m.verificationCommands || []).length) errors.push(`${tag}: verificationCommands is empty.`);
  if (!m.e2eCommand) errors.push(`${tag}: missing e2eCommand.`);
  // SPRR's Playwright config refuses to run outside the test runner (it provisions the isolated DB and boots the app).
  const viaRunner = (c) => /scripts\/test-with-postgres-tmpfs\.mjs/.test(c || "");
  if (fs.existsSync("scripts/test-with-postgres-tmpfs.mjs")) {
    if (m.e2eCommand && !viaRunner(m.e2eCommand)) errors.push(`${tag}: e2eCommand must be \`node scripts/test-with-postgres-tmpfs.mjs [--sqlite] --e2e e2e/<module>.spec.ts --reporter=junit\` (bare \`playwright test\` throws in this repo).`);
    for (const c of m.verificationCommands || []) if (/^cargo test/.test(c)) errors.push(`${tag}: verification command "${c}" needs a database; use \`node scripts/test-with-postgres-tmpfs.mjs [--sqlite] <test filter>\`.`);
  }
  if (!(m.acceptanceCriteria || []).length) errors.push(`${tag}: no acceptanceCriteria.`);
  for (const ac of m.acceptanceCriteria || []) {
    const id = acId(ac);
    if (!id) { errors.push(`${tag}: acceptance criterion without AC/TAC id: ${JSON.stringify(acText(ac).slice(0, 60))}`); continue; }
    if (id.startsWith("AC-000-")) continue; // baseline criteria are proved by every module
    if (acOwner.has(id) && acOwner.get(id) !== m.id) errors.push(`${id} is claimed by both ${acOwner.get(id)} and ${m.id}.`);
    acOwner.set(id, m.id);
  }
  for (const id of m.e2eAcceptanceCriteria || []) {
    if (!(m.acceptanceCriteria || []).some((ac) => acId(ac) === id)) errors.push(`${tag}: e2eAcceptanceCriteria ${id} is not in its acceptanceCriteria.`);
  }
}

// ---------------------------------------------------------------------------
// 1b. Technical design: tables, APIs (generated vs hand-built), and which API each screen calls
// ---------------------------------------------------------------------------
const apiOwner = new Map(); // API-nnn -> module
const routeOwner = new Map(); // "METHOD path" -> API id
const calledApis = new Set();
const genTables = new Set(); // gen-crud tables of this and earlier modules
for (const m of [...modules].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))) {
  const tag = m.id || "(no id)";
  const d = m.design;
  if (!d) { errors.push(`${tag}: missing 'design' (tables, apis, screens). The plan decides what is generated, what is hand-built, and which API each screen calls.`); continue; }
  const tables = d.tables || [], apis = d.apis || [], scr = d.screens || [];
  for (const e of m.entities || []) if (!tables.some((t) => t.entity === e)) errors.push(`${tag}: design.tables has no table for ${e}.`);
  for (const t of tables) if (t.source !== "platform") genTables.add(t.name);
  for (const t of tables) if (!t.name || !["gen-crud", "platform", "extends"].includes(t.source)) errors.push(`${tag}: table ${JSON.stringify(t.name)} needs source gen-crud | platform | extends.`);
  for (const a of apis) {
    if (!/^API-\d{3,}$/.test(a.id || "")) { errors.push(`${tag}: API without an API-nnn id (${a.method} ${a.path}).`); continue; }
    if (apiOwner.has(a.id)) errors.push(`${a.id} is defined in both ${apiOwner.get(a.id)} and ${tag}; a later module reuses the earlier id in its screen calls.`);
    apiOwner.set(a.id, tag);
    if (!["generated", "custom", "platform"].includes(a.kind)) errors.push(`${tag}: ${a.id} kind must be generated | custom | platform.`);
    if (!a.path?.startsWith("/api/")) errors.push(`${tag}: ${a.id} needs a path under /api/.`);
    const route = `${a.method} ${a.path}`;
    if (routeOwner.has(route)) errors.push(`${tag}: ${a.id} repeats ${route} (already ${routeOwner.get(route)}); reuse that one.`);
    routeOwner.set(route, a.id);
    if (a.kind === "generated" && !tables.some((t) => t.source !== "platform" && a.path === `/api/${t.name}`)) errors.push(`${tag}: ${a.id} is 'generated' but ${a.path} is not /api/<a gen-crud table of this module>.`);
    if (a.kind === "custom" && !a.why) errors.push(`${tag}: custom ${a.id} ${route} needs 'why' (transition, multi-table write, aggregate, public read, upload/export). A filtered or sorted list is the generated endpoint with query parameters.`);
  }
  for (const tr of m.transitions || []) {
    const n = apis.filter((a) => a.transition === tr).length;
    if (n !== 1) errors.push(`${tag}: ${tr} needs exactly one custom API with "transition": "${tr}" (found ${n}).`);
  }
  for (const id of m.screens || []) {
    const s = scr.find((x) => x.id === id);
    if (!s) { errors.push(`${tag}: design.screens has no entry for ${id}.`); continue; }
    if (!s.route) errors.push(`${tag}: ${id} needs a route.`);
    if (!["crud-view", "custom", "static"].includes(s.build)) errors.push(`${tag}: ${id} needs "build": crud-view (generated CrudView page) | custom | static.`);
    if (s.build === "crud-view" && !genTables.has(s.table)) errors.push(`${tag}: ${id} is a crud-view but "table" ${JSON.stringify(s.table)} is not a generated table of this or an earlier module.`);
    if (s.build === "custom" && !s.why) errors.push(`${tag}: custom screen ${id} needs 'why' (board, calendar, dashboard/report, public page, editor, wizard, multi-entity detail). A list, detail, or form of one entity is a crud-view.`);
    if (s.build !== "static" && !(s.calls || []).length) errors.push(`${tag}: ${id} lists no API calls (or set "build": "static").`);
    for (const c of s.calls || []) {
      const api = String(c).match(/^API-\d{3,}/)?.[0];
      if (!api) errors.push(`${tag}: ${id} call ${JSON.stringify(c)} must start with an API-nnn id.`);
      else if (!apiOwner.has(api)) errors.push(`${tag}: ${id} calls ${api}, which no module up to ${tag} defines.`);
      else calledApis.add(api);
    }
  }
}
for (const m of modules) for (const a of m.design?.apis || []) {
  if (a.kind !== "platform" && !a.internal && !calledApis.has(a.id)) errors.push(`${m.id}: ${a.id} ${a.method} ${a.path} is called by no screen. Remove it, add the call to the screen that uses it, or mark it "internal": true (job, webhook).`);
}

// ---------------------------------------------------------------------------
// 2. Dependencies: exist, earlier order, acyclic
// ---------------------------------------------------------------------------
for (const m of modules) {
  for (const dep of m.dependsOn || []) {
    const d = byId.get(dep);
    if (dep === m.id) errors.push(`${m.id} depends on itself.`);
    else if (!d) errors.push(`${m.id} depends on unknown module ${dep}.`);
    else if (d.order >= m.order) errors.push(`${m.id} (order ${m.order}) depends on ${dep} (order ${d.order}); dependencies must come earlier or the gate starves.`);
  }
}
const visiting = new Set();
const done = new Set();
const visit = (id, trail) => {
  if (done.has(id)) return;
  if (visiting.has(id)) { errors.push(`Circular dependency: ${[...trail, id].join(" -> ")}`); return; }
  visiting.add(id);
  for (const dep of byId.get(id)?.dependsOn || []) if (byId.has(dep)) visit(dep, [...trail, id]);
  visiting.delete(id);
  done.add(id);
};
modules.forEach((m) => visit(m.id, []));

const oqDeleted = new Set((manifest.oqDelta?.toDelete || []).map((o) => o.id));
for (const m of modules) for (const oq of m.blockedByOQ || []) if (oqDeleted.has(oq)) errors.push(`${m.id} is blocked by ${oq}, which oqDelta marks for deletion.`);

// ---------------------------------------------------------------------------
// 3. Spec coverage
// ---------------------------------------------------------------------------
const specDir = specDirFlag || manifest.specDir || path.dirname(manifestPath);
const readSpec = (name) => {
  const p = path.resolve(specDir, name);
  if (fs.existsSync(p)) return fs.readFileSync(p, "utf8");
  warnings.push(`${name} not found in ${specDir}; its coverage was not checked.`);
  return null;
};
const ids = (text, re) => [...new Set(text?.match(re) || [])];
const owned = (field) => new Set(modules.flatMap((m) => m[field] || []));

const coverage = [
  ["stories.md", /US-\d{3,}/g, "linkedStories", "user story"],
  ["brd.md", /FLOW-\d{2,}/g, "flows", "flow"],
  ["domain.md", /ENT-\d{2,}/g, "entities", "entity"],
  ["screens.md", /SCR-\d{2,}/g, "screens", "screen"],
];
for (const [file, re, field, label] of coverage) {
  const text = readSpec(file);
  if (!text) continue;
  const defined = ids(text, re);
  const claimed = owned(field);
  for (const id of defined) if (!claimed.has(id)) errors.push(`${label} ${id} (${file}) is not owned by any module (${field}).`);
  for (const id of claimed) if (!defined.includes(id)) errors.push(`A module references ${id} in ${field}, but ${file} does not define it.`);
}
const stories = readSpec("stories.md");
for (const id of ids(stories, /AC-\d{3,}-[GBDR]?\d{2,}/g)) {
  if (!id.startsWith("AC-000-") && !acOwner.has(id)) errors.push(`Acceptance criterion ${id} (stories.md) is not owned by any module.`);
}

// ---------------------------------------------------------------------------
if (fs.existsSync("scripts/test-with-postgres-tmpfs.mjs")) {
  if (manifest.runtime?.startCommand) errors.push("runtime.startCommand must be null: the E2E runner boots backend and Vite itself on an isolated test database.");
  if (!/scripts\/test-with-postgres-tmpfs\.mjs.*--e2e/.test(manifest.runtime?.fullE2eCommand || "")) errors.push("runtime.fullE2eCommand must be `node scripts/test-with-postgres-tmpfs.mjs [--sqlite] --e2e --reporter=junit`.");
}

// 4. Coverage gate decision (brief.md) vs runtime.coverageCommand
// ---------------------------------------------------------------------------
const gate = readSpec("brief.md")?.match(/Coverage gate:\s*\**\s*([^\s*|]+)/i)?.[1];
if (gate && /^\d+%?$/.test(gate) && !manifest.runtime?.coverageCommand) errors.push(`brief.md sets Coverage gate: ${gate}, but runtime.coverageCommand is missing.`);
if (gate && /^off$/i.test(gate) && manifest.runtime?.coverageCommand) warnings.push("brief.md says Coverage gate: off, but runtime.coverageCommand is set.");

// ---------------------------------------------------------------------------
// 5. Seal
// ---------------------------------------------------------------------------
const lockPath = path.join(path.dirname(path.resolve(manifestPath)), "plan-lock.json");
const existingLock = fs.existsSync(lockPath) ? JSON.parse(fs.readFileSync(lockPath, "utf8").replace(/^﻿/, "")) : null;
const computed = computeLock(manifest);
if (existingLock && seal) {
  const changed = modules.filter((m) => m.status === "DONE" && existingLock.ticketLocks?.[m.id] && existingLock.ticketLocks[m.id] !== computed.ticketLocks[m.id]).map((m) => m.id);
  if (changed.length) errors.push(`Refusing to re-seal: DONE module contracts changed (${changed.join(", ")}). Add new modules instead of editing completed ones.`);
}

if (warnings.length) console.warn("Warnings:\n" + warnings.map((w) => `  - ${w}`).join("\n"));
if (errors.length) {
  console.error("❌ Plan validation failed:\n" + errors.map((e) => `  - ${e}`).join("\n"));
  process.exit(1);
}

if (seal) {
  const lock = {
    version: 2,
    sealedAt: new Date().toISOString(),
    ...computed,
    planHash: sha256(canonicalJSON({ ticketLocks: computed.ticketLocks, featureLocks: computed.featureLocks, runtimeLock: computed.runtimeLock })),
  };
  fs.writeFileSync(lockPath, JSON.stringify(lock, null, 2) + "\n", "utf8");
  console.log(`🔒 ${existingLock ? "Re-sealed" : "Sealed"} plan at ${lockPath}.`);
}

const order = [...modules].sort((a, b) => a.order - b.order).map((m) => m.id);
console.log(`✅ Plan valid: ${modules.length} module(s), build order ${order.join(" → ")}.`);
