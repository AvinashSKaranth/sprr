#!/usr/bin/env node
import { createRequire } from "node:module";
import path from "node:path";
import { pathToFileURL } from "node:url";

const filename = process.argv[2];
if (!filename) {
  console.error("Usage: node .agents/skills/grill/scripts/smoke-wireframe.mjs <wireframe.html>");
  process.exit(1);
}

const requireFrontend = createRequire(new URL("../../../../frontend/package.json", import.meta.url));
const { chromium } = requireFrontend("@playwright/test");
const browser = await chromium.launch();
try {
  for (const width of [1366, 390]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    try {
      const errors = [];
      page.on("pageerror", error => errors.push(error.message));
      page.on("console", message => {
        if (message.type() === "error" || message.text().includes("Alpine Expression Error")) {
          errors.push(message.text());
        }
      });

      await page.goto(pathToFileURL(path.resolve(filename)).href, { timeout: 20_000 });
      const startup = await page.evaluate(() => {
        const root = document.querySelector("[x-data]");
        if (!window.MS) return "MultiStyle did not load";
        if (!window.Alpine) return "Alpine did not load";
        if (!root || root.hasAttribute("x-cloak")) return "Alpine root did not finish initializing";
        if (document.documentElement.scrollWidth > innerWidth) return "The document overflows its viewport";
        return null;
      });

      if (errors.length || startup) {
        throw new Error(`${width}px: ${errors[0] || startup}`);
      }
      console.log(`Wireframe startup passed at ${width}px`);
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
