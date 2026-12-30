import { defineConfig } from '@playwright/test';

if (process.env.SPRR_E2E !== '1') {
  throw new Error('Run pnpm run test (or node scripts/test.mjs --e2e) to provision an isolated test database.');
}

const backendPort = '3301';
const frontendPort = '5301';
const baseURL = `http://127.0.0.1:${frontendPort}`;

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: false,
  // One backend with one database: specs must not overlap.
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  // Fail fast on broken selectors/flows instead of stalling minutes per action.
  timeout: 30_000,
  expect: { timeout: 5_000 },
  // Videos + traces land in test-results/ and are embedded in playwright-report/index.html.
  reporter: [['list'], ['html', { open: 'never' }]],
  use: {
    baseURL,
    actionTimeout: 10_000,
    navigationTimeout: 15_000,
    trace: 'retain-on-failure',
    video: 'on',
    screenshot: 'only-on-failure',
  },
  webServer: [
    {
      command: 'cargo run --manifest-path ../backend/Cargo.toml',
      url: `http://127.0.0.1:${backendPort}/readyz`,
      timeout: 300_000,
      env: {
        HOST: '127.0.0.1',
        PORT: backendPort,
        JOB_WORKERS: '1',
        PUBLIC_BASE_URL: baseURL,
        // Every test comes from 127.0.0.1: the per-client limits would cut the run short.
        RATE_LIMIT_GLOBAL: '100000',
        RATE_LIMIT_AUTH: '100000',
        // Lets a spec act as Platform Superadmin: register or log in with this email (see e2e/helpers.ts).
        SUPERADMIN_EMAILS: 'e2e-superadmin@example.com',
      },
    },
    {
      command: `node ./node_modules/vite/bin/vite.js --port ${frontendPort} --strictPort`,
      url: baseURL,
      env: { SPRR_E2E_API_PORT: backendPort },
    },
  ],
});
