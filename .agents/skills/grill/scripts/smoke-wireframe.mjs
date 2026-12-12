#!/usr/bin/env node
// Wireframe smoke test: cold start at desktop and mobile, layout sanity, then replays every flow in
// spec().flows by clicking like a reviewer would. Exit 1 on the first class of failure, listing all problems.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const filename = process.argv[2];
// Split layout: rebuild wireframe.html from wireframe/*.html before testing it.
if (filename && /wireframe\.html$/.test(filename)) {
  const { assembleReq } = await import("./build-wireframe.mjs");
  assembleReq((await import("node:path")).dirname(filename));
}
if (!filename) {
  console.error("Usage: node .agents/skills/grill/scripts/smoke-wireframe.mjs <wireframe.html>");
  process.exit(1);
}

const requireFrontend = createRequire(new URL("../../../../frontend/package.json", import.meta.url));
const { chromium } = requireFrontend("@playwright/test");
const url = pathToFileURL(path.resolve(filename)).href;
const problems = [];
const browser = await chromium.launch();

async function open(width) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error" || m.text().includes("Alpine Expression Error")) errors.push(m.text()); });
  page.on("dialog", d => d.accept()); // confirm() prompts in the mock
  await page.goto(url, { timeout: 20_000 });
  await page.waitForTimeout(600);
  return { page, errors };
}

// Layout problems a validator cannot see: tables whose rows detach from headers, clipped nav, overflow.
const layoutCheck = () => {
  const out = [];
  const vw = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth > vw + 1) out.push("page scrolls horizontally");
  for (const t of document.querySelectorAll("table")) {
    if (!t.offsetParent) continue;
    const th = t.querySelector("thead th"), td = t.querySelector("tbody tr td");
    if (getComputedStyle(t).display !== "table") out.push(`table display is "${getComputedStyle(t).display}" (a class like .grid is breaking it)`);
    else if (th && td && Math.abs(th.getBoundingClientRect().left - td.getBoundingClientRect().left) > 4) out.push("table rows are not aligned with their headers");
  }
  // Charts must render: a bar at 0 height or with a transparent background is the classic
  // static-style + :style collision (Alpine replaces the whole attribute).
  for (const b of document.querySelectorAll(".wf-chart-bar")) {
    if (!b.offsetParent) continue;
    const r = b.getBoundingClientRect(), bg = getComputedStyle(b).backgroundColor;
    if (r.height < 2 || bg === "rgba(0, 0, 0, 0)" || bg === "transparent") out.push("chart bar renders empty (0 height or transparent background): bind the full style object or use the .wf-chart-bar class, never mix static style with :style");
  }
  // System columns must never be user inputs.
  for (const i of document.querySelectorAll("input[name], select[name], textarea[name]")) {
    if (i.offsetParent && (/^(tenant_id|version|id)$/.test(i.name) || i.name.endsWith("_at"))) out.push(`form exposes system field "${i.name}" (data-model column, not a user input)`);
  }
  for (const n of document.querySelectorAll("aside nav, .wf-side nav")) {
    if (!n.offsetParent) continue;
    const items = [...n.querySelectorAll("a, button")].filter(e => e.offsetParent);
    if (items.length > 1 && items[0].getBoundingClientRect().top === items[1].getBoundingClientRect().top) out.push("sidebar nav items sit in one row (nav needs flex-direction: column)");
    if (items.some(e => e.scrollWidth > e.clientWidth + 4)) out.push("sidebar nav labels are clipped");
  }
  return out;
};

