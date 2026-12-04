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
};

console.log(JSON.stringify(output, null, 2));
