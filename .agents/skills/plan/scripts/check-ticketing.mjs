#!/usr/bin/env node
/**
 * skills/plan/scripts/check-ticketing.mjs
 * Prerequisite connectivity probe for the Top 20 Development Ticketing Tools
 * Usage: node check-ticketing.mjs [requirementDir]
 *
 * Checks:
 *  1. Existing grill artifacts in the selected requirement folder
 *  2. Git remote URL & provider matching
 *  3. CLI binaries & active auth sessions
 *  4. Environment variables (process.env + local .env / .env.local key names)
 *  5. Configured MCP servers (.mcp.json, ~/.claude.json, ~/.cursor/mcp.json, etc.)
 */

import { execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const cwd = process.cwd();
const home = os.homedir();
const requirementDir = process.argv[2];
const planDir = requirementDir || ".spec";
const manifestPath = path.join(planDir, "plan-manifest.json");
const ticketsDir = path.join(planDir, "tickets");

const runCmd = (cmd, timeout = 6000) => {
  try {
    const stdout = execSync(cmd, {
      cwd,
      stdio: ["ignore", "pipe", "pipe"],
      timeout,
    })
      .toString()
      .trim();
    return { ok: true, stdout };
  } catch (err) {
    return {
      ok: false,
      stderr: err.stderr ? err.stderr.toString().trim() : err.message,
    };
  }
};

const hasBinary = (bin) => {
  const checkCmd =
    process.platform === "win32" ? `where ${bin}` : `command -v ${bin}`;
  return runCmd(checkCmd, 3000).ok;
};

// ---------------------------------------------------------------------------
// 1. Load Env Variable Names (from process.env + .env files without leaking values)
// ---------------------------------------------------------------------------
const presentEnvKeys = new Set(
  Object.keys(process.env).filter((k) =>
    Boolean(process.env[k] && process.env[k].trim()),
  ),
);

for (const envFile of [".env", ".env.local", ".env.development"]) {
  const fullPath = path.join(cwd, envFile);
  if (fs.existsSync(fullPath)) {
    try {
      const lines = fs.readFileSync(fullPath, "utf8").split(/\r?\n/);
      for (const line of lines) {
        const match = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.+)\s*$/);
        if (
          match &&
          match[2] &&
          !match[2].startsWith("#") &&
          match[2] !== '""' &&
          match[2] !== "''"
        ) {
          presentEnvKeys.add(match[1]);
        }
      }
    } catch {
      // Ignore unreadable .env
    }
  }
}

const hasAnyEnv = (keys) => keys.filter((k) => presentEnvKeys.has(k));

// ---------------------------------------------------------------------------
// 2. Detect Configured MCP Servers across Agent Harnesses
// ---------------------------------------------------------------------------
const mcpCandidateFiles = [
  path.join(cwd, ".mcp.json"),
  path.join(cwd, ".cursor", "mcp.json"),
  path.join(cwd, ".vscode", "mcp.json"),
  path.join(home, ".claude.json"),
  path.join(home, ".cursor", "mcp.json"),
  path.join(home, ".config", "opencode", "opencode.json"),
  path.join(home, ".gemini", "settings.json"),
];

const detectedMcpNames = new Set();
for (const mcpFile of mcpCandidateFiles) {
  if (fs.existsSync(mcpFile)) {
    try {
      const raw = fs.readFileSync(mcpFile, "utf8");
      const parsed = JSON.parse(raw.replace(/^\uFEFF/, ""));
      const servers = parsed.mcpServers || parsed.servers || parsed.mcp || {};
      for (const serverName of Object.keys(servers)) {
        detectedMcpNames.add(serverName.toLowerCase());
      }
    } catch {
      // Ignore malformed JSON
    }
  }
}

const hasMcpMatch = (keywords) =>
  keywords.some((kw) => [...detectedMcpNames].some((s) => s.includes(kw)));

// ---------------------------------------------------------------------------
// 3. Locate Existing grill Spec Artifacts
// ---------------------------------------------------------------------------
const candidateDirs = requirementDir ? [requirementDir] : [".", "./specs", "./.spec", "./docs"];
const specArtifacts = requirementDir
  ? ["brd.md", "brief.md", "stories.md", "wireframe.html"]
  : ["brd.md", "decision.md", "stories.md", "oq.md", "wireframe.html"];
const foundSpecs = {};

for (const file of specArtifacts) {
  for (const dir of candidateDirs) {
    const full = path.resolve(cwd, dir, file);
    if (fs.existsSync(full)) {
      foundSpecs[file] = path.relative(cwd, full) || file;
      break;
    }
  }
}

// ---------------------------------------------------------------------------
// 4. Inspect Git Remote URL
// ---------------------------------------------------------------------------
const gitRemoteRes = runCmd("git remote get-url origin", 3000);
const remoteUrl = gitRemoteRes.ok ? gitRemoteRes.stdout : "";