try {
  for (const width of [1366, 390]) {
    const { page, errors } = await open(width);
    const startup = await page.evaluate(() => {
      if (!window.MS) return "MultiStyle did not load";
      if (!window.Alpine) return "Alpine did not load";
      const root = document.querySelector("[x-data]");
      if (!root || root.hasAttribute("x-cloak")) return "Alpine root did not finish initializing";
      return null;
    });
    if (startup || errors.length) { problems.push(`${width}px startup: ${startup || errors[0]}`); await page.close(); continue; }
    const demo = await page.evaluate(() => !!document.querySelector("#wf-demo") && !!document.querySelector(".wf-fab"));
    if (!demo) problems.push("demo controls missing: keep the FAB (.wf-fab) and right drawer (#wf-demo) from wireframe-shell.html");

    // Visit every non-detail route and check layout on each; save a screenshot per route as review evidence.
    const routes = await page.evaluate(() => (window.wf?.routes || []).filter(r => !r.path.includes(":")).map(r => r.path));
    const shotDir = path.join(path.dirname(path.resolve(filename)), "shots", "smoke");
    fs.mkdirSync(shotDir, { recursive: true });
    for (const r of routes) {
      await page.evaluate(p => (location.hash = p), r);
      await page.waitForTimeout(150);
      await page.screenshot({ path: path.join(shotDir, `${width}-${r.replace(/[^a-z0-9]+/gi, "-")}.png`) }).catch(() => {});
      for (const issue of await page.evaluate(layoutCheck)) problems.push(`${width}px ${r}: ${issue}`);
    }
    // Param routes (detail/nested views using the first fixture record for each entity) get screenshots + layout checks too.
    const paramRoutes = await page.evaluate(() => {
      const db = window.wf?.db || {};
      const out = [];
      for (const r of window.wf?.routes || []) {
        if (!r.path.includes(":")) continue;
        const entity = r.entity || Object.keys(db).find((k) => r.path.includes(`/${k}s/`));
        const id = entity && db[entity]?.[0]?.id;
        if (id) out.push(r.path.replace(/:[^/]+/, id));
      }
      return out;
    });
    for (const r of paramRoutes) {
      await page.evaluate(p => (location.hash = p), r);
      await page.waitForTimeout(150);
      await page.screenshot({ path: path.join(shotDir, `${width}-${r.replace(/[^a-z0-9]+/gi, "-")}.png`) }).catch(() => {});
      for (const issue of await page.evaluate(layoutCheck)) problems.push(`${width}px ${r}: ${issue}`);
    }
    if (errors.length) problems.push(`${width}px navigation: ${errors[0]}`);
    console.log(`${width}px: started, ${routes.length} routes checked`);
    await page.close();
  }

  // Replay flows.
  const { page, errors } = await open(1366);
  const flows = await page.evaluate(() => JSON.parse(JSON.stringify(window.wf?.flows || [])));
  if (!flows.length) problems.push("no flows in spec().flows: every FLOW-xx needs a clickable step list");
  for (const f of flows) {
    const fail = msg => problems.push(`${f.id} step ${msg}`);
    // Reset data + UI state: overlay patterns (slide-over pane, palette, wizard) and an open
    // form dialog from a previous flow must not leak into the next replay.
    await page.evaluate(() => {
      location.hash = ""; window.wf.reset(); window.wf.role = window.wf.roles[0].id; window.wf.stopFlow();
      const wf = window.wf;
      if ('paneId' in wf) wf.paneId = null;
      if ('paletteOpen' in wf) wf.paletteOpen = false;
      if ('wizStep' in wf) wf.wizStep = -1;
      document.querySelectorAll('dialog[open]').forEach(d => { try { d.close(); } catch {} });
    });
    await page.waitForTimeout(150);
    if (f.steps.length < 3 || !f.steps.some(s => s.see)) fail(`list: needs 3+ steps and at least one "see" check of the outcome`);
    let i = 0;
    try {
      for (const s of f.steps) {
        i++;
        if (s.role) await page.evaluate(r => (window.wf.role = r), s.role);
        if (s.go) { await page.evaluate(p => (location.hash = p.replace(/^#/, "")), s.go); await page.waitForTimeout(150); }
        for (const [sel, v] of Object.entries(s.fill || {})) await page.locator(sel).first().fill(String(v), { timeout: 3000 });
        for (const [sel, v] of Object.entries(s.select || {})) await page.locator(sel).first().selectOption(String(v), { timeout: 3000 });
        if (s.click) { await page.locator(s.click).locator("visible=true").first().click({ timeout: 3000 }); await page.waitForTimeout(200); }
        if (s.see) await page.getByText(s.see, { exact: false }).locator("visible=true").first().waitFor({ timeout: 3000 });
      }
      console.log(`${f.id}: ${f.steps.length} steps passed`);
    } catch (e) {
      fail(`${i} ("${f.steps[i - 1].say}"): ${e.message.split("\n")[0]}`);
    }
  }
  if (errors.length) problems.push(`flow replay: ${errors[0]}`);
  await page.close();
} finally {
  await browser.close();
}

if (problems.length) {
  console.error(`Wireframe smoke failed (${problems.length}):\n  - ${problems.join("\n  - ")}`);
  process.exit(1);
}
console.log("Wireframe smoke passed");
