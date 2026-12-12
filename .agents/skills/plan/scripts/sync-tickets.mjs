#!/usr/bin/env node
/**
 * skills/plan/scripts/sync-tickets.mjs
 * Multi-Provider Two-Pass Ticket Synchronizer for the Top 20 Dev Ticketing Tools + Local .spec/
 *
 * Usage:
 *   node sync-tickets.mjs --manifest .spec/plan-manifest.json --provider <provider-id> [--project <key>] [--dry-run]
 *
 * Supported Providers (Top 20 + Local):
 *   1. github        2. jira          3. linear        4. gitlab        5. azure-devops
 *   6. clickup       7. asana         8. shortcut      9. youtrack     10. plane
 *  11. notion       12. monday       13. trello       14. bitbucket    15. pivotal
 *  16. redmine      17. height       18. gitea        19. sourcehut    20. beads (bd / task)
 *   +  local (tickets/ beside the manifest)
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const getArg = (flag, fallback = null) => {
  const idx = args.indexOf(flag);
  return idx !== -1 && args[idx + 1] ? args[idx + 1] : fallback;
};

const manifestPath = path.resolve(getArg("--manifest", ".spec/plan-manifest.json"));
const providerArg = getArg("--provider", null);
const projectKeyArg = getArg("--project", null);
const dryRun = args.includes("--dry-run");

if (!fs.existsSync(manifestPath)) {
  console.error(`❌ Manifest not found: ${manifestPath}`);
  process.exit(1);
}

const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8").replace(/^\uFEFF/, ""));
// v3: modules are the tickets (non-enumerable view, so manifest writes keep only `modules`).
// Each module is its own gate, so no separate feature items are synced.
if (Array.isArray(manifest.modules)) {
  Object.defineProperty(manifest, "tickets", { value: manifest.modules, enumerable: false });
  for (const m of manifest.modules) Object.defineProperty(m, "wave", { value: m.order, enumerable: false });
}
const provider = (providerArg || manifest.ticketingProvider || "local").toLowerCase();
const projectKey = projectKeyArg || manifest.projectKey || process.env.TICKET_PROJECT_KEY || "";
const requirementId = path.basename(path.dirname(manifestPath)).match(/^(REQ-\d{3,})-/)?.[1];
const githubIssuePrefix = (id) => `[${requirementId ? `${requirementId} ` : ""}${id}]`;
const githubTicketTitle = (ticket) =>
  `${githubIssuePrefix(ticket.id)}${ticket.title.slice(ticket.id.length + 2)}`;
const ticketsDir = path.join(path.dirname(manifestPath), "tickets");
fs.mkdirSync(ticketsDir, { recursive: true });

// Load .env / .env.local into process.env if not already populated
for (const envFile of [".env", ".env.local"]) {
  const full = path.join(process.cwd(), envFile);
  if (fs.existsSync(full)) {
    for (const line of fs.readFileSync(full, "utf8").split(/\r?\n/)) {
      const m = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.+)\s*$/);
      if (m && !process.env[m[1]]) {
        process.env[m[1]] = m[2].replace(/^['"]|['"]$/g, "").trim();
      }
    }
  }
}

const execBin = (bin, binArgs, allowFail = false) => {
  try {
    return execFileSync(bin, binArgs, {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      timeout: 20000,
    }).trim();
  } catch (err) {
    if (allowFail) return null;
    throw new Error(`${bin} ${binArgs.join(" ")} failed: ${err.stderr || err.message}`);
  }
};

const httpJson = async (url, { method = "GET", headers = {}, body = null } = {}) => {
  const res = await fetch(url, {
    method,
    headers: { "Content-Type": "application/json", Accept: "application/json", ...headers },
    body: body ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} (${url}): ${text.slice(0, 300)}`);
  }
  return text ? JSON.parse(text) : {};
};

// ---------------------------------------------------------------------------
// 1. Markdown Ticket Body Renderer (Supports Pass 1 & Pass 2 Ref Resolution)
// ---------------------------------------------------------------------------
function renderDagMarkdown() {
  const mods = [...(manifest.modules || [])].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  const byId = new Map(mods.map((m) => [m.id, m]));
  const primaryOf = (m) => (m.design?.tables || []).find((t) => (t.source === "gen-crud" || t.source === "extends") && !t.mapper && !t.tag)?.name || m.type;
  // transitive prerequisites (memoised DFS; validator guarantees acyclic + earlier-only)
  const memo = new Map();
  const transitive = (id, seen = new Set()) => {
    if (memo.has(id)) return memo.get(id);
    const out = new Set();
    for (const d of byId.get(id)?.dependsOn || []) {
      if (!byId.has(d) || seen.has(d)) continue;
      out.add(d);
      seen.add(d);
      for (const t of transitive(d, seen)) out.add(t);
    }
    memo.set(id, out);
    return out;
  };
  const lines = [
    `# Dependency DAG — ${manifest.project || "plan"}`,
    ``,
    `Build strictly top-to-bottom: a module may start only after every module above it in its transitive prerequisites is VERIFIED. The validator (\`validate-plan-dag.mjs\`) enforces this graph at seal time: dependencies must exist, point only to earlier \`order\`, and be acyclic (a cycle is reported with its full path).`,
    ``,
    `\`\`\`mermaid`,
    `flowchart TD`,
  ];
  for (const m of mods) lines.push(`  ${m.id.replace("-", "_")}["${m.id}<br/>${primaryOf(m)}"]`);
  for (const m of mods) for (const d of m.dependsOn || []) if (byId.has(d)) lines.push(`  ${d.replace("-", "_")} --> ${m.id.replace("-", "_")}`);
  lines.push(
    `\`\`\``,
    ``,
    `| Order | Module | Build after (direct \`dependsOn\`) | Must be VERIFIED before start (transitive) | Entry inputs (\`buildsOn\`) | Seams owned |`,
    `|---:|---|---|---|---|---|`,
  );
  for (const m of mods) {
    const seams = (manifest.contextContract?.seams || []).filter((s) => s.owner === m.id).map((s) => s.id).join(", ") || "—";
    lines.push(`| ${m.order} | \`${m.id}\` ${primaryOf(m)} | ${(m.dependsOn || []).map((d) => `\`${d}\``).join(", ") || "—"} | ${[...transitive(m.id)].sort().map((d) => `\`${d}\``).join(", ") || "—"} | ${(m.buildsOn || []).join("; ").replace(/\|/g, "/")} | ${seams} |`);
  }
  lines.push(``, `Circular dependencies: none can seal — a cycle either violates earlier-order (caught per-edge) or is reported as \`Circular dependency: MOD-a -> MOD-b -> ...\` by the validator's DFS. Fix by removing the back-edge or splitting the seam, then re-seal.`, ``);
  return lines.join("\n");
}

function renderContextMarkdown() {
  const cc = manifest.contextContract || { shell: "(none declared)", conventions: [], seams: [] };
  return [
    `# Context contract — ${manifest.project || "plan"}`,
    ``,
    `Sealed with the plan. Every build session reads this file (and its ticket's §0 extract) before building its module. Editing it after sealing invalidates the qualification evidence.`,
    ``,
    `## Shell`,
    cc.shell || "(none declared)",
    ``,
    `## Conventions`,
    ...((cc.conventions || []).length ? (cc.conventions || []).map((c) => `- ${c}`) : ["- (none recorded)"]),
    ``,
    `## Seams (declared cross-module work)`,
    ...((cc.seams || []).length
      ? (cc.seams || []).map((s) => `- **${s.id}** (owner \`${s.owner}\`, modules ${(s.modules || []).map((m) => `\`${m}\``).join(", ")}): ${s.description} Files: ${(s.files || []).map((f) => `\`${f}\``).join(", ")}`)
      : ["- None. No module touches another module's scope."]),
    ``,
  ].join("\n");
}

function renderQualificationMarkdown(ticket, idToRemote = new Map()) {
  const list = (xs) => (xs || []).map((x) => `\`${x}\``).join(", ") || "None";
  const check = ticket.status === "DONE" ? "x" : " ";
  const req = ticket.qualification?.requires || [];
  const steps = {
    oq: "- [ ] Fast OQ suite: `pnpm run test -- --fast` (lint + OQ-linked tests only)",
    full: "- [ ] Full suite: `pnpm run test` (all backend tests, Vitest, Playwright E2E, audits; writes `docs/report.html`)",
    e2e: `- [ ] Full E2E with JUnit evidence: \`${ticket.e2eCommand}\` → \`${ticket.e2eReport}\``,
    release: "- [ ] Release gate: `.githooks/pre-push` (full suite + frontend build)",
    audit: `- [ ] Audits: ${(manifest.runtime?.auditCommands || []).map((c) => `\`${c}\``).join(", ") || "(runtime.auditCommands)"}`,
    drift: "- [ ] Spec drift (strict): `node .agents/skills/grill/scripts/spec-drift.mjs --strict` — everything built must be in a spec; never snapshot over drift",
    coverage: `- [ ] Coverage gate: \`${manifest.runtime?.coverageCommand || "(runtime.coverageCommand)"}\``,
  };
  return [
    `# ${ticket.title}`,
    ``,
    `| Metadata | Value |`,
    `| :--- | :--- |`,
    `| **Module** | \`${ticket.id}\` (qualification, build order ${ticket.order ?? "?"}) |`,
    `| **Status** | \`${ticket.status || "TODO"}\` |`,
    `| **Depends on** | ${list(ticket.dependsOn)} — every build module must be VERIFIED first |`,
    ``,
    `## 0. Context`,
    `This ticket builds no code. It proves the finished app. Read \`CONTEXT.md\` beside the manifest; if any module contract (design, dependsOn, criteria, commands) changed since sealing, this ticket's evidence is stale — re-seal and re-run it.`,
    ``,
    `## 1. What to run (in order)`,
    ...(req.length ? req.map((r) => steps[r] || `- [ ] ${r}`) : ["- [ ] (qualification.requires is empty — plan defect)"]),
    `- [ ] OQ report: every OQ must read QUALIFIED in \`docs/report.html\`; a failure maps back to the module that owns the criterion — fix there, re-verify that module, then re-run this ticket. Never edit a test or the lock to get a pass.`,
    ``,
    `## OQs proven by this run`,
    ...((manifest.oqDelta?.toAdd || []).length ? (manifest.oqDelta.toAdd || []).map((e) => `- \`${e.id}\` ${e.title} (${e.module}; ${(e.tests || []).length} backend tests: ${(e.tests || []).map((t) => `\`${t}\``).join(", ")})`) : ["- (no oqDelta.toAdd entries in this plan)"]),
    `- Base-app OQs already registered in \`OQ_DEFINITIONS\` (scripts/run-full-suite.mjs, currently OQ-001..007) also run in the fast suite above.`,
    ``,
    `## 2. Proves`,
    `${list(ticket.proves)}`,
    ``,
    `## 3. Acceptance criteria`,
    ...(ticket.acceptanceCriteria || []).map((ac, i) => {
      const id = typeof ac === "string" ? ac : ac.id;
      const desc = { oq: "fast OQ suite (lint + OQ-linked tests) green", full: "full suite green; docs/report.html generated with every OQ QUALIFIED", e2e: "full E2E green with JUnit evidence", release: "pre-push release gate green", audit: "runtime audits green", drift: "strict spec-drift clean (snapshot only after this gate)", coverage: "coverage command meets the brief threshold" }[req[i]] || "";
      return `- [${check}] ${id}${desc ? ` — ${desc}` : ""}`;
    }),
    ``,
    `## 4. Gates`,
    ...(ticket.verificationCommands || []).map((cmd) => `- [${check}] \`${cmd}\``),
    ticket.e2eCommand ? `- [${check}] E2E: \`${ticket.e2eCommand}\`` : null,
    `- Evidence: \`${ticket.e2eReport || "evidence/<id>/results.xml"}\``,
    ``,
  ].filter((line) => line !== null).join("\n");
}

// --- Stories / AC text / planned test names (derived at render time from stories.md) ---
const AC_SLUG_STOP = new Set(["given", "when", "then", "a", "an", "the", "it", "is", "its", "to", "of", "in", "on", "for", "and", "or", "with", "are", "be", "gets", "get", "shows", "show", "that", "this"]);
function slugifyAcText(text) {
  return (String(text || "").toLowerCase().replace(/[^a-z0-9\s]/g, " ").split(/\s+/).filter((w) => w && !AC_SLUG_STOP.has(w)).slice(0, 6).join("_") || "case");
}
function plannedBackendTest(slug, acId, text) {
  const m = String(acId || "").match(/^AC-(\d{3,})-([GBDR])(\d{2,})$/i);
  if (!m) return `${slug}_ac_${slugifyAcText(text)}`;
  return `${slug}_ac_${m[1]}_${m[2].toLowerCase()}${m[3]}_${slugifyAcText(text)}`;
}
let _storiesCache = null;
function loadStories() {
  if (_storiesCache) return _storiesCache;
  const out = { stories: {}, acText: {} };
  try {
    const text = fs.readFileSync(path.join(path.dirname(manifestPath), "stories.md"), "utf8");
    for (const m of text.matchAll(/- `(AC-[\w-]+)`\s*(.+)/g)) out.acText[m[1]] = m[2].trim();
    const heads = [...text.matchAll(/^### (US-\d+):\s*(.+)$/gm)];
    heads.forEach((h, i) => {
      const body = text.slice(h.index, heads[i + 1]?.index ?? text.length);
      const field = (label) => body.match(new RegExp(`^- \\*\\*${label}:\\*\\*\\s*(.+)$`, "m"))?.[1]?.trim() || "";
      const flowSeg = body.match(/\*\*Flow:\*\*([^\n]+)/)?.[1] || "";
      const flows = [...flowSeg.matchAll(/FLOW-\d+/g)].map((m) => m[0]);
      out.stories[h[1]] = { id: h[1], title: h[2].trim(), narrative: field("Narrative"), meta: field("Priority") ? body.split("\n").filter((l) => /^- \*\*(Priority|Persona|Requirements|Screens|Entities|Transitions|Flow):\*\*/.test(l)).map((l) => l.replace(/^- \*\*|\*\*/g, "").trim()).join(" · ") : "", flow: flows[0] || "", flows };
    });
  } catch { /* stories.md optional at render time; validator enforces it at seal time */ }
  _storiesCache = out;
  return out;
}
const storyOfAc = (acId) => {
  const m = String(acId || "").match(/^AC-(\d+)-/);
  return m ? `US-${m[1].padStart(3, "0")}` : null;
};

