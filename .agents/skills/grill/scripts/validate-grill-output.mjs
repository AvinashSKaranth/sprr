#!/usr/bin/env node
/**
 * Validates grill artifacts in a requirement folder and reports every coverage gap.
 *
 *   node validate-grill-output.mjs <req-folder> [--wireframe-only]
 *
 * Structure: required files and IDs exist.
 * Coverage:  every ENT has a screen, every SCR/TR/US/FLOW is traceable in wireframe.html,
 *            every entity field appears in the wireframe, every story has G/B/D criteria,
 *            no research item is left [proposed], and the coverage gate decision is recorded.
 */
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const wireframeOnly = args.includes("--wireframe-only");
const dir = args.find((a) => !a.startsWith("--")) || ".";
const errors = [];
const warnings = [];

const read = (name) => {
  const p = path.join(dir, name);
  if (!fs.existsSync(p)) {
    errors.push(`[MISSING] ${name}`);
    return "";
  }
  const text = fs.readFileSync(p, "utf8");
  if (text.trim().length < 200) errors.push(`[TOO_SHORT] ${name} looks incomplete (< 200 chars)`);
  if (/lorem ipsum/i.test(text)) errors.push(`[PLACEHOLDER] ${name} contains Lorem ipsum`);
  if (/\{\{[A-Z_ |]+\}\}/.test(text)) errors.push(`[PLACEHOLDER] ${name} still contains template {{PLACEHOLDERS}}`);
  return text;
};
const ids = (text, re) => [...new Set(text.match(re) || [])];
const need = (cond, msg) => cond || errors.push(msg);
const norm = (s) => s.toLowerCase().replace(/[^a-z0-9]/g, "");

const html = read("wireframe.html").replace(/<!--[\s\S]*?-->/g, "");
need(/<link\b[^>]*href=["'][^"']*multistyle(?:\.min)?\.css/i.test(html), "[WIREFRAME] MultiStyle stylesheet not linked");
need(/<script\b[^>]*src=["'][^"']*multistyle(?:\.min)?\.js[\s\S]*<script\b[^>]*src=["'][^"']*alpine/i.test(html), "[WIREFRAME] MultiStyle script must load before Alpine");
need(/\sx-data(?:\s|=|>)/i.test(html), "[WIREFRAME] No Alpine x-data root");

const attrIds = (attr) => new Set(ids([...html.matchAll(new RegExp(`data-${attr}=["']([^"']+)["']`, "g"))].map((m) => m[1]).join(" "), /[A-Z]+-\d+/g));
const wfScreens = attrIds("screen");
const wfActions = attrIds("action");
const wfStories = attrIds("story");
const wfFlows = attrIds("flow");
const wfText = norm(html.replace(/<script[\s\S]*?<\/script>/gi, " ").replace(/<[^>]+>/g, " "));

const screens = read("screens.md");
const domain = read("domain.md");
const stories = read("stories.md");
const brd = read("brd.md");

const scrIds = ids(screens, /SCR-\d{2,}/g);
const entIds = ids(domain, /ENT-\d{2,}/g);
const trIds = ids(domain, /TR-\d{2,}/g);
const usIds = ids(stories, /US-\d{3,}/g);
const flowIds = ids(brd, /FLOW-\d{2,}/g);

need(scrIds.length, "[SCHEMA] screens.md defines no SCR-xx screens");
need(entIds.length, "[SCHEMA] domain.md defines no ENT-xx entities");
need(usIds.length, "[SCHEMA] stories.md defines no US-xxx stories");
need(flowIds.length, "[SCHEMA] brd.md defines no FLOW-xx journeys");

for (const id of scrIds) need(wfScreens.has(id), `[WIREFRAME_GAP] ${id} has no data-screen="${id}" section`);
for (const id of trIds) need(wfActions.has(id), `[WIREFRAME_GAP] transition ${id} has no data-action="${id}" control`);
for (const id of usIds) need(wfStories.has(id), `[WIREFRAME_GAP] ${id} is not referenced by any data-story`);
for (const id of flowIds) need(wfFlows.has(id), `[WIREFRAME_GAP] ${id} is not referenced by any data-flow`);
for (const id of entIds) need(screens.includes(id), `[SCREEN_GAP] ${id} is not used by any screen in screens.md`);

// Entity fields: first column of field tables under each ENT heading must show up in the wireframe.
for (const block of domain.split(/^###\s+(?=ENT-\d+)/m).slice(1)) {
  const ent = block.match(/^ENT-\d+/)[0];
  const body = block.split(/^#{2,4}\s/m)[0];
  const fields = [...body.matchAll(/^\|\s*`?([a-z][a-z0-9_]*)`?\s*\|/gm)].map((m) => m[1]).filter((f) => !["field", "role", "id"].includes(f));
  const missing = fields.filter((f) => !wfText.includes(norm(f)));
  if (missing.length) errors.push(`[FIELD_GAP] ${ent} fields not visible in wireframe: ${missing.join(", ")}`);
}

if (!wireframeOnly) {
  need(/FR-\d{3}/.test(brd), "[SCHEMA] brd.md has no FR-xxx requirements");
  need(/NFR-\d{3}/.test(brd), "[SCHEMA] brd.md has no NFR-xxx requirements");
  const brief = read("brief.md");
  need(/ADR-\d{3}/.test(brief), "[SCHEMA] brief.md has no ADR-xxx decisions");
  need(/Coverage gate:\s*\S+/i.test(brief), "[SCHEMA] brief.md must record 'Coverage gate: off | NN%'");

  const research = read("research.md");
  const proposed = (research.match(/\[proposed\]/gi) || []).length;
  need(proposed === 0, `[RESEARCH] ${proposed} research item(s) still [proposed]; confirm, change, or mark out-of-scope`);

  for (const block of stories.split(/^###\s+(?=US-\d+)/m).slice(1)) {
    const us = block.match(/^US-(\d+)/);
    for (const kind of ["G", "B", "D"]) {
      need(new RegExp(`AC-${us[1]}-${kind}\\d{2}`).test(block), `[AC_GAP] US-${us[1]} has no AC-${us[1]}-${kind}nn criterion`);
    }
    if (!/SCR-\d+/.test(block)) warnings.push(`US-${us[1]} lists no screens`);
  }
  for (const id of ids(stories, /SCR-\d{2,}/g)) need(scrIds.includes(id), `[REF] stories.md references undefined ${id}`);
  for (const id of ids(stories + brd, /TR-\d{2,}/g)) need(trIds.includes(id), `[REF] ${id} is referenced but not defined in domain.md`);
}

const summary = `screens ${scrIds.length}, entities ${entIds.length}, transitions ${trIds.length}, stories ${usIds.length}, flows ${flowIds.length}`;
if (warnings.length) console.warn("Warnings:\n" + warnings.map((w) => `  - ${w}`).join("\n"));
if (errors.length) {
  console.error(`❌ Grill validation failed (${errors.length} gap(s); ${summary}):\n` + errors.map((e) => `  - ${e}`).join("\n"));
  process.exit(1);
}
console.log(`✅ Grill artifacts valid (${summary}).`);
