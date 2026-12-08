#!/usr/bin/env node
/**
 * skills/grill/scripts/inspect-workspace.mjs
 * Deterministically inspects the repo for Brownfield vs Greenfield status,
 * existing stack manifests, DB schemas, and locked UI tokens (Tailwind / CSS vars / Fonts).
 */

import fs from "node:fs";
import path from "node:path";

const cwd = process.cwd();
const exists = (p) => fs.existsSync(path.join(cwd, p));
const readSafe = (p) =>
  exists(p) ? fs.readFileSync(path.join(cwd, p), "utf8") : "";

// 1. Detect Manifests & Project Mode
const manifestFiles = [
  "package.json",
  "deno.json",
  "bun.lockb",
  "Cargo.toml",
  "pyproject.toml",
  "requirements.txt",
  "go.mod",
  "pom.xml",
  "build.gradle",
  "build.gradle.kts",
  "composer.json",
  "Gemfile",
  "mix.exs",
  "CMakeLists.txt",
  "Package.swift",
  "pubspec.yaml",
].filter(exists);

const isBrownfield = manifestFiles.length > 0 || exists("src") || exists("app");

// 2. Detect Database / ORM Schemas
const dbIndicators = [
  { name: "dbmr (Rust / SQLite & PostgreSQL)", path: "backend/src/db/migrations.rs" },
  { name: "SQLx / Cargo Migrations", path: "backend/migrations" },
  { name: "Docker Compose (Postgres + Redis)", path: "docker-compose.yml" },
  { name: "Prisma", path: "prisma/schema.prisma" },
  { name: "Drizzle", path: "drizzle.config.ts" },
].filter((i) => exists(i.path));

// 3. Extract Locked UI & Aesthetic Tokens (if Brownfield)
const isSvelteMultistyleUI = exists("frontend/node_modules/svelte-multistyle-ui") ||
  readSafe("frontend/package.json").includes("svelte-multistyle-ui");

const tailwindConfigs = [
  "tailwind.config.js",
  "tailwind.config.ts",
  "tailwind.config.mjs",
  "tailwind.config.cjs",
].filter(exists);

const cssCandidates = [
  "frontend/src/app.css",
  "frontend/src/index.css",
  "src/app.css",
  "src/index.css",
  "src/global.css",
].filter(exists);

const cssContent = cssCandidates.map(readSafe).join("\n");
const cssVariables = [
  ...cssContent.matchAll(/(--[a-zA-Z0-9-]+)\s*:\s*([^;]+);/g),
]
  .slice(0, 30)
  .map((m) => ({ var: m[1], value: m[2].trim() }));

