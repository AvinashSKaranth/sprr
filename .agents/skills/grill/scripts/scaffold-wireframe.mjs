#!/usr/bin/env node
/**
 * Scaffolds <req>/wireframe/index.html and <req>/wireframe/01-main.html from
 * brief.md, screens.md, domain.md, stories.md, and brd.md, then assembles
 * <req>/wireframe.html via build-wireframe.mjs.
 *
 * Usage: node .agents/skills/grill/scripts/scaffold-wireframe.mjs <req> [--force]
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { assembleReq } from "./build-wireframe.mjs";

const args = process.argv.slice(2);
const force = args.includes("--force");
const reqArg = args.find((a) => !a.startsWith("-"));
if (!reqArg) {
  console.error("Usage: node scaffold-wireframe.mjs <req-dir> [--force]");
  process.exit(1);
}

const reqDir = path.resolve(reqArg);
const read = (f) => (fs.existsSync(path.join(reqDir, f)) ? fs.readFileSync(path.join(reqDir, f), "utf8") : "");
const brief = read("brief.md");
const screensMd = read("screens.md");
const domainMd = read("domain.md");
const storiesMd = read("stories.md");
const brdMd = read("brd.md");

const titleMatch = brief.match(/^#\s+(?:Brief\s*[—-]\s*)?(?:REQ-\d+\s*)?(.+)$/m);
const appName = (titleMatch?.[1] || path.basename(reqDir)).trim();
const shell = /\b(?:topbar|top\s*navbar)\b/i.test(brief + "\n" + screensMd) ? "topbar" : "sidebar";

// Parse SCR-xx blocks from screens.md
const screens = [];
for (const block of screensMd.split(/\n(?=###\s+SCR-\d+)/)) {
  const head = block.match(/^###\s+(SCR-\d+)\s+(.+)$/m);
  if (!head) continue;
  const id = head[1];
  const title = head[2].trim();
  const pattern = (block.match(/\*{0,2}Pattern\*{0,2}:\*{0,2}\s*([a-z-]+)/i)?.[1] || "page").toLowerCase();
  const route = block.match(/\*{0,2}Route\*{0,2}:\*{0,2}\s*(\S+)/i)?.[1] || `/${id.toLowerCase()}`;
  const navExplicit = block.match(/\*{0,2}Nav\*{0,2}:\*{0,2}\s*(true|false)/i)?.[1]?.toLowerCase();
  const workflow = block.match(/\*{0,2}Workflow\*{0,2}:\*{0,2}\s*(FLOW-\d+)/i)?.[1] || "";
  const isPrimaryPage = pattern === "page" && !/[:*]|\/new\b|^\/p\//.test(route);
  const nav = navExplicit ? navExplicit === "true" : isPrimaryPage;
  screens.push({ id, title, pattern, route, nav, workflow });
}

const trIds = [...new Set((domainMd.match(/\bTR-\d+\b/g) || []))];
const usIds = [...new Set((storiesMd.match(/\bUS-\d+\b/g) || []))];
const flowIds = [...new Set((brdMd.match(/\bFLOW-\d+\b/g) || []))];
const edgeLines = [...brdMd.matchAll(/^\s*(?:-\s*)?\*{0,2}(EDGE-\d+)\*{0,2}:\s*(.+?)\s*(?:→|->)\s*`?"([^"]+)"`?/gm)].map((m) => ({
  id: m[1],
  title: m[2].trim(),
  msg: m[3].trim(),
}));

const homeRoute = screens.find((s) => s.nav)?.route || screens[0]?.route || "/";
const assetsDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../assets");
let indexHtml = fs.readFileSync(path.join(assetsDir, "wireframe-shell.html"), "utf8");
indexHtml = indexHtml
  .replace(/<title>\{\{PROJECT_NAME\}\} wireframe<\/title>/, `<title>${appName} wireframe</title>`)
  .replace(/appName:\s*'Acme Tasks',\s*\/\/ EXAMPLE/, `appName: ${JSON.stringify(appName)},`)
  .replace(/shell:\s*'sidebar',/, `shell: '${shell}',`)
  .replace(/home:\s*'\/tasks'/g, `home: ${JSON.stringify(homeRoute)}`);

const pageRoutes = screens
  .filter((s) => s.pattern === "page")
  .map((s) => `      { path: ${JSON.stringify(s.route)}, screen: ${JSON.stringify(s.id)}, title: ${JSON.stringify(s.title)}, module: 'Product', nav: ${s.nav} },`)
  .join("\n");

const flowEntries = [
  ...flowIds.map((id) => {
    const sc = screens.find((s) => s.workflow === id) || screens[0];
    const goPath = sc?.route || homeRoute;
    return `      { id: '${id}', title: '${id}', steps: [{ say: 'Open ${sc?.title || "screen"}', go: ${JSON.stringify(goPath)} }, { say: 'Interact', click: 'Action' }, { say: 'Done', see: ${JSON.stringify(sc?.title || appName)} }] },`;
  }),
  ...edgeLines.map((e) =>
    `      { id: '${e.id}', title: ${JSON.stringify(e.title)}, steps: [{ say: 'Open', go: ${JSON.stringify(homeRoute)} }, { say: 'Trigger', click: 'Action' }, { say: 'Blocked', see: ${JSON.stringify(e.msg)} }] },`
  ),
].join("\n");

const trButtons = trIds.map((tr) => `      <button type="button" data-action="${tr}">${tr}</button>`).join("\n");
const sections = screens.map((s, idx) => {
  const storyAttr = usIds[idx % Math.max(1, usIds.length)] ? ` data-story="${usIds[idx % usIds.length]}"` : "";
  const flowAttr = s.workflow ? ` data-flow="${s.workflow}"` : "";
  const extraTr = idx === 0 ? `\n${trButtons}` : "";
  return `  <section data-screen="${s.id}"${storyAttr}${flowAttr} x-show="is('${s.id}')">\n    <div class="wf-head"><h1>${s.title}</h1><button type="button">Action</button></div>\n    <div class="wf-bar"><label>Filter<input type="search" placeholder="Filter ${s.title}"></label></div>${extraTr}\n  </section>`;
}).join("\n\n");

const modHtml = `<!-- Scaffolded by scaffold-wireframe.mjs. Customize per module and run build-wireframe.mjs. -->
<script>
wfModules.push({
  routes: [
${pageRoutes}
  ],
  flows: [
${flowEntries}
  ],
});
</script>

${sections}
`;

const wfDir = path.join(reqDir, "wireframe");
fs.mkdirSync(wfDir, { recursive: true });
const indexPath = path.join(wfDir, "index.html");
const modPath = path.join(wfDir, "01-main.html");
if (force || !fs.existsSync(indexPath)) fs.writeFileSync(indexPath, indexHtml);
if (force || !fs.existsSync(modPath)) fs.writeFileSync(modPath, modHtml);

assembleReq(reqDir);
console.log(`✅ Scaffolded wireframe/ (${screens.length} screens, ${screens.filter((s) => s.nav).length} nav:true, shell=${shell}) and assembled wireframe.html.`);
