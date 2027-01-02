import type { Locator } from '@playwright/test'
import { expect, noSideScroll, open, test } from './base'

const touch = { pointerType: 'touch', pointerId: 7, isPrimary: true, clientX: 20, clientY: 20 }
const press = (cover: Locator) => cover.dispatchEvent('pointerdown', touch)
const release = (cover: Locator) => cover.dispatchEvent('pointerup', touch)

test('holding a cover previews until release and tapping still opens the scene', async ({ page, browserName }) => {
  // The Linux WebKit bundle can reject the fixture MP4. Keep its request open to test the gesture.
  if (browserName === 'webkit') await page.route('**/preview', () => {})
  const requests: string[] = []
  page.on('request', r => {
    if (r.url().endsWith('/preview') || r.url().endsWith('/me/plays')) requests.push(r.url())
  })
  await open(page, '/#/scenes')
  const cover = page.locator('.card a.can-preview').first(), video = page.locator('.card video')
  await expect(cover).toBeVisible()
  expect(requests).toEqual([])
  await expect(page.getByRole('button', { name: 'Preview', exact: true })).toHaveCount(0)

  await press(cover)
  await expect(video).toHaveCount(1)
  await expect(video).toHaveJSProperty('muted', true)
  const preview = await video.elementHandle()
  // What Android does during a long hold: it wants to drag the picture, and takes the focus away.
  expect(await cover.evaluate(a => a.querySelector('.pic')!.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true })))).toBe(false)
  await cover.dispatchEvent('blur', { bubbles: false })
  await expect(video).toHaveCount(1)
  await release(cover)
  await expect(video).toHaveCount(0)
  expect(await preview!.getAttribute('src')).toBeNull()
  await cover.evaluate(a => (a as HTMLAnchorElement).click())
  await expect(page).toHaveURL(/#\/scenes$/)

  await press(cover)
  await expect(video).toHaveCount(1)
  await cover.dispatchEvent('pointercancel', touch)
  await expect(video).toHaveCount(0)
  await press(cover)
  await expect(video).toHaveCount(1)
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
  await expect(video).toHaveCount(0)

  await cover.tap()
  await expect(page).toHaveURL(/#\/scene\/\d+$/)
  expect(requests.some(url => url.endsWith('/preview'))).toBe(true)
  expect(requests.some(url => url.endsWith('/me/plays'))).toBe(false)
})

test('dragging a cover, SFW and disabled previews leave the preview idle', async ({ page }) => {
  const requests: string[] = []
  page.on('request', r => { if (r.url().endsWith('/preview')) requests.push(r.url()) })
  await open(page, '/#/scenes')
  const cover = page.locator('.card a.can-preview').first()
  await press(cover)
  await cover.dispatchEvent('pointermove', { ...touch, clientY: 60 })
  await page.waitForTimeout(400)
  expect(requests).toEqual([])

  await page.goto('/#/settings/sfw')
  await page.getByRole('switch', { name: 'SFW mode', exact: true }).click()
  await open(page, '/#/scenes')
  await expect(cover).toHaveCount(0)
  await page.goto('/#/settings/sfw')
  await page.getByRole('switch', { name: 'SFW mode', exact: true }).click()
  await page.goto('/#/settings/playback')
  await page.getByRole('switch', { name: 'Enable scene previews' }).click()
  await open(page, '/#/scenes')
  await expect(cover).toHaveCount(0)
  expect(requests).toEqual([])
})

