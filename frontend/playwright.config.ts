import { defineConfig } from '@playwright/test';

// Boots a throwaway SQLite backend + the Vite dev server, then drives the real UI.
// First run: `pnpm exec playwright install chromium`.
const db = `sqlite://${process.env.TEMP ?? '/tmp'}/sprr-e2e-${Date.now()}.db`;

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  use: { baseURL: 'http://127.0.0.1:5173', trace: 'retain-on-failure' },
  webServer: [
    {
      command: 'cargo run --manifest-path ../backend/Cargo.toml',
      url: 'http://127.0.0.1:3000/readyz',
      timeout: 300_000,
      reuseExistingServer: !process.env.CI,
      env: { DATABASE_TYPE: 'sqlite', DATABASE_URL: db, JOB_WORKERS: '1', STORAGE_DIR: `${process.env.TEMP ?? '/tmp'}/sprr-e2e-uploads` },
    },
    {
      command: 'pnpm dev --host 127.0.0.1',
      url: 'http://127.0.0.1:5173',
      reuseExistingServer: !process.env.CI,
    },
  ],
});
