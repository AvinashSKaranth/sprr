#!/usr/bin/env node
/**
 * skills/grill/scripts/validate-grill-output.mjs
 * Verifies the discovery artifacts in a requirement folder.
 */

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const wireframeOnly = args.includes("--wireframe-only");
const targetDir = args.find(arg => !arg.startsWith("--")) || ".";
const errors = [];

const checkFile = (filename, checks) => {
  const fullPath = path.join(targetDir, filename);
  if (!fs.existsSync(fullPath)) {
    errors.push(`[MISSING] ${filename} was not generated in ${targetDir}`);
    return;
  }
  const raw = fs.readFileSync(fullPath, "utf8");
  const content = filename === "wireframe.html" ? raw.replace(/<!--[\s\S]*?-->/g, "") : raw;
  if (content.trim().length < 200) {
    errors.push(`[TOO_SHORT] ${filename} appears incomplete (< 200 chars).`);
  }
  if (/lorem ipsum/i.test(content)) {
    errors.push(
      `[PLACEHOLDER_TEXT] ${filename} contains forbidden "Lorem ipsum" placeholder text.`,
    );
  }
  for (const [desc, regex] of checks) {
    if (!regex.test(content)) {
      errors.push(`[SCHEMA_VIOLATION] ${filename}: Missing required ${desc}`);
    }
  }
};
if (!wireframeOnly) {
  checkFile("brd.md", [
    ["Functional Requirement IDs (FR-001)", /FR-\d{3}/],
    ["Non-Functional Requirement IDs (NFR-001)", /NFR-\d{3}/],
    ["E2E Flow IDs (FLOW-01)", /FLOW-\d{2,}/],
    ["Security Headers & Toolchain section", /Content-Security-Policy|HSTS|Security/i],
  ]);
  checkFile("brief.md", [
    ["ADR IDs (ADR-001)", /ADR-\d{3}/],
    ["Compute/Deployment decision", /Lambda|ECS|EC2|Serverless|Container|VPS/i],
    ["Toolchain & Coverage decision", /80%|coverage|SAST|Sonar|Semgrep/i],
  ]);
  checkFile("stories.md", [
    ["User Story IDs (US-001)", /US-\d{3}/],
    ["Gherkin Acceptance Criteria (Given/When/Then)", /Given[\s\S]*When[\s\S]*Then/i],
    ["AC IDs (AC-001-01)", /AC-\d{3}-\d{2}/],
  ]);
}
checkFile("wireframe.html", [
  ["MultiStyle stylesheet", /<link\b[^>]*\bhref=["'][^"']*multistyle(?:\.min)?\.css/i],
  ["MultiStyle script loaded before Alpine", /<script\b[^>]*\bsrc=["'][^"']*multistyle(?:\.min)?\.js[^>]*>[\s\S]*<script\b[^>]*\bsrc=["'][^"']*alpine/i],
  ["Alpine state container (x-data)", /<[^!][^>]*\sx-data(?:\s|=|>)/i],
  ["Screen marked with a flow or story ID", /<[^!][^>]*\sdata-(?:flow|story)=["'](?:FLOW|US)-\d{2,}/i],
]);
if (errors.length > 0) {
  console.error(
    "❌ grill Validation Failed:\n" +
      errors.map((e) => `  - ${e}`).join("\n"),
  );
  process.exit(1);
} else {
  console.log(
    wireframeOnly ? "✅ Wireframe passed structural validation." : "✅ All four grill artifacts passed structural and quality validation.",
  );
}
