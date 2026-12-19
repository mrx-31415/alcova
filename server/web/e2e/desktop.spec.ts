import { expect, open, test, total } from './base'

test('sets joined by or, and one performer who fits everything', async ({ page }) => {
  await open(page)
  const side = page.locator('#side')
  await side.getByText('With a performer who is…').click()
  await side.getByLabel('Performer’s cup from').selectOption({ label: 'DD / E' })
  await expect(total(page)).toHaveText('30') // Cleo Marsh
  await side.getByRole('button', { name: 'Or something else…' }).click()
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
  const on = page.getByRole('button', { name: /Go on from 0:1\d/ })
  await expect(on).toBeVisible()
  // A short look from the start doesn't lose the place.
  await play.click()
  await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(1.5)
  await page.goto('/#/settings/look'); await page.waitForTimeout(500); await page.goto('/#/scene/1')
  await expect(on).toBeVisible()
  await on.click(); await expect.poll(() => v.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(14)
})

test('an API key works until it is removed', async ({ page, playwright, baseURL }) => {
  await open(page); await page.goto('/#/settings/keys')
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
  // It checks every request by name, so it grows with the API; Firefox draws the explorer slowly.
  test.slow()
  await page.goto('/api')
  const list = page.locator('aside').first()
  await expect(page.getByRole('heading', { name: 'Alcova', exact: true }).first()).toBeVisible({ timeout: 20_000 })
  const all = Object.values((await (await request.get('/api/v1/openapi.json')).json()).paths).flatMap((p: any) => ['get', 'post', 'put', 'patch', 'delete'].flatMap(m => p[m]?.summary ?? []))
  expect(all.length).toBeGreaterThan(25)
  for (const name of all) await expect(list.getByText(name, { exact: true }).first()).toBeAttached()
  await list.getByText('Is the server ready, and do I have to sign in?').first().click()
  await page.getByRole('button', { name: /Test Request.*get \/api\/v1\/status/ }).first().click()
  const answer = page.waitForResponse(r => r.url().endsWith('/api/v1/status'))
  await page.getByRole('button', { name: /^Send/ }).first().click()
  expect((await (await answer).json()).signed_in).toBe(true)
})