test('holding a moment plays its clip until release, when moments don’t play by themselves', async ({ page }) => {
  // The gesture is tested, not the clip: its request stays open, so the video stays until let go.
  const asked: string[] = []
  await page.route('**/clip?*', r => { asked.push(r.request().url()) })
  await page.goto('/#/moments'); await expect(page.locator('#main .mark1:visible').first()).toBeVisible()
  const plays = page.getByRole('button', { name: 'Play previews' })
  if (await plays.getAttribute('aria-pressed') === 'true') await plays.click()
  await expect(plays).toHaveAttribute('aria-pressed', 'false')
  const cover = page.locator('.mark1 a.can-preview').first(), clip = page.locator('.mark1 video.clip')
  await expect(cover).toBeVisible(); await expect(clip).toHaveCount(0)
  asked.length = 0
  await press(cover)
  await expect(clip).toHaveCount(1); await expect.poll(() => asked.length).toBe(1)
  await release(cover)
  await expect(clip).toHaveCount(0)
  // The tap that ends a hold doesn't open the scene, a quick one does.
  await cover.evaluate(a => (a as HTMLAnchorElement).click())
  await expect(page).toHaveURL(/#\/moments$/)
  await press(cover); await cover.dispatchEvent('pointermove', { ...touch, clientY: 60 })
  await page.waitForTimeout(450); await expect(clip).toHaveCount(0)
  await cover.tap()
  await expect(page).toHaveURL(/#\/scene\/\d+\/\d+$/)
})

test('a tap brings the controls, then plays or pauses once, two at a side skip, and nothing comes late', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4'); await expect(page.locator('.player')).toBeVisible()
  // Not every test browser plays the video, so it is played here, and what is asked of it is written down.
  await page.clock.install()
  await page.locator('.player video').evaluate((v: HTMLVideoElement) => {
    const w = window as unknown as { did: string[] }; w.did = []; let paused = true, at = 30
    Object.defineProperties(v, { paused: { get: () => paused, configurable: true }, currentTime: { get: () => at, set: (t: number) => { w.did.push(`to ${Math.round(t)}`); at = t }, configurable: true } })
    v.play = async () => { paused = false; w.did.push('play'); v.dispatchEvent(new Event('play')) }; v.pause = () => { paused = true; w.did.push('pause'); v.dispatchEvent(new Event('pause')) }
  })
  await page.clock.pauseAt(new Date(Date.now() + 60_000))
  const did = async (...what: string[]) => { expect(await page.evaluate(() => { const w = window as unknown as { did: string[] }; return w.did.splice(0) })).toEqual(what) }
  await page.evaluate(() => { (window as unknown as { did: string[] }).did = [] })
  const box = (await page.locator('.player').boundingBox())!, tap = (x: number, y = 0.3) => page.touchscreen.tap(box.x + box.width * x, box.y + box.height * y)
  // In the middle at once, and once. Two quick ones there are two.
  await tap(0.5, 0.2); await did('play'); await page.clock.runFor(1000); await did()
  await tap(0.5, 0.2); await did('pause'); await page.clock.runFor(1000); await did()
  // Once the controls have gone, a tap brings them back and nothing else, in the middle and at a side. Two at a side skip at once, and it plays on.
  const box1 = page.locator('.player'), gone = async () => { await page.clock.runFor(4000); await expect(box1).not.toHaveClass(/\bshow\b/) }, back = () => expect(box1).toHaveClass(/\bshow\b/)
  await tap(0.5, 0.2); await did('play'); await gone(); await tap(0.5, 0.2); await back(); await page.clock.runFor(500); await did()
  await gone(); await tap(0.1); await back(); await page.clock.runFor(1000); await did()
  await gone(); await tap(0.9); await tap(0.9); await did('to 40'); await page.clock.runFor(1000); await did()
  await gone(); await tap(0.1); await tap(0.1); await did('to 30'); await page.clock.runFor(1000); await tap(0.5, 0.2); await did('pause'); await page.clock.runFor(1000); await did()
  // One at a side waits for a second, just under the time for two and just over it.
  await tap(0.1); await did(); await page.clock.runFor(319); await did(); await page.clock.runFor(1); await did('play'); await page.clock.runFor(1000); await did()
  await tap(0.1); await page.clock.runFor(310); await tap(0.1); await did('to 20'); await page.clock.runFor(300); await tap(0.1); await did('to 10'); await expect(page.locator('.jump')).toHaveText('−20 s'); await page.clock.runFor(2000); await did()
  await tap(0.9); await tap(0.9); await did('to 20'); await expect(page.locator('.jump')).toHaveText('+10 s'); await page.clock.runFor(2000); await did()
  // Left and then right isn't two at one side: it is one tap.
  await tap(0.1); await tap(0.9); await did(); await page.clock.runFor(1000); await did('pause')
  // A control, a finger that starts to scroll, and leaving: the tap before them is forgotten.
  await tap(0.1); await page.getByRole('button', { name: 'Sound (m)' }).tap(); await page.clock.runFor(1000); await did()
  await tap(0.1); await page.locator('.player video').evaluate(v => { for (const type of ['pointerdown', 'pointercancel']) v.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerType: 'touch', clientX: 20, clientY: 200 })) }); await page.clock.runFor(1000); await did()
  // A finger that moved isn't a tap, also if the browser says it was a click.
  await page.locator('.player video').evaluate(v => { const r = v.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + 40; v.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerType: 'touch', clientX: x, clientY: y })); v.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: x + 60, clientY: y })) }); await page.clock.runFor(1000); await did()
  await tap(0.1); await page.evaluate(() => { location.hash = '#/scenes' }); await expect(page.locator('.player')).toHaveCount(0); const before = await page.evaluate(() => (window as unknown as { did: string[] }).did.splice(0)); await page.clock.runFor(1000); await did()
  expect(before).not.toContain('play')
})

