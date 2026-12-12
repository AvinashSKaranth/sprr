#!/usr/bin/env node
// Compatibility shim: the single test tool is now scripts/test.mjs.
import { runMain } from "./test.mjs";
await runMain();
