import { defineConfig, devices } from '@playwright/test'
const port = 8650
// Every kind of client Alcova is meant for, as far as it can be emulated. Two need their own start: "fresh" sets a server up,
// and it runs first; the others use the library it leaves behind.
export default defineConfig({
  testDir: 'e2e', outputDir: 'test-results', fullyParallel: true, workers: process.env.CI ? 2 : 4, retries: process.env.CI ? 1 : 0, forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
  use: { baseURL: `http://127.0.0.1:${port}`, trace: 'retain-on-failure', storageState: undefined },
  webServer: [{ command: 'python3 ../fixtures/box.py 8651 test-library/sprite.jpg', url: 'http://127.0.0.1:8651/', gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 } }, { command: 'python3 ../fixtures/stash_fake.py 8652 test-library/stash.sqlite test-library/blobs made-up-key', url: 'http://127.0.0.1:8652/', gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 } }, { command: `python3 ../fixtures/library.py "$ALCOVA" test-library && exec "$ALCOVA" --data test-library/data serve --listen 127.0.0.1:${port} > test-library/log`, url: `http://127.0.0.1:${port}/api/v1/status`, timeout: 90_000, gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 }, reuseExistingServer: false, env: { ALCOVA: process.env.ALCOVA ?? '../../target/release/alcova' } }],
  projects: [
    { name: 'fresh', testMatch: 'setup.spec.ts', ...(process.env.SHORT_START ? { grep: /a new server is set up|the library is made ready/ } : {}), fullyParallel: false, workers: 1, use: { ...devices['Desktop Chrome'] } },
    ...([
      ['desktop-chromium', { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } }],
      ['desktop-firefox', { ...devices['Desktop Firefox'], viewport: { width: 1440, height: 900 } }],
      ['android-phone', devices['Pixel 7']],
      ['iphone', devices['iPhone 15']],
      ['tablet', devices['iPad (gen 7)']],
      // A television: large, seen from afar, and only arrow keys.
      ['tv', { ...devices['Desktop Chrome'], viewport: { width: 1920, height: 1080 }, hasTouch: false, userAgent: 'Mozilla/5.0 (Linux; Android 12; TV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36' }],
    ] as const).map(([name, use]) => ({ name, workers: 1, testMatch: name === 'tv' ? ['app.spec.ts', 'versus.spec.ts', 'tv.spec.ts'] : ['app.spec.ts', 'versus.spec.ts', ...(['android-phone', 'iphone', 'tablet'].includes(name) ? ['touch-preview.spec.ts'] : []), ...(name.startsWith('desktop') ? ['desktop.spec.ts'] : [])], dependencies: ['fresh'], use: { ...use, storageState: 'test-results/signed-in.json' } })),
  ],
})
