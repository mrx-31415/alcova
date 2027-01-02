import { expect, open, test, total } from './base'

test('sets joined by or, and one performer who fits everything', async ({ page }) => {
  await open(page)
  const side = page.locator('#side')
  await side.getByLabel('Performer’s cup from').selectOption({ label: 'DD / E' })
  await expect(total(page)).toHaveText('30') // Cleo Marsh
  await side.getByRole('button', { name: 'Or a second filter…' }).click()
  await side.getByRole('button', { name: /^Dora Vale/ }).click()
  await expect(total(page)).toHaveText('60')
  await page.locator('.head').getByRole('button', { name: 'Remove Dora Vale' }).click()
  await expect(total(page)).toHaveText('30')
  await side.getByRole('button', { name: 'Clear' }).click()
  await expect(total(page)).toHaveText('150')
})

test('typing searches without anything blinking', async ({ page }) => {
  await open(page)
  await page.evaluate(() => { const w = window as any; w.least = 99; new MutationObserver(() => (w.least = Math.min(w.least, document.querySelectorAll('.card').length))).observe(document.querySelector('.box')!, { childList: true, subtree: true }) })
  await page.keyboard.press('/'); await page.keyboard.type('harbour', { delay: 40 })
  // Two studios, which are half of all; and the titles "… Harbour …", which are ten of the others at most.
  await expect.poll(async () => +(await total(page).textContent())!).toBeLessThan(100)
  expect(await page.evaluate(() => (window as any).least)).toBeGreaterThan(5)
})

test('video no browser plays is converted, also after jumping', async ({ page, browserName }) => {
  await open(page)
  test.skip(browserName !== 'firefox', 'the Chromium that comes with the test tool has no H.264')
  for (const [id, how] of [[2, 'audio'], [3, 'convert']] as const) {
    await page.goto(`/#/scene/${id}`)
    const v = page.locator('.player video')
    await expect(v).toHaveAttribute('data-how', how)
    await page.getByRole('button', { name: 'Play', exact: true }).click()
    await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime), { timeout: 20_000 }).toBeGreaterThan(0.5)
    await v.evaluate((v: HTMLVideoElement) => { v.currentTime = 15 })
    await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime), { timeout: 20_000 }).toBeGreaterThan(15.5)
  }
})

test('what was watched is remembered', async ({ page, browserName }) => {
  test.skip(browserName !== 'firefox', 'the Chromium that comes with the test tool has no H.264')
  await open(page); await page.goto('/#/scene/1')
  const v = page.locator('.player video')
  const play = page.getByRole('button', { name: 'Play', exact: true })
  await play.click()
  await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime), { timeout: 15_000 }).toBeGreaterThan(3.5)
  await v.evaluate((v: HTMLVideoElement) => { v.currentTime = 14 }); await page.waitForTimeout(1500)
  await page.goBack()
  await expect.poll(async () => (await (await page.request.get('/api/v1/scenes/1')).json()).my).toMatchObject({ plays: 1 })
  await page.goto('/#/scene/1')
  const on = page.getByRole('button', { name: /Resume at 0:1\d/ })
  await expect(on).toBeVisible()
  // A short look from the start doesn't lose the place.
  await play.click()
  await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(1.5)
  await page.goto('/#/settings/look'); await page.waitForTimeout(500); await page.goto('/#/scene/1')
  await expect(on).toBeVisible()
  await on.click(); await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(14)
})

test('an API key works until it is removed', async ({ page, playwright, baseURL }) => {
  await open(page); await page.goto('/#/settings/api')
  const name = 'Test ' + Math.random()
  await page.getByLabel('Name of the key').fill(name); await page.getByRole('button', { name: 'Make key' }).click()
  const key = await page.locator('.newkey code').textContent()
  const script = await playwright.request.newContext({ baseURL, storageState: { cookies: [], origins: [] }, extraHTTPHeaders: { authorization: 'Bearer ' + key } })
  expect((await script.get('/api/v1/me')).status()).toBe(200)
  expect((await script.put('/api/v1/me/favorites/tag/1')).status()).toBe(403)
  const row = page.locator('.lines>div', { hasText: name })
  await row.getByRole('button', { name: 'Remove' }).click(); await expect(row).toHaveCount(0)
  expect((await script.get('/api/v1/me')).status()).toBe(401)
})

