#!/usr/bin/env node
/**
 * Spec drift: what was built or removed outside the grill → plan → build loop.
 *
 *   node spec-drift.mjs              report drift (exit 0)
 *   node spec-drift.mjs --strict     exit 1 when anything built is unspecified, or something specified was removed
 *   node spec-drift.mjs --snapshot   record the current build as the baseline (.spec/as-built.json)
 *   node spec-drift.mjs --json
 *
 * Built = tables, columns, backend modules, API prefixes, frontend screens (from inspect-workspace).
 * Each item added since the snapshot is "specified" if any .spec requirement or the glossary mentions it,
 * otherwise "unspecified". Removed items and glossary terms whose table is gone are always reported.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = new Set(process.argv.slice(2));
const here = path.dirname(fileURLToPath(import.meta.url));
const SNAP = path.join(".spec", "as-built.json");

const inv = JSON.parse(execFileSync(process.execPath, [path.join(here, "inspect-workspace.mjs")], { encoding: "utf8" })).asBuilt;
const items = (b) => [
  ...Object.entries(b.tables).flatMap(([t, v]) => [`table:${t}`, ...v.columns.map((c) => `column:${t}.${c}`)]),
  ...b.modules.flatMap((m) => [`module:${m.module}`, ...m.api.map((a) => `api:${a}`)]),
  ...b.screens.map((s) => `screen:${s}`),
].sort();
const current = items(inv);

if (args.has("--snapshot")) {
  fs.writeFileSync(SNAP, JSON.stringify({ recordedAt: new Date().toISOString(), items: current }, null, 2) + "\n");
  console.log(`Recorded ${current.length} built items in ${SNAP}`);
  process.exit(0);
}

const snap = fs.existsSync(SNAP) ? JSON.parse(fs.readFileSync(SNAP, "utf8")).items : [];
const walk = (d) => fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]) : [];
const specText = walk(".spec").filter((f) => f.endsWith(".md")).map((f) => fs.readFileSync(f, "utf8")).join("\n");
const mentioned = (item) => {
  const name = item.slice(item.indexOf(":") + 1);
  const key = item.startsWith("column:") ? name.split(".")[1] : name.replace(/\[(\w+)\]/g, ":$1");
  return new RegExp(`(^|[^\\w/-])${key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}([^\\w-]|$)`, "m").test(specText);
};

const added = current.filter((i) => !snap.includes(i));
const removed = snap.filter((i) => !current.includes(i));
const unspecified = added.filter((i) => !mentioned(i))
  .filter((i, _, all) => !i.startsWith("column:") || !all.includes(`table:${i.slice(7).split(".")[0]}`)); // a new table's columns are implied
const glossary = fs.existsSync(".spec/GLOSSARY.md") ? fs.readFileSync(".spec/GLOSSARY.md", "utf8") : "";
// A term is stale only when its table was built (in the baseline) and is gone now; terms for tables not built yet are fine.
const staleTerms = glossary.split(/^(?=\*\*.+?\*\*:)/m).map((e) => [e.match(/^\*\*(.+?)\*\*:/)?.[1], e.match(/Stored as `(\w+)`/)?.[1]])
  .filter(([term, table]) => term && table && snap.includes(`table:${table}`) && !inv.tables[table]).map(([term, table]) => `${term} → ${table}`);

const report = { snapshot: snap.length ? SNAP : null, added: added.length, unspecified, removed, staleTerms };
if (args.has("--json")) console.log(JSON.stringify(report, null, 2));
else {
  if (!snap.length) console.log(`No ${SNAP} yet: run with --snapshot to record the baseline.`);
  const list = (title, xs) => xs.length && console.log(`${title} (${xs.length}):\n  - ${xs.join("\n  - ")}`);
  list("Built but not in any spec", unspecified);
  list("In the baseline but no longer built", removed);
  list("Glossary terms whose table is gone", staleTerms);
  if (!unspecified.length && !removed.length && !staleTerms.length) console.log(`No spec drift (${added.length} new item(s), all specified).`);
}
process.exit(args.has("--strict") && (unspecified.length || removed.length || staleTerms.length) ? 1 : 0);
