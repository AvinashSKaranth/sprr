import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import path from 'path';

const apiTarget = `http://127.0.0.1:${process.env.SPRR_E2E_API_PORT || 3000}`;

// Dev-only demo exposure (set in root .env, propagated by scripts/dev.mjs):
// SPRR_DEV_HOST=0.0.0.0 and SPRR_ALLOWED_HOSTS=demo.example.com exposes the
// Vite server on all interfaces under that hostname. Unset = localhost only.
// With an HTTPS reverse proxy in front (443 -> this port), also set
// SPRR_HMR_HOST=demo.example.com so the HMR client dials wss://host:443
// instead of ws://host:5173; the proxy must forward WebSocket upgrades.
const devHost = process.env.SPRR_DEV_HOST || '127.0.0.1';
const allowedHosts = process.env.SPRR_ALLOWED_HOSTS?.split(',').map((h) => h.trim()).filter(Boolean);
const hmrHost = process.env.SPRR_HMR_HOST || undefined;

export default defineConfig({
  plugins: [svelte()],
  resolve: {
    alias: {
      $lib: path.resolve(__dirname, './src/lib'),
      $routes: path.resolve(__dirname, './src/routes'),
    },
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
  },
  server: {
    host: devHost,
    ...(allowedHosts?.length ? { allowedHosts } : {}),
    ...(hmrHost ? { hmr: { protocol: 'wss' as const, host: hmrHost, clientPort: 443 } } : {}),
    port: 5173,
    proxy: {
      '/api/': {
        target: apiTarget,
        changeOrigin: true
      },
      '/openapi.json': {
        target: apiTarget,
        changeOrigin: true
      },
      '/docs': {
        target: apiTarget,
        changeOrigin: true
      }
    }
  }
});