const renderTicketMarkdown = (ticket, idToRemote = new Map()) => {
  if (ticket.type === "qualification") return renderQualificationMarkdown(ticket, idToRemote);
  const formatRef = (tckId) => {
    const r = idToRemote.get(tckId);
    if (!r) return `\`${tckId}\``;
    const refLabel = String(r.key).startsWith("#") ? r.key : `#${r.key}`;
    return r.url ? `[${refLabel}](${r.url}) (\`${tckId}\`)` : `${refLabel} (\`${tckId}\`)`;
  };

  const list = (xs) => (xs || []).map((x) => `\`${x}\``).join(", ") || "None";
  const check = ticket.status === "DONE" ? "x" : " ";
  const reqDir = path.relative(process.cwd(), path.dirname(manifestPath)).split(path.sep).join("/") || ".";
  const cc = manifest.contextContract || {};
  const mySeams = (cc.seams || []).filter((s) => s.owner === ticket.id || (s.modules || []).includes(ticket.id));
  const contextLines = [
    `## 0. Context (sealed — re-read every session)`,
    `**Shell:** ${cc.shell || "(see CONTEXT.md)"}`,
    ...((cc.conventions || []).length ? (cc.conventions || []).map((c) => `- Convention: ${c}`) : []),
    ...(mySeams.length ? mySeams.map((s) => `- Seam ${s.id} (owner \`${s.owner}\`): ${s.description} Files: ${(s.files || []).map((f) => `\`${f}\``).join(", ")}`) : [`- Seams touching this module: none declared.`]),
    `Full contract: \`CONTEXT.md\` beside this ticket.`,
    ``,
  ];
  const { stories, acText: specAcText } = loadStories();
  const storySection = (ticket.linkedStories || []).length ? [
    `## Stories`,
    `Embedded at plan time from the requirement's stories.md and sealed with the lock — this ticket is self-contained for its stories and criteria; you do not need stories.md (or any other run's folder) to build or test this module.`,
    ...(ticket.linkedStories || []).map((us) => {
      const s = stories[us];
      if (!s) return `### ${us} (narrative not embedded at sync time; criteria with text are in §3 below and sealed in the manifest)`;
      return [`### ${us} — ${s.title}`, s.narrative ? `As written: ${s.narrative}` : null, s.meta ? s.meta : null].filter(Boolean).join("\n");
    }),
    ``,
  ] : [];
  const slug = ticket.e2eCommand?.match(/e2e\/([^/]+)\.spec\.ts/)?.[1] || (ticket.design?.tables || []).find((t) => t.source === "gen-crud" && !t.mapper && !t.tag)?.name || "module";
  const acEntries = (ticket.acceptanceCriteria || []).map((ac) => {
    const id = typeof ac === "string" ? ac : (ac.id || ac.text?.match(/\b(?:AC|TAC)-\d+-[GBDR]?\d+\b/)?.[0] || "");
    return { id, text: (typeof ac === "object" ? ac.text : "") || specAcText[id] || "" };
  });
  const coveredE2e = new Set();
  const e2eLines = (ticket.flows || []).map((flow) => {
    const acs = (ticket.e2eAcceptanceCriteria || []).filter((id) => { const s = stories[storyOfAc(id)]; return s && ((s.flows || []).includes(flow) || s.flow === flow); });
    acs.forEach((id) => coveredE2e.add(id));
    const st = stories[storyOfAc(acs[0])];
    return `- \`${flow}${acs.length ? " " + acs.join(" ") : ""}: ${st ? st.title : ticket.title.replace(/^\[[^\]]+\]\s*/, "")}\``;
  });
  for (const id of ticket.e2eAcceptanceCriteria || []) if (!coveredE2e.has(id)) { const st = stories[storyOfAc(id)]; e2eLines.push(`- \`${id}: ${st ? st.title : id}\``); }
  const deferredMap = new Map((ticket.deferredCriteria || []).map((d) => [d.id, d.to]));
  const nowEntries = acEntries.filter((e) => !deferredMap.has(e.id));
  const deferredEntries = acEntries.filter((e) => deferredMap.has(e.id));
  const myOqs = (manifest.oqDelta?.toAdd || []).filter((e) => e.module === ticket.id);
  const incomingDeferred = (manifest.modules || []).flatMap((m) => (m.deferredCriteria || []).filter((d) => d.to === ticket.id).map((d) => {
    const fromSlug = m.e2eCommand?.match(/e2e\/([^/]+)\.spec\.ts/)?.[1] || "module";
    const ac = (m.acceptanceCriteria || []).find((a) => (typeof a === "object" ? a.id : a) === d.id);
    return { from: m.id, id: d.id, name: plannedBackendTest(fromSlug, d.id, (typeof ac === "object" ? ac.text : "") || specAcText[d.id] || "") };
  }));
  const testLines = [
    `## Tests to write (what runs in this module's gates)`,
    `Backend integration tests — append to \`backend/tests/integration_tests.rs\`; name every test with its criterion (the plan-lock hash proves these ids):`,
    ...nowEntries.map((e) => `- \`${plannedBackendTest(slug, e.id, e.text)}\` — ${e.id}${e.text ? `: ${e.text}` : ""}`),
    ...(deferredEntries.length ? [`Deferred out — do NOT write these here; the target module proves them (see its ticket):`, ...deferredEntries.map((e) => `- \`${plannedBackendTest(slug, e.id, e.text)}\` — ${e.id} → ${deferredMap.get(e.id)}`)] : []),
    ...(incomingDeferred.length ? [`Deferred in from earlier modules — prove these here (the deferring module could not):`, ...incomingDeferred.map((d) => `- \`${d.name}\` — ${d.id} (deferred from ${d.from})`)] : []),
    `E2E tests — \`frontend/e2e/${slug}.spec.ts\`; each test title must carry its FLOW and AC ids (verify-feature requires them):`,
    ...(e2eLines.length ? e2eLines : [`- (no FLOW/E2E criterion owned here; still cover the module's main journey)`]),
    `OQ registration — at build, add to \`OQ_DEFINITIONS\` in \`scripts/run-full-suite.mjs\` (this is what \`pnpm run test -- --fast\` and the qualification ticket run) and write the doc \`qms/OQs/<OQ-id>-<SLUG>.md\`:`,
    ...(myOqs.length ? myOqs.map((e) => `- \`${e.id}\` ${e.title} — tests: ${(e.tests || []).map((t) => `\`${t}\``).join(", ")}${e.gxp ? ` — GxP: ${e.gxp}` : ""}`) : [`- (no OQ entry for this module in oqDelta.toAdd)`]),
    ``,
  ];

  return [
    `# ${ticket.title}`,
    ``,
    `| Metadata | Value |`,
    `| :--- | :--- |`,
    `| **Module** | \`${ticket.id}\` (${ticket.type || "module"}, build order ${ticket.order ?? "?"}) |`,
    `| **Status** | \`${ticket.status || "TODO"}\` |`,
    `| **Depends on** | ${ticket.dependsOn?.length ? ticket.dependsOn.map(formatRef).join(", ") : "None"} |`,
    `| **Builds on** (call these, do not rebuild) | ${list(ticket.buildsOn)} |`,
    `| **Used by** | ${list(ticket.usedBy)} |`,
    `| **Blocked by OQ** | ${list(ticket.blockedByOQ)} |`,
    `| **Stories / requirements** | ${list([...(ticket.linkedStories || []), ...(ticket.linkedRequirements || [])])} |`,
    `| **Entities** | ${list(ticket.entities)} |`,
    `| **Screens** | ${list(ticket.screens)} |`,
    `| **Transitions / flows** | ${list([...(ticket.transitions || []), ...(ticket.flows || [])])} |`,
    ``,
    ...contextLines,
    ...storySection,
    `## 1. What to build`,
    `Build the whole module end to end: migrations, dbmr models, API routes, every listed screen, transitions, notifications, reports, and tests.`,
    `Read the listed ids in \`${reqDir}/domain.md\`, \`screens.md\`, and \`wireframe.html\` for entity/screen detail. Your stories and criteria are embedded above (§Stories, §3, sealed in the manifest) — do not go looking for a \`stories.md\` in another run's folder.`,
    ticket.notes ? `\n**Notes:** ${ticket.notes}` : null,
    ticket.outOfScope?.length ? `\n**Out of scope:** ${ticket.outOfScope.join("; ")}` : null,
    ``,
    `## 1b. Design (decided by the plan; follow it)`,
    `**Tables:** ${(ticket.design?.tables || []).map((t) => {
      const shape = [
        t.mapper ? "mapper" : null, t.tag ? "tag" : null,
        t.scopeColumn ? `scope=${t.scopeColumn}` : null,
        typeof t.versioned === "boolean" ? `versioned=${t.versioned}` : null,
        typeof t.safeDelete === "boolean" ? `safeDelete=${t.safeDelete}` : null,
        (t.unique || []).length ? `unique=${t.unique.join("+")}` : null,
        (t.search || []).length ? `search=${t.search.join(",")}` : null,
        (t.relations || []).length ? `relations=${t.relations.map((r) => `${r.name}:${r.kind}->${r.table}`).join(",")}` : null,
        (t.fk || []).length ? `fk=${t.fk.map((f) => `${f.column}->${f.table}`).join(",")}` : null,
        t.router && Object.keys(t.router).length ? `router=${JSON.stringify(t.router)}` : null,
      ].filter(Boolean).join("; ");
      return `\`${t.name}\` (${t.entity}, ${t.source}${shape ? `; ${shape}` : ""}${t.notes ? `: ${t.notes}` : ""})`;
    }).join("; ") || "None"}`,
    ``,
    `| API | Kind | Route | Why / transition |`,
    `| :--- | :--- | :--- | :--- |`,
    ...(ticket.design?.apis || []).map((a) => `| ${a.id} | ${a.kind} | \`${a.method} ${a.path}\` | ${[a.transition, a.why, a.internal ? "internal" : null].filter(Boolean).join(", ") || ""} |`),
    ``,
    ...(ticket.design?.screens || []).map((s) => {
      const lib = s.library?.component ? `library=${s.library.component}` : (s.library?.components || []).length ? `library=[${s.library.components.join(", ")}]` : null;
      return `- **${s.id}** \`${s.route}\` [${s.build}${s.table ? ` on \`${s.table}\`` : ""}${s.why ? `: ${s.why}` : ""}${lib ? `; ${lib}` : ""}${s.host ? `; host=${s.host}` : ""}]: ${(s.calls || []).join("; ") || "no calls"}${s.customise ? `. Customise: ${s.customise}` : ""}`;
    }),
    ``,
    `## 2. Scope`,
    `- **Globs:** ${list(ticket.scope)}`,
    `- **Shared files:** ${list(ticket.filesToModify)}`,
    ``,
    `## 3. Acceptance criteria (test names must contain these ids)`,
    ...(ticket.acceptanceCriteria || []).map((ac) => `- [${check}] ${typeof ac === "string" ? ac : `${ac.id ? `${ac.id} ` : ""}${ac.text}`}`),
    `- E2E-proved: ${list(ticket.e2eAcceptanceCriteria)}`,
    ``,
    ...testLines,
    `## 4. Gates`,
    ...(ticket.verificationCommands || []).map((cmd) => `- [${check}] \`${cmd}\``),
    ticket.e2eCommand ? `- [${check}] E2E: \`${ticket.e2eCommand}\`` : null,
    ``,
  ].filter((line) => line !== null).join("\n");
};