// ---------------------------------------------------------------------------
// 5. Probe Top 20 Development Ticketing Tools
// ---------------------------------------------------------------------------
const evaluateTool = ({
  rank,
  id,
  name,
  preferred = false,
  bins = [],
  authCmd = null,
  envKeys = [],
  mcpKeywords = [],
  remoteRegex = null,
  workspaceCheck = null,
}) => {
  const installedBins = bins.filter(hasBinary);
  const matchedEnv = hasAnyEnv(envKeys);
  const mcpConnected = hasMcpMatch(mcpKeywords);
  const remoteMatched = remoteRegex ? remoteRegex.test(remoteUrl) : false;
  const workspaceMatched = workspaceCheck ? workspaceCheck() : false;

  let cliAuthenticated = false;
  let authDetails = null;

  if (installedBins.length > 0 && authCmd) {
    const authRes = runCmd(authCmd, 5000);
    cliAuthenticated = authRes.ok;
    authDetails = authRes.ok
      ? authRes.stdout.split("\n")[0]
      : authRes.stderr.split("\n")[0];
  }

  const ready =
    cliAuthenticated ||
    matchedEnv.length > 0 ||
    mcpConnected ||
    workspaceMatched ||
    (installedBins.length > 0 && !authCmd);

  // Score calculation so the best connected tool wins automatically
  let score = 0;
  if (ready) score += 50;
  if (preferred && ready) score += 40;
  if (remoteMatched && ready) score += 25;
  if (cliAuthenticated) score += 20;
  if (mcpConnected) score += 15;
  if (matchedEnv.length > 0) score += 10;

  return {
    rank,
    id,
    name,
    ready,
    score,
    signals: {
      cliInstalled: installedBins,
      cliAuthenticated,
      envVarsDetected: matchedEnv,
      mcpServerConfigured: mcpConnected,
      gitRemoteMatched: remoteMatched,
      workspaceMatched,
      authDetails,
    },
  };
};

