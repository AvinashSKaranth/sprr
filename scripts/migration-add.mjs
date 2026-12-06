#!/usr/bin/env node
/**
 * SPRR Migration File Generator
 * Usage:
 *   node scripts/migration-add.mjs <migration_name>
 * Example:
 *   node scripts/migration-add.mjs create_table_projects
 *
 * Creates:
 *   migrations/up/<timestamp>_<name>.sql
 *   migrations/down/<timestamp>_<name>.sql
 */

import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, '..');

const args = process.argv.slice(2).filter((arg) => !arg.startsWith('-'));
const rawName = args[0];

if (!rawName) {
  console.error('❌ Error: Migration name is required.');
  console.log('\nUsage:');
  console.log('  node scripts/migration-add.mjs <migration_name>');
  console.log('\nExample:');
  console.log('  node scripts/migration-add.mjs create_table_projects');
  process.exit(1);
}

// Format timestamp: YYYYMMDDHHMMSS in UTC
const now = new Date();
const pad = (n) => String(n).padStart(2, '0');
const timestamp = `${now.getUTCFullYear()}${pad(now.getUTCMonth() + 1)}${pad(now.getUTCDate())}${pad(now.getUTCHours())}${pad(now.getUTCMinutes())}${pad(now.getUTCSeconds())}`;

// Sanitize migration name
const sanitizedName = rawName
  .toLowerCase()
  .trim()
  .replace(/[^a-z0-9_]/g, '_')
  .replace(/_+/g, '_');

const filename = `${timestamp}_${sanitizedName}.sql`;

const upDir = path.join(rootDir, 'migrations', 'up');
const downDir = path.join(rootDir, 'migrations', 'down');

fs.mkdirSync(upDir, { recursive: true });
fs.mkdirSync(downDir, { recursive: true });

const upPath = path.join(upDir, filename);
const downPath = path.join(downDir, filename);

const upTemplate = `-- ==============================================================================
-- Migration Up: ${sanitizedName}
-- Timestamp: ${timestamp} (${now.toISOString()})
-- ==============================================================================

-- Write your forward DDL statements below.
-- Note: Use standard SQL; runner adapts SERIAL -> INTEGER PRIMARY KEY AUTOINCREMENT
-- and TIMESTAMPTZ/JSONB -> TEXT when running on SQLite.

`;

const downTemplate = `-- ==============================================================================
-- Migration Down: ${sanitizedName}
-- Timestamp: ${timestamp} (${now.toISOString()})
-- ==============================================================================

-- Write your rollback DDL statements below (e.g. DROP TABLE, DROP INDEX).

`;

fs.writeFileSync(upPath, upTemplate, 'utf8');
fs.writeFileSync(downPath, downTemplate, 'utf8');

console.log('✔ Migration files created successfully:');
console.log(`  ▲ Up:   migrations/up/${filename}`);
console.log(`  ▼ Down: migrations/down/${filename}`);