// ---------------------------------------------------------------------------
// 1b. Feature (Epic) Markdown Renderer
// ---------------------------------------------------------------------------
const renderFeatureMarkdown = (feature, manifest, idToRemote = new Map()) => {
  const formatRef = (tckId) => {
    const r = idToRemote.get(tckId);
    if (!r) return `\`${tckId}\``;
    return r.url ? `[#${r.key}](${r.url}) (\`${tckId}\`)` : `#${r.key} (\`${tckId}\`)`;
  };
  const checklist = (manifest.tickets || [])
    .filter((t) => (feature.tickets || []).includes(t.id))
    .map((t) => `- [ ] ${formatRef(t.id)} ${t.title.replace(`[${t.id}] `, "")}`)
    .join("\n");
  return [
    `# [${feature.id}] ${feature.title}`,
    ``,
    `| Metadata | Value |`,
    `| :--- | :--- |`,
    `| **Feature ID** | \`${feature.id}\` |`,
    `| **Build Order** | ${feature.order ?? "?"} |`,
    `| **Status** | \`${feature.status || "TODO"}\` |`,
    `| **Linked Stories / Reqs** | ${[...(feature.linkedStories || []), ...(feature.linkedRequirements || [])].map((x) => `\`${x}\``).join(", ")} |`,
    `| **Flows** | ${(feature.flows || []).map((x) => `\`${x}\``).join(", ") || "None"} |`,
    `| **E2E Acceptance Criteria** | ${(feature.e2eAcceptanceCriteria || []).map((x) => `\`${x}\``).join(", ")} |`,
    ``,
    `## 1. Scope`,
    `The feature is DONE when its E2E gate passes. See the requirement's \`evidence/${feature.id}/\` folder.`,
    ``,
    `## 2. Execution Order`,
    `Build only after all features with a lower \`order\` are VERIFIED. Tickets:`,
    checklist || "(no tickets listed)",
    ``,
    `## 3. E2E Gate`,
    `- Command: \`${feature.e2eCommand || "(not set)"}\``,
    `- Report: \`${feature.e2eReport || "(not set)"}\``,
    ``,
  ].join("\n");
};

