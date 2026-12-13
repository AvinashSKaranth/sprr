#!/usr/bin/env node
/**
 * skills/plan/scripts/write-oqs.mjs
 * Phase 5 of /plan: materialise every oqDelta.toAdd entry as a committed OQ doc
 * (qms/OQs/OQ-NNN-<SLUG>.md, status PLANNED) and write a CR (Change Request)
 * PR body the planner commits on a branch and raises with gh — features (the
 * sealed plan under .spec/<req>/) and OQs travel together through the CR.
 * /build starts only after the CR is merged to the default branch: the OQ doc
 * is the test-case builder's input (Good/Bad cases per OQ), the suite
 * registration (OQ_DEFINITIONS) happens at build when the tests land.
 *
 * Usage: node write-oqs.mjs --manifest <req>/plan-manifest.json [--dry-run]
 * Idempotent: existing OQ docs are left untouched.
 */
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const get = (f, fb = null) => { const i = args.indexOf(f); return i !== -1 && args[i + 1] ? args[i + 1] : fb; };
const dryRun = args.includes("--dry-run");
const positional = args.find((a) => !a.startsWith("-"));
const manifestPath = path.resolve(get("--manifest", positional || ".spec/plan-manifest.json"));
if (!fs.existsSync(manifestPath)) { console.error(`❌ Manifest not found at: ${manifestPath}`); process.exit(1); }
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8").replace(/^\uFEFF/, ""));
const reqDir = path.dirname(manifestPath);
const repoRoot = process.cwd();
const oqDir = path.join(repoRoot, "qms/OQs");
const date = (manifest.generatedAt || new Date().toISOString()).slice(0, 10);

const slugOf = (title) => String(title || "oq").toUpperCase().replace(/[^A-Z0-9]+/g, "-").replace(/^-|-$/g, "").split("-").filter(Boolean).slice(0, 5).join("-") || "OQ";
const kindOf = (testName) => {
  const m = String(testName).match(/_ac_\d{3}_([gbdr])(\d{2})_/i);
  if (!m) return "Case";
  return { g: "Good case", b: "Bad case", d: "Data/default case", r: "Regression case" }[m[1].toLowerCase()] + ` (${m[1].toUpperCase()}${m[2]})`;
};

const entries = manifest.oqDelta?.toAdd || [];
if (!entries.length) { console.error("❌ oqDelta.toAdd is empty — every build module must define an OQ (plan rule 10)."); process.exit(1); }

const written = [];
for (const e of entries) {
  const fileName = `${e.id}-${slugOf(e.title)}.md`;
  const filePath = path.join(oqDir, fileName);
  if (fs.existsSync(filePath)) { written.push({ file: fileName, skipped: true }); continue; }
  const cases = (e.tests || []).map((t, i) => `- **Test Case ${i + 1}** (${kindOf(t)}): \`${t}\``).join("\n");
  const doc = `# Operational Qualification: ${e.title} (${e.id})

---
oq_id: "${e.id}"
title: "${e.title}"
status: "PLANNED"
category: "HARD_BLOCKER"
created_date: "${date}"
owner: "plan (${manifest.project || "requirement"})"
module: "${e.module}"
---

## 1. Qualification Item
Verify that the behaviour owned by \`${e.module}\` meets its linked criteria when built: ${e.title}. A later module that breaks this OQ must be caught by the full OQ run (\`pnpm run test -- --fast\`) before that module commits.

## 2. Linked Specifications & Requirements
- **User Stories**: ${(e.stories || []).map((s) => `\`${s}\``).join(", ") || "—"}
- **Requirements**: ${e.reqs || "—"}
- **Module**: \`${e.module}\` (see \`.spec/${path.basename(reqDir)}/tickets/${e.module}.md\`)
- **GxP**: ${e.gxp || "ALCOA+ Audit Trail & Traceability"}

## 3. Test Cases & Verification Gate
${cases}
- **Good cases** prove the criterion holds; **Bad cases** prove it fails closed (401/403/404/409/422 as applicable). The test-case builder builds exactly these names at build time and registers them in \`OQ_DEFINITIONS\` (\`scripts/run-full-suite.mjs\`); this doc's status flips to QUALIFIED only when they pass in the full OQ run.

## 4. Operational Sign-off
- **Verification Method**: \`pnpm run test -- --fast\` (all registered OQs) per module gate; full suite + report at qualification.
- **Status**: PLANNED — created by /plan via CR; tests land with \`${e.module}\` at build.
`;
  if (!dryRun) { fs.mkdirSync(oqDir, { recursive: true }); fs.writeFileSync(filePath, doc, "utf8"); }
  written.push({ file: fileName, skipped: false });
}

const modLines = (manifest.modules || []).map((m) => `| ${m.order} | \`${m.id}\` | ${m.type} | ${(m.design?.tables || []).find((t) => (t.source === "gen-crud" || t.source === "extends") && !t.mapper && !t.tag)?.name || "—"} | ${(m.linkedStories || []).join(", ") || "—"} |`).join("\n");
const oqLines = entries.map((e) => `- \`${e.id}\` ${e.title} (\`${e.module}\`, ${(e.tests || []).length} planned tests)`).join("\n");
const crBody = `## CR — ${manifest.project || "Requirement"}: sealed plan + Operational Qualifications

This Change Request raises the **features** (sealed module plan under \`.spec/${path.basename(reqDir)}/\`: manifest, lock, CONTEXT.md, dependencies.md, tickets) and the **OQs** below. No product code yet — \`/build\` starts only after this CR merges to the default branch. At build, each module writes its OQ's named tests (good + bad cases), registers the OQ in \`OQ_DEFINITIONS\`, and runs the full OQ suite before committing; a later module that breaks an OQ fails its own gate.

### Modules (build order)
| Order | Module | Type | Primary table | Stories |
|---:|---|---|---|---|
${modLines}

### OQs in this CR (qms/OQs/)
${oqLines}
`;
if (!dryRun) fs.writeFileSync(path.join(reqDir, "cr-body.md"), crBody, "utf8");

console.log(`✅ ${dryRun ? "[dry-run] would write" : "Wrote"} ${written.filter((w) => !w.skipped).length} OQ doc(s) to qms/OQs/ (${written.filter((w) => w.skipped).length} already present, skipped).`);
console.log(`\nRaise the CR (features + OQs travel together):`);
console.log(`  git checkout -b plan/${path.basename(reqDir).toLowerCase()}`);
console.log(`  git add .spec/${path.basename(reqDir)} qms/OQs`);
console.log(`  git commit -m "plan(${path.basename(reqDir)}): sealed module plan + OQs (CR)"`);
console.log(`  gh pr create --title "CR: ${manifest.project || path.basename(reqDir)} — sealed plan + OQs" --body-file .spec/${path.basename(reqDir)}/cr-body.md`);
console.log(`Build starts only after this CR merges to the default branch.`);
