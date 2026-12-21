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
  await expect(clip).toHaveCount(1); expect(asked).toHaveLength(1)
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