test('a finger turns through the video: finer near the middle, and it goes there on release', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4'); const player = page.locator('.player'), hud = page.locator('.jhud'), video = player.locator('video'); await expect(player).toBeVisible()
  const b = (await player.boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2
  await video.evaluate((v: HTMLVideoElement) => { let at = 50; Object.defineProperty(v, 'currentTime', { get: () => at, set: (t: number) => { at = t }, configurable: true }) })
  const at = () => video.evaluate((v: HTMLVideoElement) => v.currentTime), send = (type: string, r: number, part: number) => video.dispatchEvent(type, { ...touch, pointerId: 9, clientX: x + r * Math.cos(part * 2 * Math.PI), clientY: y + r * Math.sin(part * 2 * Math.PI) })
  /** A quarter turn at this distance, and how many seconds that was. */
  const quarter = async (r: number, name: string, end = 'pointerup') => {
    const from = await at(); await send('pointerdown', 0, 0); await send('pointermove', r, 0); await expect(page.locator('.jring i')).toHaveCount(2); for (let i = 1; i <= 5; i++) await send('pointermove', r, i / 20)
    await expect(hud).toContainText(name); await expect(page.locator('.jring i.on')).toHaveAttribute('data-said', name)
    await send(end, r, 0.25); await expect(page.locator('.jring')).toBeHidden(); await expect(hud).toBeHidden(); return (await at()) - from
  }
  expect(await quarter(25, 'Fine')).toBeCloseTo(2.5, 1); expect(await quarter(60, 'Coarse')).toBeCloseTo(11.25, 0)
  // All of the wheel fits in the video, also on a phone held upright.
  await send('pointerdown', 0, 0); await send('pointermove', 30, 0); const wheel = (await page.locator('.jring i').first().boundingBox())!; expect(wheel.y).toBeGreaterThan(b.y); expect(wheel.y + wheel.height + 10).toBeLessThan(b.y + b.height); await send('pointercancel', 30, 0)
  // Taken away by the browser it goes nowhere, and only resting neither.
  expect(await quarter(60, 'Coarse', 'pointercancel')).toBe(0)
  const still = await at(); await send('pointerdown', 0, 0); await expect(hud).toContainText('Turn around here'); await send('pointerup', 0, 0); await expect(hud).toBeHidden(); expect(await at()).toBe(still)
  await noSideScroll(page)
})

