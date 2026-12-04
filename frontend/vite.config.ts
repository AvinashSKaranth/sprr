import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import path from 'path';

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
        target: 'http://127.0.0.1:3000',
        changeOrigin: true
      },
      '/openapi.json': {
        target: 'http://127.0.0.1:3000',
        changeOrigin: true
      },
      '/docs': {
        target: 'http://127.0.0.1:3000',
        changeOrigin: true
      }
    }
  }
});
