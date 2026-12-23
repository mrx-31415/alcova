import type { Locator } from '@playwright/test'
import { expect, open, test } from './base'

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
  await page.goto('/#/settings/look')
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
