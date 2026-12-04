#!/usr/bin/env node
/**
 * skills/grill/scripts/validate-grill-output.mjs
 * Verifies all 5 artifacts exist and meet strict structural contracts for plan.
 */

import fs from "node:fs";
import path from "node:path";

const targetDir = process.argv[2] || ".";
const errors = [];

const checkFile = (filename, checks) => {
  const fullPath = path.join(targetDir, filename);
  if (!fs.existsSync(fullPath)) {
    errors.push(`[MISSING] ${filename} was not generated in ${targetDir}`);
    return;
  }
  const content = fs.readFileSync(fullPath, "utf8");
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
checkFile("brd.md", [
  ["Functional Requirement IDs (FR-001)", /FR-\d{3}/],
  ["Non-Functional Requirement IDs (NFR-001)", /NFR-\d{3}/],
  ["E2E Flow IDs (FLOW-01)", /FLOW-\d{2,}/],
  [
    "Security Headers & Toolchain section",
    /Content-Security-Policy|HSTS|Security/i,
  ],
]);
checkFile("decision.md", [
  ["ADR IDs (ADR-001)", /ADR-\d{3}/],
  [
    "Compute/Deployment decision",
    /Lambda|ECS|EC2|Serverless|Container|VPS/i,
  ],
  [
    "Toolchain & Coverage decision",
    /80%|coverage|SAST|Sonar|Semgrep/i,
  ],
]);
checkFile("stories.md", [
  ["User Story IDs (US-001)", /US-\d{3}/],
  [
    "Gherkin Acceptance Criteria (Given/When/Then)",
    /Given[\s\S]*When[\s\S]*Then/i,
  ],
  [
    "AC IDs (AC-001-01)",
    /AC-\d{3}-\d{2}/,
  ],
]);
checkFile("oq.md", [
  [
    "Open Question IDs or Assumptions (OQ-001 / Assumption)",
    /OQ-\d{3}|Assumption/i,
  ],
]);
checkFile("wireframe.html", [
  ["Interactive state container or Alpine/JS", /x-data|script/i],
]);
if (errors.length > 0) {
  console.error(
    "❌ grill Validation Failed:\n" +
      errors.map((e) => `  - ${e}`).join("\n"),
  );
  process.exit(1);
} else {
  console.log(
    "✅ All 5 grill artifacts passed structural and quality validation.",
  );
}
