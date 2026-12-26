import { expect, open, test } from './base'
test('a remote control is enough to find a scene, open it and come back', async ({ page }) => {
  await open(page)
  const focus = () => page.evaluate(() => { const e = document.activeElement as HTMLElement; return { card: (e.closest('.card') as HTMLElement | null)?.dataset.id, seen: e.getBoundingClientRect().top >= 0 && e.getBoundingClientRect().bottom <= innerHeight } })
  await page.keyboard.press('ArrowDown')
  const first = (await focus()).card
  expect(first).toBeTruthy()
  await page.keyboard.press('ArrowRight'); expect((await focus()).card).not.toBe(first)
  await page.keyboard.press('ArrowLeft'); expect((await focus()).card).toBe(first)
  // Down the list, where more has to load on the way.
  // How many presses that takes depends on the layout, so it stops at a card that wasn't there at first.
  const had = await page.locator('#main .card').evaluateAll(all => all.map(e => (e as HTMLElement).dataset.id))
  for (let i = 0; i < 100; i++) { await page.keyboard.press('ArrowDown'); const { card } = await focus(); if (card && !had.includes(card)) break }
  expect(had).not.toContain((await focus()).card)
  const at = await focus()
  expect(at.seen).toBe(true)
  await page.keyboard.press('Enter')
  await expect(page.locator('.player,.facts2 h1').first()).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.facts2')).toHaveCount(0)
})

test('a rating moves by tenths with left and right, and up and down leave it', async ({ page }) => {
  await page.goto('/#/performer/6'); await expect(page.locator('.id h1')).toBeVisible()
  const rating = page.getByRole('slider', { name: 'My rating' }); await rating.focus()
  const was = +(await rating.inputValue())
  await page.keyboard.press(was < 100 ? 'ArrowRight' : 'ArrowLeft'); await expect(rating).toHaveValue(String(was < 100 ? was + 1 : was - 1))
  await page.keyboard.press('ArrowDown'); await expect(rating).not.toBeFocused()
})

test('a remote reaches the timeline a plugin made, moves along it, plays with its middle button, and leaves it', async ({ page }) => {
  const length = 60, row = { label: 'Walking', tag: null, color: '#ff8800', blocks: [[10, 40]], scores: [0, 80, 90, 85, 0, 0], first: 10, skip_to: false }
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/scenes/4', async route => { const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, duration: length } }) })
  await page.route('**/api/v1/scenes/4/tracks', route => route.fulfill({ json: { plugin: 'Finder', spacing: 10, skip: null, by_hand: false, rows: [row], upto: null } }))
  await page.route('**/api/v1/scenes/4/found', route => route.fulfill({ json: { plugin: 'Finder', looking: 'done', changed: false, paused: false, ahead: 0, done: null, note: null, error: null, at: 1, moments: [], tags: [] } }))
  await page.goto('/#/scene/4'); const line = page.getByRole('slider', { name: 'What is in the video', exact: true }), video = page.locator('.player video'); await expect(line).toBeVisible()
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.readyState)).toBeGreaterThan(0)
  const on = () => line.evaluate(e => e === document.activeElement)
  for (let i = 0; i < 12 && !(await on()); i++) await page.keyboard.press('ArrowDown')
  await expect(line).toBeFocused(); await expect(line).toBeInViewport()
  await page.keyboard.press('ArrowRight'); await page.keyboard.press('ArrowRight'); await expect(line).toBeFocused(); await expect(line).toHaveAttribute('aria-valuetext', /^0:(19|2\d), Walking/)
  const stopped = () => video.evaluate((v: HTMLVideoElement) => v.paused), was = await stopped()
  await page.keyboard.press('Enter'); await expect.poll(stopped).toBe(!was); await expect(line).toBeFocused()
  await page.keyboard.press('ArrowDown'); await expect(line).not.toBeFocused()
})