test('dragging along the line shows the frame there as large as the video, and it goes there on release', async ({ page }) => {
  const asked: URL[] = []; page.on('request', r => { if (r.url().includes('/frame?')) asked.push(new URL(r.url())) })
  await open(page); await page.goto('/#/scene/4'); const player = page.locator('.player'), video = player.locator('video'), line = player.getByRole('slider', { name: 'Position' }), frame = player.locator('.jreal'), shot = player.locator('.tip .shot'); await expect(line).toBeVisible()
  await video.evaluate((v: HTMLVideoElement) => { let at = 5; Object.defineProperty(v, 'currentTime', { get: () => at, set: (t: number) => { at = t }, configurable: true }) })
  await line.evaluate(e => { e.setPointerCapture = () => {} })
  const b = (await line.boundingBox())!, end = Number(await line.getAttribute('aria-valuemax')), at = () => video.evaluate((v: HTMLVideoElement) => v.currentTime), send = (type: string, part: number) => line.dispatchEvent(type, { ...touch, pointerId: 9, clientX: b.x + b.width * part, clientY: b.y + b.height / 2 })
  await send('pointerdown', 0.2); await send('pointermove', 0.4); await send('pointermove', 0.5); await expect(frame).toBeVisible(); await expect(shot).toBeHidden(); await expect(player.locator('.big')).toBeHidden(); await expect(player.locator('.tip')).toBeVisible(); await expect(player.locator('.jring')).toBeHidden()
  const [f, p] = [(await frame.boundingBox())!, (await player.boundingBox())!]; expect(Math.abs(f.width - p.width)).toBeLessThan(2); expect(Math.abs(f.height - p.height)).toBeLessThan(2)
  // Once it rests, the exact one. The video itself hasn't moved until it is let go.
  await expect.poll(() => asked.at(-1)?.searchParams.get('exact')).toBe('true'); expect(Number(asked.at(-1)!.searchParams.get('at'))).toBeCloseTo(end / 2, 0); expect(await at()).toBe(5)
  await send('pointerup', 0.5); expect(await at()).toBeCloseTo(end / 2, 0); await expect(player.locator('.tip')).toBeHidden(); await video.dispatchEvent('seeked'); await expect(frame).toBeHidden()
  // Taken away by the browser it goes nowhere.
  const was = await at(); await send('pointerdown', 0.8); await send('pointermove', 0.9); await expect(frame).toBeVisible(); await send('pointercancel', 0.9); await expect(frame).toBeHidden(); expect(await at()).toBe(was); await noSideScroll(page)
})