// ---------------------------------------------------------------------------
// 2. Provider Adapter Registry (All Top 20 Tools)
// ---------------------------------------------------------------------------
const ADAPTERS = {
  // 1. GitHub Issues (gh CLI or REST API)
  github: {
    async closeObsoleteOq(oq) {
      const list = JSON.parse(
        execBin(
          "gh",
          ["issue", "list", "--state", "open", "--search", `[${oq.id}] in:title`, "--json", "number,title"],
          true
        ) || "[]"
      );
      for (const iss of list) {
        execBin(
          "gh",
          ["issue", "close", String(iss.number), "--comment", `Closed by plan CR reconciliation: ${oq.reason || "Obsolete OQ"}`],
          true
        );
      }
    },
    async upsertTicket(ticket, body) {
      const labels = ["plan", ticket.priority || "P1", `wave-${ticket.wave ?? 0}`];
      for (const l of labels) execBin("gh", ["label", "create", l, "--force"], true);
      const prefix = githubIssuePrefix(ticket.id);
      const title = githubTicketTitle(ticket);
      const existing = JSON.parse(
        execBin(
          "gh",
          ["issue", "list", "--state", "all", "--search", `"${prefix}" in:title`, "--json", "number,title,url"],
          true
        ) || "[]"
      ).find((i) => i.title.startsWith(prefix));
      if (existing) {
        execBin("gh", ["issue", "edit", String(existing.number), "--title", title, "--body", body]);
        return { key: existing.number, url: existing.url };
      }
      const url = execBin("gh", [
        "issue",
        "create",
        "--title",
        title,
        "--body",
        body,
        "--label",
        labels.join(","),
      ]);
      const num = url.match(/\/issues\/(\d+)$/)?.[1] || url;
      return { key: Number(num) || num, url };
    },
    async updateBody(remote, ticket, body) {
      execBin("gh", ["issue", "edit", String(remote.key), "--body", body], true);
    },
    async upsertFeature(feature, body) {
      const labels = ["plan", "feature"];
      for (const l of labels) execBin("gh", ["label", "create", l, "--force"], true);
      const prefix = githubIssuePrefix(feature.id);
      const title = `${prefix} ${feature.title}`;
      const existing = JSON.parse(
        execBin(
          "gh",
          ["issue", "list", "--state", "all", "--search", `"${prefix}" in:title`, "--json", "number,title,url"],
          true
        ) || "[]"
      ).find((i) => i.title.startsWith(prefix));
      if (existing) {
        execBin("gh", ["issue", "edit", String(existing.number), "--title", title, "--body", body]);
        return { key: existing.number, url: existing.url };
      }
      const url = execBin("gh", ["issue", "create", "--title", title, "--body", body, "--label", labels.join(",")]);
      const num = url.match(/\/issues\/(\d+)$/)?.[1] || url;
      return { key: Number(num) || num, url };
    },
  },

  // 2. Jira (REST API v3 or jira CLI)
  jira: {
    async closeObsoleteOq(oq) {
      if (process.env.JIRA_BASE_URL && process.env.JIRA_API_TOKEN && process.env.JIRA_EMAIL) {
        const auth = Buffer.from(`${process.env.JIRA_EMAIL}:${process.env.JIRA_API_TOKEN}`).toString("base64");
        const jql = encodeURIComponent(`summary ~ "[${oq.id}]"`);
        const search = await httpJson(`${process.env.JIRA_BASE_URL}/rest/api/3/search?jql=${jql}`, {
          headers: { Authorization: `Basic ${auth}` },
        });
        for (const issue of search.issues || []) {
          await httpJson(`${process.env.JIRA_BASE_URL}/rest/api/3/issue/${issue.key}/comment`, {
            method: "POST",
            headers: { Authorization: `Basic ${auth}` },
            body: { body: `Closed by plan CR: ${oq.reason}` },
          });
        }
      }
    },
    async upsertTicket(ticket, body) {
      if (process.env.JIRA_BASE_URL && process.env.JIRA_API_TOKEN && process.env.JIRA_EMAIL) {
        const auth = Buffer.from(`${process.env.JIRA_EMAIL}:${process.env.JIRA_API_TOKEN}`).toString("base64");
        const pKey = projectKey || process.env.JIRA_PROJECT_KEY || "ENG";
        const created = await httpJson(`${process.env.JIRA_BASE_URL}/rest/api/3/issue`, {
          method: "POST",
          headers: { Authorization: `Basic ${auth}` },
          body: {
            fields: {
              project: { key: pKey },
              summary: ticket.title,
              issuetype: { name: "Task" },
              labels: ["plan", `wave-${ticket.wave ?? 0}`, ticket.priority || "P1"],
              description: {
                type: "doc",
                version: 1,
                content: [{ type: "paragraph", content: [{ type: "text", text: body }] }],
              },
            },
          },
        });
        return { key: created.key, url: `${process.env.JIRA_BASE_URL}/browse/${created.key}` };
      }
      const out = execBin("jira", ["issue", "create", "-tTask", `-s${ticket.title}`, `-b${body}`, "--no-input"]);
      const key = out.match(/[A-Z][A-Z0-9]+-\d+/)?.[0] || ticket.id;
      return { key, url: out };
    },
    async updateBody(remote, ticket, body, idToRemote) {
      if (process.env.JIRA_BASE_URL && process.env.JIRA_API_TOKEN && process.env.JIRA_EMAIL) {
        const auth = Buffer.from(`${process.env.JIRA_EMAIL}:${process.env.JIRA_API_TOKEN}`).toString("base64");
        for (const depId of ticket.dependsOn || []) {
          const depRemote = idToRemote.get(depId);
          if (depRemote?.key) {
            await httpJson(`${process.env.JIRA_BASE_URL}/rest/api/3/issueLink`, {
              method: "POST",
              headers: { Authorization: `Basic ${auth}` },
              body: {
                type: { name: "Blocks" },
                inwardIssue: { key: String(depRemote.key) },
                outwardIssue: { key: String(remote.key) },
              },
            }).catch(() => {});
          }
        }
      }
    },
  },

  // 3. Linear (GraphQL API)
  linear: {
    async upsertTicket(ticket, body) {
      const apiKey = process.env.LINEAR_API_KEY || process.env.LINEAR_TOKEN;
      if (!apiKey) throw new Error("LINEAR_API_KEY required for direct Linear sync");
      const teamId = projectKey || process.env.LINEAR_TEAM_ID;
      const query = `mutation IssueCreate($title: String!, $description: String!, $teamId: String!) {
        issueCreate(input: { title: $title, description: $description, teamId: $teamId }) {
          issue { id identifier url }
        }
      }`;
      const res = await httpJson("https://api.linear.app/graphql", {
        method: "POST",
        headers: { Authorization: apiKey },
        body: { query, variables: { title: ticket.title, description: body, teamId } },
      });
      const iss = res.data?.issueCreate?.issue;
      return { key: iss?.identifier || ticket.id, internalId: iss?.id, url: iss?.url };
    },
    async updateBody(remote, ticket, body) {
      const apiKey = process.env.LINEAR_API_KEY || process.env.LINEAR_TOKEN;
      if (!apiKey || !remote.internalId) return;
      const query = `mutation IssueUpdate($id: String!, $description: String!) {
        issueUpdate(id: $id, input: { description: $description }) { success }
      }`;
      await httpJson("https://api.linear.app/graphql", {
        method: "POST",
        headers: { Authorization: apiKey },
        body: { query, variables: { id: remote.internalId, description: body } },
      });
    },
  },

  // 4. GitLab Issues (glab CLI)
  gitlab: {
    async upsertTicket(ticket, body) {
      const labels = `plan,wave-${ticket.wave ?? 0},${ticket.priority || "P1"}`;
      const out = execBin("glab", ["issue", "create", "--title", ticket.title, "--description", body, "--label", labels, "--yes"]);
      const num = out.match(/issues\/(\d+)/)?.[1] || ticket.id;
      return { key: num, url: out };
    },
    async updateBody(remote, ticket, body) {
      execBin("glab", ["issue", "update", String(remote.key), "--description", body], true);
    },
  },

  // 5. Azure DevOps Boards (az boards CLI)
  "azure-devops": {
    async upsertTicket(ticket, body) {
      const out = execBin("az", ["boards", "work-item", "create", "--type", "Task", "--title", ticket.title, "--description", body, "-o", "json"]);
      const parsed = JSON.parse(out);
      return { key: parsed.id, url: parsed.url };
    },
    async updateBody(remote, ticket, body) {
      execBin("az", ["boards", "work-item", "update", "--id", String(remote.key), "--description", body], true);
    },
  },

  // 6. ClickUp (REST API v2)
  clickup: {
    async upsertTicket(ticket, body) {
      const token = process.env.CLICKUP_API_KEY || process.env.CLICKUP_TOKEN;
      const listId = projectKey || process.env.CLICKUP_LIST_ID;
      const res = await httpJson(`https://api.clickup.com/api/v2/list/${listId}/task`, {
        method: "POST",
        headers: { Authorization: token },
        body: { name: ticket.title, markdown_description: body, tags: ["plan", `wave-${ticket.wave ?? 0}`] },
      });
      return { key: res.id, url: res.url };
    },
    async updateBody(remote, ticket, body) {
      const token = process.env.CLICKUP_API_KEY || process.env.CLICKUP_TOKEN;
      await httpJson(`https://api.clickup.com/api/v2/task/${remote.key}`, {
        method: "PUT",
        headers: { Authorization: token },
        body: { markdown_description: body },
      });
    },
  },

  // 7. Asana (REST API v1)
  asana: {
    async upsertTicket(ticket, body) {
      const token = process.env.ASANA_ACCESS_TOKEN || process.env.ASANA_PAT;
      const projectGid = projectKey || process.env.ASANA_PROJECT_GID;
      const res = await httpJson("https://app.asana.com/api/1.0/tasks", {
        method: "POST",
        headers: { Authorization: `Bearer ${token}` },
        body: { data: { name: ticket.title, notes: body, projects: projectGid ? [projectGid] : [] } },
      });
      return { key: res.data.gid, url: res.data.permalink_url };
    },
    async updateBody(remote, ticket, body) {
      const token = process.env.ASANA_ACCESS_TOKEN || process.env.ASANA_PAT;
      await httpJson(`https://app.asana.com/api/1.0/tasks/${remote.key}`, {
        method: "PUT",
        headers: { Authorization: `Bearer ${token}` },
        body: { data: { notes: body } },
      });
    },
  },

  // 8. Shortcut (REST API v3)
  shortcut: {
    async upsertTicket(ticket, body) {
      const token = process.env.SHORTCUT_API_TOKEN;
      const workflowStateId = Number(process.env.SHORTCUT_WORKFLOW_STATE_ID || 500000006);
      const res = await httpJson("https://api.app.shortcut.com/api/v3/stories", {
        method: "POST",
        headers: { "Shortcut-Token": token },
        body: { name: ticket.title, description: body, workflow_state_id: workflowStateId },
      });
      return { key: res.id, url: res.app_url };
    },
    async updateBody(remote, ticket, body) {
      const token = process.env.SHORTCUT_API_TOKEN;
      await httpJson(`https://api.app.shortcut.com/api/v3/stories/${remote.key}`, {
        method: "PUT",
        headers: { "Shortcut-Token": token },
        body: { description: body },
      });
    },
  },

  // 9. JetBrains YouTrack (REST API)
  youtrack: {
    async upsertTicket(ticket, body) {
      const base = process.env.YOUTRACK_URL?.replace(/\/$/, "");
      const token = process.env.YOUTRACK_TOKEN;
      const projId = projectKey || process.env.YOUTRACK_PROJECT_ID;
      const res = await httpJson(`${base}/api/issues?fields=idReadable,id`, {
        method: "POST",
        headers: { Authorization: `Bearer ${token}` },
        body: { project: { id: projId }, summary: ticket.title, description: body },
      });
      return { key: res.idReadable, url: `${base}/issue/${res.idReadable}` };
    },
    async updateBody(remote, ticket, body) {
      const base = process.env.YOUTRACK_URL?.replace(/\/$/, "");
      const token = process.env.YOUTRACK_TOKEN;
      await httpJson(`${base}/api/issues/${remote.key}`, {
        method: "POST",
        headers: { Authorization: `Bearer ${token}` },
        body: { description: body },
      });
    },
  },

  // 10. Plane (plane.so REST API v1)
  plane: {
    async upsertTicket(ticket, body) {
      const base = (process.env.PLANE_BASE_URL || "https://api.plane.so").replace(/\/$/, "");
      const slug = process.env.PLANE_WORKSPACE_SLUG;
      const proj = projectKey || process.env.PLANE_PROJECT_ID;
      const res = await httpJson(`${base}/api/v1/workspaces/${slug}/projects/${proj}/issues/`, {
        method: "POST",
        headers: { "X-API-Key": process.env.PLANE_API_KEY },
        body: { name: ticket.title, description_html: `<pre>${body}</pre>` },
      });
      return { key: res.id, url: `${base}/${slug}/projects/${proj}/issues/${res.id}` };
    },
    async updateBody() {},
  },

  // 11. Notion Databases (REST API v1)
  notion: {
    async upsertTicket(ticket, body) {
      const token = process.env.NOTION_API_KEY || process.env.NOTION_TOKEN;
      const dbId = projectKey || process.env.NOTION_DATABASE_ID;
      const res = await httpJson("https://api.notion.com/v1/pages", {
        method: "POST",
        headers: { Authorization: `Bearer ${token}`, "Notion-Version": "2022-06-28" },
        body: {
          parent: { database_id: dbId },
          properties: { Name: { title: [{ text: { content: ticket.title } }] } },
          children: [
            {
              object: "block",
              type: "paragraph",
              paragraph: { rich_text: [{ text: { content: body.slice(0, 1900) } }] },
            },
          ],
        },
      });
      return { key: res.id, url: res.url };
    },
    async updateBody() {},
  },

  // 12. Monday.com (GraphQL API)
  monday: {
    async upsertTicket(ticket) {
      const token = process.env.MONDAY_API_TOKEN || process.env.MONDAY_API_KEY;
      const boardId = projectKey || process.env.MONDAY_BOARD_ID;
      const query = `mutation ($boardId: ID!, $itemName: String!) { create_item (board_id:$boardId, item_name: $itemName) { id } }`;
      const res = await httpJson("https://api.monday.com/v2", {
        method: "POST",
        headers: { Authorization: token },
        body: { query, variables: { boardId, itemName: ticket.title } },
      });
      const id = res.data?.create_item?.id || ticket.id;
      return { key: id, url: `https://monday.com/boards/${boardId}/pulses/${id}` };
    },
    async updateBody() {},
  },

  // 13. Trello (REST API v1)
  trello: {
    async upsertTicket(ticket, body) {
      const key = process.env.TRELLO_API_KEY;
      const token = process.env.TRELLO_TOKEN;
      const idList = projectKey || process.env.TRELLO_LIST_ID;
      const url = `https://api.trello.com/1/cards?key=${key}&token=${token}`;
      const res = await httpJson(url, { method: "POST", body: { idList, name: ticket.title, desc: body } });
      return { key: res.shortLink || res.id, url: res.shortUrl };
    },
    async updateBody(remote, ticket, body) {
      const key = process.env.TRELLO_API_KEY;
      const token = process.env.TRELLO_TOKEN;
      await httpJson(`https://api.trello.com/1/cards/${remote.key}?key=${key}&token=${token}`, {
        method: "PUT",
        body: { desc: body },
      });
    },
  },

  // 14. Bitbucket Issues (REST API 2.0)
  bitbucket: {
    async upsertTicket(ticket, body) {
      const repoSlug = projectKey || process.env.BITBUCKET_REPO_FULL_NAME;
      const token = process.env.BITBUCKET_TOKEN;
      const res = await httpJson(`https://api.bitbucket.org/2.0/repositories/${repoSlug}/issues`, {
        method: "POST",
        headers: { Authorization: `Bearer ${token}` },
        body: { title: ticket.title, content: { raw: body }, kind: "task", priority: "major" },
      });
      return { key: res.id, url: res.links?.html?.href };
    },
    async updateBody(remote, ticket, body) {
      const repoSlug = projectKey || process.env.BITBUCKET_REPO_FULL_NAME;
      const token = process.env.BITBUCKET_TOKEN;
      await httpJson(`https://api.bitbucket.org/2.0/repositories/${repoSlug}/issues/${remote.key}`, {
        method: "PUT",
        headers: { Authorization: `Bearer ${token}` },
        body: { content: { raw: body } },
      });
    },
  },

  // 15. Pivotal Tracker (REST API v5)
  pivotal: {
    async upsertTicket(ticket, body) {
      const token = process.env.TRACKER_API_TOKEN || process.env.PIVOTAL_TRACKER_TOKEN;
      const projId = projectKey || process.env.PIVOTAL_PROJECT_ID;
      const res = await httpJson(`https://www.pivotaltracker.com/services/v5/projects/${projId}/stories`, {
        method: "POST",
        headers: { "X-TrackerToken": token },
        body: { name: ticket.title, description: body, story_type: "feature" },
      });
      return { key: res.id, url: res.url };
    },
    async updateBody() {},
  },

  // 16. Redmine (REST API)
  redmine: {
    async upsertTicket(ticket, body) {
      const base = process.env.REDMINE_URL?.replace(/\/$/, "");
      const proj = projectKey || process.env.REDMINE_PROJECT_ID;
      const res = await httpJson(`${base}/issues.json`, {
        method: "POST",
        headers: { "X-Redmine-API-Key": process.env.REDMINE_API_KEY },
        body: { issue: { project_id: proj, subject: ticket.title, description: body } },
      });
      return { key: res.issue.id, url: `${base}/issues/${res.issue.id}` };
    },
    async updateBody() {},
  },

  // 17. Height (height.app REST API)
  height: {
    async upsertTicket(ticket, body) {
      const token = process.env.HEIGHT_API_KEY || process.env.HEIGHT_TOKEN;
      const listId = projectKey || process.env.HEIGHT_LIST_ID;
      const res = await httpJson("https://api.height.app/tasks", {
        method: "POST",
        headers: { Authorization: `api-key ${token}` },
        body: { name: ticket.title, description: body, listIds: listId ? [listId] : [] },
      });
      return { key: res.index || res.id, url: res.url };
    },
    async updateBody() {},
  },

  // 18. Gitea / Forgejo / Codeberg (tea CLI)
  gitea: {
    async upsertTicket(ticket, body) {
      const out = execBin("tea", ["issues", "create", "--title", ticket.title, "--description", body]);
      const num = out.match(/#(\d+)/)?.[1] || ticket.id;
      return { key: num, url: out };
    },
    async updateBody() {},
  },

  // 19. SourceHut (hut CLI)
  sourcehut: {
    async upsertTicket(ticket, body) {
      const out = execBin("hut", ["todo", "ticket", "create", "--title", ticket.title]);
      return { key: out, url: out };
    },
    async updateBody() {},
  },

  // 20. Beads (`bd`) / Taskwarrior (`task`)
  beads: {
    async upsertTicket(ticket, body) {
      const hasBd = execBin("bd", ["--version"], true);
      if (hasBd) {
        const out = execBin("bd", ["create", ticket.title, "-d", body, "-p", ticket.priority === "P0" ? "0" : "1"]);
        const id = out.match(/bd-[a-z0-9]+/i)?.[0] || ticket.id;
        return { key: id, url: `.beads/${id}` };
      }
      const out = execBin("task", ["add", `project:${manifest.project || "app"}`, ticket.title]);
      const id = out.match(/Created task (\d+)/)?.[1] || ticket.id;
      return { key: id, url: `task:${id}` };
    },
    async updateBody(remote, ticket, _body, idToRemote) {
      const hasBd = execBin("bd", ["--version"], true);
      if (hasBd && ticket.dependsOn?.length) {
        for (const depId of ticket.dependsOn) {
          const depRemote = idToRemote.get(depId);
          if (depRemote?.key) {
            execBin("bd", ["dep", "add", String(remote.key), String(depRemote.key)], true);
          }
        }
      }
    },
  },
};

// ---------------------------------------------------------------------------
// 3. Main Execution Pipeline (Local Write + 2-Pass Remote Sync)
// ---------------------------------------------------------------------------
const main = async () => {
  const idToRemote = new Map();
  for (const t of manifest.tickets) {
    t.title = t.title.startsWith(`[${t.id}]`) ? t.title : `[${t.id}] ${t.title}`;
    if (t.remoteIssueNumber) {
      idToRemote.set(t.id, { key: t.remoteIssueNumber, url: t.remoteIssueUrl });
    }
  }

  // Write ticket Markdown before contacting the tracker.
  fs.writeFileSync(path.join(path.dirname(manifestPath), "CONTEXT.md"), renderContextMarkdown(), "utf8");
  fs.writeFileSync(path.join(path.dirname(manifestPath), "dependencies.md"), renderDagMarkdown(), "utf8");
  for (const t of manifest.tickets) {
    fs.writeFileSync(path.join(ticketsDir, `${t.id}.md`), renderTicketMarkdown(t, idToRemote), "utf8");
  }

  // Also render a local markdown per feature for human review
  const featuresDir = path.join(path.dirname(manifestPath), "features");
  if (Array.isArray(manifest.features) && manifest.features.length > 0) {
    fs.mkdirSync(featuresDir, { recursive: true });
    for (const feature of manifest.features) {
      fs.writeFileSync(path.join(featuresDir, `${feature.id}.md`), renderFeatureMarkdown(feature, manifest, idToRemote), "utf8");
    }
  }

  if (provider === "local" || dryRun) {
    console.log(`✅ Wrote ${manifest.tickets.length} local ticket files to ${ticketsDir} (provider=${provider}).`);
    return;
  }

  const adapter = ADAPTERS[provider];
  if (!adapter) {
    console.error(`❌ Unknown provider "${provider}". Supported: local, ${Object.keys(ADAPTERS).join(", ")}`);
    process.exit(1);
  }

  try {
    // Step A: Close/archive obsolete OQs from Brownfield CR delta
    if (adapter.closeObsoleteOq && manifest.oqDelta?.toDelete?.length) {
      for (const oq of manifest.oqDelta.toDelete) {
        await adapter.closeObsoleteOq(oq);
      }
    }

    // Step B: PASS 1 — Upsert all tickets in Wave / Topological order
    for (const t of manifest.tickets) {
      if (t.remoteIssueNumber) {
        // Already synced previously — do not create duplicates on re-run
        continue;
      }
      const pass1Body = renderTicketMarkdown(t, idToRemote);
      const remote = await adapter.upsertTicket(t, pass1Body);
      idToRemote.set(t.id, remote);
      t.remoteIssueNumber = remote.key;
      t.remoteIssueUrl = remote.url;
      // Persist after EACH create so a crash/partial failure does not lose remote IDs (prevents duplicates on re-run)
      manifest.ticketingProvider = provider;
      manifest.lastSyncedAt = new Date().toISOString();
      fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n", "utf8");
    }

    // Step B2: PASS 1.5 — Create/refresh one tracker item per feature (epic), listing its tickets
    if (Array.isArray(manifest.features) && manifest.features.length > 0) {
      for (const feature of manifest.features) {
        if (feature.remoteIssueNumber) continue; // idempotent re-run
        const featureBody = renderFeatureMarkdown(feature, manifest, idToRemote);
        const pseudoTicket = {
          id: feature.id,
          title: `[${feature.id}] ${feature.title}`,
          wave: feature.order ?? 0,
          priority: "P1",
          type: "feature",
        };
        const remote = typeof adapter.upsertFeature === "function"
          ? await adapter.upsertFeature(feature, featureBody)
          : await adapter.upsertTicket(pseudoTicket, featureBody);
        feature.remoteIssueNumber = remote.key;
        feature.remoteIssueUrl = remote.url;
        fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n", "utf8");
      }
    }

    // Step C: PASS 2 — Rewrite bodies & link native blockers using resolved Issue IDs
    for (const t of manifest.tickets) {
      const finalBody = renderTicketMarkdown(t, idToRemote);
      fs.writeFileSync(path.join(ticketsDir, `${t.id}.md`), finalBody, "utf8");
      const remote = idToRemote.get(t.id);
      if (remote && adapter.updateBody) {
        await adapter.updateBody(remote, t, finalBody, idToRemote);
      }
    }

    manifest.ticketingProvider = provider;
    manifest.lastSyncedAt = new Date().toISOString();
    fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n", "utf8");
    console.log(`✅ Successfully synced ${manifest.tickets.length} tickets to "${provider}" with resolved dependency links.`);
  } catch (err) {
    // Graceful MCP Queue Fallback if provider is connected via MCP rather than local CLI/Env
    const mcpQueuePath = path.join(path.dirname(manifestPath), "mcp-sync-queue.json");
    fs.writeFileSync(
      mcpQueuePath,
      JSON.stringify(
        {
          provider,
          reason: err.message,
          instructions: "Direct CLI/REST sync failed or requires MCP session. Execute Pass 1 create and Pass 2 blocker links using the harness MCP server tools, then update the manifest.",
          manifestPath: path.relative(process.cwd(), manifestPath).split(path.sep).join("/"),
          oqToDelete: manifest.oqDelta?.toDelete || [],
          ticketsInWaveOrder: manifest.tickets.map((t) => ({
            id: t.id,
            title: provider === "github" ? githubTicketTitle(t) : t.title,
            wave: t.wave,
            dependsOn: t.dependsOn,
            blocks: t.blocks,
            markdownFile: path.relative(process.cwd(), path.join(ticketsDir, `${t.id}.md`)).split(path.sep).join("/"),
          })),
        },
        null,
        2
      ),
      "utf8"
    );
    console.warn(`⚠️ Direct CLI/REST sync for "${provider}" encountered an error (${err.message}).`);
    console.warn(`📄 Generated MCP hand-off payload at ${mcpQueuePath} and preserved all local tickets in ${ticketsDir}.`);
    // Signal failure so callers/CI do not mistake a partial sync for success
    process.exitCode = 1;
  }
};

main();