test('the API explorer lists every request and runs one', async ({ page, request }) => {
  // Firefox draws the explorer slowly.
  test.slow()
  await page.goto('/api')
  const list = page.locator('aside').first()
  await expect(page.getByRole('heading', { name: 'Alcova', exact: true }).first()).toBeVisible({ timeout: 20_000 })
  const all = Object.values((await (await request.get('/api/v1/openapi.json')).json()).paths).flatMap((p: any) => ['get', 'post', 'put', 'patch', 'delete'].flatMap(m => p[m]?.summary ?? []))
  expect(all.length).toBeGreaterThan(25)
  // Read in one go: asking for each name by itself took Firefox over a minute.
  await expect.poll(() => list.evaluate((el, all) => {
    const plain = (t: string | null) => (t ?? '').replace(/\s+/g, ' ').trim()
    const there = new Set([...el.querySelectorAll('*')].map(e => plain(e.textContent)))
    return all.filter(name => !there.has(plain(name)))
  }, all), { timeout: 20_000 }).toEqual([])
  await list.getByText('Is the server ready, and do I have to sign in?').first().click()
  await page.getByRole('button', { name: /Test Request.*get \/api\/v1\/status/ }).first().click()
  const answer = page.waitForResponse(r => r.url().endsWith('/api/v1/status'))
  await page.getByRole('button', { name: /^Send/ }).first().click()
  expect((await (await answer).json()).signed_in).toBe(true)
})

test('the menu opens under the Menu button, wherever the button is, and each page in it has its own icon', async ({ page }) => {
  await open(page)
  const more = page.getByRole('button', { name: 'Menu', exact: true }), menu = page.locator('#menu')
  // Narrower, Moments and Tags move into the menu, and the button moves left.
  for (const width of [1280, 900]) {
    await page.setViewportSize({ width, height: 800 })
    await more.click(); await expect(menu).toBeVisible()
    const b = (await more.boundingBox())!, m = (await menu.boundingBox())!
    expect(Math.abs(m.x - b.x)).toBeLessThanOrEqual(1)
    expect(m.y - (b.y + b.height)).toBeGreaterThanOrEqual(0); expect(m.y - (b.y + b.height)).toBeLessThanOrEqual(16)
    // Nothing in it that the top bar shows already.
    const bar = await page.locator('#bar .pages a:visible').allInnerTexts(), listed = await menu.locator('a:visible span').allInnerTexts()
    expect(listed.filter(t => bar.some(b => b.startsWith(t.split(' ')[0])))).toEqual([])
    await page.keyboard.press('Escape'); await expect(menu).toBeHidden()
  }
  await more.click()
  const icon = (name: string) => menu.getByRole('link', { name }).locator('use').getAttribute('href')
  expect(await icon('Library')).not.toEqual(await icon('Collections'))
})

test('a worker machine joins with the program itself, and stops once removed', async ({ page, browserName }, info) => {
  test.skip(browserName !== 'chromium', 'one browser is enough: this is the program, not the page')
  // Without plugins to work for, it says hello every 30 seconds: then it hears it was removed.
  test.setTimeout(90_000)
  const { spawn } = await import('node:child_process')
  const { mkdtempSync } = await import('node:fs')
  const { tmpdir } = await import('node:os')
  const { join } = await import('node:path')
  await open(page)
  const origin = new URL(page.url()).origin
  const made = await (await page.request.post('/api/v1/workers', { headers: { origin }, data: { name: `Test machine ${info.project.name}` } })).json()
  const env = { ...process.env, ALCOVA_WORKER_HOME: mkdtempSync(join(tmpdir(), 'alcova-worker-')), ALCOVA_WORKER_NO_SERVICE: '1' }
  const program = spawn(process.env.ALCOVA ?? '../../target/release/alcova', ['worker', 'join', origin, made.code], { env, stdio: ['ignore', 'pipe', 'pipe'] })
  let said = ''
  program.stdout.on('data', (d) => (said += d))
  program.stderr.on('data', (d) => (said += d))
  const ended = new Promise<number | null>((done) => program.on('exit', done))
  const mine = async () => ((await (await page.request.get('/api/v1/workers')).json()) as { id: number, state: string | null }[]).find((w) => w.id === made.id)
  await expect.poll(async () => (await mine())?.state, { timeout: 20_000 }).toBeTruthy()
  expect(said).toContain(`Joined as Test machine ${info.project.name}`)
  await page.request.delete(`/api/v1/workers/${made.id}`, { headers: { origin } })
  expect(await ended).toBe(0)
  expect(said).toContain('Removed in Alcova: stopping.')
  // Started again, as its service would, it stops at once.
  const again = spawn(process.env.ALCOVA ?? '../../target/release/alcova', ['worker', 'run'], { env, stdio: 'ignore' })
  expect(await new Promise((done) => again.on('exit', done))).toBe(0)
})

