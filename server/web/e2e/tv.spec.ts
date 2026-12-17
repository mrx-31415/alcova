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
  for (let i = 0; i < 60; i++) await page.keyboard.press('ArrowDown')
  const at = await focus()
  expect(at.seen).toBe(true)
  await page.keyboard.press('Enter')
  await expect(page.locator('.player,.facts2 h1').first()).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.facts2')).toHaveCount(0)
})