const googleFonts = [
  ...cssContent.matchAll(/fonts\.googleapis\.com\/css2\?family=([^&"')\s]+)/g),
].map((m) => decodeURIComponent(m[1]));

// 4. As-built inventory: what already exists, so grill reads facts instead of asking for them.
const walk = (dir, out = []) => {
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { if (e.name !== "node_modules") walk(p, out); } else out.push(p);
  }
  return out;
};
const rel = (p) => path.relative(cwd, p).split(path.sep).join("/");

// Tables and columns: the init template (the baseline `pnpm run init` copies, gitignored in migrations/), then migrations.
const sqlFiles = [
  ...walk(path.join(cwd, "scripts/templates")).filter((f) => /initial_up\.sql$/.test(f)),
  ...walk(path.join(cwd, "migrations/up")).filter((f) => f.endsWith(".sql")).sort(),
];
const tables = {};
for (const f of sqlFiles) {
  const sql = fs.readFileSync(f, "utf8").replace(/--.*$/gm, "");
  for (const m of sql.matchAll(/CREATE TABLE (?:IF NOT EXISTS )?(\w+)\s*\(([\s\S]*?)\n\);/gi)) {
    tables[m[1]] = { source: rel(f), columns: m[2].split(/,\s*\n/).map((l) => l.trim().split(/\s+/)[0])
      .filter((c) => c && !/^(PRIMARY|UNIQUE|FOREIGN|CHECK|CONSTRAINT)$/i.test(c)) };
  }
  for (const m of sql.matchAll(/ALTER TABLE (\w+) ADD COLUMN (?:IF NOT EXISTS )?(\w+)/gi)) tables[m[1]]?.columns.push(m[2]);
  for (const m of sql.matchAll(/DROP TABLE (?:IF EXISTS )?(\w+)/gi)) delete tables[m[1]];
}

// Backend modules and their mounted API prefixes.
const libRs = readSafe("backend/src/lib.rs");
const modulesDir = path.join(cwd, "backend/src/modules");
const modules = fs.existsSync(modulesDir)
  ? fs.readdirSync(modulesDir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => ({
      module: e.name,
      api: [...libRs.matchAll(new RegExp(`nest\\(\\s*"([^"]+)",\\s*${e.name}\\w*_router`, "g"))].map((m) => m[1]),
      summary: (readSafe(`backend/src/modules/${e.name}/mod.rs`).match(/^\/\/!\s*(.+)$/m) || [])[1] || "",
    }))
  : [];

// Frontend screens (SvelteKit routes).
const routesDir = path.join(cwd, "frontend/src/routes");
const screens = walk(routesDir).filter((f) => f.endsWith("+page.svelte"))
  .map((f) => "/" + path.relative(routesDir, path.dirname(f)).split(path.sep).join("/")).map((r) => r.replace(/\/$/, "") || "/").sort();

// Earlier requirements and the shared glossary.
const specDir = path.join(cwd, ".spec");
const requirements = fs.existsSync(specDir)
  ? fs.readdirSync(specDir).filter((d) => /^REQ-\d+/.test(d)).sort().map((d) => {
      const text = walk(path.join(specDir, d)).filter((f) => f.endsWith(".md")).map((f) => fs.readFileSync(f, "utf8")).join("\n");
      const count = (re) => new Set(text.match(re) || []).size;
      return { req: d, files: fs.readdirSync(path.join(specDir, d)),
        ids: { FR: count(/FR-\d{3}/g), FLOW: count(/FLOW-\d+/g), US: count(/US-\d{3}/g), ENT: count(/ENT-\d+/g), SCR: count(/SCR-\d+/g), TR: count(/TR-\d+/g) },
        stories: [...text.matchAll(/^#{2,3}\s+(US-\d+)\s*[:·-]?\s*(.+)$/gm)].map((m) => `${m[1]} ${m[2].trim()}`) };
    })
  : [];
const glossary = readSafe(".spec/GLOSSARY.md");
const nextReq = `REQ-${String(Math.max(0, ...requirements.map((r) => +r.req.match(/\d+/)[0])) + 1).padStart(3, "0")}`;

const output = {
  mode: isBrownfield ? "BROWNFIELD (Existing App)" : "GREENFIELD (New App)",
  stack: "SPRR (Svelte 5 + Rust dbmr + Postgres/SQLite + Redis/Memory)",
  uiLockedIn:
    isBrownfield && (isSvelteMultistyleUI || tailwindConfigs.length > 0 || cssVariables.length > 0),
  isSvelteMultistyleUI,
  detectedManifests: manifestFiles,
  detectedDatabaseSchemas: dbIndicators.map((d) => d.name),
  uiTokens: {
    tailwindConfigFiles: tailwindConfigs,
    cssEntryFiles: cssCandidates,
    extractedCssVariables: cssVariables,
    detectedGoogleFonts: googleFonts,
  },
  asBuilt: {
    nextReq,
    glossary: glossary ? { path: ".spec/GLOSSARY.md", terms: [...glossary.matchAll(/^\*\*(.+?)\*\*:/gm)].map((m) => m[1]) } : null,
    requirements,
    modules,
    screens,
    tables,
  },
};

console.log(JSON.stringify(output, null, 2));