test('nothing in the bar lies over anything else, however wide the window is', async ({ page }) => {
  // As full as it gets: many new scenes, a mood with a long name, a filter in use and, on a tag's page, the Filter button at every width.
  await page.route('**/api/v1/new-scenes/count', r => r.fulfill({ json: { scenes: 120 } }))
  await page.route('**/api/v1/me/moods', r => r.fulfill({ json: { current: 1, until: null, moods: [{ id: 1, name: 'A quiet evening with someone else', filter: {}, guesses: true, scenes: 9, editor: null }] } }))
  await page.setViewportSize({ width: 800, height: 900 }); await open(page); await page.locator('#filter').click(); await page.locator('#side').getByLabel('Favourites', { exact: true }).check(); await page.locator('#side .x').click()
  await expect(page.locator('#bar #count')).toHaveText('1'); await expect(page.locator('#bar .newn')).toHaveText('99+')
  for (const where of ['scenes', 'tag/1']) {
    await page.goto('/#/' + where); await expect(page.locator('html')).toHaveAttribute('data-page', where.split('/')[0])
    for (const width of [761, 768, 810, 834, 900, 1000, 1079, 1080, 1200, 1279, 1280, 1366, 1440, 1599, 1600]) {
      await page.setViewportSize({ width, height: 900 })
      // The names themselves too: a link can be narrower than its word. Not in the search and the mood, which cut their own off.
      expect(await page.locator('#bar').evaluate(bar => {
        const inside = bar.getBoundingClientRect(), all = [...bar.querySelectorAll('a,button,label')].filter(e => (e as HTMLElement).offsetParent).map(e => { const r = document.createRange(); r.selectNodeContents(e); const a = e.getBoundingClientRect(), b = e.matches('label,.moodb') ? a : r.getBoundingClientRect(); return { name: e.textContent!.trim() || e.getAttribute('aria-label'), left: Math.min(a.left, b.left || a.left), right: Math.max(a.right, b.right) } })
        const word = bar.querySelector('.newn')!.previousElementSibling!.getBoundingClientRect(), count = bar.querySelector('.newn')!.getBoundingClientRect()
        if (count.left < word.right - 1) return ['the count over New']
        return all.flatMap((a, i) => [...(a.right > inside.right + 1 ? [a.name + ' sticks out'] : []), ...all.slice(i + 1).filter(b => a.left < b.right - 1 && b.left < a.right - 1).map(b => `${a.name} over ${b.name}`)])
      }), `${where} at ${width}`).toEqual([])
      expect((await page.locator('#bar .search').boundingBox())!.width, `search at ${width}`).toBeGreaterThan(90)
    }
  }
})

test('two fingers on a touchpad slide through a video, and a mouse turns through it', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4'); const player = page.locator('.player'), video = player.locator('video'), hud = player.locator('.jhud'); await expect(player).toBeVisible()
  await video.evaluate((v: HTMLVideoElement) => { let at = 50; Object.defineProperty(v, 'currentTime', { get: () => at, set: (t: number) => { at = t }, configurable: true }) })
  const at = () => video.evaluate((v: HTMLVideoElement) => v.currentTime), b = (await player.boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2, top = () => page.evaluate(() => scrollY)
  await page.mouse.move(x, y); await page.mouse.wheel(20, 2); await page.mouse.wheel(20, 2); await expect.poll(at).toBeGreaterThan(50.3); await expect(hud).toBeHidden()
  const later = await at(); expect(later).toBeLessThan(59); expect(await top()).toBe(0)
  await page.mouse.wheel(-20, 0); await expect.poll(at).toBeLessThan(later); await expect(hud).toBeHidden()
  // Up and down is the page's.
  const was = await at(); await page.mouse.wheel(3, 60); await expect.poll(top).toBeGreaterThan(0); await expect(hud).toBeHidden(); expect(await at()).toBe(was); await page.evaluate(() => scrollTo(0, 0)); await expect.poll(top).toBe(0)
  // A quarter turn with the mouse, which isn't a click: what plays or waits goes on doing so.
  const still = await video.evaluate((v: HTMLVideoElement) => v.paused); await page.mouse.move(x, y); await page.mouse.down(); for (let i = 0; i <= 5; i++) await page.mouse.move(x + 25 * Math.cos(i * Math.PI / 10), y + 25 * Math.sin(i * Math.PI / 10)); await expect(hud).toContainText('Fine'); await page.mouse.up(); await expect(hud).toBeHidden()
  expect(await at() - was).toBeCloseTo(2.5, 0); expect(await video.evaluate((v: HTMLVideoElement) => v.paused)).toBe(still)
})

test('a slow server never shows the sign-in to someone who is in', async ({ page }) => {
  await page.addInitScript(() => { const w = window as any; w.doors = 0; new MutationObserver(() => { if (document.querySelector('.door')) w.doors++ }).observe(document, { childList: true, subtree: true }) })
  await page.route('**/api/v1/me', async r => { await new Promise(done => setTimeout(done, 1500)); await r.continue() })
  await open(page)
  expect(await page.evaluate(() => (window as any).doors)).toBe(0)
  // Someone who has to sign in still sees where.
  await page.route('**/api/v1/status', async r => { const answer = await r.fetch(); await r.fulfill({ response: answer, json: { ...(await answer.json()), sign_in: true, signed_in: false } }) })
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
})
