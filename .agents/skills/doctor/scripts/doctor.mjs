#!/usr/bin/env node
/**
 * Workspace doctor: checks that the tools a skill needs are present before it starts.
 *
 *   node .agents/skills/doctor/scripts/doctor.mjs [--need grill|plan|build|all] [--has-websearch] [--json]
 *
 * Exit 1 only when a REQUIRED capability for the requested skill is missing.
 * Recommended/optional gaps print a warning and the skill runs in reduced mode.
 * Never installs anything; prints the install hint instead.
 */
import { execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const argv = process.argv.slice(2);
const need = argv.includes("--need") ? argv[argv.indexOf("--need") + 1] : "all";
const asJson = argv.includes("--json");
const hasWebsearch = argv.includes("--has-websearch") || process.env.SPRR_WEBSEARCH === "1";
const root = process.cwd();
const home = os.homedir();

const run = (cmd, timeout = 15000) => {
  try {
    return { ok: true, out: execSync(cmd, { stdio: ["ignore", "pipe", "pipe"], timeout, encoding: "utf8" }).trim() };
  } catch {
    return { ok: false, out: "" };
  }
};
const exists = (p) => fs.existsSync(p);
const read = (p) => (exists(p) ? fs.readFileSync(p, "utf8") : "");
const firstLine = (s) => s.split(/\r?\n/)[0].slice(0, 60);
const cli = (cmd) => () => {
  const r = run(cmd);
  return { ok: r.ok, detail: r.ok ? firstLine(r.out) || "ok" : "not found" };
};

const playwright = () => {
  const local = exists(path.join(root, "frontend/node_modules/@playwright/test"));
  const onPath = run("playwright --version").ok;
  const browserDirs = [
    process.env.PLAYWRIGHT_BROWSERS_PATH,
    path.join(process.env.LOCALAPPDATA || "", "ms-playwright"),
    path.join(home, ".cache/ms-playwright"),
    path.join(home, "Library/Caches/ms-playwright"),
  ].filter(Boolean);
  const browsers = browserDirs.some((d) => exists(d) && fs.readdirSync(d).some((n) => n.startsWith("chromium")));
  const ok = (local || onPath) && browsers;
  return { ok, detail: `${local ? "frontend-local" : onPath ? "PATH" : "missing"}, browsers ${browsers ? "installed" : "missing"}` };
};

// Research = at least one web search/fetch route. Harness-native search can't be probed from a
// script, so the agent declares it with --has-websearch.
const research = () => {
  const routes = [];
  if (hasWebsearch) routes.push("harness websearch");
  if (run("tinyfish --version").ok) routes.push("tinyfish");
  if (run("firecrawl --version").ok) routes.push("firecrawl");
  return { ok: routes.length > 0, detail: routes.join(", ") || "none" };
};

const skillsLock = () => {
  const lock = read(path.join(root, "skills-lock.json"));
  if (!lock) return { ok: true, detail: "no skills-lock.json" };
  const missing = Object.keys(JSON.parse(lock).skills || {}).filter((s) => !exists(path.join(root, ".agents/skills", s, "SKILL.md")));
  return { ok: missing.length === 0, detail: missing.length ? `missing: ${missing.join(", ")}` : "all present" };
};

const mcpConfigs = () => {
  const files = [
    ".mcp.json", "opencode.json", "opencode.jsonc", ".codex/config.toml",
    path.join(home, ".config/opencode/opencode.json"), path.join(home, ".config/opencode/opencode.jsonc"),
    path.join(home, ".codex/config.toml"), path.join(home, ".claude.json"),
  ];
  const text = files.map((f) => read(path.isAbsolute(f) ? f : path.join(root, f))).join("\n").toLowerCase();
  const found = ["tinyfish", "firecrawl", "context7", "codegraph", "serena", "exa", "brave", "tavily"].filter((n) => text.includes(n));
  return { ok: true, detail: found.length ? `configured: ${found.join(", ")} (connectivity not checked)` : "none found" };
};

// tier: required -> exit 1 when missing for a skill in `skills`; recommended/optional -> warn.
const CHECKS = [
  { id: "node", tier: "required", skills: ["grill", "plan", "build"], probe: cli("node --version"), hint: "https://nodejs.org" },
  { id: "git", tier: "required", skills: ["grill", "plan", "build"], probe: cli("git --version"), hint: "https://git-scm.com" },
  { id: "research", tier: "required", skills: ["grill"], probe: research, hint: "Recommended: npm i -g @tiny-fish/cli (or npm i -g firecrawl-cli), or run in a harness with a web search tool and pass --has-websearch" },
  { id: "playwright", tier: "required", skills: ["grill", "build"], probe: playwright, hint: "pnpm --dir frontend install && pnpm --dir frontend exec playwright install chromium" },
  { id: "cargo", tier: "required", skills: ["build"], probe: cli("cargo --version"), hint: "https://rustup.rs" },
  { id: "pnpm", tier: "required", skills: ["build"], probe: () => { const p = run("pnpm --version"), n = run("npm --version"); return { ok: p.ok || n.ok, detail: p.ok ? `pnpm ${p.out}` : n.ok ? `npm ${n.out}` : "not found" }; }, hint: "npm i -g pnpm" },
  { id: "docker", tier: "optional", skills: ["build"], probe: cli("docker info --format {{.ServerVersion}}"), hint: "Docker Desktop (needed only for Postgres/Redis mode)" },
  { id: "gh", tier: "optional", skills: ["plan", "build"], probe: cli("gh --version"), hint: "https://cli.github.com (only for GitHub ticket sync / PRs)" },
  { id: "rtk", tier: "recommended", skills: ["grill", "plan", "build"], probe: cli("rtk --version"), hint: "see .agents/skills/rtk/references/install-and-verify.md" },
  { id: "codegraph", tier: "recommended", skills: ["plan", "build"], probe: () => { const r = run("codegraph --version"); return { ok: r.ok, detail: r.ok ? `${exists(path.join(root, ".codegraph")) ? "indexed" : "installed, run `codegraph init` to index"}` : "not found" }; }, hint: "see .agents/skills/codegraph/references/install.md" },
  { id: "ctx7", tier: "recommended", skills: ["plan", "build"], probe: () => { const c = run("ctx7 --version"); return c.ok ? { ok: true, detail: "PATH" } : { ok: run("npx --version").ok, detail: "via npx ctx7@latest" }; }, hint: "npm i -g ctx7" },
  { id: "skills", tier: "recommended", skills: ["grill", "plan", "build"], probe: skillsLock, hint: "npx skills add <source> per skills-lock.json" },
  { id: "mcp", tier: "info", skills: ["grill", "plan", "build"], probe: mcpConfigs, hint: "" },
];

const wanted = need === "all" ? CHECKS : CHECKS.filter((c) => c.skills.includes(need));
const results = wanted.map((c) => ({ id: c.id, tier: c.tier, ...c.probe(), hint: c.hint }));
const missingRequired = results.filter((r) => r.tier === "required" && !r.ok);
const ok = missingRequired.length === 0;

if (asJson) {
  console.log(JSON.stringify({ need, ok, results }, null, 2));
} else {
  for (const r of results) {
    const mark = r.ok ? "OK  " : r.tier === "required" ? "FAIL" : "WARN";
    console.log(`${mark} ${r.id.padEnd(11)} ${r.tier.padEnd(11)} ${r.detail}${r.ok ? "" : `  -> ${r.hint}`}`);
  }
  console.log(ok ? `\nWorkspace ready for: ${need}` : `\nMissing required for ${need}: ${missingRequired.map((r) => r.id).join(", ")}`);
}
process.exit(ok ? 0 : 1);