const TOP_20_TOOLS = [
  evaluateTool({
    rank: 1,
    id: "github",
    name: "GitHub Issues / GitHub Projects (Preferred)",
    preferred: true,
    bins: ["gh"],
    authCmd: "gh auth status",
    envKeys: ["GH_TOKEN", "GITHUB_TOKEN"],
    mcpKeywords: ["github"],
    remoteRegex: /github\.com/i,
  }),
  evaluateTool({
    rank: 2,
    id: "jira",
    name: "Jira (Atlassian)",
    bins: ["jira", "acli"],
    authCmd: hasBinary("jira") ? "jira me" : null,
    envKeys: [
      "JIRA_API_TOKEN",
      "JIRA_TOKEN",
      "ATLASSIAN_API_TOKEN",
      "JIRA_BASE_URL",
    ],
    mcpKeywords: ["jira", "atlassian"],
  }),
  evaluateTool({
    rank: 3,
    id: "linear",
    name: "Linear",
    bins: ["linear"],
    envKeys: ["LINEAR_API_KEY", "LINEAR_TOKEN"],
    mcpKeywords: ["linear"],
  }),
  evaluateTool({
    rank: 4,
    id: "gitlab",
    name: "GitLab Issues / Boards",
    bins: ["glab"],
    authCmd: "glab auth status",
    envKeys: ["GITLAB_TOKEN", "GITLAB_PRIVATE_TOKEN", "GL_TOKEN"],
    mcpKeywords: ["gitlab"],
    remoteRegex: /gitlab/i,
  }),
  evaluateTool({
    rank: 5,
    id: "azure-devops",
    name: "Azure DevOps Boards",
    bins: ["az"],
    authCmd: "az account show --query name -o tsv",
    envKeys: ["AZURE_DEVOPS_EXT_PAT", "AZDO_PERSONAL_ACCESS_TOKEN"],
    mcpKeywords: ["azure", "ado", "azdo"],
    remoteRegex: /dev\.azure\.com|visualstudio\.com/i,
  }),
  evaluateTool({
    rank: 6,
    id: "clickup",
    name: "ClickUp",
    bins: ["clickup"],
    envKeys: ["CLICKUP_API_KEY", "CLICKUP_API_TOKEN", "CLICKUP_TOKEN"],
    mcpKeywords: ["clickup"],
  }),
  evaluateTool({
    rank: 7,
    id: "asana",
    name: "Asana",
    bins: ["asana"],
    envKeys: ["ASANA_ACCESS_TOKEN", "ASANA_PAT", "ASANA_TOKEN"],
    mcpKeywords: ["asana"],
  }),
  evaluateTool({
    rank: 8,
    id: "shortcut",
    name: "Shortcut (formerly Clubhouse)",
    bins: ["shortcut"],
    envKeys: ["SHORTCUT_API_TOKEN", "CLUBHOUSE_API_TOKEN"],
    mcpKeywords: ["shortcut"],
  }),
  evaluateTool({
    rank: 9,
    id: "youtrack",
    name: "JetBrains YouTrack",
    bins: ["youtrack"],
    envKeys: ["YOUTRACK_TOKEN", "YOUTRACK_API_TOKEN", "YOUTRACK_URL"],
    mcpKeywords: ["youtrack"],
  }),
  evaluateTool({
    rank: 10,
    id: "plane",
    name: "Plane (plane.so)",
    bins: ["plane"],
    envKeys: ["PLANE_API_KEY", "PLANE_WORKSPACE_SLUG", "PLANE_BASE_URL"],
    mcpKeywords: ["plane"],
  }),
  evaluateTool({
    rank: 11,
    id: "notion",
    name: "Notion Projects & Issue Databases",
    bins: ["notion"],
    envKeys: ["NOTION_API_KEY", "NOTION_TOKEN", "NOTION_DATABASE_ID"],
    mcpKeywords: ["notion"],
  }),
  evaluateTool({
    rank: 12,
    id: "monday",
    name: "Monday.com Dev",
    bins: ["monday"],
    envKeys: ["MONDAY_API_TOKEN", "MONDAY_API_KEY"],
    mcpKeywords: ["monday"],
  }),
  evaluateTool({
    rank: 13,
    id: "trello",
    name: "Trello",
    bins: ["trello"],
    envKeys: ["TRELLO_API_KEY", "TRELLO_TOKEN"],
    mcpKeywords: ["trello"],
  }),
  evaluateTool({
    rank: 14,
    id: "bitbucket",
    name: "Bitbucket Issues",
    bins: ["bkt"],
    envKeys: ["BITBUCKET_TOKEN", "BITBUCKET_APP_PASSWORD"],
    mcpKeywords: ["bitbucket"],
    remoteRegex: /bitbucket\.org/i,
  }),
  evaluateTool({
    rank: 15,
    id: "pivotal",
    name: "Pivotal Tracker",
    bins: ["tracker"],
    envKeys: ["TRACKER_API_TOKEN", "PIVOTAL_TRACKER_TOKEN"],
    mcpKeywords: ["pivotal"],
  }),
  evaluateTool({
    rank: 16,
    id: "redmine",
    name: "Redmine",
    bins: ["redmine"],
    envKeys: ["REDMINE_API_KEY", "REDMINE_URL"],
    mcpKeywords: ["redmine"],
  }),
  evaluateTool({
    rank: 17,
    id: "height",
    name: "Height (height.app)",
    bins: ["height"],
    envKeys: ["HEIGHT_API_KEY", "HEIGHT_TOKEN"],
    mcpKeywords: ["height"],
  }),
  evaluateTool({
    rank: 18,
    id: "gitea",
    name: "Gitea / Forgejo / Codeberg Issues",
    bins: ["tea"],
    authCmd: "tea login list",
    envKeys: ["GITEA_TOKEN", "FORGEJO_TOKEN", "CODEBERG_TOKEN"],
    mcpKeywords: ["gitea", "forgejo"],
    remoteRegex: /gitea|forgejo|codeberg\.org/i,
  }),
  evaluateTool({
    rank: 19,
    id: "sourcehut",
    name: "SourceHut (todo.sr.ht)",
    bins: ["hut"],
    envKeys: ["SOURCEHUT_TOKEN", "SRHT_TOKEN"],
    mcpKeywords: ["sourcehut"],
    remoteRegex: /sr\.ht/i,
  }),
  evaluateTool({
    rank: 20,
    id: "beads",
    name: "Beads (bd) / Taskwarrior (Git-Native Dev Issue Trackers)",
    bins: ["bd", "task"],
    envKeys: ["BEADS_DIR", "TASKDATA"],
    mcpKeywords: ["beads", "taskwarrior"],
    workspaceCheck: () => fs.existsSync(path.join(cwd, ".beads")),
  }),
];

// Sort connected tools by score (GitHub Issues wins automatically when ready)
const connectedTools = TOP_20_TOOLS.filter((t) => t.ready).sort(
  (a, b) => b.score - a.score,
);

const recommendedProvider =
  connectedTools.length > 0 ? connectedTools[0].id : "local";
const recommendationReason =
  connectedTools.length > 0
    ? `Connected to ${connectedTools[0].name} (Top ranked active provider; score: ${connectedTools[0].score}).`
    : `No authenticated remote ticketing tool detected. Using local tickets in ${ticketsDir}.`;

const output = {
  prerequisiteCheck: "COMPLETED",
  foundSpecArtifacts: foundSpecs,
  missingSpecArtifacts: specArtifacts.filter((f) => !foundSpecs[f]),
  existingPlanManifest: fs.existsSync(manifestPath),
  gitRemote: remoteUrl || null,
  detectedMcpServers: [...detectedMcpNames],
  recommendedProvider,
  recommendationReason,
  localSpecFallback: {
    id: "local",
    ready: true,
    manifestPath,
    ticketsDir,
  },
  connectedProviders: connectedTools,
  allProbedProvidersSummary: TOP_20_TOOLS.map((t) => ({
    rank: t.rank,
    id: t.id,
    name: t.name,
    ready: t.ready,
    cliInstalled: t.signals.cliInstalled,
    envVarsDetected: t.signals.envVarsDetected,
    mcpServerConfigured: t.signals.mcpServerConfigured,
  })),
};

console.log(JSON.stringify(output, null, 2));
