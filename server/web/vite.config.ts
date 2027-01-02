import { readdir, readFile, writeFile } from 'node:fs/promises'
import { promisify } from 'node:util'
import { brotliCompress, gzip } from 'node:zlib'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'
export default defineConfig({
  plugins: [svelte(), {
    // The explorer is the page /api, as the server has it; here it is built from its source instead.
    name: 'api-page', configureServer: s => { s.middlewares.use((req, _res, next) => { if (req.url === '/api' || req.url === '/api/') req.url = '/api.html'; next() }) },
  }, {
    // Every text file also as gzip and Brotli, so the server sends them as they are instead of packing them for each visitor.
    name: 'packed', apply: 'build', async closeBundle() {
      const names = (await readdir('dist', { recursive: true })).filter(n => /\.(js|css|html|svg|json|webmanifest)$/.test(n))
      await Promise.all(names.map(async n => {
        const file = 'dist/' + n, plain = await readFile(file)
        for (const [end, pack] of [['.gz', promisify(gzip)], ['.br', promisify(brotliCompress)]] as const) { const small = await pack(plain); if (small.length < plain.length) await writeFile(file + end, small) }
      }))
    },
  }],
  build: { target: 'es2022', rollupOptions: { input: ['index.html', 'api.html'] } },
  // The server compares the address with the page a request comes from, so it has to stay what the browser used.
  server: { proxy: { '^/api/': { target: process.env.ALCOVA_SERVER ?? 'http://127.0.0.1:8600', changeOrigin: false } } },
  test: {
    include: ['src/**/*.test.ts'],
    coverage: {
      include: ['src/lib/{filter,folders,format,arrows,toml,conditions,custom,listed,own,settings,mood,tune,studio-filter,weigh,values}.ts'],
      thresholds: { lines: 95, functions: 95, branches: 85, perFile: { 100: true } },
    },
  },
})
