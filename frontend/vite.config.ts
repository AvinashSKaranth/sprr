import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import path from 'path';

const apiTarget = `http://127.0.0.1:${process.env.SPRR_E2E_API_PORT || 3000}`;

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
    host: '127.0.0.1',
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