test('a moment is set with the wheel on its picture and the line below, for the start or the end', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Moments' }).click(); await page.locator('section.marks').getByRole('button', { name: 'Add a moment' }).click()
  const edit = page.getByRole('dialog', { name: 'Add a moment' }), view = edit.locator('.mview'), line = edit.getByRole('slider', { name: /far$/ }), time = (w: string) => edit.getByLabel(`${w}, time`), hud = edit.locator('.jhud')
  await time('Start').fill('0:20'); await time('Start').press('Enter'); await expect(time('Start')).toHaveValue('0:20.0')
  await line.evaluate(e => { e.setPointerCapture = () => {} })
  const b = (await view.boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2
  const send = (type: string, r: number, part: number, how: object = touch) => view.locator('video').dispatchEvent(type, { ...how, button: 0, pointerId: 9, clientX: x + r * Math.cos(part * 2 * Math.PI), clientY: y + r * Math.sin(part * 2 * Math.PI) })
  const quarter = async (r: number, end = 'pointerup', how: object = touch) => { await send('pointerdown', 0, 0, how); for (let i = 0; i <= 5; i++) await send('pointermove', r, i / 20, how); await expect(hud).toBeVisible(); await send(end, r, 0.25, how); await expect(hud).toBeHidden() }
  // It turns from the time that is set, wherever the video is, and the time follows.
  await quarter(25); await expect(time('Start')).toHaveValue('0:22.5'); await quarter(25, 'pointercancel'); await expect(time('Start')).toHaveValue('0:22.5')
  await quarter(25, 'pointerup', { ...touch, pointerType: 'mouse' }); await expect(time('Start')).toHaveValue('0:25.0')
  // A new end is the one that moves from then on, and never before the start.
  await edit.getByRole('button', { name: 'Add an end' }).click(); await expect(time('End')).toHaveValue('0:35.0'); await quarter(25); await expect(time('End')).toHaveValue('0:37.5'); await expect(time('Start')).toHaveValue('0:25.0')
  const l = (await line.boundingBox())!, most = Number(await line.getAttribute('aria-valuemax')), drag = async (part: number, end = 'pointerup') => { for (const [type, p] of [['pointerdown', 0.3], ['pointermove', part], [end, part]] as const) await line.dispatchEvent(type, { ...touch, button: 0, pointerId: 9, clientX: l.x + l.width * p, clientY: l.y + l.height / 2 }) }
  const value = async (w: string) => (await time(w).inputValue()).split(':').reduce((n, p) => n * 60 + Number(p), 0)
  await drag(0.6); expect(await value('End')).toBeCloseTo(0.6 * most, 0); const was = await value('End'); await drag(0.9, 'pointercancel'); expect(await value('End')).toBe(was)
  await drag(0); await expect(time('End')).toHaveValue('0:25.1')
  // Past its end, the whole moment moves along.
  await time('End').fill('0:30'); await time('End').press('Enter'); await edit.getByRole('button', { name: 'Start', exact: true }).click(); await drag(0.6); expect(await value('Start')).toBeCloseTo(0.6 * most, 0); expect(await value('End') - await value('Start')).toBeCloseTo(5, 1)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/moment-${test.info().project.name}.png` })
  await edit.getByRole('button', { name: 'Remove the end' }).click(); await expect(time('End')).toHaveCount(0); await noSideScroll(page)
})

test('a faint wheel shows where to turn, until someone knows it', async ({ page }) => {
  await page.clock.install(); await open(page); await page.goto('/#/scene/4'); const player = page.locator('.player'), video = player.locator('video'), hint = player.locator('.jhint span'); await expect(player).toBeVisible()
  // Pausing with a finger brings it for a moment, three times in all. Without a finger it stays away.
  const pause = async (finger: boolean) => { if (finger) await video.dispatchEvent('pointerdown', { ...touch, clientX: 200, clientY: 100 }); await video.dispatchEvent('pointercancel', touch); await video.dispatchEvent('pause') }
  await pause(true); await expect(hint).toBeVisible(); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/hint-${test.info().project.name}.png` })
  await video.dispatchEvent('play'); await expect(hint).toBeHidden()
  await page.clock.runFor(1500); await pause(false); await expect(hint).toBeHidden()
  for (let i = 0; i < 2; i++) { await pause(true); await expect(hint).toBeVisible(); await page.clock.runFor(2500); await expect(hint).toBeHidden() }
  await pause(true); await expect(hint).toBeHidden()
  // Where a moment is set it is there from the start, also for who knows it in the player, and goes for good once the wheel was turned twice there.
  await page.evaluate(() => { localStorage.wheelTurned = 2 })
  await page.getByRole('tab', { name: 'Moments' }).click(); await page.locator('section.marks').getByRole('button', { name: 'Add a moment' }).click()
  const view = page.locator('.mview'), film = view.locator('video'), here = view.locator('.jhint span'); await film.dispatchEvent('play'); await page.clock.runFor(4000); await expect(here).toBeVisible()
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/hint2-${test.info().project.name}.png` })
  const b = (await view.boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2, send = (type: string, dx: number, dy: number) => film.dispatchEvent(type, { ...touch, clientX: x + dx, clientY: y + dy })
  for (let i = 0; i < 2; i++) { await expect(here).toBeVisible(); await send('pointerdown', 0, 0); await expect(here).toBeHidden(); await send('pointermove', 25, 0); await send('pointermove', 0, 25); await send('pointerup', 0, 25); await film.dispatchEvent('pause') }
  await expect(here).toBeHidden(); await noSideScroll(page)
})

test('a preview made after the page was read plays too', async ({ page }) => {
  // The list still says what it knew then.
  await page.route('**/api/v1/scenes/query', async r => { const a = await r.fetch(), b = await a.json(); for (const s of b.items ?? []) s.has_preview = false; await r.fulfill({ response: a, json: b }) })
  const asked = page.waitForRequest(r => r.url().endsWith('/preview')); asked.catch(() => {})
  await page.goto('/#/scenes'); const cover = page.locator('.card a.cover').first(); await expect(cover).toBeVisible(); await expect(page.locator('.can-preview')).toHaveCount(0)
  await cover.focus(); await page.keyboard.down(' '); await asked; await page.keyboard.up(' '); await expect(page.locator('.card video')).toHaveCount(0)
})

test('the cover stays until the preview moves', async ({ page, browserName }) => {
  let go = () => {}; const asked = new Promise<void>(r => (go = r))
  await page.route('**/preview', async r => { await asked; await r.continue().catch(() => {}) })
  await open(page, '/#/scenes'); const cover = page.locator('.card a.can-preview').first(), video = page.locator('.card video')
  await press(cover); await expect(video).toHaveCount(1); await expect(video).toHaveCSS('opacity', '0')
  // The Linux WebKit bundle can reject the fixture MP4.
  if (browserName !== 'webkit') { go(); await expect(video).toHaveCSS('opacity', '1') }
  go(); await release(cover); await expect(video).toHaveCount(0)
})
