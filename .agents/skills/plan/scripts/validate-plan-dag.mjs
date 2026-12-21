#!/usr/bin/env node
/**
 * skills/plan/scripts/validate-plan-dag.mjs
 * Validates a v4 module plan (plan-manifest.json with `modules`):
 *  1. Module structure: ids, order, scope globs, ACs, verification commands, e2e gate.
 *     One primary table per build module (mapper/tag/platform/extends excluded; no cap),
 *     exactly one trailing `qualification` module, duplicate ownership is an error.
 *  2. Dependencies exist, are acyclic, and point only at earlier modules (gates run in `order`).
 *  3. Spec coverage: every US, non-baseline AC, FLOW, ENT, SCR, and TR from the requirement
 *     folder is owned by exactly one module; references point at ids that exist.
 *  4. Context contract present; cross-module file edits covered by declared seams;
 *     screen hosts owned same/earlier; one route written by one module.
 *  5. Library-first design: gen-crud tables declare dbmr shape (scope/version/safeDelete/
 *     unique/search/relations/fk), ?include= resolves to a relation, custom `why` is a
 *     closed enum, no custom export over a generated table, screens name library parts.
 *  6. Coverage gate in brief.md matches runtime.coverageCommand.
 *  7. With `--seal`, writes plan-lock.json beside the manifest (refuses to change DONE modules).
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
      dependsOn: t.dependsOn || [],
      design: t.design || null,
      proves: t.proves || [],
      deferredCriteria: t.deferredCriteria || [],
      oq: (m.oqDelta?.toAdd || []).filter((e) => e.module === t.id),
      scope: t.scope || [],
      filesToModify: t.filesToModify || [],
      contextContract: m.contextContract || {},
      parallel: t.parallel === true,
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
if (manifest.version !== 4) errors.push(`Manifest version must be 4 (one-table-per-module plan); got ${manifest.version}. v3 manifests no longer validate: re-plan and re-seal.`);
if (modules.length === 0) errors.push("Manifest contains zero modules (expected top-level \"modules\": [...], with \"linkedStories\" and \"oqDelta\" at root).");
// No module-count cap and no minimum module size: a 30-50 module requirement plans
// 30-50 build modules. Sizing is one primary table per module (checked in 1b).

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
  if (!["foundation", "module", "integration", "qualification"].includes(m.type)) errors.push(`${tag}: type must be foundation | module | integration | qualification.`);
  // No linkedStories requirement: under one-table-per-module sizing a child table
  // (sections, custom_field_values) may own no story of its own — its proof ACs are
  // split from the host story. Exactly-once US coverage (section 3) still applies.
  if (!Array.isArray(m.buildsOn) || m.buildsOn.length === 0) errors.push(`${tag}: 'buildsOn' must name the existing code this module calls (platform pieces, earlier modules' entities or endpoints).`);
  if (!Array.isArray(m.scope) || m.scope.length === 0) errors.push(`${tag}: 'scope' must list path globs (e.g. backend/src/modules/<name>/**).`);
  if (!(m.verificationCommands || []).length) errors.push(`${tag}: verificationCommands is empty.`);
  if (m.type !== "qualification" && !(m.verificationCommands || []).some((c) => String(c).includes("pnpm run test -- --fast"))) errors.push(`${tag}: verificationCommands must include the full OQ run (\`pnpm run test -- --fast\`) before this module commits — a later module that breaks an earlier OQ must fail its own gate.`);
  // The whole backend suite grows ~23s per module; verify-ticket's default 600s cap is reached around MOD-012.
  const buildCount = modules.filter((x) => x.type === "module" || x.type === "foundation").length;
  if (buildCount > 8 && Number(manifest.runtime?.verifyTimeoutMs ?? 600000) < 1200000) warnings.push(`runtime.verifyTimeoutMs is ${manifest.runtime?.verifyTimeoutMs ?? 600000}; with ${buildCount} build modules the whole backend suite is projected to exceed 600s around MOD-012. Set 1200000.`);
  if (!m.e2eCommand) errors.push(`${tag}: missing e2eCommand.`);
  // SPRR's Playwright config refuses to run outside the test runner (it provisions the isolated DB and boots the app).
  const viaRunner = (c) => /scripts\/test\.mjs/.test(c || "");
  if (fs.existsSync("scripts/test.mjs")) {
    if (m.e2eCommand && !viaRunner(m.e2eCommand)) errors.push(`${tag}: e2eCommand must be \`node scripts/test.mjs --e2e e2e/<module>.spec.ts --reporter=junit\` (bare \`playwright test\` throws in this repo).`);
    for (const c of m.verificationCommands || []) if (/^cargo test/.test(c)) errors.push(`${tag}: verification command "${c}" needs a database; use \`node scripts/test.mjs <test filter>\`.`);
  }
  for (const c of [...(m.verificationCommands || []), m.e2eCommand || ""]) if (/\b(createdb|dropdb|psql)\b|DATABASE_URL=/.test(String(c))) errors.push(`${tag}: verification command "${c}" provisions a database by hand — only \`node scripts/test.mjs\` may provision the isolated test database (hand-rolled URLs cost minutes per test and can hang).`);
  if (!(m.acceptanceCriteria || []).length) errors.push(`${tag}: no acceptanceCriteria.`);
  for (const ac of m.acceptanceCriteria || []) {
    const raw = typeof ac === "string" ? ac : ac.id || ac.text || "";
    if (m.type === "qualification") {
      if (!/^QC-\d{3,}-\d{2,}$/.test(raw.trim())) errors.push(`${tag}: qualification criterion must be a QC-nnn-nn id: ${JSON.stringify(raw.slice(0, 60))}`);
      continue;
    }
    const id = acId(ac);
    if (!id) { errors.push(`${tag}: acceptance criterion without AC/TAC id: ${JSON.stringify(acText(ac).slice(0, 60))}`); continue; }
    if (typeof ac === "string" || !ac.text || !String(ac.text).trim()) errors.push(`${tag}: criterion ${id} must be an {id, text} object carrying the verbatim text from stories.md — a bare id is opaque to the build session that must write its test.`);
    if (id.startsWith("AC-000-")) continue; // baseline criteria are proved by every module
    if (acOwner.has(id) && acOwner.get(id) !== m.id) errors.push(`${id} is claimed by both ${acOwner.get(id)} and ${m.id}.`);
    acOwner.set(id, m.id);
  }
  for (const id of m.e2eAcceptanceCriteria || []) {
    if (!(m.acceptanceCriteria || []).some((ac) => acId(ac) === id)) errors.push(`${tag}: e2eAcceptanceCriteria ${id} is not in its acceptanceCriteria.`);
  }
}

// ---------------------------------------------------------------------------
// 1a. Types, qualification ticket, duplicate ownership, context contract & seams
// ---------------------------------------------------------------------------
// Exactly-once ownership for every spec id space (ACs are checked in 1, TRs in 3).
for (const [field, label] of [["linkedStories", "user story"], ["entities", "entity"], ["screens", "screen"], ["flows", "flow"], ["transitions", "transition"]]) {
  const owner = new Map();
  for (const m of modules) for (const id of m[field] || []) {
    if (owner.has(id) && owner.get(id) !== m.id) errors.push(`${label} ${id} is owned by both ${owner.get(id)} and ${m.id} (exactly one owner allowed).`);
    owner.set(id, m.id);
  }
}
const foundations = modules.filter((m) => m.type === "foundation");
if (foundations.length > 1) errors.push(`At most one foundation module is allowed; got ${foundations.map((m) => m.id).join(", ")}.`);
if (foundations.length === 1 && modules.length > 1 && foundations[0].order !== Math.min(...modules.map((m) => m.order))) errors.push(`${foundations[0].id}: a foundation module must be first (lowest order).`);
const integrations = modules.filter((m) => m.type === "integration");
if (integrations.length > 1) errors.push(`At most one integration module is allowed; got ${integrations.map((m) => m.id).join(", ")}.`);
const qualifications = modules.filter((m) => m.type === "qualification");
if (qualifications.length !== 1) errors.push(`Exactly one qualification module is required (the closing OQ/full-E2E ticket); got ${qualifications.length}.`);
if (integrations.length === 1 && modules.length > 2) {
  const sortedOrders = modules.map((m) => m.order).sort((a, b) => a - b);
  const expectedIntegrationOrder = qualifications.length === 1 ? sortedOrders[sortedOrders.length - 2] : sortedOrders[sortedOrders.length - 1];
  if (integrations[0].order !== expectedIntegrationOrder) {
    warnings.push(`${integrations[0].id}: integration module is at order ${integrations[0].order}; Core Rule 2 expects it second-to-last (order ${expectedIntegrationOrder}, right before qualification) so cross-module flows run after all feature modules.`);
  }
}
const deferredIds = new Set();
for (const m of modules) {
  const ownAcs = new Set((m.acceptanceCriteria || []).map(acId).filter(Boolean));
  for (const d of m.deferredCriteria || []) {
    if (!ownAcs.has(d.id)) errors.push(`${m.id}: deferredCriteria ${d.id} is not in its acceptanceCriteria.`);
    const target = byId.get(d.to);
    if (!target) errors.push(`${m.id}: deferredCriteria ${d.id} points at unknown module ${d.to}.`);
    else if (target.order <= m.order) errors.push(`${m.id}: deferredCriteria ${d.id} must defer to a later module (got ${d.to}, order ${target.order}).`);
    deferredIds.add(d.id);
  }
}
for (const q of qualifications) {
  const tag = q.id;
  const maxOrder = Math.max(...modules.map((m) => m.order));
  if (q.order !== maxOrder) errors.push(`${tag}: the qualification module must be last (highest order).`);
  for (const other of modules) if (other.id !== q.id && !(q.dependsOn || []).includes(other.id)) errors.push(`${tag}: qualification must depend on every other module; missing ${other.id}.`);
  for (const f of ["linkedStories", "linkedRequirements", "entities", "screens", "transitions", "flows"]) if ((q[f] || []).length) errors.push(`${tag}: qualification owns no ${f} (it proves other modules' criteria, it does not own spec ids).`);
  if (q.design && ((q.design.tables || []).length || (q.design.apis || []).length || (q.design.screens || []).length)) errors.push(`${tag}: qualification design must be empty (no tables/apis/screens of its own).`);
  const requires = q.qualification?.requires || [];
  const allowedReq = ["oq", "full", "e2e", "release", "audit", "drift", "coverage"];
  for (const r of requires) if (!allowedReq.includes(r)) errors.push(`${tag}: qualification.requires entry ${JSON.stringify(r)} is not one of ${allowedReq.join("|")}.`);
  for (const need of ["oq", "full", "e2e", "release", "audit", "drift"]) if (!requires.includes(need)) errors.push(`${tag}: qualification.requires must include "${need}".`);
  if (requires.includes("coverage") && !manifest.runtime?.coverageCommand) errors.push(`${tag}: requires includes "coverage" but runtime.coverageCommand is not set (brief Coverage gate).`);
  if (manifest.runtime?.coverageCommand && !requires.includes("coverage")) errors.push(`${tag}: runtime.coverageCommand is set but qualification.requires lacks "coverage".`);
  const vc = q.verificationCommands || [];
  if (!vc.some((c) => /pnpm run test -- --fast/.test(c))) errors.push(`${tag}: verificationCommands must run the fast OQ suite (\`pnpm run test -- --fast\`).`);
  if (!vc.some((c) => /^pnpm run test(\s|$)/.test(c) && !/--fast/.test(c))) errors.push(`${tag}: verificationCommands must run the full suite (\`pnpm run test\`).`);
  if (manifest.runtime?.fullE2eCommand && q.e2eCommand !== manifest.runtime.fullE2eCommand) errors.push(`${tag}: e2eCommand must equal runtime.fullE2eCommand (the full E2E run).`);
  const proves = new Set(q.proves || []);
  if (!proves.size) errors.push(`${tag}: proves[] is required (every E2E AC, FLOW, and deferred AC).`);
  for (const m of modules) {
    if (m.id === q.id) continue;
    for (const id of m.e2eAcceptanceCriteria || []) if (!proves.has(id)) errors.push(`${tag}: proves[] is missing E2E criterion ${id} (owned by ${m.id}).`);
    for (const id of m.flows || []) if (!proves.has(id)) errors.push(`${tag}: proves[] is missing flow ${id} (owned by ${m.id}).`);
  }
  for (const id of deferredIds) if (!proves.has(id)) errors.push(`${tag}: proves[] is missing deferred criterion ${id}.`);
  for (const e of manifest.oqDelta?.toAdd || []) if (!proves.has(e.id)) errors.push(`${tag}: proves[] is missing defined OQ ${e.id} (oqDelta.toAdd).`);
}
// OQ definitions: every build/integration module defines at least one Operational
// Qualification in oqDelta.toAdd (next free OQ-NNN after the existing
// OQ_DEFINITIONS in scripts/run-full-suite.mjs; tests = planned backend test names).
{
  const oqAdds = manifest.oqDelta?.toAdd || [];
  const seenOq = new Set();
  for (const e of oqAdds) {
    const otag = e.id || "(OQ)";
    if (!/^OQ-\d{3,}$/.test(e.id || "")) errors.push(`oqDelta.toAdd: ${JSON.stringify(e.id)} must be an OQ-NNN id (next free number after the existing OQ_DEFINITIONS).`);
    if (seenOq.has(e.id)) errors.push(`oqDelta.toAdd: duplicate OQ id ${e.id}.`);
    seenOq.add(e.id);
    const owner = byId.get(e.module);
    if (!owner) errors.push(`${otag}: module ${JSON.stringify(e.module)} is not a module in this plan.`);
    else if (owner.type === "qualification") errors.push(`${otag}: an OQ entry belongs to a build/integration module, not the qualification module.`);
    if (!e.title || !String(e.title).trim()) errors.push(`${otag}: OQ entry needs a title.`);
    if (!(e.tests || []).length || (e.tests || []).some((t) => typeof t !== "string" || !t.trim())) errors.push(`${otag}: OQ entry needs tests[] — the planned backend test names that prove it (registered in OQ_DEFINITIONS at build).`);
  }
  for (const m of modules) {
    if (m.type === "qualification") continue;
    if (!oqAdds.some((e) => e.module === m.id)) errors.push(`${m.id}: no OQ defined in oqDelta.toAdd — every build module defines at least one OQ (id, title, gxp, and the planned backend test names under tests[]).`);
  }
  // Deferred criteria must be routed: the target module's OQ tests must name the
  // planned test for the deferred AC, so the module that can prove it is obliged to.
  for (const m of modules) for (const d of m.deferredCriteria || []) {
    const norm = d.id.toLowerCase().replace(/-/g, "_");
    const targetTests = oqAdds.filter((e) => e.module === d.to).flatMap((e) => e.tests || []);
    if (!targetTests.some((t) => t.toLowerCase().replace(/-/g, "_").includes(norm))) errors.push(`${m.id}: deferred ${d.id} -> ${d.to} is not routed — ${d.to}'s oqDelta tests[] must contain its planned test name (containing ${norm}), and its ticket lists it under incoming deferred criteria.`);
  }
}
// Optional parallel scheduling: `parallel: true` opts a module into concurrent build
// with other modules at the same DAG level. Safe only when same-level parallel modules
// share no owned files (declared wiring files excluded — merged serially by the integrator)
// and no seam targets a same-level module. Absent/false (the default) means sequential.
{
  const WIRING = new Set(["backend/src/modules/mod.rs", "backend/src/lib.rs", "backend/src/openapi.rs", "backend/src/modules/rbac/mod.rs", "backend/tests/integration_tests.rs", "scripts/run-full-suite.mjs", "frontend/src/routes/+layout.svelte", "frontend/src/lib/router/index.svelte.ts", "frontend/src/lib/api/schema.d.ts", "frontend/src/lib/api/index.ts", "frontend/openapi.json"]);
  const levelOf = new Map();
  const level = (id, seen = new Set()) => {
    if (levelOf.has(id)) return levelOf.get(id);
    if (seen.has(id)) return 0;
    seen.add(id);
    const deps = (byId.get(id)?.dependsOn || []).filter((d) => byId.has(d));
    const l = deps.length ? 1 + Math.max(...deps.map((d) => level(d, seen))) : 1;
    levelOf.set(id, l);
    return l;
  };
  modules.forEach((m) => level(m.id));
  const byLevel = new Map();
  for (const m of modules) { const l = levelOf.get(m.id); if (!byLevel.has(l)) byLevel.set(l, []); byLevel.get(l).push(m); }
  for (const m of modules) {
    if (!m.parallel) continue;
    if (m.type !== "module") errors.push(`${m.id}: parallel:true is only allowed on build modules (integration/qualification are barriers).`);
    const peers = (byLevel.get(levelOf.get(m.id)) || []).filter((x) => x.id !== m.id && x.parallel);
    if (!peers.length) warnings.push(`${m.id}: parallel:true but no other parallel module at DAG level ${levelOf.get(m.id)} — the flag has no effect.`);
    for (const p of peers) {
      if (m.id > p.id) continue; // report each pair once
      const mine = new Set((m.filesToModify || []).filter((f) => !WIRING.has(f)));
      const overlap = (p.filesToModify || []).filter((f) => !WIRING.has(f) && mine.has(f));
      if (overlap.length) errors.push(`${m.id} and ${p.id} are both parallel at DAG level ${levelOf.get(m.id)} but share owned files (${overlap.join(", ")}) — parallel modules must be file-disjoint outside declared wiring files.`);
    }
    for (const s of manifest.contextContract?.seams || []) {
      if (s.owner !== m.id) continue;
      for (const other of s.modules || []) if (other !== m.id && byId.has(other) && levelOf.get(other) === levelOf.get(m.id)) errors.push(`${m.id}: seam ${s.id} targets same-level module ${other} — a parallel module's seams may only touch earlier-level modules.`);
    }
  }
}
const cc = manifest.contextContract;
if (!cc || typeof cc !== "object") errors.push("Manifest is missing 'contextContract' (shell, conventions, seams) — every build session re-reads it; see plan-templates.md.");
else {
  if (!cc.shell || !String(cc.shell).trim()) errors.push("contextContract.shell is required (the shared chrome/host map every screen mounts into).");
  if (!Array.isArray(cc.conventions)) errors.push("contextContract.conventions must be an array (may be empty).");
  if (!Array.isArray(cc.seams)) errors.push("contextContract.seams must be an array (may be empty when no module touches another's scope).");
  for (const s of cc.seams || []) {
    const stag = s.id || "(seam)";
    if (!byId.has(s.owner)) errors.push(`${stag}: seam owner ${JSON.stringify(s.owner)} is not a module in this plan.`);
    for (const mid of s.modules || []) if (!byId.has(mid)) errors.push(`${stag}: seam lists unknown module ${mid}.`);
    if (!(s.files || []).length) errors.push(`${stag}: seam must list the exact cross-module files it touches.`);
    if (!s.description || !String(s.description).trim()) errors.push(`${stag}: seam needs a description (what cross-scope work, and why it cannot live in the owner).`);
  }
}
const seamCovers = (ownerId, file) => (cc?.seams || []).some((s) => s.owner === ownerId && (s.files || []).includes(file));
const scopePrefix = (glob) => {
  const head = String(glob).split("*")[0].replace(/\/$/, "") + "/";
  return head.split("/").filter(Boolean).length >= 3 ? head : null; // ignore broad prefixes like migrations/
};
for (const m of modules) {
  const ownPrefixes = (m.scope || []).map(scopePrefix).filter(Boolean);
  for (const f of m.filesToModify || []) {
    if (ownPrefixes.some((p) => f.startsWith(p))) continue;
    const foreign = modules.filter((o) => o.id !== m.id && (o.scope || []).map(scopePrefix).filter(Boolean).some((p) => f.startsWith(p)));
    if (foreign.length && !seamCovers(m.id, f)) errors.push(`${m.id}: filesToModify lists ${f}, which is inside ${foreign.map((o) => o.id).join(", ")}'s scope — declare it in a seam owned by ${m.id} (contextContract.seams) or remove it.`);
  }
}

// ---------------------------------------------------------------------------
// 1b. Technical design: tables, APIs (generated vs hand-built), and which API each screen calls
// ---------------------------------------------------------------------------
const apiOwner = new Map(); // API-nnn -> module
const apiDefs = new Map(); // API-nnn -> api object
const routeOwner = new Map(); // "METHOD path" -> API id
const calledApis = new Set();
const genTables = new Set(); // gen-crud tables of this and earlier modules
const CUSTOM_WHY = ["transition", "multi-table write", "aggregate", "public read", "upload", "export", "search"];
const PLATFORM_TABLES = new Set(["users", "tenants", "files", "audit_logs", "roles", "memberships", "invites", "api_keys", "jobs", "job_schedules", "outbox", "email_outbox"]);
const allGenTables = new Set(modules.flatMap((m) => (m.design?.tables || []).filter((t) => t.source === "gen-crud").map((t) => t.name)));
const tableRelations = new Map(); // table -> Set(relation names), across the whole plan
for (const m of modules) for (const t of m.design?.tables || []) tableRelations.set(t.name, new Set((t.relations || []).map((r) => r.name)));
const screenOwnerModule = new Map(); // SCR id -> owning module (from modules[].screens)
for (const m of modules) for (const id of m.screens || []) screenOwnerModule.set(id, m);
const screenRouteOwner = new Map(); // route base -> module id (one writer per route)
for (const m of [...modules].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))) {
  const tag = m.id || "(no id)";
  const d = m.design;
  if (!d) { errors.push(`${tag}: missing 'design' (tables, apis, screens). The plan decides what is generated, what is hand-built, and which API each screen calls.`); continue; }
  const tables = d.tables || [], apis = d.apis || [], scr = d.screens || [];
  for (const e of m.entities || []) if (!tables.some((t) => t.entity === e)) errors.push(`${tag}: design.tables has no table for ${e}.`);
  for (const t of tables) if (t.source !== "platform") genTables.add(t.name);
  for (const t of tables) if (!t.name || !["gen-crud", "platform", "extends"].includes(t.source)) errors.push(`${tag}: table ${JSON.stringify(t.name)} needs source gen-crud | platform | extends.`);
  // Cohesive capability sizing: a build module owns 1+ primary tables (satellite/child tables fold in;
  // mappers/tags/platform never count alone). Warn on tiny 0-screen micro-modules that waste session overhead.
  const primaries = tables.filter((t) => (t.source === "gen-crud" || t.source === "extends") && !t.mapper && !t.tag);
  if (m.type === "module" || m.type === "foundation") {
    if (primaries.length < 1) errors.push(`${tag}: a ${m.type} module must own at least one primary table (gen-crud or extends); found 0.`);
    const ownAcCount = (m.acceptanceCriteria || []).filter((ac) => !String(acId(ac) || "").startsWith("AC-000-")).length;
    if (m.type === "module" && (m.screens || []).length === 0 && ownAcCount < 4) {
      warnings.push(`${tag}: micro-module (0 screens, ${ownAcCount} own ACs) — fold it into its owner capability module to cut session/gate overhead and keep modules independently testable.`);
    }
  } else if (m.type === "integration" && primaries.length) {
    errors.push(`${tag}: an integration module owns no primary table (found ${primaries.map((t) => t.name).join(", ")}); those tables belong to their own modules.`);
  }
  for (const t of tables) {
    if (t.source !== "gen-crud") continue;
    const tt = `${tag}: table ${t.name}`;
    if (!t.scopeColumn || typeof t.scopeColumn !== "string") errors.push(`${tt} needs "scopeColumn" (tenant scope, normally "tenant_id") — declare the dbmr shape the generator consumes.`);
    if (typeof t.versioned !== "boolean") errors.push(`${tt} needs "versioned": true|false (optimistic locking).`);
    if (typeof t.safeDelete !== "boolean") errors.push(`${tt} needs "safeDelete": true|false (soft delete / Trash).`);
    if (!Array.isArray(t.unique)) errors.push(`${tt} needs "unique": [] (list every unique column/index, [] if none).`);
    if (!Array.isArray(t.search)) errors.push(`${tt} needs "search": [] (searchable columns, [] if none).`);
    if (!Array.isArray(t.relations)) errors.push(`${tt} needs "relations": [] ({name, kind: belongs_to|has_many|has_one|many_to_many, table} — every ?include= must resolve here).`);
    for (const r of t.relations || []) if (!r.name || !["belongs_to", "has_many", "has_one", "many_to_many"].includes(r.kind) || !r.table) errors.push(`${tt}: relation ${JSON.stringify(r.name)} needs name, kind belongs_to|has_many|has_one|many_to_many, and table.`);
    for (const fk of t.fk || []) {
      if (!fk.column || !fk.table) { errors.push(`${tt}: fk entry needs {column, table}.`); continue; }
      if (!genTables.has(fk.table) && !PLATFORM_TABLES.has(fk.table)) errors.push(`${tt}: fk ${fk.column} references ${fk.table}, which no module up to ${tag} declares (migration order would break — declare the referenced table earlier or same module).`);
    }
  }
  for (const a of apis) {
    if (!/^API-\d{3,}$/.test(a.id || "")) { errors.push(`${tag}: API without an API-nnn id (${a.method} ${a.path}).`); continue; }
    if (apiOwner.has(a.id)) errors.push(`${a.id} is defined in both ${apiOwner.get(a.id)} and ${tag}; a later module reuses the earlier id in its screen calls.`);
    apiOwner.set(a.id, tag);
    apiDefs.set(a.id, a);
    if (!["generated", "custom", "platform"].includes(a.kind)) errors.push(`${tag}: ${a.id} kind must be generated | custom | platform.`);
    if (!a.path?.startsWith("/api/")) errors.push(`${tag}: ${a.id} needs a path under /api/.`);
    const route = `${a.method} ${a.path}`;
    if (routeOwner.has(route)) errors.push(`${tag}: ${a.id} repeats ${route} (already ${routeOwner.get(route)}); reuse that one.`);
    routeOwner.set(route, a.id);
    if (a.kind === "generated" && !tables.some((t) => t.source !== "platform" && a.path === `/api/${t.name}`)) errors.push(`${tag}: ${a.id} is 'generated' but ${a.path} is not /api/<a gen-crud table of this module>.`);
    if (a.kind === "custom" && !CUSTOM_WHY.includes(a.why)) errors.push(`${tag}: custom ${a.id} ${route} needs 'why' from the closed enum (${CUSTOM_WHY.join(" | ")}); got ${JSON.stringify(a.why)}. A filtered or sorted list is the generated endpoint with query parameters.`);
    if (a.kind === "custom" && a.why === "export") {
      const exp = a.path.match(/^\/api\/([a-z0-9_]+)\/export\/?$/i);
      if (exp && allGenTables.has(exp[1])) errors.push(`${tag}: custom ${a.id} ${route} re-implements export for generated table ${exp[1]} — dbmr serves it as GET /api/${exp[1]}?output_content_type=csv|xml; use the generated endpoint.`);
    }
  }
  for (const tr of m.transitions || []) {
    const n = apis.filter((a) => a.transition === tr || (a.kind === "generated" && Array.isArray(a.transitions) && a.transitions.includes(tr))).length;
    if (n !== 1) errors.push(`${tag}: ${tr} needs exactly one API (custom with "transition": "${tr}" or generated with "transitions": [..., "${tr}"]) (found ${n}).`);
  }
  for (const id of m.screens || []) {
    const s = scr.find((x) => x.id === id);
    if (!s) { errors.push(`${tag}: design.screens has no entry for ${id}.`); continue; }
    if (!s.route) errors.push(`${tag}: ${id} needs a route.`);
    if (!["crud-view", "custom", "static"].includes(s.build)) errors.push(`${tag}: ${id} needs "build": crud-view (generated CrudView page) | custom | static.`);
    if (s.build === "crud-view" && !genTables.has(s.table)) errors.push(`${tag}: ${id} is a crud-view but "table" ${JSON.stringify(s.table)} is not a generated table of this or an earlier module.`);
    if (s.build === "custom" && !s.why) errors.push(`${tag}: custom screen ${id} needs 'why' (board, calendar, dashboard/report, public page, editor, wizard, multi-entity detail). A list, detail, or form of one entity is a crud-view.`);
    if (!s.library || typeof s.library !== "object") errors.push(`${tag}: ${id} needs a "library" contract (crud-view: {component: "CrudView"}; custom: {components: [...]} naming the library components it is built from; static: {components: []}).`);
    else if (s.build === "crud-view" && s.library.component !== "CrudView") errors.push(`${tag}: ${id} is crud-view but library.component is ${JSON.stringify(s.library.component)}, not "CrudView".`);
    else if (s.build === "custom" && !(s.library.components || []).length) errors.push(`${tag}: custom screen ${id} must name its library components in library.components (FilterBar, Drawer, CommandPalette, Stepper, charts, ...) — "custom" is not a component; hand-rolling a shipped widget is a defect.`);
    const routeBase = String(s.route || "").split("?")[0];
    if (routeBase) {
      const prev = screenRouteOwner.get(routeBase);
      if (prev && prev !== m.id) errors.push(`${tag}: ${id} writes route ${routeBase}, already written by ${prev} — one route is owned by one module (declare host instead of co-writing).`);
      screenRouteOwner.set(routeBase, m.id);
    }
    if (s.host) {
      const hostMod = screenOwnerModule.get(s.host);
      if (!hostMod) errors.push(`${tag}: ${id} declares host ${s.host}, which no module owns.`);
      else if (hostMod.order > m.order) errors.push(`${tag}: ${id} is hosted by ${s.host} (MOD ${hostMod.id}, order ${hostMod.order}), built later — a screen's host must be owned same/earlier, or move ${id} to the host's module via a seam.`);
    }
    if (s.build !== "static" && !(s.calls || []).length) errors.push(`${tag}: ${id} lists no API calls (or set "build": "static").`);
    for (const c of s.calls || []) {
      const api = String(c).match(/^API-\d{3,}/)?.[0];
      if (!api) errors.push(`${tag}: ${id} call ${JSON.stringify(c)} must start with an API-nnn id.`);
      else if (!apiOwner.has(api)) errors.push(`${tag}: ${id} calls ${api}, which no module up to ${tag} defines.`);
      else {
        calledApis.add(api);
        const inc = String(c).match(/[?&]include=([\w,]+)/);
        const def = apiDefs.get(api);
        if (inc && def?.kind === "generated") {
          const tbl = def.path.replace(/^\/api\//, "").split("/")[0];
          const rels = tableRelations.get(tbl) || new Set();
          for (const name of inc[1].split(",")) if (!rels.has(name)) errors.push(`${tag}: ${id} calls ${api} ?include=${name}, but ${tbl} declares no relation "${name}" — gen-crud cannot emit it. Declare the relation on ${tbl} or drop the include.`);
        }
      }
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
{
  const definedUs = new Set(ids(stories, /US-\d{3,}/g));
  for (const e of manifest.oqDelta?.toAdd || []) for (const us of e.stories || []) if (definedUs.size && !definedUs.has(us)) errors.push(`${e.id}: oqDelta entry references story ${us}, which stories.md does not define.`);
}
const domainText = readSpec("domain.md");
if (domainText) {
  const definedTr = ids(domainText, /TR-\d{2,}/g);
  const ownedTr = owned("transitions");
  for (const id of definedTr) if (!ownedTr.has(id)) errors.push(`Transition ${id} (domain.md) is not owned by any module (transitions).`);
  for (const id of ownedTr) if (!definedTr.includes(id)) errors.push(`A module references transition ${id}, but domain.md does not define it.`);
}

// ---------------------------------------------------------------------------
if (fs.existsSync("scripts/test.mjs")) {
  if (manifest.runtime?.startCommand) errors.push("runtime.startCommand must be null: the E2E runner boots backend and Vite itself on an isolated test database.");
  if (!/scripts\/test\.mjs.*--e2e/.test(manifest.runtime?.fullE2eCommand || "")) errors.push("runtime.fullE2eCommand must be `node scripts/test.mjs --e2e --reporter=junit`.");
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
    contextHash: sha256(canonicalJSON(manifest.contextContract || {})),
    planHash: sha256(canonicalJSON({ ticketLocks: computed.ticketLocks, featureLocks: computed.featureLocks, runtimeLock: computed.runtimeLock, contextHash: sha256(canonicalJSON(manifest.contextContract || {})) })),
  };
  fs.writeFileSync(lockPath, JSON.stringify(lock, null, 2) + "\n", "utf8");
  console.log(`🔒 ${existingLock ? "Re-sealed" : "Sealed"} plan at ${lockPath}.`);
}

const order = [...modules].sort((a, b) => a.order - b.order).map((m) => m.id);
console.log(`✅ Plan valid: ${modules.length} module(s), build order ${order.join(" → ")}.`);
