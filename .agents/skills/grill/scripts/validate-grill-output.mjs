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
import { assembleReq } from "./build-wireframe.mjs";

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

// Split layout: wireframe/index.html + one file per module. wireframe.html is assembled from them, fresh on every run.
const moduleFiles = assembleReq(dir);
const html = read("wireframe.html").replace(/<!--[\s\S]*?-->/g, "");
need(/<link\b[^>]*href=["'][^"']*multistyle(?:\.min)?\.css/i.test(html), "[WIREFRAME] MultiStyle stylesheet not linked");
need(/<script\b[^>]*src=["'][^"']*multistyle(?:\.min)?\.js[\s\S]*<script\b[^>]*src=["'][^"']*alpine/i.test(html), "[WIREFRAME] MultiStyle script must load before Alpine");
need(/\sx-data(?:\s|=|>)/i.test(html), "[WIREFRAME] No Alpine x-data root");
// MultiStyle classless defaults that silently break layouts (see wireframe-guide "MultiStyle pitfalls").
need(!/<(?:table|thead|tbody|tr)\b[^>]*class=["'][^"']*\bgrid\b/i.test(html), "[WIREFRAME] .grid is MultiStyle's layout grid: never put it on a table (rows detach from headers)");
need(!/<aside\b[\s\S]*?<nav\b/i.test(html) || /\bnav\s*\{[^}]*(?:flex-direction:\s*column|display:\s*(?:block|grid))/i.test(html),
  "[WIREFRAME] MultiStyle styles <nav> as a horizontal row: a sidebar <nav> needs flex-direction: column (or display: block)");

const attrIds = (attr) => new Set(ids([...html.matchAll(new RegExp(`data-${attr}=["']([^"']+)["']`, "g"))].map((m) => m[1]).join(" "), /[A-Z]+-\d+/g));
// The shell keeps transitions, flows and form fields as data in spec(); count those as traceable too.
const scripts = [...html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]).join("\n");
const specIds = (re) => new Set([...scripts.matchAll(re)].map((m) => m[1]));
const wfScreens = attrIds("screen");
const wfActions = new Set([...attrIds("action"), ...specIds(/\bid:\s*['"](TR-\d+)['"]/g)]);
const wfStories = attrIds("story");
const flowSteps = new Map([...scripts.matchAll(/\bid:\s*['"]((?:FLOW|EDGE)-\d+)['"][\s\S]*?steps:\s*\[([\s\S]*?)\]\s*\}/g)].map((m) => [m[1], (m[2].match(/\bsay:/g) || []).length]));
const wfFlows = new Set([...attrIds("flow"), ...flowSteps.keys()]);
// System columns are data-model internals (tenant scoping, optimistic-lock version,
// timestamps): never user-facing form fields or columns, and never required by coverage.
const isSystemField = (f) => ["tenant_id", "version", "is_deleted", "id", "recipient_id"].includes(f) || f.endsWith("_at");
// Form ban is narrower than coverage exclusion: FK selects (team_id, owner_id, assignee…) are legitimate user inputs.
const isSystemFormField = (f) => ["tenant_id", "version", "is_deleted", "id"].includes(f) || f.endsWith("_at");
const specText = [...scripts.matchAll(/\bkey:\s*['"]([^'"]+)['"][\s\S]{0,60}?\blabel:\s*['"]([^'"]+)['"]/g)]
  .filter((m) => !isSystemField(m[1])).map((m) => m[2]).join(" ");
// Field coverage counts only visible product UI: <script> spec data and <details> dumps don't count.
const visibleHtml = html.replace(/<script[\s\S]*?<\/script>/gi, " ").replace(/<details\b[\s\S]*?<\/details>/gi, " ");
const wfText = norm(visibleHtml.replace(/<[^>]+>/g, " ") + " " + specText);
need(!/<summary\b[^>]*>(?:(?!<\/summary>).)*(field map|schema|entity map)/i.test(html), "[WIREFRAME] a spec/schema panel is visible in the product UI — fields belong in forms, columns, and detail views, not in a <details> dump");
{
  const sysFormFields = [...new Set([...scripts.matchAll(/\bkey:\s*['"]([^'"]+)['"]/g)].map((m) => m[1]).filter(isSystemFormField))];
  need(!sysFormFields.length, `[WIREFRAME] forms expose system fields (${sysFormFields.join(", ")}): tenant_id / version / *_at are data-model columns, never user inputs — remove them from forms`);
}
need(!/\bdata-example\b/.test(html), "[WIREFRAME] EXAMPLE sections from wireframe-shell.html are still present; replace them with the requirement's screens");
need(/id=["']wf-demo["']/.test(html) && /\bwf-fab\b/.test(html), "[WIREFRAME] Demo controls must be the shell's FAB + right drawer (#wf-demo), not a bar in the product UI");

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
// Workflow patterns: overlay SCRs (slide-over, modal, tab, wizard step, inline, split) are hosted
// inside their host screen's section — a standalone route for one means the workflow was flattened
// into pages. Workflow compositions in screens.md are where FLOW steps get their patterns.
if (!/Workflow compositions/.test(screens)) warnings.push("screens.md has no '## Workflow compositions' section: declare each FLOW's steps with surface patterns (see templates.md)");
{
  const routedScreens = new Set([...scripts.matchAll(/screen:\s*['"](SCR-\d+)['"]/g)].map((m) => m[1]));
  for (const block of screens.split(/^###\s+(?=SCR-\d+)/m).slice(1)) {
    const id = block.match(/^SCR-\d+/)?.[0];
    if (!id) continue;
    const pattern = block.match(/\*{0,2}Pattern\*{0,2}:\*{0,2}\s*([a-z-]+)/i)?.[1]?.toLowerCase();
    if (!pattern) { warnings.push(`${id} declares no Pattern (page | slide-over | modal | inline | tab | wizard-step | split)`); continue; }
    if (pattern !== "page" && routedScreens.has(id)) errors.push(`[PATTERN_GAP] ${id} is declared '${pattern}' but has a route to a standalone page: host it inside its host screen (wireframe-components.md pattern 1) or re-decide the pattern in screens.md`);
  }
}
// One file holding every module comes out thin: past 10 screens the wireframe is written one module file at a time.
if (!moduleFiles) need(scrIds.length <= 10, `[WIREFRAME_SPLIT] ${scrIds.length} screens in a single wireframe.html. Use the split layout: copy wireframe-shell.html to wireframe/index.html and write one wireframe/NN-<module>.html per module (see wireframe-guide.md); build-wireframe.mjs assembles wireframe.html.`);
else {
  need(moduleFiles.length, "[WIREFRAME_SPLIT] wireframe/ has index.html but no module files (wireframe/01-<module>.html, ...)");
  // The shell Inbox section may carry the requirement's inbox SCR id (guide: extend it, don't duplicate it).
  const indexHtml = fs.readFileSync(path.join(dir, "wireframe", "index.html"), "utf8");
  const inboxScreen = (indexHtml.match(/path:\s*['"]\/inbox['"]\s*,\s*screen:\s*['"](SCR-\d+)['"]/) || [])[1];
  const indexSansInbox = inboxScreen ? indexHtml.split('data-screen="' + inboxScreen + '"').join('').split("data-screen='" + inboxScreen + "'").join('') : indexHtml;
  need(!/data-screen=["']SCR-\d/.test(indexSansInbox), "[WIREFRAME_SPLIT] wireframe/index.html contains product screens; move each section into its module file (the shell Inbox section may carry the inbox SCR id)");
  for (const f of moduleFiles) {
    const src = fs.readFileSync(f, "utf8"), n = new Set(src.match(/data-screen=["']SCR-[\w-]+/g) || []).size;
    need(src.length <= 60000 && n <= 10, `[WIREFRAME_SPLIT] ${path.basename(f)} holds ${n} screens in ${Math.round(src.length / 1000)} KB; keep a module file under 10 screens and 60 KB (split it in two files)`);
    need(/wfModules\.push\(/.test(src), `[WIREFRAME_SPLIT] ${path.basename(f)} has no <script>wfModules.push({...})</script> spec slice`);
  }
}
// Depth: a requirement with many screens must not get thinner screens. Count what a user can operate per screen.
const wfStarts = [...html.matchAll(/<\w+\b[^>]*data-screen=["'](SCR-[\w-]+)["']/g)];
const wfDepth = wfStarts.map((m, i) => {
  const part = html.slice(m.index, wfStarts[i + 1]?.index ?? html.indexOf("<script", m.index));
  return { id: m[1], chars: part.length, controls: (part.match(/<(button|input|select|textarea|a)\b/g) || []).length };
});
const stubs = wfDepth.filter((s) => s.chars < 900 && s.controls < 2);
if (stubs.length) errors.push(`[THIN_SCREEN] stub screens: ${stubs.map((s) => s.id).join(", ")}. Build each as screens.md describes it: its content, filters, actions, and empty state.`);
const medianControls = wfDepth.map((s) => s.controls).sort((a, b) => a - b)[wfDepth.length >> 1] ?? 0;
if (wfDepth.length >= 8 && medianControls < 3) errors.push(`[THIN_SCREEN] half of the ${wfDepth.length} screens have fewer than 3 controls (buttons, inputs, links). Thinnest: ${[...wfDepth].sort((a, b) => a.controls - b.controls).slice(0, 8).map((s) => `${s.id} (${s.controls})`).join(", ")}. Add the actions, filters, and links screens.md lists for them.`);
// Anti-stub gates: catch scripted boilerplate wireframes that satisfy ID/control counts without real design.
{
  const stubReasons = [];
  if (/\bAcme Tasks\b/.test(visibleHtml)) stubReasons.push('leftover shell brand "Acme Tasks"');
  const boilerplateHits = (visibleHtml.match(/Screen for [^.<]+ module\.\s*Covers /gi) || []).length;
  if (boilerplateHits >= 2) stubReasons.push(`${boilerplateHits}x "Screen for <Module> module. Covers …" boilerplate`);
  const sampleHits = (visibleHtml.match(/\b(?:Sample|Second) [A-Z][a-z]+ [a-z]+/g) || []).length;
  const emptyHits = (visibleHtml.match(/No [A-Z][^.<]{2,30} yet\. Create the first one\./g) || []).length;
  if (sampleHits >= 4 && emptyHits >= 2) stubReasons.push(`${sampleHits}x "Sample/Second <title>" rows alongside ${emptyHits}x "No <title> yet." empty states`);
  if (stubReasons.length) errors.push(`[STUB_WIREFRAME] wireframe contains generated boilerplate (${stubReasons.join("; ")}). Build real domain screens, fixtures, and empty states toggled by state — not copy-pasted stubs.`);

  const trObjs = [...scripts.matchAll(/\{\s*["']?id["']?:\s*['"](TR-\d+)['"][^}]*\}/g)].map((m) => m[0]);
  const actionN = trObjs.filter((o) => /["']?label["']?:\s*['"]Action \d+['"]/i.test(o)).length;
  if (actionN >= 3) errors.push(`[FAKE_TRANSITIONS] ${actionN} transitions use placeholder labels ("Action N"). Name every transition with its real domain action.`);
  const trSigs = trObjs.map((o) => [o.match(/["']?entity["']?:\s*['"]([^'"]*)['"]/)?.[1], o.match(/["']?from["']?:\s*(\[[^\]]*\])/)?.[1], o.match(/["']?to["']?:\s*['"]([^'"]*)['"]/)?.[1]].join("|"));
  const sigCounts = new Map();
  for (const s of trSigs) if (s !== "||") sigCounts.set(s, (sigCounts.get(s) || 0) + 1);
  const topTrSig = [...sigCounts.entries()].sort((a, b) => b[1] - a[1])[0];
  if (topTrSig && topTrSig[1] >= 8 && topTrSig[1] / trObjs.length >= 0.5) errors.push(`[FAKE_TRANSITIONS] ${topTrSig[1]}/${trObjs.length} transitions share the exact same entity/from/to (${topTrSig[0]}). Model each transition's real states.`);

  const flowStepBodies = [...scripts.matchAll(/\bid:\s*['"](FLOW-\d+)['"][\s\S]*?steps:\s*\[([\s\S]*?)\]\s*\}/g)]
    .map((m) => ({ id: m[1], sig: m[2].replace(/\s+/g, " ").trim() }));
  const dupGroups = new Map();
  for (const f of flowStepBodies) dupGroups.set(f.sig, [...(dupGroups.get(f.sig) || []), f.id]);
  const dupFlows = [...dupGroups.values()].filter((g) => g.length >= 2);
  if (dupFlows.length) errors.push(`[DUPLICATE_FLOWS] identical step lists shared across flows: ${dupFlows.map((g) => g.join(", ")).join(" | ")}. Each FLOW must replay its own distinct journey.`);
  // Topbar shell overflows when too many routes mark nav: true.
  const navTrueCount = (scripts.match(/\bnav:\s*true\b/g) || []).length;
  if (/shell:\s*['"]topbar['"]/i.test(scripts) && navTrueCount > 6) {
    warnings.push(`[TOPBAR_CROWDED] shell is 'topbar' with ${navTrueCount} nav:true routes — keep ≤6 primary destinations in the topbar; move secondary screens into tabs, profile menu, or links.`);
  }
}
for (const id of trIds) need(wfActions.has(id), `[WIREFRAME_GAP] transition ${id} has no data-action="${id}" control`);
for (const id of usIds) need(wfStories.has(id), `[WIREFRAME_GAP] ${id} is not referenced by any data-story`);
for (const id of flowIds) need(wfFlows.has(id), `[WIREFRAME_GAP] ${id} is not referenced by any data-flow`);
for (const id of flowIds) need((flowSteps.get(id) || 0) >= 3, `[FLOW_GAP] ${id} needs a clickable step list (3+ steps) in spec().flows`);
for (const id of entIds) need(screens.includes(id), `[SCREEN_GAP] ${id} is not used by any screen in screens.md`);
// Edge cases must be playable, not just listed: each EDGE-xx is a flows entry that ends on the message the user sees.
const edgeIds = ids(brd, /EDGE-\d{2,}/g);
const edgeMissing = edgeIds.filter((id) => (flowSteps.get(id) || 0) < 3);
const edgeNeed = Math.min(10, Math.ceil(edgeIds.length * 0.75)); // ponytail: three quarters, capped at 10, keeps large specs buildable
if (edgeIds.length - edgeMissing.length < edgeNeed) {
  errors.push(`[EDGE_GAP] only ${edgeIds.length - edgeMissing.length}/${edgeIds.length} edge cases can be played in the wireframe (need ${edgeNeed}): add a spec().flows entry with id 'EDGE-xx' (3+ steps, the last one a \`see\` of the blocked reason or error) for ${edgeMissing.join(", ")}`);
} else if (edgeMissing.length) warnings.push(`edge cases not playable in the wireframe: ${edgeMissing.join(", ")}`);
// Edge messages must be the exact words the user sees, transcribed from the answers — paraphrases ("Field error") fail.
for (const line of brd.split("\n")) {
  const m = line.match(/^\|\s*`?(EDGE-\d+)`?[^|]*\|[^|]*\|[^|]*\|\s*([^|]+)\|/);
  if (!m) continue;
  const sees = m[2].trim();
  const quoted = /["“]/.test(sees);
  const words = sees.split(/\s+/).filter(Boolean).length;
  need(quoted || words >= 5, `[EDGE_MSG] ${m[1]} user-sees text is a paraphrase ("${sees}"): transcribe the exact message from the answers (quoted) or a full sentence`);
}
// One screen per surface: duplicate titles mean tabs/views got flattened into parallel screens.
{
  const titles = new Map();
  for (const m of screens.matchAll(/^###\s+(SCR-\d+)\s+(.+)$/gm)) {
    const t = m[2].trim().toLowerCase();
    if (titles.has(t)) errors.push(`[SCREEN_DUP] ${m[1]} duplicates the title of ${titles.get(t)} ("${m[2].trim()}"): one screen per surface — tabs live inside their detail screen, not as separate SCRs`);
    else titles.set(t, m[1]);
  }
}
// Reverse traceability: the wireframe must not invent screens the spec never declared.
// Check every data-screen id (including non-numeric default shell sections, which
// survive copy-paste unless deliberately claimed by the spec or removed).
const allScreenIds = new Set([...wfScreens, ...[...html.matchAll(/data-screen=["']([^"']+)["']/g)].map((m) => m[1]).filter((id) => /^[A-Z][A-Z0-9_-]*$/.test(id))]);
for (const id of allScreenIds) {
  if (id.startsWith("BASE") || id === "SCR-INBOX") continue;
  need(scrIds.includes(id), `[SCREEN_EXTRA] ${id} exists in the wireframe but is not declared in screens.md: remove the undeclared section (route, nav entries) or declare it in screens.md`);
}
// Row affordances + icon-over-text (ux §1; grill Rule 12 interaction packet): frequent
// row actions act in place; compact/repeated controls are icons, not words. Spec-side
// naming is a hard gate (discovery failure); wireframe marker checks are warnings
// (wf-prio-bars / wf-assign-btn are the catalog conventions, not the only markup).
{
  const specAll = screens + "\n" + brd;
  const hasField = (f) => new RegExp(`^\\|\\s*\`?${f}\`?\\s*\\|`, "m").test(domain);
  const hasAssignees = hasField("assignees?");
  const hasPriority = hasField("priority");
  if (hasAssignees && !/(row|board card)[^\n]{0,140}(assignee|avatar|person_add)[^\n]{0,140}(button|picker|popover|icon)|(assignee|avatar)[^\n]{0,100}(button|picker|popover)[^\n]{0,100}(row|board card|without opening)/i.test(specAll)) {
    errors.push("[AFFORDANCE_GAP] an entity has assignees but screens.md/brd.md never name an in-row assignee button/picker (assign from the row without opening detail): name it in Content/Actions and add an assign-from-row FLOW step");
  }
  if (hasPriority && !/signal[- ]bars?|prio[-_ ]bars?/i.test(specAll)) {
    errors.push("[AFFORDANCE_GAP] an entity has priority but screens.md/brd.md never name signal-bar priority (click cycles low → medium → high → urgent): name the icon affordance in Content/Actions and add a priority-cycle FLOW step");
  }
  const buttonTexts = [...visibleHtml.matchAll(/<(?:button|a)\b([^>]*)>([\s\S]*?)<\/(?:button|a)>/gi)]
    .map((m) => ({ attrs: m[1], text: m[2].replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim() }));
  const detailsBtns = buttonTexts.filter((b) => /\bDetails\b/.test(b.text) && !/role=["']tab["']/i.test(b.attrs));
  if (detailsBtns.length) warnings.push(`[ROW_DETAILS] ${detailsBtns.length} per-row "Details" button/link(s) in the wireframe: row/name click opens detail — remove the Details affordance (ux §1 row affordances)`);
  if (hasPriority && /<t[dh]\b[^>]*>[\s\S]{0,160}?<select\b[^>]*x-model="[^"]*priority/i.test(visibleHtml)) {
    warnings.push("[ROW_PRIORITY] priority is a <select> inside a table cell: rows use the signal-bar click-cycle icon (wf-prio-bars + campaign for urgent), never a text select");
  }
  if (hasPriority && !/prio[-_ ]bars?|signal[-_ ]bars?|Click to change priority/i.test(visibleHtml)) {
    warnings.push("[ROW_PRIORITY] no signal-bar priority control in the wireframe (catalog wf-prio-bars, campaign icon when urgent): priority in rows/cards is an icon click-cycle, not text or a badge");
  }
  if (hasAssignees && !/wf-assign-btn|toggleRowAssign|rowAssign/i.test(visibleHtml)) {
    warnings.push("[ROW_ASSIGN] no row assignee button in the wireframe (catalog wf-assign-btn popover, person_add when unassigned): assignees on rows/cards need an in-place picker button");
  }
  // Library-first routing (wireframe guide + catalog §§18-19): rich-text fields need the
  // library editor, file fields need a dropzone — stand-in textarea/text inputs are defects.
  const fieldRows = [...domain.matchAll(/^\|\s*`?([a-z][a-z0-9_]*)`?\s*\|\s*([^|]+)\|/gm)];
  const richFields = fieldRows.filter((m) => /rich/.test(m[2])).map((m) => m[1]);
  if (richFields.length && !/data-ms-editor/.test(visibleHtml)) {
    warnings.push(`[EDITOR_GAP] rich-text field(s) ${richFields.join(", ")} but no library editor (data-ms-editor) in the wireframe: render the MultiStyle editor add-on (guide routing table, catalog §18), never a <textarea> stand-in`);
  }
  const fileFields = fieldRows.filter((m) => /\bfile\b/.test(m[2])).map((m) => m[1]);
  if (fileFields.length && !/class="[^"]*dropzone|type=["']file["']/.test(visibleHtml)) {
    warnings.push(`[UPLOAD_GAP] file field(s) ${fileFields.join(", ")} but no upload dropzone in the wireframe: render .dropzone file inputs (catalog §19, generic forms type:'file'), never filename text inputs`);
  }
  const iconLabels = ["Add", "Edit", "Delete", "List", "Board", "Calendar"];
  const textBtns = buttonTexts.filter((b) => iconLabels.includes(b.text) && !/bulk/i.test(b.attrs));
  if (textBtns.length) {
    const counts = iconLabels.map((l) => [l, textBtns.filter((b) => b.text === l).length]).filter(([, n]) => n).map(([l, n]) => `${l} ×${n}`).join(", ");
    warnings.push(`[ICON_TEXT] ${textBtns.length} text-only compact button(s) (${counts}): icons over text — add (+), edit (pencil), delete (trash), view_list/view_column/calendar_month switcher, each with an aria-label; keep words only on primary/confirm/destructive actions`);
  }
}
// The screenshot audit is part of the build, not optional polish (ux skill §§5–6).
need(fs.existsSync(path.join(dir, "ux-review.md")), "[UX_REVIEW] ux-review.md missing: run the ux skill AUDIT (screenshot-walk at desktop+mobile widths, severity findings with builder directives) and fix severity ≥3 before handoff");
{
  const uxReview = fs.existsSync(path.join(dir, "ux-review.md")) ? fs.readFileSync(path.join(dir, "ux-review.md"), "utf8") : "";
  if (uxReview && !/Phase 7b/.test(uxReview)) warnings.push("[UX_TRIAGE] ux-review.md has no Phase 7b triage (practice fixes vs stakeholder-class findings): classify every finding, fix practice defects silently, and record stakeholder-class findings as Agent Decisions in the handoff — no post-build question round");
}
// Three edge cases per two modules is the floor: rules about the domain (deletes with dependents, loops, people leaving,
// outsider boundaries, invalid dates), not only field-length limits.
const edgeFloor = Math.max(5, Math.ceil(1.5 * (domain.match(/^## Module:/gm) || []).length));
need(wireframeOnly || edgeIds.length >= edgeFloor, `[SCHEMA] brd.md lists ${edgeIds.length} EDGE-xx edge cases; this product needs at least ${edgeFloor} (three per two modules). Take them from the edge-case and people-change answers in qa/decisions.md: deletes with dependents, loops, a person deactivated, what an outsider cannot see, invalid dates, conflicts, limits`);
// Reports promised in domain.md need somewhere to live.
if (/^##\s+Reports\b[^\n]*\n(?:[^\n#]*\n)*?\|[^\n]*\n\|\s*:?-[^\n]*\n\|\s*[^|\s]/m.test(domain)) {
  need(/\*\*Type:\*\*[^\n]*\b(dashboard|report)/i.test(screens), "[SCREEN_GAP] domain.md lists reports but screens.md has no dashboard or report screen");
}

// Brownfield: an ENT must not re-specify a platform concept (glossary term, _Avoid_ synonym, or existing table)
// unless it declares how it builds on it ("Platform: extends|reuses `table`").
const glossary = fs.existsSync(path.join(dir, "..", "GLOSSARY.md")) ? fs.readFileSync(path.join(dir, "..", "GLOSSARY.md"), "utf8") : "";
const platform = new Map(); // normalized name -> table
const avoid = new Map(); // normalized _Avoid_ synonym -> canonical term
// One entry = "**Term**:" up to the next entry or heading. Only entries under "## Platform" name existing tables;
// product terms that grill adds (under "## Product") are new and must not count as duplicates.
const platformPart = (glossary.split(/^## Platform\s*$/m)[1] || "").split(/^## /m)[0];
const entries = (text) => text.split(/^(?=\*\*.+?\*\*:)/m).map((e) => ({
  term: e.match(/^\*\*(.+?)\*\*:/)?.[1], table: e.match(/Stored as `(\w+)`/)?.[1],
  // Only unqualified synonyms auto-match; "Task (for background work)" depends on context.
  avoid: (e.match(/^_Avoid_:\s*(.+)$/m)?.[1] || "").split(",").map((a) => a.trim()).filter((a) => a && !a.includes("(")),
})).filter((e) => e.term);
for (const e of entries(platformPart)) if (e.table) for (const name of [e.term, ...e.avoid]) platform.set(norm(name), e.table);
for (const e of entries(glossary)) for (const a of e.avoid) avoid.set(norm(a), e.term);
const repoRoot = path.resolve(dir, "..", "..");
// Tables that exist from committed migrations.
const sqlFiles = fs.existsSync(path.join(repoRoot, "migrations/up"))
  ? fs.readdirSync(path.join(repoRoot, "migrations/up")).sort().map((t) => path.join(repoRoot, "migrations/up", t))
  : [];
for (const t of sqlFiles.filter((f) => fs.existsSync(f))) {
  for (const m of fs.readFileSync(t, "utf8").matchAll(/CREATE TABLE (?:IF NOT EXISTS )?(\w+)/gi)) {
    platform.set(norm(m[1]), m[1]);
    platform.set(norm(m[1].replace(/s$/, "")), m[1]);
  }
}
for (const m of domain.matchAll(/^###\s+(ENT-\d+)\s+(.+)$/gm)) {
  const table = platform.get(norm(m[2]));
  const block = domain.slice(m.index).split(/\n###?\s/)[0];
  if (avoid.has(norm(m[2]))) { errors.push(`[GLOSSARY] ${m[1]} "${m[2].trim()}" is a term the glossary says to avoid: call it "${avoid.get(norm(m[2]))}", or give it a qualified product name`); continue; }
  if (table && !/Platform:\s*(?:extends|reuses)\b|Status:\s*changed/i.test(block)) {
    errors.push(`[PLATFORM_DUP] ${m[1]} ${m[2].trim()} duplicates existing \`${table}\`: reuse it via the Platform reuse table, or state "Platform: extends|reuses \`${table}\`"`);
  }
}
if (platform.size && !wireframeOnly) need(fs.existsSync(path.join(dir, "as-is.md")), "[MISSING] as-is.md (what exists and what this requirement touches)");

// Entity fields: first column of field tables under each ENT heading must show up in the wireframe.
for (const block of domain.split(/^###\s+(?=ENT-\d+)/m).slice(1)) {
  const ent = block.match(/^ENT-\d+/)[0];
  const body = block.split(/^#{2,4}\s/m)[0];
  const fields = [...body.matchAll(/^\|\s*`?([a-z][a-z0-9_]*)`?\s*\|/gm)].map((m) => m[1]).filter((f) => !["field", "role", "id"].includes(f));
  const missing = fields.filter((f) => !isSystemField(f) && !wfText.includes(norm(f)));
  if (missing.length) errors.push(`[FIELD_GAP] ${ent} fields not visible in wireframe: ${missing.join(", ")}`);
}

// Answers must reach the artifacts: qa/decisions.md is the ledger written after each round (it survives context loss),
// so every answered round needs its entries there.
const qaDir = path.join(dir, "qa");
if (!wireframeOnly && fs.existsSync(qaDir)) {
  const ledger = fs.existsSync(path.join(qaDir, "decisions.md")) ? fs.readFileSync(path.join(qaDir, "decisions.md"), "utf8") : "";
  const rounds = fs.readdirSync(qaDir).map((f) => f.match(/^round-(\d+)-answers\.md$/)?.[1]).filter(Boolean);
  const unlogged = rounds.filter((n) => !new RegExp(`^[-*|\\s]*R${n}-Q\\d+`, "m").test(ledger));
  if (unlogged.length) errors.push(`[DECISIONS] qa/decisions.md has no \`R<round>-Q<n>: <outcome> → <ids>\` lines for round(s) ${unlogged.join(", ")}. Reread those questions and answers, log each settled outcome in full, and make sure each one is in domain/screens/stories/brd.`);
}

if (!wireframeOnly) {
  need(/FR-\d{3}/.test(brd), "[SCHEMA] brd.md has no FR-xxx requirements");
  need(/NFR-\d{3}/.test(brd), "[SCHEMA] brd.md has no NFR-xxx requirements");
  const brief = read("brief.md");
  need(/ADR-\d{3}/.test(brief), "[SCHEMA] brief.md has no ADR-xxx decisions");
  need(/\*{0,2}Coverage gate\*{0,2}:\*{0,2}\s*\S+/i.test(brief), "[SCHEMA] brief.md must record 'Coverage gate: off | NN%'");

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
