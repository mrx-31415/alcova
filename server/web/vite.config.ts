import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'
export default defineConfig({
  plugins: [svelte()],
  build: { target: 'es2022', rollupOptions: { input: ['index.html', 'api.html'] } },
  server: { proxy: { '/api': 'http://127.0.0.1:8600' } },
  test: { include: ['src/**/*.test.ts'], coverage: { include: ['src/lib/{filter,format}.ts'], thresholds: { lines: 95, functions: 95, branches: 85 } } },
})
