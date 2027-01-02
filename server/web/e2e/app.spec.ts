import type { Locator, Page } from '@playwright/test'
import { closeFilters, expect, filters, noSideScroll, open, phone, test, total } from './base'
import { PARTS } from '../src/lib/settings'
// What has to work on every client. The numbers follow from how fixtures/library.py makes its 150 scenes.

test('the review tour guides you through live pages and returns to Settings', async ({ page }) => {
  await page.goto('/#/settings/review-tour')
  await page.getByRole('button', { name: 'Start tour' }).click()
  const tour = page.getByRole('region', { name: 'Review tour' })
  await expect(page).toHaveURL(/#\/scenes$/)
  await expect(tour.getByRole('heading', { name: 'Browse scenes' })).toBeVisible()
  await tour.getByRole('button', { name: 'Next' }).click()
  await tour.getByRole('button', { name: 'Next' }).click()
  await expect(page).toHaveURL(/#\/moments$/)
  await tour.getByRole('button', { name: 'Back' }).click()
  await expect(page).toHaveURL(/#\/scenes$/)
  await noSideScroll(page)
  await tour.getByRole('button', { name: 'Exit tour' }).click()
  await expect(page).toHaveURL(/#\/settings\/review-tour$/)
  await expect(tour).toHaveCount(0)
})

/** What help presses on the way to its next step has been pressed. */
const arrived = (page: Page) => expect(page.locator('.tour.busy')).toHaveCount(0, { timeout: 60_000 })
/** What the help says slides to its place. Pressed on the way there, Playwright scrolls the page up and down to get at the button, and may miss it. */
const still = (page: Page) => page.evaluate(async () => {
  for (let quiet = 0, n = 0; quiet < 5 && n < 200; n++) { await new Promise(r => setTimeout(r, 30)); quiet = document.querySelector('.tour .tip3')?.getAnimations().length ? 0 : quiet + 1 }
})
for (const [name, n] of [['Filters', 8], ['Choosing a match', 8], ['Moments', 7], ['Duplicates', 8], ['Editing a scene', 7], ['Tidying tags', 7], ['Background work', 7], ['Moving for good', 6]] as const) test(`the help "${name}" is in Settings, and points at what is there`, async ({ page }) => {
  // Without the presses in between, which have a test of their own.
  test.slow(); await page.emulateMedia({ reducedMotion: 'reduce' })
  const box = page.locator('.tour .tip3')
  await page.route('**/api/v1/me', r => r.request().method() === 'PATCH' ? r.fulfill({ status: 204 }) : r.fallback())
  const sent: string[] = []; page.on('request', r => { if (r.method() !== 'GET' && !/\/(query|facets|filter-lists|names|places|folders|playback|me)$/.test(new URL(r.url()).pathname)) sent.push(r.method() + ' ' + r.url()) })
  await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Show me: ' + name, exact: true }).click()
  for (let i = 1; i <= n; i++) {
    await expect(box).toContainText(`${i} of ${n}`, { timeout: 15000 }); await expect(box).toBeInViewport({ ratio: 1 })
    await box.getByRole('button', { name: i < n ? 'Next' : 'Done', exact: true }).click()
  }
  await expect(page.locator('.tour')).toHaveCount(0); await noSideScroll(page); expect(sent).toEqual([])
})
test('the help for filters builds an example, draws it, and puts your own filter back', async ({ page }) => {
  test.setTimeout(180_000)
  await page.goto('/#/scenes'); await filters(page); const side = page.locator('#side'), box = page.locator('.tour .tip3'), next = async () => { await still(page); await box.getByRole('button', { name: /^(Next|Done)$/ }).click(); await arrived(page) }
  await side.getByLabel('Not watched yet').evaluate((x: HTMLElement) => { x.closest('details')!.open = true; x.click() })
  await expect(side.locator('.picked .chip')).toHaveText(['Not watched yet'])
  const own = await page.evaluate(() => JSON.stringify(Object.values(sessionStorage)))
  await side.getByRole('button', { name: 'Help with filters' }).click()
  await expect(box).toContainText('1 of 8', { timeout: 15000 }); await expect(side.locator('.picked .chip')).toHaveCount(1); await expect(side.locator('.picked')).not.toContainText('Not watched yet'); await next()
  await expect(side.locator('.picked .chip')).toHaveCount(2); await next()
  await expect(side.locator('.why .venn').first()).toBeInViewport(); await next()
  await expect(side.locator('.why .wl .bar').first()).toBeInViewport()
  await side.locator('.why .wl input').first().click(); await expect(side.locator('.why .wsay')).toContainText('one part off'); await next()
  await expect(side.locator('.picked .grp')).toBeInViewport(); await expect(side.locator('.picked .grp .by').first()).toHaveText('or'); await next()
  await expect(side.locator('.picked .set')).toHaveCount(2)
  // An example is never kept, so even leaving in the middle loses nothing.
  expect(await page.evaluate(() => JSON.stringify(Object.values(sessionStorage)))).toBe(own)
  await next(); await next(); await next()
  await expect(page.locator('.tour')).toHaveCount(0); await expect(side.locator('.picked .chip')).toHaveText(['Not watched yet']); await expect(side.locator('.why')).toHaveCount(0)
})
test('help with editing a scene can be opened while editing, and what was changed is still there after it', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' }); await page.route('**/api/v1/me', r => r.request().method() === 'PATCH' ? r.fulfill({ status: 204 }) : r.fallback())
  const sent: string[] = []; page.on('request', r => { if (r.method() === 'PATCH' && /\/scenes\/\d+$/.test(r.url())) sent.push(r.url()) })
  const ed = page.getByRole('dialog', { name: 'Edit scene' }), tour = page.locator('.tour'), why = ed.getByRole('button', { name: 'Help with editing a scene' })
  await page.goto('/#/scene/4'); await page.getByRole('button', { name: 'Edit', exact: true }).click(); const was = await ed.getByLabel('Title', { exact: true }).inputValue()
  await ed.getByLabel('Title', { exact: true }).fill('Half a title'); await ed.getByLabel('Add to tags').fill('Something of my own'); await ed.getByLabel('Add to tags').press('Enter'); await ed.getByLabel('Add to performers').fill('Ad')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/edit-help-${test.info().project.name}.png` })
  await why.click(); await expect(tour).toContainText('Change what it says', { timeout: 15000 }); await expect(ed).toHaveCount(0)
  // Left in the middle, while the example is open.
  await tour.getByRole('button', { name: 'Next' }).click(); await expect(tour).toContainText('Its title'); await expect(ed.getByLabel('Title', { exact: true })).toHaveValue('A walk by the sea'); await expect(why).toHaveCount(0)
  await page.keyboard.press('Escape'); await expect(tour).toHaveCount(0)
  await expect(ed.getByLabel('Title', { exact: true })).toHaveValue('Half a title'); await expect(ed).toContainText('Something of my own'); await expect(ed.getByLabel('Add to performers')).toHaveValue('Ad'); await expect(why).toBeFocused(); await noSideScroll(page)
  // Closed without saving, it is gone for good.
  await ed.getByRole('button', { name: 'Cancel' }).click(); await expect(ed).toHaveCount(0); await page.getByRole('button', { name: 'Edit', exact: true }).click(); await expect(ed.getByLabel('Title', { exact: true })).toHaveValue(was); expect(sent).toEqual([])
})
test('help keeps still while something is pressed', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' }); await page.route('**/api/v1/me', r => r.request().method() === 'PATCH' ? r.fulfill({ status: 204 }) : r.fallback())
  const tour = page.locator('.tour'), go = tour.getByRole('button', { name: 'Next' }), y = () => page.evaluate(() => scrollY)
  await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Show me: Choosing a match' }).click(); await expect(tour).toContainText('Say this just came in'); await expect(go).toBeVisible()
  // A moment after it has begun, it brings back what has left the screen. That is when Next is held here.
  const box = (await go.boundingBox())!; await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await page.mouse.down()
  await page.evaluate(() => { const lit = document.querySelector('.tour .hole')!.getBoundingClientRect(); scrollBy({ top: lit.top - 20, behavior: 'instant' }) }); const was = await y()
  await page.waitForTimeout(1300); expect(await y()).toBe(was)
  // Let go, it goes on as before: the light is on what the next step is about.
  await page.mouse.up(); await go.click(); await expect(tour).toContainText('Is it this one?')
  await expect.poll(() => page.evaluate(() => Math.abs(document.querySelector('.tour .hole')!.getBoundingClientRect().top + 6 - document.querySelector('.iti .cand')!.getBoundingClientRect().top))).toBeLessThan(2)
})
test('help shows its examples live, and whatever is pressed there changes nothing', async ({ page }) => {
  test.setTimeout(240_000)
  const sent: string[] = [], tour = page.locator('.tour'), press = (name: string | RegExp) => page.getByRole('button', { name }).first().click(), next = async () => { await still(page); await tour.getByRole('button', { name: /^(Next|Done)$/ }).click(); await arrived(page) }, at = (title: string) => expect(tour).toContainText(title, { timeout: 15000 })
  page.on('request', r => { if (r.method() !== 'GET' && !/\/(query|facets|filter-lists|names|places|folders|playback|me)$/.test(new URL(r.url()).pathname)) sent.push(r.method() + ' ' + r.url()) })
  const start = async (name: string) => { await page.goto('/#/settings/help'); await press('Show me: ' + name) }
  await start('Choosing a match'); await at('Say this just came in'); const file = page.locator('.iti-one .fn'); await expect(file).toHaveText(/\.mp4$/); const name = (await file.textContent())!; await next()
  await at('Is it this one?'); await next(); await at('Then look at the next'); await next()
  await page.locator('.whois').getByRole('button').first().click(); await next()
  await at('This is the one'); await press('Yes, use it'); await at('All filled in'); await expect(page.locator('.newp>.strip')).toContainText('1 scene filled in'); await next()
  await expect(page.locator('.iti .lookup')).toBeInViewport(); await expect(page.locator('.iti .lookup input')).not.toHaveValue(''); await page.locator('.iti .lookup .do').click(); await at('Found it'); await next(); await expect(tour).toHaveCount(0); await expect(file.filter({ hasText: name })).toHaveCount(0)
  await start('Duplicates'); await at('One video, two files'); await expect(page.locator('.dp-group')).toHaveCount(1); await noSideScroll(page); await next(); await next(); await next()
  await press('Make one scene'); await at('One scene now'); await expect(page.locator('.dp-group article')).toHaveCount(1); await expect(page.locator('.dp-file', { hasText: 'Downloads' })).toBeVisible(); await noSideScroll(page)
  await page.locator('.dp-one').getByRole('button', { name: 'Move the other file to the trash' }).click(); await at('It waits in the trash'); await expect(page.locator('.dp-can li')).toContainText('moved'); await next()
  await at('Gone for good'); await expect(page.locator('.dp-acts')).toContainText('Delete 1 file for good'); await next(); await at('More than one kind'); await expect(page.locator('.dp-can')).toHaveCount(0); await next(); await expect(tour).toHaveCount(0); await expect(page).toHaveURL(/duplicates\/same$/); await expect(page.locator('.dp-file', { hasText: 'Downloads' })).toHaveCount(0)
  await start('Moments'); await at('A moment is a time'); const v = page.locator('.player video'), was = await v.evaluate((x: HTMLVideoElement) => x.currentTime); await expect(page.locator('.player')).not.toContainText('only an example'); const all = page.locator('.marks .mk'), n = await all.count(); await next(); await next()
  await page.locator('.marks').getByRole('button', { name: 'Add a moment' }).click(); const box = page.locator('dialog.medit'); await at('Say what it is'); await expect(box).toBeVisible(); await expect(box.locator('.ec')).toHaveCount(0); await next()
  await at('And save it'); await expect(box.locator('.ec')).toHaveCount(1); const tag = (await box.locator('.ec>span').textContent())!; await box.getByRole('button', { name: 'Save' }).click(); await at('There it is'); await expect(box).toHaveCount(0); await expect(all).toHaveCount(n + 1); await expect(page.locator('.marks .example')).toContainText(tag); await next(); await next()
  await expect(tour).toHaveCount(0); await expect(page.locator('.marks .example')).toHaveCount(0)
  // The video is back where it was, and trying the example wasn't watching it.
  await expect.poll(() => v.evaluate((x: HTMLVideoElement) => [x.paused, Math.round(x.currentTime)])).toEqual([true, Math.round(was)])
  expect(sent).toEqual([])
})
test('help presses what one would press, and a second press does not wait for it', async ({ page }) => {
  test.setTimeout(180_000)
  const tour = page.locator('.tour'), next = tour.getByRole('button', { name: /^(Next|Done)$/ }), hand = tour.locator('.hand')
  await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Show me: Filters', exact: true }).click(); await expect(tour).toContainText('1 of 8', { timeout: 15000 })
  await still(page); await next.click(); await expect(hand).toBeVisible(); await expect(tour).toContainText('2 of 8', { timeout: 40_000 }); await arrived(page); await expect(hand).toHaveCount(0)
  // What was typed to find it is gone, and the choice is made.
  await expect(page.locator('#side .picked .chip')).toHaveCount(2); expect(await page.locator('#side details input[type=search]').evaluateAll(l => l.map(x => (x as HTMLInputElement).value).join(''))).toBe('')
  for (const i of [3, 4]) { await still(page); await next.click(); await expect(tour).toContainText(`${i} of 8`, { timeout: 40_000 }); await arrived(page) }
  // Safari on a Mac doesn't focus what is clicked, so nothing has the focus then.
  await still(page); await next.click(); await expect(hand).toBeVisible(); await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur()); await page.keyboard.press('Enter'); await expect(tour).toContainText('5 of 8', { timeout: 2500 }); await expect(page.locator('#side .picked .grp')).toBeVisible()
  // Leaving in the middle of it leaves nothing behind.
  await still(page); await next.click(); await expect(hand).toBeVisible(); await page.keyboard.press('Escape'); await expect(tour).toHaveCount(0); await expect(page.locator('#side .picked')).toHaveCount(0)
})
test('the help of a page is offered once, when there is something to show', async ({ page }) => {
  let helped = {}
  await page.route('**/api/v1/me', async r => {
    if (r.request().method() === 'PATCH') { helped = r.request().postDataJSON().settings.helped; return r.fulfill({ status: 204 }) }
    const got = await r.fetch(), me = await got.json(); await r.fulfill({ response: got, json: { ...me, settings: { ...me.settings, helped } } })
  })
  const card = page.getByRole('region', { name: 'Help', exact: true })
  await page.goto('/#/health/duplicates/same'); await expect(card).toContainText('more than once')
  await card.getByRole('button', { name: 'No thanks' }).click(); await expect(card).toHaveCount(0); expect(helped).toEqual({ duplicates: true })
  await page.reload(); await expect(page.locator('.dp-group').first()).toBeVisible(); await expect(card).toHaveCount(0)
  await page.getByRole('button', { name: 'Help with duplicates' }).click(); await expect(page.locator('.tour .tip3')).toContainText('One video, two files', { timeout: 15000 })
})
test('the quick tour lights up each thing, lets SFW mode be tried, and leaves everything as it was', async ({ page }) => {
  test.slow(); await page.emulateMedia({ reducedMotion: 'reduce' })
  await open(page); await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Start the tour' }).click()
  await expect(page).toHaveURL(/#\/scenes$/)
  const tour = page.locator('.tour').getByRole('dialog'), hole = page.locator('.tour .hole'), next = tour.getByRole('button', { name: 'Next' }), root = page.locator('html')
  // What is lit is where the thing is, and what is said doesn't cover it.
  const lights = async (what: string) => { await expect(next.or(tour.getByRole('button', { name: 'Done' }))).toBeFocused(); await expect(async () => {
    const a = (await page.locator(what).locator('visible=true').first().boundingBox())!, h = (await hole.boundingBox())!, t = (await tour.boundingBox())!, wide = await page.evaluate(() => [innerWidth, innerHeight])
    for (const [x, y] of [[h.x, a.x - 6], [h.y, a.y - 6], [h.width, a.width + 12], [h.height, Math.min(a.height, wide[1] - 12 - a.y) + 12]]) expect(Math.abs(x - y)).toBeLessThan(2)
    expect(t.x >= 0 && t.y >= 0 && t.x + t.width <= wide[0] && t.y + t.height <= wide[1]).toBe(true)
    expect(t.x >= a.x + a.width || t.x + t.width <= a.x || t.y >= a.y + a.height || t.y + t.height <= a.y).toBe(true)
  }).toPass({ timeout: 10_000 }); await noSideScroll(page) }
  await expect(tour).toContainText('1 of 5'); await lights('#main .card'); await next.click()
  await expect(tour).toContainText('Narrow it down'); await expect(page.locator('#side .picked .chip')).toHaveCount(1); await lights('#side .picked'); await next.click()
  await expect(tour).toContainText('Jump anywhere'); await expect(page.locator('#fq')).not.toHaveValue(''); await lights('#found section'); await expect(page.locator('#side .picked .chip')).toHaveCount(0); await next.click()
  const sfw = page.locator('.sfwb').locator('visible=true').first()
  await expect(tour).toContainText('Someone walking in?'); await expect(page.locator('#find')).toHaveCount(0); await lights('.sfwb'); await expect(sfw).toHaveAttribute('aria-pressed', 'true'); await sfw.click(); await expect(sfw).toHaveAttribute('aria-pressed', 'false'); await next.click()
  await expect(tour).toContainText('Library and Settings'); await expect(tour.getByRole('button', { name: 'Skip' })).toHaveCount(0); await lights('#menu .mline'); await expect(page.locator('#menu .sfwb')).toHaveAttribute('aria-pressed', 'false')
  await tour.getByRole('button', { name: 'Done' }).click(); await expect(tour).toHaveCount(0); await expect(page.locator('#menu')).toBeHidden(); await expect(root).toHaveAttribute('data-page', 'scenes')
  // The menu closes at a press outside it again, and Escape ends the tour at any stop.
  await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Start the tour' }).click(); await next.click(); await expect(tour).toContainText('Narrow it down'); await page.keyboard.press('Escape'); await expect(tour).toHaveCount(0)
  expect(await page.locator('#menu').getAttribute('popover')).toBe('auto')
})
test('the quick tour presses what it is about, and stopping in the middle leaves nothing behind', async ({ page }) => {
  test.setTimeout(180_000); await open(page); await page.goto('/#/settings/help'); await page.getByRole('button', { name: 'Start the tour' }).click()
  const tour = page.locator('.tour'), next = tour.getByRole('button', { name: 'Next' }), at = async (n: number) => { await expect(tour).toContainText(`${n} of 5`, { timeout: 40_000 }); await arrived(page) }
  await at(1); await next.click(); await expect(tour.locator('.hand')).toBeVisible(); await at(2); await expect(page.locator('#side .picked .chip')).toHaveCount(1)
  await next.click(); await at(3); await expect(page.locator('#found section').first()).toBeVisible(); await next.click(); await at(4); await expect(page.locator('html')).toHaveAttribute('data-sfw')
  await page.keyboard.press('Escape'); await expect(tour).toHaveCount(0); await expect(page.locator('html')).not.toHaveAttribute('data-sfw'); await expect(page.locator('#find')).toHaveCount(0); await expect(page.locator('#side .picked .chip')).toHaveCount(0)
})

test('only administrators are offered the review tour', async ({ page }) => {
  await page.route('**/api/v1/me', async route => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), administrator: false } })
  })
  await page.goto('/#/settings')
  await expect(page.getByRole('link', { name: 'Look' })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Review tour' })).toHaveCount(0)
  await page.goto('/#/settings/review-tour')
  await expect(page.locator('.settings .head')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Start tour' })).toHaveCount(0)
})

test('the list shows everything, and more while scrolling', async ({ page }) => {
  await open(page)
  await expect(total(page)).toHaveText('150')
  await expect(page.locator('.card').first().locator('img')).toHaveJSProperty('complete', true)
  expect(await page.locator('.card .pic img').first().evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(200)
  await expect(async () => { await page.evaluate(() => scrollTo(0, document.body.scrollHeight)); expect(await page.locator('.card').count()).toBe(150) }).toPass()
  expect(new Set(await page.locator('.card').evaluateAll(c => c.map(x => (x as HTMLElement).dataset.id))).size).toBe(150)
  await noSideScroll(page)
})

for (const list of ['scenes', 'moments']) {
  test(`${list} can reverse sort direction and paginate in the selected order`, async ({ page }) => {
    await page.goto('/#/' + list)
    const head = page.locator('#main .head:visible')
    const sort = head.getByRole('combobox', { name: 'Sort' })
    const direction = head.getByRole('button', { name: /^Sort direction/ })
    const cards = page.locator('#main .card:visible')
    const ids = () => cards.evaluateAll(cs => cs.map(c => Number((c as HTMLElement).dataset.id)))
    const order = async (sort: string, desc: boolean, seed?: number) => {
      const r = await page.request.post(`/api/v1/${list}/query`, { headers: { origin: new URL(page.url()).origin }, data: { sort, desc, seed, limit: 150 } })
      expect(r.ok()).toBe(true)
      return (await r.json()).items.map((item: { id: number }) => item.id)
    }
    const first = async (sort: string, desc: boolean) => {
      const expected = await order(sort, desc)
      await expect(cards.first()).toHaveAttribute('data-id', String(expected[0]))
      return expected
    }
    const all = async (expected: number[]) => {
      await expect(async () => {
        await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
        expect(await ids()).toEqual(expected)
      }).toPass()
      await page.evaluate(() => scrollTo(0, 0))
    }

    await sort.selectOption('title')
    await first('title', false)
    await direction.press('Enter')
    await first('title', true)
    await sort.selectOption('date')
    await expect(direction).toHaveAccessibleName('Sort direction: descending')
    await first('date', true)
    await direction.click()
    const oldest = await first('date', false)
    await noSideScroll(page)
    await all(oldest)

    await cards.first().locator('.cover').click()
    await expect(page).toHaveURL(/#\/scene\//)
    await page.goBack()
    await expect(direction).toHaveAccessibleName('Sort direction: ascending')
    await first('date', false)

    const shuffled = page.waitForRequest(r => r.url().endsWith(`/api/v1/${list}/query`) && r.postDataJSON().sort === 'random')
    await sort.selectOption('random')
    await expect(direction).toHaveCount(0)
    await all(await order('random', true, (await shuffled).postDataJSON().seed))
    await sort.selectOption('date')
    await expect(direction).toHaveAccessibleName('Sort direction: descending')
    await first('date', true)
  })
}

test('a studio can be included, then left out, and stays after a reload', async ({ page }) => {
  await open(page); await filters(page)
  await page.locator('#side').getByRole('button', { name: /^Paper Kite/ }).click()
  await expect(page.locator('#side h2 .n')).toHaveText('38')
  await page.locator('#side').getByRole('button', { name: 'Exclude Paper Kite' }).click()
  await expect(page.locator('#side h2 .n')).toHaveText('112')
  await closeFilters(page)
  await page.reload()
  await expect(total(page)).toHaveText('112')
  if (!phone(page)) { await page.locator('.head').getByRole('button', { name: 'Remove Paper Kite' }).click(); await expect(total(page)).toHaveText('150') }
})

for (const at of ['scenes', 'moments']) test(`a codec is chosen from those there are, on ${at}, and is still there after a reload`, async ({ page }) => {
  await page.goto('/#/' + at); const n = page.locator('#main .head:visible h1 .n').first(); await expect(n).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }
  const { choices, total: all } = (await (await page.request.post(`/api/v1/${at}/facets`, { headers, data: {} })).json()) as { total: number; choices: { video_codec: { value: string; count: number }[] } }, codecs = choices.video_codec
  expect(codecs[0].value).toBe('h264')
  const pick = async (word: string) => { await side.getByRole('searchbox', { name: 'Find a filter' }).fill('codec'); await side.getByRole('button', { name: 'Video codec' }).click(); if (word) await side.getByLabel('How').selectOption({ label: word }) }
  await pick(''); const list = side.getByRole('group', { name: 'Video codec' }); await expect(list.getByRole('button')).toHaveCount(codecs.length); await expect(side.getByText('Choose one or more')).toBeVisible()
  await list.getByRole('button', { name: /^H\.264/ }).click(); await expect(list.getByRole('button', { name: /^H\.264/ })).toHaveText(new RegExp(`${codecs[0].count.toLocaleString('en')}$`))
  await expect(side.getByText(`${codecs[0].count.toLocaleString('en')} would match`)).toBeVisible(); await noSideScroll(page); await side.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(n).toHaveText(codecs[0].count.toLocaleString('en')); await expect(side.locator('.chip')).toHaveText('Video codec is H.264')
  await page.reload(); await expect(n).toHaveText(codecs[0].count.toLocaleString('en')); await filters(page)
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await pick('is not'); await list.getByRole('button', { name: /^H\.264/ }).click(); await side.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(n).toHaveText((all - codecs[0].count).toLocaleString('en')); await expect(side.locator('.chip')).toHaveText('Video codec is not H.264')
})

for (const [list, name, card] of [['scenes', 'Cover size', '.grid .card'], ['performers', 'Photo size', '.people .person']]) {
  test(`find and select everything with a small ${name.toLowerCase()} on ${list}`, async ({ page }, info) => {
    await page.goto('/#/' + list)
    const cards = page.locator(`#main ${card}`).filter({ visible: true })
    await expect(cards.first()).toBeVisible()
    await filters(page)
    const side = page.locator('#side:visible')
    await side.getByRole('searchbox', { name: 'Find a filter' }).fill(name.toLowerCase())
    if (list === 'scenes') {
      await side.getByRole('button', { name: /^Cover size/ }).filter({ visible: true }).click()
      await side.getByLabel('How').selectOption({ label: 'at most' })
      await side.getByLabel('Value', { exact: true }).fill('700')
      await expect(side.getByText('1 would match')).toBeVisible()
      await side.getByRole('button', { name: 'Add', exact: true }).click()
    } else {
      await side.getByLabel('Photo size at most').fill('700')
      await side.getByLabel('Photo size at most').press('Tab')
    }
    await expect(cards).toHaveCount(1)
    await expect(cards.first()).toHaveAttribute('data-id', list === 'scenes' ? '3' : '1')
    await noSideScroll(page)
    const saved = side.getByRole('group', { name: 'Saved filters' }), title = `${name} up to 700 on ${info.project.name} ${info.retry}`
    const button = (n: string) => saved.getByRole('button', { name: n, exact: true })
    await button('Save current filter').click()
    await saved.getByLabel('Filter name').fill(title)
    await button('Save').click()
    await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
    await button('Saved filters').click()
    await side.getByRole('button', { name: 'Clear', exact: true }).click()
    await expect(cards.nth(1)).toBeVisible()
    await button('Saved filters').click()
    await button(title).click()
    await expect(cards).toHaveCount(1)
    await page.getByRole('button', { name: 'Select several' }).filter({ visible: true }).click()
    const bar = page.getByRole('region', { name: 'Selected' }).filter({ visible: true })
    await bar.getByRole('button', { name: /^All / }).click()
    await expect(bar).toContainText('1 selected')
    await expect(cards.first()).toHaveClass(/picked1/)
    const mine = (await (await page.request.get('/api/v1/me/filters')).json()) as { id: number; name: string }[]
    const row = mine.find(f => f.name === title)!
    await page.request.delete('/api/v1/me/filters/' + row.id, { headers: { origin: new URL(page.url()).origin } })
  })
}

test('what I stopped part-way without it counting is found, and how long I watched', async ({ page }) => {
  await open(page); const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }
  // A scene of its own for every kind of client, as they all run at once.
  const id = 101 + ['desktop-chromium', 'desktop-firefox', 'tablet', 'iphone', 'android-phone', 'tv'].indexOf(test.info().project.name)
  const watch = (position: number, watched: number) => page.request.post('/api/v1/me/plays', { headers, data: { scene: id, position, watched, started: true } })
  const count = async (filter: unknown) => ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { filter, limit: 1 } })).json()) as { total: number }).total
  expect((await watch(11, 0.6)).ok()).toBe(true); expect(await count({ all: [{ field: 'id', op: 'any', value: [id] }, { field: 'my.unfinished', op: 'eq', value: true }, { field: 'my.watched', op: 'gte', value: 0.6 }, { field: 'my.watched_part', op: 'gt', value: 0 }] })).toBe(1)
  await filters(page); const field = async (typed: string, name: string, how: string, value?: string) => { await side.getByRole('searchbox', { name: 'Find a filter' }).fill(typed); await side.getByRole('button', { name: new RegExp('^(Other ways: )?' + name) }).click(); await side.getByLabel('How', { exact: true }).selectOption({ label: how }); if (value) await side.getByLabel('Value', { exact: true }).fill(value) }
  const add = () => side.getByRole('button', { name: 'Add', exact: true }).click(), chips = side.locator('.chip')
  await field('part-way', 'Stopped part-way', 'yes'); await add(); await field('times watched', 'Times watched', 'exactly', '0'); await add(); await expect(chips).toHaveText(['Stopped part-way: yes', 'Times watched exactly 0'])
  await field('total time', 'How much I watched', 'at most', '50'); await expect(side.getByText(/^[1-9]\d* would match/)).toBeVisible(); await add(); await expect(chips.nth(2)).toHaveText('How much I watched at most 50 %')
  await field('time watched', 'Time watched', 'never opened'); await expect(side.getByText('0 would match')).toBeVisible(); await add(); await expect(chips.nth(3)).toHaveText('Time watched: never opened'); await noSideScroll(page)
  await watch(0, 0)
})

test('facts about the file are asked for in the units people use', async ({ page }) => {
  await open(page); await filters(page); const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }
  const count = async (filter: unknown) => ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { filter, limit: 1 } })).json()) as { total: number }).total
  const field = async (typed: string, name: string, how: string) => { await side.getByRole('searchbox', { name: 'Find a filter' }).fill(typed); await side.getByRole('button', { name: new RegExp('^' + name) }).click(); await side.getByLabel('How').selectOption({ label: how }) }
  await field('fps', 'Frame rate', 'exactly'); await side.getByLabel('Value').fill('24'); const film = await count({ field: 'frame_rate', op: 'eq', value: 24 }); expect(film).toBeGreaterThan(0)
  await expect(side.getByText(`${film} would match`)).toBeVisible(); await side.getByLabel('Value').fill('23.976'); await expect(side.getByText('0 would match')).toBeVisible(); await side.getByRole('button', { name: 'Cancel', exact: true }).click()
  await field('bits', 'Bitrate', 'at most'); await side.getByLabel('Value').fill('1'); await side.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(side.locator('.chip')).toHaveText('Bitrate at most 1 Mbit/s'); await expect(total(page)).toHaveText(String(await count({ field: 'bit_rate', op: 'lte', value: 1_000_000 })))
  await field('sound', 'Audio codec', 'is not known'); await side.getByRole('button', { name: 'Add', exact: true }).click(); await expect(side.locator('.chip').nth(1)).toHaveText('Audio codec is not known'); await noSideScroll(page)
})

test('gaps in scenes are found from the panel, and by how many tags or performers they have', async ({ page }) => {
  await open(page); await filters(page); const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }
  const count = async (filter: unknown) => ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { filter, limit: 1 } })).json()) as { total: number }).total.toLocaleString('en')
  for (const [name, field] of [['Director', 'director'], ['Production date', 'production_date'], ['Code', 'code']]) {
    await side.getByRole('button', { name, exact: true }).click(); await expect(side.locator('.chip')).toHaveText('Missing: ' + name); await expect(total(page)).toHaveText(await count({ field, op: 'is_null' }))
    await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(side.locator('.chip')).toHaveCount(0)
  }
  await side.getByRole('searchbox', { name: 'Find a filter' }).fill('number of tags'); await side.getByRole('button', { name: /^Number of tags/ }).click(); await side.getByLabel('How').selectOption({ label: 'at most' }); await side.getByLabel('Value').fill('2'); await side.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(side.locator('.chip')).toHaveText('Number of tags at most 2'); await expect(total(page)).toHaveText(await count({ field: 'tag_count', op: 'lte', value: 2 })); await noSideScroll(page)
  await page.reload(); await expect(total(page)).toHaveText(await count({ field: 'tag_count', op: 'lte', value: 2 }))
})

test('the word between two choices is pressed to turn it, and one more is added beside them', async ({ page }) => {
  await open(page); await filters(page); const side = page.locator('#side'), chips = side.locator('.picked .chips').first(), says = (t: string) => expect.poll(async () => (await chips.innerText()).replace(/\s+/g, ' ').trim()).toBe(t), n = page.locator('#main .head:visible h1 .n').first(), headers = { origin: new URL(page.url()).origin }
  const pick = async (name: string) => { const find = side.getByRole('searchbox', { name: 'Find a filter' }); await find.fill(name); await side.locator('.finds li .yes', { hasText: name }).first().click(); await find.fill('') }
  const facets = (await (await page.request.post('/api/v1/scenes/filter-lists', { headers, data: { filter: null, q: '', lists: [{ list: 'tags', limit: 40 }] } })).json())[0].items as { id: number; name: string }[], id = (name: string) => facets.find(t => t.name === name)!.id
  const count = async (filter: unknown) => ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { filter, limit: 1 } })).json()) as { total: number }).total.toLocaleString('en'), has = (name: string) => ({ field: 'tags', op: 'any', value: [id(name)], children: true })
  await pick('Beach'); await pick('Boat'); await says('Beach and Boat'); await expect(n).toHaveText(await count({ all: [has('Beach'), has('Boat')] }))
  await side.getByRole('button', { name: 'and: change to or' }).click(); await says('Beach or Boat or…'); await expect(n).toHaveText(await count({ any: [has('Beach'), has('Boat')] })); await noSideScroll(page)
  // One more goes in the same frame, and Cancel leaves it out.
  await side.getByRole('button', { name: 'Add one that is enough as well' }).click(); await pick('Forest'); await expect(side.locator('.grp .chip')).toHaveCount(3); await side.getByRole('button', { name: 'Cancel', exact: true }).click(); await says('Beach or Boat or…')
  await side.getByRole('button', { name: 'or: change to and' }).click(); await says('Beach and Boat'); await noSideScroll(page)
  // The one chosen last is the one that gets another beside it. Without another, nothing changes.
  await expect(side.locator('.orto')).toHaveText('Boat or…'); await side.locator('.orto').click(); await expect(side.locator('.grp.on .chip')).toHaveText(['Boat']); await side.getByRole('button', { name: 'Done', exact: true }).click(); await says('Beach and Boat')
  // The same for what is asked of a performer: "or" adds one that is enough, and the word turns both ways.
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); const set = async (name: string, value: string) => { const x = side.getByLabel(name, { exact: true }); await x.evaluate(e => { for (let d = e.closest('details'); d; d = d.parentElement!.closest('details')) d.open = true }); await x.evaluate(e => e.tagName) === 'SELECT' ? await x.selectOption(value) : (await x.fill(value), await x.press('Tab')) }
  await set('Performer’s age from', '25'); await side.locator('.orto').click(); await set('Performer’s height from', '170'); await side.getByRole('button', { name: 'Done', exact: true }).click(); const age = { age: [25, null] }, cm = { cm: [170, null] }
  await says('Performer’s age 25 or more or Performer’s height 170 cm or more or…'); await expect(n).toHaveText(await count({ any: [{ performer: age }, { performer: cm }] }))
  await side.getByRole('button', { name: 'or: change to and' }).click(); await says('Performer’s age 25 or more and Performer’s height 170 cm or more'); await expect(n).toHaveText(await count({ performer: { ...age, ...cm } }))
  await side.getByRole('button', { name: 'and: change to or' }).click(); await says('Performer’s age 25 or more or Performer’s height 170 cm or more or…'); await noSideScroll(page)
})

for (const at of ['scenes', 'moments']) test(`groups of filters are built, cancelled, folded, saved and removed on ${at}`, async ({ page }, info) => {
  test.slow() // The longest one: on a busy machine WebKit needs more than the usual time for all of its steps.
  await page.goto('/#/' + at); const n = page.locator('#main .head:visible h1 .n').first(); await expect(n).toHaveText(/\d/); const everything = (await n.textContent())!; await filters(page)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, group = side.locator('.grp'), done = side.getByRole('button', { name: 'Done', exact: true }), or = side.locator('.orto'), ways = side.getByRole('button', { name: 'More ways…' })
  const count = async (filter: unknown) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter, limit: 1 } })).json()) as { total: number }).total.toLocaleString('en')
  const over = async (min: string, max: string) => { await side.getByLabel('Length from', { exact: true }).fill(min); await side.getByLabel('Length from', { exact: true }).press('Tab'); await side.getByLabel('Length to', { exact: true }).fill(max); await side.getByLabel('Length to', { exact: true }).press('Tab') }
  const long = (a: number, b: number) => [{ field: 'duration', op: 'gte', value: a * 60 }, { field: 'duration', op: 'lt', value: b * 60 + 60 }]
  // (4K or a length of 5 to 10 minutes) and not (a length of 8 to 20 minutes and not organized)
  await expect(or).toHaveCount(0); await side.getByRole('button', { name: '4K', exact: true }).click(); await expect(or).toHaveText('4K or…'); await or.click(); await expect(group.getByText('choose below')).toBeVisible(); await over('5', '10')
  const first = { any: [{ field: 'height', op: 'gte', value: 2000 }, { all: long(5, 10) }] }, any = await count({ any: [{ all: long(5, 10) }, first.any[0]] }); await expect(n).toHaveText(any); await done.click(); await expect(done).toHaveCount(0)
  await over('8', '20'); await or.click(); await ways.click(); const second = group.nth(1); await second.getByRole('button', { name: 'All of', exact: true }).click(); await second.getByRole('button', { name: 'Not', exact: true }).click()
  await side.getByRole('searchbox', { name: 'Find a filter' }).fill('organized'); await side.getByRole('button', { name: 'Organized' }).click(); await side.getByLabel('How', { exact: true }).selectOption({ label: 'no' }); await side.getByRole('button', { name: 'Add', exact: true }).click(); await done.click()
  const whole = { all: [first, { not: { all: [...long(8, 20), { field: 'organized', op: 'eq', value: false }] } }] }, both = await count(whole)
  await expect(n).toHaveText(both); expect(both).not.toBe(any); await noSideScroll(page)
  await expect(page.locator('#main .head:visible .chip')).toHaveText([/^\(.*4K.*\) *$/, /^Not \(Length 8 to 20 min and Organized: no\) *$/])
  const saved = side.getByRole('group', { name: 'Saved filters' }), title = `Groups on ${at} ${info.project.name} ${info.retry}`, button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true'); await button('Saved filters').click()
  // Changed and cancelled: as it was, also what was inside the other group.
  await second.getByRole('button', { name: 'Edit', exact: true }).click(); await second.getByRole('button', { name: 'Remove Length 8 to 20 min' }).click(); await expect(second.locator('.chip')).toHaveCount(1); for (const what of ['4K', 'Length 5 to 10 min']) await group.first().getByRole('button', { name: 'Remove ' + what }).click(); await expect(group).toHaveCount(1)
  await side.getByRole('button', { name: 'Cancel', exact: true }).click(); await expect(group).toHaveCount(2); await expect(second.locator('.chip')).toHaveCount(2); await expect(n).toHaveText(both); await expect(saved.getByText('Edited')).toHaveCount(0)
  await second.getByRole('button', { name: 'Fold the group' }).click(); await expect(second.locator('.gsum')).toHaveText('Not (Length 8 to 20 min and Organized: no)'); await expect(second.locator('.chip')).toHaveCount(0)
  await page.reload(); await expect(n).toHaveText(both); await filters(page); await expect(second.locator('.gsum')).toBeVisible()
  await second.getByRole('button', { name: 'Remove the group' }).click(); await expect(n).toHaveText(any); await expect(saved.getByText('Edited')).toHaveCount(0)
  await button('Saved filters').click(); await button(title).click(); await expect(n).toHaveText(both); await filters(page); await expect(group).toHaveCount(2)
  const mine = (await (await page.request.get('/api/v1/me/filters')).json()) as { id: number; name: string; query: { filter: unknown } }[], kept = mine.find(f => f.name === title)!
  expect(await count(kept.query.filter)).toBe(both); await page.request.delete('/api/v1/me/filters/' + kept.id, { headers })
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(group).toHaveCount(0); await expect(n).toHaveText(everything)
})

for (const at of ['scenes', 'moments']) test(`why a saved filter finds nothing is found by switching parts off, on ${at}`, async ({ page }, info) => {
  await page.goto('/#/' + at); const n = page.locator('#main .head:visible h1 .n').first(); await expect(n).toHaveText(/\d/); const everything = (await n.textContent())!
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, title = `Finds nothing ${at} ${info.project.name} ${info.retry} ${info.repeatEachIndex}`, why = side.getByRole('region', { name: 'What each part does' }), says = why.getByRole('status')
  // A length the wrong way round, beside 4K, in a group; saved by the page's own Save.
  await filters(page); await side.getByRole('button', { name: '4K', exact: true }).click(); await side.locator('.orto').click(); await side.getByRole('button', { name: 'More ways…' }).click(); await side.getByRole('button', { name: 'All of', exact: true }).click()
  await side.getByLabel('Length from', { exact: true }).fill('30'); await side.getByLabel('Length from', { exact: true }).press('Tab'); await side.getByLabel('Length to', { exact: true }).fill('5'); await side.getByLabel('Length to', { exact: true }).press('Tab'); await side.getByRole('button', { name: 'Done', exact: true }).click(); await expect(n).toHaveText('0')
  const saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true'); await button('Saved filters').click(); await closeFilters(page)
  const stored = async () => ((await (await page.request.get('/api/v1/me/filters')).json()) as { id: number; name: string }[]).find(f => f.name === title)!, before = await stored()
  // From the empty list to what it is made of.
  await page.locator('#main').getByRole('button', { name: 'See why' }).click(); await expect(says).toHaveText('Nothing fits'); await expect(why.getByText('The first is more than the last, so nothing fits')).toBeVisible()
  await expect(why.getByRole('checkbox')).toHaveCount(3); await noSideScroll(page)
  const four = ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter: { field: 'height', op: 'gte', value: 2000 }, limit: 1 } })).json()) as { total: number }).total.toLocaleString('en')
  await why.getByRole('checkbox', { name: 'Length 30 to 5 min', exact: true }).uncheck(); await expect(n).toHaveText(four); await expect(says).toHaveText(new RegExp(`^${four} \\w+ fits?, with one part off$`)); await expect(saved.getByText('Edited')).toHaveCount(0)
  // The whole group off is everything, as nothing else is asked. On again is as it was.
  const group = why.getByRole('checkbox', { name: /^\(?4K/ }).first(); await group.uncheck(); await expect(n).toHaveText(everything); await group.check(); await expect(n).toHaveText(four)
  // Updating the saved one now doesn't lose what is only switched off.
  await button('Saved filters').click(); await button('Manage ' + title).click(); await button('Update').click(); await button('Update').click(); await expect(button(title)).toBeVisible(); expect(await stored()).toEqual(before); await button('Saved filters').click()
  // No answer and a refusal aren't nothing.
  await page.route(`**/api/v1/${at}/query`, r => r.abort()); await group.uncheck(); await expect(says).toHaveText('Counting…'); await expect(page.locator('.saving')).toContainText('Alcova doesn’t answer right now'); await expect(page.locator('#main .empty:visible')).toHaveCount(0); await page.unroute(`**/api/v1/${at}/query`); await expect(says).toHaveText(/ fits?, with one part off$/)
  await page.route(`**/api/v1/${at}/query`, r => r.fulfill({ status: 400, json: { error: { code: 'bad', message: 'made up' } } })); await group.check(); await expect(says).toHaveText('The server can’t use this filter: made up'); await page.unroute(`**/api/v1/${at}/query`)
  await why.getByRole('button', { name: 'Done', exact: true }).click(); await expect(why).toHaveCount(0); await expect(n).toHaveText('0'); await expect(side.locator('.chip.away')).toHaveCount(0)
  await page.request.delete('/api/v1/me/filters/' + before.id, { headers })
})

for (const at of ['scenes', 'moments']) test(`see why shows how much each part limits, on ${at}`, async ({ page }) => {
  await page.goto('/#/' + at); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, why = side.getByRole('region', { name: 'What each part does' }), row = (name: string | RegExp) => why.getByRole('listitem').filter({ has: page.getByRole('checkbox', { name, exact: true }) }).last()
  const count = async (...all: unknown[]) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter: all.length ? { all } : null, limit: 0 } })).json()) as { total: number }).total
  const says = (alone: number, more?: number) => alone.toLocaleString('en') + ' alone' + (more == null ? '' : `, ${more < 0 ? '−' : '+'}${Math.abs(more).toLocaleString('en')} without it`)
  const four = { field: 'height', op: 'gte', value: 2000 }, long = { field: 'duration', op: 'gte', value: 20 * 60 }
  await side.getByRole('button', { name: '4K', exact: true }).click(); await side.getByLabel('Length from', { exact: true }).fill('20'); await side.getByLabel('Length from', { exact: true }).press('Tab')
  // The numbers come late here, and nothing moves when they do.
  let go = () => {}; const held = new Promise<void>(r => (go = r)); await page.route(`**/api/v1/${at}/query`, async r => { await held; await r.continue() })
  await side.getByRole('button', { name: 'See what each part does…' }).click(); await expect(why.locator('.bar')).toHaveCount(2); await expect(why.locator('.bar i')).toHaveCount(0); const tall = (await why.boundingBox())!.height
  go(); await expect(why.locator('.bar i')).toHaveCount(2); expect(Math.abs((await why.boundingBox())!.height - tall)).toBeLessThan(1); await page.unroute(`**/api/v1/${at}/query`)
  const [a, b, both] = [await count(four), await count(long), await count(four, long)]
  await expect(row('4K').locator('.bar')).toContainText(says(a, b - both)); await expect(row('Length 20 min or more').locator('.bar')).toContainText(says(b, a - both))
  // The one that keeps the most away is pointed out, unless both keep as many.
  // The same numbers as circles: only the one, only the other, and both.
  const venn = why.getByRole('img', { name: /^How the parts overlap/ }), areas = venn.locator('text.n1'), n = (x: number) => x.toLocaleString('en')
  await expect.poll(async () => (await areas.allTextContents()).sort()).toEqual([n(a - both), n(b - both), n(both)].sort()); await expect(venn).toHaveAccessibleName(new RegExp(`both: ${n(both)}$`)); await expect(venn.locator('text.main')).toHaveText(n(both)); expect((await venn.boundingBox())!.width).toBeGreaterThan(180)
  await expect(why.locator('.tight')).toHaveCount(a === b ? 0 : 1); if (a !== b) { await expect(row(b > a ? '4K' : 'Length 20 min or more').locator('.tight')).toBeVisible() }
  await noSideScroll(page)
  // Switched off, it still says what it is by itself, and the other one is all there is.
  await why.getByRole('checkbox', { name: '4K', exact: true }).uncheck(); await expect(row('4K').locator('.bar small')).toHaveText(says(a)); await expect(row('Length 20 min or more').locator('.bar')).toContainText(says(b, await count() - b)); await expect(why.locator('.tight')).toHaveCount(0)
  await expect(areas).toHaveText([n(b)])
  await why.getByRole('checkbox', { name: '4K', exact: true }).check(); await expect(areas).toHaveCount(3)
  // A third makes seven areas, which add up to everything that fits any of them; four stand around what they share.
  await side.getByLabel('Year from', { exact: true }).fill('2021'); await side.getByLabel('Year from', { exact: true }).press('Tab'); await expect(areas).toHaveCount(7); const any = ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter: { any: [four, long, { field: 'date', op: 'gte', value: '2021' }] }, limit: 0 } })).json()) as { total: number }).total
  await expect.poll(async () => (await areas.allTextContents()).reduce((n, t) => n + +t.replace(/,/g, ''), 0)).toBe(any); await noSideScroll(page)
  // With one of the three off, the other two are as before it came. It is never drawn from old and new numbers together, not even for a moment.
  const seven = (await areas.allTextContents()).join()
  await venn.evaluate(e => { const seen: string[] = ((window as any).seen = []); new MutationObserver(() => seen.push([...e.querySelectorAll('text.n1')].map(t => t.textContent).join())).observe(e, { subtree: true, childList: true, characterData: true }) })
  await why.getByRole('checkbox', { name: 'Year 2021 or more' }).uncheck(); await expect.poll(async () => (await areas.allTextContents()).sort()).toEqual([n(a - both), n(b - both), n(both)].sort())
  const last = (await areas.allTextContents()).join(); expect((await page.evaluate(() => (window as any).seen as string[])).filter(t => t !== seven && t !== last)).toEqual([])
  await why.getByRole('checkbox', { name: 'Year 2021 or more' }).check(); await side.getByLabel('Not watched yet').click(); await expect(why.locator('.bar')).toHaveCount(4); await expect(venn).toHaveCount(1); await expect(venn).toHaveAccessibleName(new RegExp(`4K: ${n(a)}; .*all of them: [\\d,]+$`)); await expect(venn.locator('.ring')).toHaveCount(4)
  await why.getByRole('button', { name: 'Done', exact: true }).click(); await expect(why).toHaveCount(0)
})

test('the filter panel stays where it is when the lists above become shorter', async ({ page }) => {
  await page.goto('/#/scenes'); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), four = side.locator('.seg').getByRole('button', { name: '4K', exact: true }), long = side.getByLabel('Length from', { exact: true }), chips = side.locator('.chips').first()
  const boat = side.getByRole('button', { name: /^Boat/ }); await expect(boat).toBeVisible(); await long.click(); await long.fill('900'); await four.evaluate(b => b.scrollIntoView({ block: 'center' })); await page.waitForTimeout(300)
  const at = (await four.boundingBox())!; await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2); await page.mouse.down(); await page.waitForTimeout(90); await page.mouse.up()
  await expect(chips).toContainText('4K'); await expect(chips).toContainText('Length 900 min or more')
  // Nothing fits, so the lists above have become much shorter by now. What was pressed is still there.
  await expect(side.locator('h2 .n')).toHaveText('0'); await expect(boat).toHaveCount(0); await page.waitForTimeout(300)
  expect(Math.abs((await four.boundingBox())!.y - at.y)).toBeLessThan(60)
})

test('what one moves to in the filter panel is never behind its heading', async ({ page }) => {
  await page.goto('/#/scenes'); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), long = side.getByLabel('Length from', { exact: true }), four = side.locator('.seg').getByRole('button', { name: '4K', exact: true }); await expect(side.getByRole('button', { name: /^Boat/ })).toBeVisible()
  // From below, so that it comes in at the top.
  for (const [it, go] of [[long, () => long.evaluate((e: HTMLElement) => e.focus())], [four, () => four.scrollIntoViewIfNeeded()]] as const) {
    await side.evaluate(s => { s.scrollTop = s.scrollHeight }); await page.waitForTimeout(300); await go(); await page.waitForTimeout(300)
    expect((await it.boundingBox())!.y).toBeGreaterThanOrEqual(await side.locator('.top').first().evaluate(e => e.getBoundingClientRect().bottom) - 1)
  }
})

for (const at of ['scenes', 'moments']) test(`circles that share nothing stand apart, on ${at}`, async ({ page }) => {
  await page.goto('/#/' + at); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, why = side.getByRole('region', { name: 'What each part does' }), venn = why.getByRole('img', { name: /^How the parts overlap/ }), rings = venn.locator('.ring')
  const put = async (label: string, v: string) => { await side.getByLabel(label, { exact: true }).fill(v); await side.getByLabel(label, { exact: true }).press('Tab') }
  const count = async (...all: unknown[]) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter: { all }, limit: 0 } })).json()) as { total: number }).total, n = (x: number) => x.toLocaleString('en')
  const gap = async () => { const [a, b] = [(await rings.nth(0).boundingBox())!, (await rings.nth(1).boundingBox())!]; return b.x - (a.x + a.width) }
  // Nothing is as long as this, so whatever the others are, they have nothing in common with it.
  const long = { field: 'duration', op: 'gte', value: 900 * 60 }, four = { field: 'height', op: 'gte', value: 2000 }
  expect(await count(long)).toBe(0)
  await put('Length from', '900'); await side.getByRole('button', { name: '4K', exact: true }).click(); await side.getByRole('button', { name: 'See what each part does…' }).click()
  await expect(venn.locator('text.n1')).toHaveText(['0', n(await count(four)), '0']); expect(await gap()).toBeGreaterThan(0)
  // Among four, the one without anything in common stands apart, and the others are around what they share.
  await put('Year from', '2015'); await side.getByLabel('Not watched yet').check(); await expect(rings).toHaveCount(4); await expect(venn.locator('.ring.one')).toHaveCount(1)
  const others = await count(four, { field: 'date', op: 'gte', value: '2015' }, { field: 'my.plays', op: 'eq', value: 0 }); expect(others).toBeGreaterThan(0); await expect(venn).toHaveAccessibleName(new RegExp(`all but Length 900 min or more: ${n(others)}; all of them: 0$`)); await expect(venn.locator('text.main')).toHaveText(n(others))
  const alone = (await venn.locator('.ring.one').boundingBox())!; for (const i of [1, 2, 3]) expect((await rings.nth(i).boundingBox())!.x).toBeGreaterThan(alone.x + alone.width)
  // Every name is outside of its circle, wherever that stands.
  const names = () => venn.evaluate(e => { const c = [...e.querySelectorAll<SVGCircleElement>('.ring')]; return [...e.querySelectorAll<SVGPathElement>('defs path')].map((p, i) => { const m = p.getPointAtLength(p.getTotalLength() / 2); return Math.hypot(m.x - +c[i].getAttribute('cx')!, m.y - +c[i].getAttribute('cy')!) - +c[i].getAttribute('r')! }) })
  for (const far of await names()) { expect(far).toBeGreaterThan(4); expect(far).toBeLessThan(16) }
  await put('Length from', '1'); await expect(venn.locator('.ring.one')).toHaveCount(0); await expect(venn.locator('text.main.lit')).toHaveCount(1); await noSideScroll(page)
  await put('Year from', ''); await side.getByLabel('Not watched yet', { exact: true }).last().uncheck()
  await put('Length from', '20'); await expect(venn.locator('text.main')).toHaveText(n(await count(four, { field: 'duration', op: 'gte', value: 1200 }))); expect(await gap()).toBeLessThan(0)
  await noSideScroll(page)
})

test('what each part does is asked for again when a count got lost', async ({ page }) => {
  await page.goto('/#/scenes'); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), numbers = side.locator('.why .venn text.n1'), long = side.getByLabel('Length from', { exact: true })
  await long.fill('20'); await long.press('Tab'); await side.getByRole('button', { name: '4K', exact: true }).click(); await expect(side.getByRole('button', { name: 'See what each part does…' })).toBeVisible()
  let lost = 0
  await page.route('**/api/v1/scenes/query', route => (route.request().postDataJSON().limit === 0 && lost < 2 ? (lost++, route.abort()) : route.continue()))
  await side.getByRole('button', { name: 'See what each part does…' }).click(); await expect(numbers).toHaveCount(3); expect(lost).toBe(2)
  // One the server can't use is asked once: it says why, and leaves it.
  let wrong = 0; await page.unroute('**/api/v1/scenes/query')
  await page.route('**/api/v1/scenes/query', route => (wrong++, route.fulfill({ status: 400, json: { error: { code: 'invalid', message: 'Not like this', field: null } } })))
  await long.fill('21'); await long.press('Tab'); await expect(side.locator('.why .wsay')).toContainText('Not like this'); await page.waitForTimeout(700); const n = wrong; await page.waitForTimeout(1500); expect(wrong).toBe(n)
})

test('a database that is dragged to another place stays there while the page reads its lists', async ({ page }) => {
  // While scenes are linked, the page reads its lists every two seconds. The answer still has the order from before.
  let order = ['https://one.example/graphql', 'https://two.example/graphql'], read = 0; const sent: string[][] = []
  const known = (endpoint: string, i: number) => ({ endpoint, name: ['One', 'Two'][+endpoint.includes('two')], account: null, has_key: true, unlinked: 5, linked: null, linking: i ? null : { done: 1, of: 5 } })
  await page.route(/\/api\/v1\/services$/, route => { read++; return route.fulfill({ json: order.map(known) }) })
  await page.route(/\/api\/v1\/services\/order$/, route => { order = route.request().postDataJSON().endpoints; sent.push(order); return route.fulfill({ status: 204 }) })
  await page.goto('/#/settings/metadata')
  const rows = page.locator('.keys1 [data-keyed] b'), grips = page.locator('.keys1 .grip'); await expect(rows).toHaveText(['One', 'Two']); await grips.nth(1).scrollIntoViewIfNeeded(); await page.waitForTimeout(300)
  const from = (await grips.nth(1).boundingBox())!, to = (await grips.nth(0).boundingBox())!, was = read
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2); await page.mouse.down(); await page.mouse.move(to.x + to.width / 2, to.y + 4, { steps: 5 }); await expect(rows).toHaveText(['Two', 'One'])
  await expect.poll(() => read, { timeout: 10_000 }).toBeGreaterThan(was + 1); await expect(rows).toHaveText(['Two', 'One']); await page.mouse.up()
  await expect.poll(() => sent).toEqual([['https://two.example/graphql', 'https://one.example/graphql']]); await expect(rows).toHaveText(['Two', 'One'])
})

for (const at of ['scenes', 'moments']) test(`a group is drawn by itself, whether any, all or none of it has to fit, on ${at}`, async ({ page }) => {
  await page.goto('/#/' + at); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, why = side.getByRole('region', { name: 'What each part does' }), drawing = why.getByRole('img', { name: /^The parts of the group/ }), group = side.locator('.grp')
  const count = async (filter: unknown) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter, limit: 0 } })).json()) as { total: number }).total
  const four = { field: 'height', op: 'gte', value: 2000 }, long = { field: 'duration', op: 'gte', value: 20 * 60 }, n = (x: number) => x.toLocaleString('en')
  await side.getByRole('button', { name: '4K', exact: true }).click(); await side.locator('.orto').click(); await side.getByLabel('Length from', { exact: true }).fill('20'); await side.getByLabel('Length from', { exact: true }).press('Tab'); await side.getByRole('button', { name: 'Done', exact: true }).click()
  const [a, b, both, everything] = [await count(four), await count(long), await count({ all: [four, long] }), await count(null)], areas = [n(a - both), n(b - both), n(both)].sort()
  const numbers = (which: string) => expect.poll(async () => (await drawing.locator('text.n1' + which).allTextContents()).sort())
  // Any of them: every circle is coloured. Each has its name on it.
  await side.getByRole('button', { name: 'See what each part does…' }).click(); await numbers('').toEqual(areas); await numbers('.lit').toEqual(areas); expect((await drawing.boundingBox())!.width).toBeGreaterThan(140)
  await expect(drawing.locator('text.name textPath')).toHaveText(['Length 20 min or more', '4K'])
  // All of them: only what they share.
  await group.getByRole('button', { name: 'Add one that is enough as well' }).click(); await group.getByRole('button', { name: 'More ways…' }).click(); await group.getByRole('button', { name: 'All of', exact: true }).click(); await side.locator('.ging').getByRole('button', { name: 'Done', exact: true }).click(); await numbers('.lit').toEqual([n(both)]); await numbers('').toEqual(areas)
  // Not all of them: everything but that, also what is in neither.
  const neither = n(everything - a - b + both); await group.getByRole('button', { name: 'Not', exact: true }).click(); await numbers('.lit').toEqual([n(a - both), n(b - both), neither].sort())
  // Not any of them: only what is outside.
  await group.getByRole('button', { name: 'Any of', exact: true }).click(); await numbers('.lit').toEqual([neither]); await expect(drawing).toHaveAccessibleName(new RegExp(`none of them: ${neither}$`)); await expect(group.locator('.gsay')).toHaveText('None of these'); await noSideScroll(page)
})

for (const at of ['scenes', 'moments']) test(`a filter is changed by tapping it, on ${at}`, async ({ page }) => {
  test.slow() // Many steps: on a busy machine WebKit needs more than the usual time for all of them.
  await page.goto('/#/' + at); const head = page.locator('#main .head:visible'), n = head.locator('h1 .n').first(); await expect(n).toHaveText(/\d/)
  const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }, from = side.getByLabel('Year from', { exact: true }), chips = head.locator('.chip')
  const count = async (...all: unknown[]) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter: { all }, limit: 0 } })).json()) as { total: number }).total.toLocaleString('en')
  const since = (year: string) => ({ field: 'date', op: 'gte', value: year }), tags = (value: number) => ({ field: 'tag_count', op: 'lte', value })
  // A year: its box is there with the year selected, so that typing replaces it.
  await filters(page); await from.fill('2019'); await from.press('Enter'); await expect(chips).toHaveText(['Year 2019 or more']); await closeFilters(page)
  await chips.getByRole('button', { name: 'Year 2019 or more', exact: true }).click(); await expect(from).toBeFocused(); await expect(from).toBeInViewport(); await expect(from).toHaveValue('2019')
  await page.keyboard.type('2021'); await page.keyboard.press('Enter'); await expect(chips).toHaveText(['Year 2021 or more']); await expect(n).toHaveText(await count(since('2021')))
  // A condition opens with what was chosen and typed, and takes its own place again.
  await side.getByRole('searchbox', { name: 'Find a filter' }).fill('number of tags'); await side.getByRole('button', { name: /^Number of tags/ }).click(); await side.getByLabel('How', { exact: true }).selectOption({ label: 'at most' }); await side.getByLabel('Value').fill('2'); await side.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(chips).toHaveText(['Year 2021 or more', 'Number of tags at most 2']); await closeFilters(page)
  await chips.getByRole('button', { name: 'Number of tags at most 2', exact: true }).click(); const box = side.getByRole('region', { name: 'Change a condition' })
  await expect(box.getByLabel('How', { exact: true })).toBeFocused(); await expect(box.getByLabel('How', { exact: true }).locator('option:checked')).toHaveText('at most'); await expect(box.getByLabel('Value')).toHaveValue('2')
  await box.getByLabel('Value').fill('3'); await expect(box.getByText(`${await count(since('2021'), tags(3))} would match`)).toBeVisible(); await box.getByRole('button', { name: 'Change', exact: true }).click()
  await expect(chips).toHaveText(['Year 2021 or more', 'Number of tags at most 3']); await expect(n).toHaveText(await count(since('2021'), tags(3))); await expect(box).toHaveCount(0)
  // Turned around, and left as it was on Cancel.
  await side.getByRole('button', { name: 'Number of tags at most 3', exact: true }).click(); await box.getByLabel('Leave out what fits this').check(); await box.getByRole('button', { name: 'Change', exact: true }).click(); await expect(n).toHaveText(await count(since('2021'), { not: tags(3) }))
  await side.getByRole('button', { name: 'Not Number of tags at most 3', exact: true }).click(); await expect(box.getByLabel('Leave out what fits this')).toBeChecked(); await box.getByLabel('Value').fill('9'); await box.getByRole('button', { name: 'Cancel' }).click(); await expect(chips).toHaveText(['Year 2021 or more', 'Not Number of tags at most 3'])
  // Taken away while it is open, there is nothing left to change.
  await side.getByRole('button', { name: 'Not Number of tags at most 3', exact: true }).click(); await expect(box).toBeVisible(); await side.getByRole('button', { name: 'Remove Number of tags at most 3' }).click(); await expect(box).toHaveCount(0); await expect(chips).toHaveText(['Year 2021 or more'])
  // In a group it is the group's own that is changed.
  await side.getByLabel('Not watched yet').evaluate((x: HTMLElement) => { x.closest('details')!.open = true; x.click() }); await side.locator('.orto', { hasText: 'Not watched yet' }).click(); await from.fill('2015'); await from.press('Enter'); await side.getByRole('button', { name: 'Done', exact: true }).click()
  await side.locator('.grp').getByRole('button', { name: 'Year 2015 or more', exact: true }).click(); await expect(from).toHaveValue('2015'); await expect(from).toBeFocused(); await page.keyboard.type('2016'); await page.keyboard.press('Enter'); await side.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(side.locator('.grp .chip')).toHaveText(['Year 2016 or more', 'Not watched yet']); await expect(side.locator('.set > .chips > .chip')).toHaveText(['Year 2021 or more']); await noSideScroll(page)
  // A group opens too, also a folded one that is left out, and stays as it is.
  await side.getByRole('button', { name: 'Add one that is enough as well' }).click(); await side.getByRole('button', { name: 'More ways…' }).click(); await side.locator('.grp').getByRole('button', { name: 'Not', exact: true }).click(); await side.getByRole('button', { name: 'Done', exact: true }).click(); await side.getByRole('button', { name: 'Fold the group' }).click(); await closeFilters(page); const left = chips.filter({ hasText: '2016' }); await expect(left).toHaveText(/^Not /)
  await left.getByRole('button').first().click(); await expect(side.locator('.grp').getByRole('button', { name: 'Not', exact: true })).toBeFocused(); await expect(left).toHaveText(/^Not /)
})

for (const at of ['scenes', 'moments']) test(`tapping a tag or a tick shows where it was chosen, and never turns it around, on ${at}`, async ({ page }) => {
  await page.goto('/#/' + at); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const loved = at === 'moments' ? 'Favourite scenes' : 'Favourites'
  const side = page.locator('#side'), chips = page.locator('#main .head:visible .chip'), list = side.locator('section', { has: page.getByRole('heading', { name: 'Performers', exact: true }) }), row = list.locator('li').first(), name = (await row.locator('.what').textContent())!
  await row.locator('.yes').click(); await side.getByLabel(loved, { exact: true }).check(); await expect(chips).toHaveText([name, loved]); await closeFilters(page)
  await chips.getByRole('button', { name, exact: true }).click(); await expect(row.locator('.yes')).toBeFocused(); await expect(row).toBeInViewport(); await expect(chips).toHaveText([name, loved])
  // Leaving it out is the button beside it, and there it opens the next time.
  await row.getByRole('button', { name: 'Exclude ' + name }).click(); await expect(chips).toHaveText(['Not ' + name, loved]); await closeFilters(page)
  await chips.getByRole('button', { name: 'Not ' + name, exact: true }).click(); await expect(row.getByRole('button', { name: 'Exclude ' + name })).toBeFocused(); await expect(chips).toHaveText(['Not ' + name, loved]); await closeFilters(page)
  await chips.getByRole('button', { name: loved, exact: true }).click(); await expect(side.getByLabel(loved, { exact: true })).toBeFocused(); await expect(side.getByLabel(loved, { exact: true })).toBeChecked()
})

test('ages of performers and scenes of studios are changed by tapping them too', async ({ page }) => {
  const side = page.locator('#side'), chips = page.locator('#main .head:visible .chip')
  await page.goto('/#/performers'); await expect(page.locator('.person:visible').first()).toBeVisible(); await filters(page)
  await side.getByText('About them', { exact: true }).click(); await side.getByLabel('Age from').fill('30'); await side.getByLabel('Age from').press('Tab'); await side.getByText('About them', { exact: true }).click(); await closeFilters(page)
  await chips.getByRole('button', { name: 'Age 30 or more', exact: true }).click(); await expect(side.getByLabel('Age from')).toBeFocused(); await page.keyboard.type('35'); await page.keyboard.press('Enter'); await expect(chips).toHaveText(['Age 35 or more']); await closeFilters(page)
  await page.goto('/#/studios'); await expect(page.locator('.stl-card:visible').first()).toBeVisible(); await filters(page); await side.getByLabel('Its own scenes from').fill('1'); await closeFilters(page)
  await chips.getByRole('button', { name: 'Its own scenes 1 or more', exact: true }).click(); await expect(side.getByLabel('Its own scenes from')).toBeFocused()
})

for (const at of ['scenes', 'moments']) test(`a folder is a filter, with what is below it, on ${at}`, async ({ page }) => {
  await page.goto('/#/' + at); const head = page.locator('#main .head:visible'), n = head.locator('h1 .n').first(), chips = head.locator('.chip'); await expect(n).toHaveText(/\d/); await filters(page)
  const headers = { origin: new URL(page.url()).origin }, side = page.locator('#side'), list = side.locator('section', { has: page.getByRole('heading', { name: 'Folders', exact: true }) }), row = (name: string) => list.locator('li').filter({ has: page.locator('.what', { hasText: new RegExp(`^${name}$`) }) })
  const ask = async (path: string, data: unknown) => (await page.request.post(`/api/v1/${at}/${path}`, { headers, data })).json()
  const all = (await ask('folders', { limit: 100 })) as { id: string; name: string; within: string; count: number }[], below = all.find(f => f.name === 'new')!, top = all.find(f => f.within === '')!
  expect(top.count).toBeGreaterThanOrEqual(below.count); await expect(row('new').locator('i')).toHaveText(below.count.toLocaleString('en'))
  await row('new').locator('.yes').click(); await expect(chips).toHaveText(['Folder: new']); await expect(n).toHaveText(below.count.toLocaleString('en'))
  // Left out, with the button beside it, and shown where it is when it is tapped.
  await row('new').locator('.no').click(); await expect(chips).toHaveText(['Not Folder: new']); const rest = await ask('query', { filter: { not: { field: 'folder', op: 'any', value: [below.id], children: true } }, limit: 0 }); await expect(n).toHaveText(rest.total.toLocaleString('en')); await closeFilters(page)
  await chips.getByRole('button', { name: 'Not Folder: new', exact: true }).click(); await expect(row('new').locator('.no')).toBeFocused(); await noSideScroll(page)
})

test('any field can be a condition, and half typed is not the same as nothing found', async ({ page }, info) => {
  await open(page); await filters(page)
  const side = page.locator('#side'), add = side.getByRole('button', { name: 'Add', exact: true })
  await side.getByRole('searchbox', { name: 'Find a filter' }).fill('duration')
  await side.getByRole('button', { name: 'Other ways: Length' }).click()
  await expect(side.getByText('Type a value')).toBeVisible()
  await expect(add).toBeDisabled()
  await side.getByLabel('Value').fill('50')
  // Other tests change the library too, so the count is read from what the panel says before adding.
  const hint = side.getByText(/^[\d,]+ would match$/)
  await expect(hint).toBeVisible()
  const long = (await hint.textContent())!.split(' ')[0]
  await add.click()
  await expect(total(page)).toHaveText(long)
  // The keyboard alone: find a field, take the first, type a value and add it.
  await side.getByRole('searchbox', { name: 'Find a filter' }).focus(); await page.keyboard.type('title'); await page.keyboard.press('Enter')
  await side.getByLabel('Value').fill('quiet'); await expect(hint).toBeVisible()
  const both = (await hint.textContent())!.split(' ')[0]
  await page.keyboard.press('Enter')
  await expect(total(page)).toHaveText(both)
  await expect(side.locator('.chip', { hasText: 'Title contains “quiet”' })).toBeVisible()
  await noSideScroll(page)
  await page.reload(); await expect(total(page)).toHaveText(both)
  // Saved and opened again, every condition is still there.
  await filters(page)
  const saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  const title = 'Long and quiet ' + info.project.name
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click()
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(total(page)).not.toHaveText(both)
  await page.reload(); await filters(page)
  await button('Saved filters').click(); await button(title).click()
  await expect(total(page)).toHaveText(both)
  await filters(page)
  await expect(side.locator('.chip', { hasText: 'Length at least 50 min' })).toBeVisible()
  await button('Saved filters').click(); await button('Manage ' + title).click(); await button('Delete').click(); await button('Delete').click()
  await expect(button(title)).toHaveCount(0)
})
test('a studio counts what is below it', async ({ page }) => {
  await open(page); await filters(page)
  await page.locator('#side').getByRole('button', { name: /^Blue Harbour/ }).click()
  await expect(page.locator('#side h2 .n')).toHaveText('74') // 37 of its own, 37 of the studio below it: scene 9 has none
})

test('studios are listed, and each has a page with the studios below it, and can still filter the list', async ({ page }) => {
  await open(page)
  await page.goto('/#/studios')
  const cards = page.locator('.stl-card')
  await page.getByLabel('Find a studio').fill('harbour'); await expect(cards).toHaveCount(2); await expect(cards.filter({ hasText: 'Harbour Nights' })).toContainText('in Blue Harbour')
  await filters(page); await page.locator('#side').getByLabel('Only those at the top').check(); await closeFilters(page); await expect(cards).toHaveCount(1); await noSideScroll(page)
  await cards.getByText('Blue Harbour').click()
  await expect(page.locator('main h1:visible')).toHaveText('Blue Harbour')
  await expect(page.locator('.sth .tfacts')).toContainText('74 scenes'); await expect(page.locator('.sth .tfacts')).toContainText('37 of its own')
  const n = page.locator('main .head:visible .n').last()
  await expect(n).toHaveText('74'); await page.getByLabel('With the studios below it').uncheck(); await expect(n).toHaveText('37')
  await noSideScroll(page)
  await expect(page.getByRole('region', { name: 'Most often in its scenes' }).getByRole('link')).not.toHaveCount(0)
  const below = page.getByRole('navigation', { name: 'Studios below it' }).getByRole('link', { name: /Harbour Nights/ })
  await expect(below).toContainText('37'); await below.click()
  await expect(page.locator('main h1:visible')).toHaveText('Harbour Nights'); await expect(page.getByRole('navigation', { name: 'Above it' })).toContainText('Blue Harbour')
  await page.getByRole('button', { name: 'Filter scenes' }).click()
  await expect(page).toHaveURL(/#\/scenes$/); await expect(total(page)).toHaveText('37')
})

test('studios are filtered by what they lack, where they are and how many scenes they have', async ({ page }) => {
  await open(page); await page.goto('/#/studios'); const names = page.locator('.stl-card b:visible'), n = page.locator('#main .head:visible h1 .n'), side = page.locator('#side')
  type S = { name: string; aliases: string[]; linked: boolean; described: boolean; own: number; scenes: number; parent: number | null }
  const all = (await (await page.request.get('/api/v1/studios')).json()) as S[], those = (f: (s: S) => boolean) => all.filter(f).map(s => s.name)
  await expect(names).toHaveText(all.map(s => s.name)); await filters(page); await expect(side.locator('h2 .n')).toHaveText(String(all.length))
  await side.getByLabel('Not linked to a database').check(); const unlinked = those(s => !s.linked); expect(unlinked.length).toBeGreaterThan(0); expect(unlinked.length).toBeLessThan(all.length); await expect(names).toHaveText(unlinked); await expect(side.locator('.chip')).toHaveText(['Not linked to a database'])
  await side.getByLabel('With other names').check(); await expect(names).toHaveText(those(s => !s.linked && s.aliases.length > 0)); await expect(side.locator('.chip')).toHaveCount(2)
  // Kept through a reload, and taken away at the title.
  await page.reload(); await expect(n).toHaveText(String(those(s => !s.linked && s.aliases.length > 0).length)); await page.locator('#main .head:visible').getByRole('button', { name: 'Remove With other names' }).click(); await expect(names).toHaveText(unlinked)
  await filters(page); await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(names).toHaveCount(all.length)
  const most = Math.max(...all.map(s => s.own)); await side.getByLabel('Its own scenes to').fill(String(most - 1)); await expect(names).toHaveText(those(s => s.own < most)); await noSideScroll(page)
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await closeFilters(page)
  // Another name finds it too.
  await page.getByRole('searchbox', { name: 'Find a studio' }).fill('night quay'); await expect(names).toHaveText(['Harbour Nights'])
})

test('the parts of the filter panel are one line each until they are opened, and stay as they were left', async ({ page }) => {
  await page.addInitScript(() => { if (!sessionStorage.started) { sessionStorage.started = 'yes'; localStorage['alcova-open'] = '[]' } })
  await open(page); await filters(page); const side = page.locator('#side'), part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: new RegExp('^\\s*' + name) }) })
  await expect(part('Performers')).toBeVisible(); await expect(side.locator('details[open]')).toHaveCount(0); await expect(side.getByLabel('Length from', { exact: true })).toBeHidden(); await expect(side.getByLabel('Favourites', { exact: true })).toBeHidden(); await noSideScroll(page)
  // What is asked for most comes first, what I watched right after the video, and what is saved is near the top.
  await expect(side.locator('details summary').first()).toHaveText(/^\s*Tags/); expect((await side.locator('details summary').allInnerTexts()).map(t => t.trim()).join()).toContain('Video,Watched and rated'); await expect(side.getByRole('group', { name: 'Saved filters' })).toBeInViewport()
  await part('Watched and rated').locator('summary').click(); await expect(part('Watched and rated').getByRole('checkbox')).toHaveCount(2); await side.getByLabel('Favourites', { exact: true }).check(); await expect(part('Watched and rated').getByLabel('1 chosen')).toBeVisible(); await part('Watched and rated').locator('summary').click()
  await side.locator('.chip').getByRole('button', { name: 'Favourites', exact: true }).click(); await expect(side.getByLabel('Favourites', { exact: true })).toBeFocused(); await part('Watched and rated').locator('summary').click(); await side.getByRole('button', { name: 'Remove Favourites' }).click()
  await part('Video').locator('summary').click(); await side.getByLabel('Length from', { exact: true }).fill('10'); await side.getByLabel('Length from', { exact: true }).press('Tab'); await side.getByRole('button', { name: '720p', exact: true }).click()
  // How much is chosen in it shows while it is closed, and a press on a chip opens it.
  await part('Video').locator('summary').click(); await expect(side.getByLabel('Length from', { exact: true })).toBeHidden(); await expect(part('Video').getByLabel('2 chosen')).toBeVisible()
  await side.locator('.chip').getByRole('button', { name: /^Length/ }).click(); await expect(side.getByLabel('Length from', { exact: true })).toBeFocused()
  await part('Studios').locator('summary').click(); await expect(part('Studios').locator('li').first()).toBeVisible()
  // The browser tells the page a moment after a part opened, and only then it is remembered.
  await expect.poll(() => page.evaluate(() => JSON.parse(localStorage['alcova-open']).length)).toBe(2)
  await page.reload(); await expect(page.locator('#main .card').first()).toBeVisible(); await filters(page); await expect(side.locator('details[open]')).toHaveCount(2); await expect(part('Studios')).toHaveAttribute('open')
})

for (const at of ['scenes', 'moments']) test(`who is in it, how the picture stands, its links and more can be asked for, on ${at}`, async ({ page }) => {
  test.slow(); await page.goto('/#/' + at); await expect(page.locator('#main .head:visible h1 .n').first()).toHaveText(/\d/); await filters(page)
  const side = page.locator('#side'), n = side.locator('h2 .n'), chip = side.locator('.picked .chip'), headers = { origin: new URL(page.url()).origin }, find = side.getByLabel('Find a filter')
  const count = async (filter: unknown) => ((await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter, limit: 0 } })).json()) as { total: number }).total.toLocaleString('en')
  const everything = await count(null), fits = async (text: string, filter: unknown) => { const some = await count(filter); expect([text, some]).not.toEqual([text, everything]); expect(some).not.toBe('0'); await expect(chip).toHaveText([text]); await expect(n).toHaveText(some); await noSideScroll(page); await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(n).toHaveText(everything) }
  const ask = async (words: string, name: string, how: string, more?: () => Promise<void>) => { await find.fill(words); await side.locator('.finds').getByRole('button', { name, exact: true }).click(); await side.getByLabel('How', { exact: true }).selectOption({ label: how }); await more?.(); await side.getByRole('button', { name: 'Add', exact: true }).click(); await expect(find).toHaveValue('') }
  // Tags of the performers, in the part Performers. The tags of the scene are others.
  const theirs = side.locator('details').filter({ has: page.locator('summary', { hasText: 'Tags of performers' }) }).last(); await theirs.locator('summary').click(); await theirs.locator('.yes', { hasText: 'Lively' }).click()
  await fits('Performer with Lively', { field: 'performers.tags', op: 'any', value: [7], children: true })
  const pick = (name: RegExp) => () => side.locator('.finds .pchips').getByRole('button', { name }).click()
  await ask('landscape', 'Orientation', 'is', pick(/^Landscape/)); await fits('Orientation is Landscape', { field: 'orientation', op: 'any', value: ['landscape'] })
  if (at === 'scenes') {
    await ask('url', 'Web link', 'contains', () => side.getByLabel('Value', { exact: true }).fill('EXAMPLE.com')); await fits('Web link contains “EXAMPLE.com”', { field: 'links', op: 'contains', value: 'example.com' })
    await ask('stashdb', 'Linked to a service', 'to', pick(/^example\.com/)); await fits('Linked to example.com', { field: 'services', op: 'any', value: ['https://example.com/graphql'] })
    await find.fill('moment added'); await expect(side.getByText('No filter, tag or name fits that')).toBeVisible()
  } else {
    // All of them were added on one day, so that day has them all.
    await ask('moment added', 'Moment added', 'on', () => side.getByLabel('Value', { exact: true }).fill('2001-02-03')); await expect(chip).toHaveText(['Moment added on 2001-02-03']); await expect(n).toHaveText('0')
    await chip.getByRole('button').first().click(); await expect(side.getByRole('button', { name: 'Change', exact: true })).toBeVisible()
  }
  await noSideScroll(page)
})

test('one search finds a filter wherever it is, and each field opens where it stands', async ({ page }) => {
  await page.addInitScript(() => { if (!sessionStorage.started) { sessionStorage.started = 'yes'; localStorage['alcova-open'] = '[]' } })
  await open(page); await filters(page); const side = page.locator('#side'), find = side.getByLabel('Find a filter'), finds = side.locator('.finds'), part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: name }) })
  // A tag and a field, by one search. The parts are back when it is empty.
  await find.fill('boat'); await expect(finds.getByRole('heading', { name: 'Tags', exact: true })).toBeVisible(); await expect(side.locator('details')).toHaveCount(0); await noSideScroll(page)
  await find.fill('hevc'); await expect(finds.getByRole('button', { name: 'Video codec' })).toBeVisible(); await find.fill('nothing like it'); await expect(finds.getByText('No filter, tag or name fits that')).toBeVisible()
  await find.press('Escape'); await expect(find).toHaveValue(''); await expect(part('Video')).toBeVisible()
  // In its part it opens below its name, and what was made shows how much is chosen there.
  await part('Video').locator('summary').click(); await part('Video').getByRole('button', { name: 'Video codec' }).click(); await part('Video').getByRole('group', { name: 'Video codec' }).getByRole('button', { name: /^H\.264/ }).click()
  await part('Video').getByRole('button', { name: 'Add', exact: true }).click(); await expect(side.locator('.chip')).toHaveText(/H\.264/); await expect(part('Video').getByLabel('1 chosen')).toBeVisible(); await noSideScroll(page)
  // From the chip it opens there again, also from a closed part. Those that are asked for less are behind More.
  await part('Video').locator('summary').click(); await side.locator('.chip button').first().click(); await expect(part('Video')).toHaveAttribute('open'); await expect(part('Video').getByRole('button', { name: 'Change', exact: true })).toBeVisible(); await part('Video').getByRole('button', { name: 'Cancel' }).click()
  await expect(part('Video').getByRole('button', { name: /^Frame rate/ })).toHaveCount(0); await part('Video').getByRole('button', { name: 'More filters' }).click(); await expect(part('Video').getByRole('button', { name: /^Frame rate/ })).toBeVisible()
  // Length has boxes of its own, and every other way beside them.
  await part('Video').getByRole('button', { name: 'Other ways' }).first().click(); await part('Video').getByLabel('How', { exact: true }).selectOption({ label: 'is not known' }); await expect(part('Video').getByText('would match')).toBeVisible()
})

test('the search for filters gives the same controls as the parts, knows the parts by name, and says when there is more', async ({ page }) => {
  await open(page); await filters(page); const side = page.locator('#side'), find = side.getByLabel('Find a filter'), finds = side.locator('.finds'), chip = side.locator('.picked .chip')
  // A tick is a tick here too, and Enter goes to it without pressing it.
  await find.fill('favourite'); const tick = finds.getByLabel('Favourites', { exact: true }); await expect(tick).toBeVisible(); await find.press('Enter'); await expect(tick).toBeFocused(); await expect(tick).not.toBeChecked()
  await tick.check(); await expect(chip).toHaveText(['Favourites']); await side.getByRole('button', { name: 'Clear', exact: true }).click()
  await find.fill('length'); await finds.getByLabel('Length from', { exact: true }).fill('10'); await finds.getByLabel('Length from', { exact: true }).press('Tab'); await expect(chip).toHaveCount(1); await side.getByRole('button', { name: 'Clear', exact: true }).click()
  await expect(finds.getByRole('button', { name: 'Other ways: Length' })).toBeVisible(); await noSideScroll(page)
  // The name of a part shows what is in it.
  await find.fill('watched and'); await expect(finds.getByRole('button', { name: 'Last watched' })).toBeVisible(); await expect(finds.getByLabel('Favourites', { exact: true })).toBeVisible()
  await find.fill('studios'); await expect(finds.getByRole('heading', { name: 'Studios', exact: true })).toBeVisible(); await expect(finds.locator('li .yes').first()).toBeVisible()
  await find.fill('tags'); await noSideScroll(page)
  const tags = side.locator('details').filter({ has: page.locator('summary', { hasText: /^\s*Tags(?! of)/ }) }); await finds.getByRole('button', { name: /^Open Tags to see \d+ more$/ }).click()
  await expect(find).toHaveValue(''); await expect(tags).toHaveAttribute('open'); await expect(tags.locator('summary')).toBeFocused(); await expect(tags.getByText(/^\d+ more\. Type above to find them\.$/)).toBeVisible()
})

test('the filter panel only gets what it shows, and finds the rest by name', async ({ page }) => {
  const sizes: number[] = [], whole: string[] = []
  page.on('response', async r => { const at = new URL(r.url()).pathname; if (at.endsWith('/scenes/filter-lists')) sizes.push(...((await r.json()) as { items: unknown[] }[]).map(l => l.items.length)); else if (/scenes\/(facets|folders)$/.test(at)) whole.push(at) })
  await open(page); await filters(page); const side = page.locator('#side'), headers = { origin: new URL(page.url()).origin }
  const { tags } = (await (await page.request.post('/api/v1/scenes/facets', { headers, data: { limit: 5000 } })).json()) as { tags: { name: string; count: number }[] }
  const part = side.locator('details').filter({ has: page.locator('summary', { hasText: /^\s*Tags(?! of)/ }) }), rows = part.locator('li .yes'), find = part.getByLabel('Find tags'), last = tags.at(-1)!
  if (!(await part.getAttribute('open').then(o => o !== null))) await part.locator('summary').click()
  expect(tags.length).toBeGreaterThan(12); await expect(rows).toHaveCount(7); await expect(part.getByText(`${tags.length - 7} more. Type above to find them.`)).toBeVisible()
  // One that isn't among the first is found, chosen, and stays there with its number.
  await find.fill(last.name.toUpperCase()); await expect(rows.filter({ hasText: last.name }).first()).toBeVisible(); await rows.filter({ hasText: last.name }).first().click()
  await expect(side.locator('.picked .chip')).toHaveCount(1); await find.fill(''); await expect(rows.first()).toHaveText(new RegExp(`${last.name}\\s*${last.count}`)); await expect(rows.first()).toHaveAttribute('aria-pressed', 'true')
  await find.fill('nothing like it'); await expect(part.getByText('Nothing found')).toBeVisible(); await noSideScroll(page)
  expect(Math.max(...sizes)).toBeLessThanOrEqual(20); expect(whole).toEqual([])
})

test('Enter in the search for filters adds what was named, and nothing that only stands first', async ({ page }) => {
  await open(page); await filters(page); const side = page.locator('#side'), find = side.getByLabel('Find a filter'), first = side.locator('.finds li .yes').first(), chip = side.locator('.picked .chip')
  await find.fill('studios'); await expect(first).toBeVisible(); await find.press('Enter'); await expect(first).toBeFocused(); await expect(chip).toHaveCount(0)
  await find.fill('boat'); await expect(first).toContainText('Boat'); await find.press('Enter'); await expect(chip).toHaveCount(1); await expect(first).toHaveAttribute('aria-pressed', 'true')
  // A second Enter doesn't take it away again.
  await find.press('Enter'); await expect(first).toBeFocused(); await expect(chip).toHaveCount(1)
})

test('filters that find nothing leave the parts in their place, and say that they are empty', async ({ page }) => {
  await page.addInitScript(() => { if (!sessionStorage.started) { sessionStorage.started = 'yes'; localStorage['alcova-open'] = '[]' } })
  await open(page); await filters(page); const side = page.locator('#side'), find = side.getByLabel('Find a filter'), part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: new RegExp('^\\s*' + name) }) })
  await expect(part('Folders')).toBeVisible(); await part('Video').locator('summary').click(); await side.getByLabel('Length from', { exact: true }).fill('900'); await side.getByLabel('Length from', { exact: true }).press('Tab'); await expect(side.locator('h2 .n')).toHaveText('0')
  await part('Studios').locator('summary').click(); await expect(part('Studios').getByText('Nothing among what is shown')).toBeVisible(); await expect(part('Folders')).toBeVisible()
  await find.fill('boat'); await expect(side.getByText('Nothing among what is shown fits that')).toBeVisible(); await noSideScroll(page)
})

test('a chip opens its control also when that is inside a closed part of a closed part', async ({ page }) => {
  await page.addInitScript(() => { if (!sessionStorage.started) { sessionStorage.started = 'yes'; localStorage['alcova-open'] = '[]' } })
  await open(page); await filters(page); const side = page.locator('#side'), age = side.getByLabel('Performer’s age from', { exact: true })
  const outer = side.locator('details').filter({ has: page.locator('summary', { hasText: /^\s*Performers/ }) }), inner = outer.locator('details').filter({ has: page.locator('summary', { hasText: 'With a performer who is…' }) })
  await outer.locator('summary').first().click(); await inner.locator('summary').click(); await age.fill('30'); await age.press('Tab'); await expect(side.locator('.picked .chip')).toHaveCount(1)
  await inner.locator('summary').click(); await outer.locator('summary').first().click(); await expect(age).toBeHidden()
  await side.locator('.picked .chip button').first().click(); await expect(age).toBeFocused(); await expect(age).toBeInViewport()
})

test('library health counts what may need work, and each check opens the list with it set', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: /^Menu/ }).click(); await page.locator('#menu').getByRole('link', { name: 'Library' }).click()
  await expect(page.locator('main h1:visible')).toHaveText('Library'); await page.getByRole('tab', { name: 'Health' }).click(); await expect(page).toHaveURL(/#\/health$/)
  const card = (name: string) => page.getByRole('button', { name: new RegExp(name) })
  await expect(card('No studio')).toBeVisible(); await noSideScroll(page)
  // Other clients change the library meanwhile, so the count is read from the card.
  const studio = (await card('No studio').locator('.hl-n').textContent())!
  await card('No studio').click()
  await expect(total(page)).toHaveText(studio); await expect(page.locator('#side')).toContainText('Missing: Studio')
  await page.goBack(); await expect(card('Not linked to a database')).toBeVisible()
  const linked = (await card('Not linked to a database').locator('.hl-n').textContent())!
  await card('Not linked to a database').click(); await expect(total(page)).toHaveText(linked)
})

test('files that can’t be read are listed under what is wrong with them, and can be tried again', async ({ page }) => {
  const file = (id: number, name: string, reason: string, more = {}) => ({ id, name, folder: 'new/deeper', library: 'Films', size: 5_000_000, reason, said: 'it is damaged, or not a video', tried_at: 1_700_000_000, trying: false, scene: null, ...more })
  let files = [file(1, 'half of it.mp4', 'cut_off'), file(2, 'nothing.mp4', 'empty', { size: 0 }), file(3, 'the other half with quite a long name that has to go on a second line somewhere.mp4', 'cut_off')], away = [{ library: 'Old disk', files: 2 }], stuck = true
  const asked: unknown[] = []
  await page.route('**/api/v1/files/unreadable', r => r.fulfill({ json: { total: files.length, files, away } }))
  await page.route('**/api/v1/files/unreadable/retry', async r => {
    if (stuck) { stuck = false; return r.fulfill({ status: 500, json: { error: { code: 'broken', message: 'Not just now' } } }) }
    const only = r.request().postDataJSON().files as number[] | undefined; asked.push(only ?? 'all'); files = only ? files.filter(f => !only.includes(f.id)) : files.map(f => ({ ...f, trying: true })); await r.fulfill({ status: 204 })
  })
  // Work that failed, as a plugin's does, says nothing about files.
  await page.route('**/api/v1/jobs', r => r.fulfill({ json: { running: [], waiting: [], failed: [], failed_total: 93, paused: false, recent: [] } }))
  await open(page); await page.goto('/#/settings/libraries')
  await expect(page.locator('#s-look')).toContainText('3 files can’t be read'); await page.locator('#s-look').getByRole('link', { name: 'See why' }).click()
  await expect(page).toHaveURL(/#\/health\/unreadable$/); await expect(page.locator('main h1:visible')).toHaveText('Files that can’t be read')
  const cut = page.getByRole('region', { name: 'Cut off' }), empty = page.getByRole('region', { name: 'Empty' })
  await expect(cut.getByRole('listitem')).toHaveCount(2); await expect(empty).toContainText('There is nothing in the file.'); await expect(empty).toContainText('Films / new / deeper'); await noSideScroll(page)
  await expect(page.getByText('A folder of Old disk can’t be reached')).toBeVisible()
  await expect(empty.getByText('it is damaged, or not a video')).toBeHidden(); await empty.getByText('Show the message').click(); await expect(empty.getByText('it is damaged, or not a video')).toBeVisible()
  await page.getByRole('button', { name: 'Try nothing.mp4 again' }).click(); await expect(page.getByRole('alert')).toHaveText('Not just now'); await expect(empty).toBeVisible()
  await page.getByRole('button', { name: 'Try nothing.mp4 again' }).click(); await expect(empty).toHaveCount(0); await expect(page.getByRole('alert')).toHaveCount(0)
  await page.getByRole('button', { name: 'Try all again' }).click(); await expect(page.getByText('Trying 2 files again.')).toBeVisible(); await expect(page.getByRole('button', { name: 'Try all again' })).toBeDisabled()
  expect(asked).toEqual([[2], 'all'])
  await page.getByRole('link', { name: 'Health', exact: true }).click(); await expect(page.getByRole('button', { name: /^2 Files that can’t be read/ })).toBeVisible()
  files = []; away = []; await page.getByRole('button', { name: /Files that can’t be read/ }).click(); await expect(page.getByText('Every file can be read.')).toBeVisible()
})

test('files that can’t be read go to the trash after another try, and those that stay say why', async ({ page }) => {
  const file = (id: number, name: string, reason: string) => ({ id, name, folder: '', library: 'Films', size: 5000, reason, said: 'no', tried_at: 1_700_000_000, trying: false, scene: null })
  const all = [file(1, 'half.mp4', 'cut_off'), file(2, 'mended.mp4', 'cut_off'), file(3, 'locked.mp4', 'not_allowed')]
  let gone: number[] = [], on = false, whole = false
  const asked: unknown[] = []
  await page.route('**/api/v1/files/unreadable', r => { const files = all.filter(f => !gone.includes(f.id) && !(whole && f.id === 2)); return r.fulfill({ json: { total: files.length, files, away: [] } }) })
  await page.route('**/api/v1/trash', r => r.fulfill({ json: { on, size: 5000 * gone.length, files: gone.map(id => ({ id, name: all[id - 1].name, path: '/made-up/' + all[id - 1].name, size: 5000, at: 1_700_000_000, scene: 7, title: 'Half a film', reason: 'cut_off', last: true })) } }))
  await page.route('**/api/v1/trash/unreadable', r => { const { files } = r.request().postDataJSON(); asked.push(files); whole = true; gone = files.filter((f: number) => f !== 2); return r.fulfill({ json: { files: gone, failed: files.includes(2) ? [{ file: 2, name: 'mended.mp4', why: 'it can be read after all, so it stays' }] : [] } }) })
  await page.route('**/api/v1/trash/restore', r => { const { files } = r.request().postDataJSON(); gone = []; return r.fulfill({ json: { files, failed: [] } }) })
  await open(page); await page.goto('/#/health/unreadable')
  const cut = page.getByRole('region', { name: 'Cut off' }), move = page.getByRole('button', { name: 'Move 2 to the trash' })
  await expect(cut.getByRole('listitem')).toHaveCount(2); await expect(page.getByText('Turn it on under')).toBeVisible(); await expect(move).toHaveCount(0)
  on = true; await page.reload(); await expect(move).toBeVisible(); await noSideScroll(page)
  // Nothing can be said about what is in it, so it isn't offered.
  await expect(page.getByRole('button', { name: 'Move locked.mp4 to the trash' })).toHaveCount(0)
  await move.click(); await page.getByRole('button', { name: 'Cancel' }).click(); expect(asked).toEqual([])
  await move.click(); await page.getByRole('button', { name: 'Move them' }).click()
  await expect(page.getByRole('alert')).toHaveText('“mended.mp4”: it can be read after all, so it stays.'); await expect(page.getByText('1 file moved to the trash')).toBeVisible(); await expect(cut).toHaveCount(0)
  expect(asked).toEqual([[1, 2]])
  await page.getByRole('button', { name: 'Undo' }).click(); await expect(cut.getByRole('listitem')).toHaveCount(1)
  await page.getByRole('button', { name: 'Move half.mp4 to the trash' }).click(); await expect(cut).toHaveCount(0); await expect(page.getByRole('alert')).toHaveCount(0)
  // The trash says what was wrong, and what is lost when it is emptied.
  await page.goto('/#/health/duplicates/trash'); const trash = page.getByRole('region', { name: 'Files in the trash' }); await expect(trash).toContainText('Cut off')
  await trash.getByRole('button', { name: 'Empty the trash' }).click(); await expect(trash).toContainText('1 scene has no other file.'); await noSideScroll(page)
  await trash.getByRole('button', { name: 'Cancel' }).click()
})

test('duplicates are shown side by side: the same file, those that look alike, and those of another length', async ({ page }) => {
  await open(page); await page.goto('/#/health'); await page.getByRole('button', { name: /Files there more than once/ }).click()
  await expect(page).toHaveURL(/health\/duplicates\/same$/); await expect(page.locator('main h1:visible')).toHaveText('Duplicates')
  const groups = page.locator('.dp-group'), kinds = page.getByRole('group', { name: 'Which duplicates' }), titles = (n: number) => groups.filter({ has: page.getByRole('link', { name: new RegExp(` ${n}$`) }) }).first()
  await expect(titles(141)).toContainText('2 files'); await expect(titles(141).getByRole('article')).toHaveCount(2); await expect(titles(141)).toContainText('142 '); await expect(page.getByRole('group', { name: 'How alike' })).toHaveCount(0); await noSideScroll(page)
  await kinds.getByRole('button', { name: /^Look alike/ }).click(); await expect(titles(143).getByRole('article')).toHaveCount(2); await expect(titles(143)).toContainText('48:04'); await expect(titles(143)).toContainText('H.264'); await expect(page.getByText(/qualities\. \d+ files .* can’t be compared this way/)).toBeVisible()
  // One bit differs: a small difference, neither the very same pictures nor a guess.
  await expect(titles(143).locator('.dp-sure')).toHaveText('Normal'); await expect(titles(143).locator('.dp-how-far')).toHaveText('Pictures 98 % alike · Same length')
  await page.getByRole('group', { name: 'How alike' }).getByRole('button', { name: 'Strict' }).click(); await expect(groups).toHaveCount(0); await expect(page.getByText('No two videos look alike.')).toBeVisible()
  await page.getByRole('button', { name: 'Loose' }).click(); await expect(page.getByText('Only the least certain ones.')).toBeVisible(); await expect(titles(143)).toHaveCount(0); await noSideScroll(page)
  await page.getByRole('button', { name: 'Normal' }).click(); await kinds.getByRole('button', { name: /^Cut or longer/ }).click(); await expect(titles(145).getByRole('article')).toHaveCount(2); await expect(titles(145).locator('.dp-how-far')).toHaveText(/^Pictures 98 % alike · 20 s shorter, next to the longest$|^Pictures 98 % alike · 0:20 shorter, next to the longest$/); await noSideScroll(page)
  // As long or not may be another video, so nothing is suggested there.
  await expect(titles(145)).not.toContainText('Keep this one'); await kinds.getByRole('button', { name: /^Look alike/ }).click()
  await expect(titles(143).locator('.keep')).toContainText('Keep this one'); await expect(titles(143).getByRole('article').filter({ has: page.locator('.keep') })).toContainText('143'); await expect(titles(143).locator('.keep')).toContainText('the highest resolution'); await noSideScroll(page)
  await kinds.getByRole('button', { name: /^Cut or longer/ }).click()
  await titles(145).getByRole('link', { name: / 146$/ }).first().click(); await expect(page.locator('.facts2 h1')).toHaveText(/ 146$/); await page.goBack(); await expect(titles(145)).toBeVisible()
  await page.getByRole('link', { name: 'Health', exact: true }).click(); await expect(page.locator('main h1:visible')).toHaveText('Library')
})

test('files that are no duplicates are left alone, and brought back', async ({ page }) => {
  // The others look at the same list meanwhile, so here the answers are made up.
  const calls: unknown[] = []; let left = false
  await page.route('**/api/v1/duplicates/leave', async r => { calls.push(r.request().postDataJSON()); left = (calls.at(-1) as { leave: boolean }).leave; await r.fulfill({ status: 204 }) })
  await page.route('**/api/v1/duplicates?*', async r => { const a = await r.fetch(), v = await a.json(); await r.fulfill({ response: a, json: left ? { ...v, alike: 0, left: 1, groups: [] } : { ...v, left: 0 } }) })
  await open(page); await page.goto('/#/health/duplicates/alike'); const group = page.locator('.dp-group').first(), alone = page.getByRole('button', { name: 'Not duplicates' }).first()
  await alone.click(); await expect(group).toHaveCount(0); await expect(page.getByRole('status').filter({ hasText: '2 files are left alone' })).toBeVisible(); await expect(page.getByText('1 pair is left alone.')).toBeVisible(); await noSideScroll(page)
  await page.getByRole('button', { name: 'Undo' }).click(); await expect(group).toBeVisible(); expect(calls).toEqual([{ files: [143, 144], leave: true }, { files: [143, 144], leave: false }])
  await alone.click(); await page.getByRole('button', { name: 'Bring it back' }).click(); await expect(group).toBeVisible(); expect(calls.at(-1)).toEqual({ leave: false })
})

test('duplicates become one scene, what is too many can go, and it is undone', async ({ page }) => {
  // The others look at the same scenes meanwhile, so here nothing is really merged. The server's own tests do that.
  let one = false; const calls: unknown[] = []
  await page.route('**/api/v1/scenes/merge', async r => { calls.push(r.request().postDataJSON()); one = true; await r.fulfill({ json: { run: 7 } }) })
  await page.route('**/api/v1/runs/7/undo', async r => { calls.push('undo'); one = false; await r.fulfill({ json: { scenes: 2 } }) })
  await page.route('**/api/v1/duplicates?*', async r => { const a = await r.fetch(), v = await a.json(); if (one) for (const g of v.groups) { g.into = null; g.scenes[0].files.push(...g.scenes.splice(1).flatMap((s: { files: unknown[] }) => s.files)) } await r.fulfill({ response: a, json: v }) })
  // With a size of its own: how large the made-up videos get depends on the ffmpeg that made them.
  await page.route('**/api/v1/duplicates/extra', async r => { const g = (await (await page.request.get('/api/v1/duplicates?kind=alike')).json()).groups[0]; await r.fulfill({ json: one ? { size: 5e8, files: [{ file: { ...g.scenes[1].files[0], size: 5e8 }, scene: 143, title: g.scenes[0].scene.title, path: '/videos/a/can go.mp4', keep: 'kept.mp4' }] } : { size: 0, files: [] } }) })
  await open(page); await page.goto('/#/health/duplicates/alike'); const group = page.locator('.dp-group').first(), kinds = page.getByRole('group', { name: 'Which duplicates' })
  await expect(group).toContainText('stays. It gets the tags, performers, moments, plays and files of the other'); await group.getByRole('button', { name: 'Make one scene' }).click()
  await expect(page.getByRole('status').filter({ hasText: '2 scenes are one now' })).toBeVisible(); await expect(group.getByRole('article')).toHaveCount(1); await expect(kinds.getByRole('button', { name: /^Can go/ })).toHaveText('Can go1'); await noSideScroll(page)
  await expect(group).toContainText('The other file takes up 500 MB'); await group.getByRole('button', { name: 'See what can go' }).click(); await expect(page.getByText('/videos/a/can go.mp4')).toBeVisible(); await expect(page.getByText('Keep kept.mp4')).toBeVisible(); await noSideScroll(page)
  expect(decodeURIComponent((await page.getByRole('link', { name: 'Save the list' }).getAttribute('href'))!.split(',')[1])).toBe('/videos/a/can go.mp4\n')
  await page.getByRole('button', { name: 'Undo' }).click(); await expect(page.getByText('Nothing can go yet.')).toBeVisible(); expect(calls).toEqual([{ into: 144, scenes: [143], play: 143 }, 'undo'])
  await kinds.getByRole('button', { name: /^Look alike/ }).click(); await expect(group.getByRole('article')).toHaveCount(2)
})

test('two performers who are one are made one, or left alone, and it is undone', async ({ page }) => {
  // The others look at the same performers meanwhile, so here nothing is really merged. The server's own tests do that.
  let gone = false, left = 0; const calls: unknown[] = []
  await page.route('**/api/v1/performers/doubles?*', async r => {
    const { items } = await (await page.request.get('/api/v1/performers?limit=4&sort=name')).json() as { items: { id: number; picture: string | null }[] }
    const one = (i: number, more: object) => ({ id: items[i].id, picture: items[i].picture, birthdate: '1990-05-10', aliases: [], scenes: 3, services: [], ...more })
    const pairs = [
      { why: 'birthday', into: items[0].id, together: 2, people: [one(0, { name: 'Ada Example', scenes: 12, aliases: ['A. Example', 'Ada', 'Adele', 'Addie', 'Birdie'], services: [{ name: 'One Box', page: 'https://box.example/performers/1' }] }), one(1, { name: 'Ada Example', scenes: 1 })] },
      { why: 'name', into: items[2].id, together: 0, people: [one(2, { name: 'Nora Example-With-A-Long-Name' }), one(3, { name: 'Nora Example-With-A-Long-Name', birthdate: null, services: [{ name: 'Two Box', page: null }] })] },
    ].filter((_, i) => !(gone && i === 0) && i >= left)
    await r.fulfill({ json: { pairs: r.request().url().includes('limit=0') ? [] : pairs, total: pairs.length, left } })
  })
  await page.route('**/api/v1/performers/merge', async r => { calls.push(r.request().postDataJSON()); gone = true; await r.fulfill({ json: { run: 7 } }) })
  await page.route('**/api/v1/runs/7/undo', async r => { calls.push('undo'); gone = false; await r.fulfill({ json: { scenes: 0 } }) })
  await page.route('**/api/v1/performers/doubles/leave', async r => { const b = r.request().postDataJSON(); calls.push(b); left = b.leave ? 1 : 0; await r.fulfill({ status: 204 }) })
  await open(page); await page.goto('/#/health'); await page.getByRole('button', { name: /Performers there twice/ }).click(); await expect(page).toHaveURL(/health\/duplicates\/performers$/)
  const of = page.getByRole('group', { name: 'Duplicates of what' }), pairs = page.locator('.du-pair'), first = pairs.first(), said = page.locator('.du-said'), stays = first.locator('.stays')
  await expect(pairs).toHaveCount(2); await expect(of.getByRole('button', { name: /^Performers/ })).toHaveText('Performers2'); await expect(first).toContainText('The same name and birthday'); await expect(first).toContainText('together in 2 scenes'); await expect(first).toContainText('Also A. Example, Ada, Adele, Addie and 1 more'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/doubles-${test.info().project.name}.png`, fullPage: true })
  // The suggestion is only that: the other one can stay instead.
  await expect(stays).toContainText('12 scenes'); await first.getByRole('button', { name: 'Keep this one' }).click(); await expect(stays).toHaveCount(1); await expect(stays).toContainText('1 scene')
  const [x, y] = (await (await page.request.get('/api/v1/performers?limit=4&sort=name')).json()).items.map((p: { id: number }) => p.id)
  await first.getByRole('button', { name: 'Make one performer' }).click(); await expect(said).toContainText('“Ada Example” is one performer now'); await expect(pairs).toHaveCount(1); await expect(first).toContainText('Birthday not known'); await noSideScroll(page)
  await said.getByRole('button', { name: 'Undo' }).click(); await expect(pairs).toHaveCount(2); await expect(said).toHaveCount(0); expect(calls).toEqual([{ into: y, performers: [x] }, 'undo'])
  await first.getByRole('button', { name: 'Not the same person' }).click(); await expect(said).toContainText('stay two performers'); await expect(pairs).toHaveCount(1); expect(calls.at(-1)).toEqual({ performers: [x, y], leave: true })
  await page.getByRole('button', { name: 'Show it again' }).click(); await expect(pairs).toHaveCount(2); expect(calls.at(-1)).toEqual({ leave: false })
  await of.getByRole('button', { name: 'Videos' }).click(); await expect(page).toHaveURL(/duplicates\/same$/); await expect(page.getByRole('group', { name: 'Which duplicates' })).toBeVisible(); await expect(pairs).toHaveCount(0); await noSideScroll(page)
})

test('a file that one scene has too many goes to the trash from where the scenes were merged', async ({ page }) => {
  const sent: unknown[] = []; let one = false, bin = false
  await page.route('**/api/v1/scenes/merge', async r => { one = true; await r.fulfill({ json: { run: 7 } }) })
  await page.route('**/api/v1/duplicates?*', async r => { const a = await r.fetch(), v = await a.json(); if (one) for (const g of v.groups) { g.into = null; g.scenes[0].files.push(...g.scenes.splice(1).flatMap((s: { files: unknown[] }) => s.files)) } if (bin) v.groups.shift(); await r.fulfill({ response: a, json: v }) })
  await page.route('**/api/v1/duplicates/extra', async r => { const g = (await (await page.request.get('/api/v1/duplicates?kind=alike')).json()).groups[0]; await r.fulfill({ json: one && !bin ? { size: 5e8, files: [{ file: { ...g.scenes[1].files[0], size: 5e8 }, scene: 143, title: 'Two of it', path: null, keep: 'kept.mp4' }] } : { size: 0, files: [] } }) })
  await page.route('**/api/v1/trash', async r => {
    if (r.request().method() === 'POST') { sent.push(r.request().postDataJSON().files); bin = true; return r.fulfill({ json: { files: r.request().postDataJSON().files, failed: [] } }) }
    await r.fulfill({ json: { on: true, size: bin ? 5e8 : 0, files: bin ? [{ id: 77, name: 'too many.mp4', path: '/videos/a/too many.mp4', size: 5e8, at: Date.now() / 1000 - 60, scene: 143, title: 'Two of it' }] : [] } })
  })
  const spare = (await (await page.request.get('/api/v1/duplicates?kind=alike')).json()).groups[0].scenes[1].files[0].id
  await open(page); await page.goto('/#/health/duplicates/alike'); const group = page.locator('.dp-group').first(), said = page.locator('.dp-said'), move = group.getByRole('button', { name: 'Move the other file to the trash' })
  await expect(group.getByRole('button', { name: 'Make one scene' })).toBeVisible(); await expect(move).toHaveCount(0)
  await group.getByRole('button', { name: 'Make one scene' }).click(); await expect(move).toBeVisible(); await noSideScroll(page); await move.click()
  await expect(said).toContainText('1 file moved to the trash. It takes up space until you empty it.'); expect(sent).toEqual([[spare]]); await noSideScroll(page)
  await said.getByRole('button', { name: 'See the trash' }).click(); await expect(page.getByText('/videos/a/too many.mp4')).toBeVisible(); await expect(said.getByRole('button', { name: 'See the trash' })).toHaveCount(0)
})

test('files that can go are moved to the trash, put back, and deleted only when it is emptied', async ({ page }) => {
  const sent: unknown[] = []; let bin = false, on = false
  const g = async () => (await (await page.request.get('/api/v1/duplicates?kind=alike')).json()).groups[0]
  await page.route('**/api/v1/duplicates/extra', async r => { const x = await g(); await r.fulfill({ json: bin ? { size: 0, files: [] } : { size: 5e8, files: [{ file: { ...x.scenes[1].files[0], id: 77, name: 'can go.mp4' }, scene: 143, title: 'Two of it', path: '/videos/a/can go.mp4', keep: 'kept.mp4' }] } }) })
  await page.route('**/api/v1/trash', async r => {
    if (r.request().method() === 'POST') { sent.push(['move', r.request().postDataJSON().files]); bin = true; return r.fulfill({ json: { files: [77], failed: [] } }) }
    await r.fulfill({ json: { on, size: bin ? 5e8 : 0, files: bin ? [{ id: 77, name: 'can go.mp4', path: '/videos/a/can go.mp4', size: 5e8, at: Date.now() / 1000 - 60, scene: 143, title: 'Two of it' }] : [] } })
  })
  let stuck = true
  await page.route('**/api/v1/trash/restore', async r => { sent.push(['back', r.request().postDataJSON().files]); bin = false; await r.fulfill({ json: { files: [77], failed: [] } }) })
  await page.route('**/api/v1/trash/empty', async r => { sent.push(['empty', r.request().postDataJSON().files]); if (stuck) { stuck = false; return r.fulfill({ json: { files: [], failed: [{ file: 77, name: 'can go.mp4', why: 'the file that was kept instead isn’t there any more' }] } }) } bin = false; await r.fulfill({ json: { files: [77], failed: [] } }) })
  // Off, there is only the way to turn it on.
  await open(page); await page.goto('/#/health/duplicates/extra'); const kinds = page.getByRole('group', { name: 'Which duplicates' }), all = page.getByRole('button', { name: 'Move it to the trash' })
  await expect(page.getByText('Alcova can move them to a trash folder for you')).toBeVisible(); await expect(all).toHaveCount(0); await expect(kinds.getByRole('button', { name: /^Trash/ })).toHaveCount(0)
  // On, one press moves it and one brings it back.
  on = true; await page.reload(); await all.click(); await expect(page.getByRole('status').filter({ hasText: '1 file moved to the trash' })).toBeVisible(); await expect(kinds.getByRole('button', { name: /^Trash/ })).toHaveText('Trash1')
  await page.getByRole('button', { name: 'Undo' }).click(); await page.getByRole('button', { name: 'Move can go.mp4 to the trash' }).click(); await noSideScroll(page)
  await kinds.getByRole('button', { name: /^Trash/ }).click(); await expect(page.getByText('/videos/a/can go.mp4')).toBeVisible(); await noSideScroll(page)
  // Emptying asks first, and says what stayed.
  await page.getByRole('button', { name: 'Empty the trash…' }).click(); await expect(page.getByText('This can’t be undone')).toBeVisible(); await page.getByRole('button', { name: 'Cancel' }).click(); expect(sent).toEqual([['move', [77]], ['back', [77]], ['move', [77]]])
  const empty = async () => { await page.getByRole('button', { name: 'Empty the trash…' }).click(); await page.getByRole('button', { name: 'Delete 1 file for good' }).click() }
  await empty(); await expect(page.getByRole('alert')).toContainText('“can go.mp4”: the file that was kept instead isn’t there any more.'); await empty(); await expect(page.getByText('The trash is empty.')).toBeVisible(); await expect(page.getByRole('button', { name: 'Undo' })).toHaveCount(0)
})

test('the trash folder is off until it is turned on in the settings', async ({ page }) => {
  // The server is shared by all of these tests, so the switch is only pretended.
  let trash = false; const sent: unknown[] = []
  await page.route('**/api/v1/settings', async r => { if (r.request().method() === 'PATCH') { sent.push(r.request().postDataJSON()); trash = r.request().postDataJSON().trash } const a = await r.fetch({ method: 'GET', postData: undefined }); await r.fulfill({ response: a, json: { ...await a.json(), trash } }) })
  await open(page); await page.goto('/#/settings/libraries/trash'); const flip = page.getByRole('switch', { name: 'Trash folder' })
  await expect(flip).toHaveAttribute('aria-checked', 'false'); await flip.click(); await expect(flip).toHaveAttribute('aria-checked', 'true'); await noSideScroll(page); await flip.click(); await expect(flip).toHaveAttribute('aria-checked', 'false')
  expect(sent).toEqual([{ trash: true }, { trash: false }])
})

test('the search in the bar looks through the list on the page, and each keeps its own words', async ({ page }) => {
  await open(page); const box = page.locator('#q'), n = page.locator('#main .head h1 .n:visible')
  await page.goto('/#/performers'); await expect(page.locator('.person').first()).toBeVisible(); await expect(page.locator('#main input[type=search]:visible')).toHaveCount(0)
  await page.evaluate(() => scrollTo(0, 300)); await page.keyboard.press('/'); await expect(box).toBeFocused()
  await expect(box).toHaveAttribute('placeholder', 'Find a performer'); await box.fill('birch'); await expect(page.locator('.person')).toHaveCount(1); await expect(page).toHaveURL(/#\/performers$/)
  expect(await page.evaluate(() => scrollY)).toBe(0); await noSideScroll(page)
  await page.goto('/#/tags'); await expect(box).toHaveValue(''); await expect(box).toHaveAttribute('placeholder', 'Find a tag'); await box.fill('seaside'); await expect(n).toHaveText('1'); await noSideScroll(page)
  await page.goto('/#/studios'); await expect(box).toHaveValue(''); await expect(box).toHaveAttribute('placeholder', 'Find a studio'); await box.fill('no such studio'); await expect(page.getByText('No studio has that in its name.')).toBeVisible(); await noSideScroll(page)
  await page.goto('/#/performers'); await expect(box).toHaveValue('birch')
  // Someone's own page has no list to search: there it finds scenes, as before.
  await page.locator('.person').click(); await expect(page.locator('.id h1')).toBeVisible(); await expect(box).toHaveValue(''); await expect(box).toHaveAttribute('placeholder', 'Search scenes')
  await box.fill('garden'); await expect(page).toHaveURL(/#\/scenes$/); await expect(box).toHaveValue('garden')
})

test('searching everything finds other names too, and Back closes it', async ({ page }) => {
  await open(page)
  const find = () => (phone(page) ? page.locator('#dock').getByRole('button', { name: 'Search' }) : page.locator('#all')).click()
  await find(); await page.locator('#fq').fill('seaside')
  await expect(page.locator('#found')).toContainText('also Seaside')
  await page.goBack()
  await expect(page.locator('#find')).toHaveCount(0)
  await find(); await page.locator('#fq').fill('birch')
  await page.locator('#found .fp').getByText('Ada Birch').click()
  await expect(page.locator('.id h1')).toHaveText('Ada Birch'); await expect(page.locator('.hero ~ .head .n')).toHaveText('30')
  await expect(page.locator('#find')).toHaveCount(0)
})

test('searching everything finds settings too, last, and also when the library can’t be searched', async ({ page }) => {
  await open(page)
  const find = () => (phone(page) ? page.locator('#dock').getByRole('button', { name: 'Search' }) : page.locator('#all')).click()
  const sets = page.locator('#found .fsets a'), power = page.locator('#s-power [aria-pressed=true]')
  await find(); await page.locator('#fq').fill('cpu'); await expect(sets).toHaveCount(1); await expect(sets).toContainText('How hard may the server work?'); await expect(sets).toContainText('Background work'); await expect(page.locator('#found :is(.hint,.every)')).toHaveCount(0)
  await page.locator('#fq').press('Enter')
  await expect(page).toHaveURL(/#\/settings\/work\/power$/); await expect(page.locator('#find')).toHaveCount(0); await expect(power).toBeFocused()
  // The setting that is open already is shown again.
  await page.evaluate(() => { (document.activeElement as HTMLElement).blur(); scrollTo(0, 0) })
  await find(); await page.locator('#fq').fill('cpu'); await sets.click(); await expect(page.locator('#find')).toHaveCount(0); await expect(power).toBeFocused(); await expect(power).toBeInViewport()
  await page.goto('/#/scenes'); await expect(page.locator('#main .card').first()).toBeVisible()
  await find(); await page.locator('#fq').fill('password'); await expect(sets.first()).toContainText('Password'); await page.locator('#fq').fill('s'); await expect(sets).toHaveCount(0)
  await page.locator('#fq').fill('scenes'); await expect(sets).toHaveCount(4); await expect(page.locator('#found section').last()).toHaveClass(/fsets/)
  // All of them are listed in Settings, with the same words in the bar.
  const every = page.locator('#found .fsets .every'), n = +(await every.textContent())!.replace(/\D/g, ''); expect(n).toBeGreaterThan(4)
  await every.click(); await expect(page).toHaveURL(/#\/settings$/); await expect(page.getByLabel('Find a setting')).toHaveValue('scenes'); await expect(page.locator('.snav .hits a')).toHaveCount(n); await noSideScroll(page)
  await page.goBack(); await expect(page).toHaveURL(/#\/scenes$/); await expect(page.getByLabel('Search scenes')).toHaveValue('')
  await page.route('**/api/v1/search*', r => r.abort()); await find()
  await page.locator('#fq').fill('dark'); await expect(page.locator('.saving')).toContainText('Alcova doesn’t answer right now'); await expect(sets.first()).toContainText('Colours')
  // SFW mode covers what is in the library, not the settings.
  await page.evaluate(() => { document.documentElement.dataset.sfw = 'blur'; document.documentElement.dataset.words = '' }); await expect(page.locator('#found .fsets')).toHaveCSS('filter', 'none')
})

test('searching goes on by itself once the server is back', async ({ page }) => {
  await open(page); let missed = 0, back = false
  await page.route('**/api/v1/search*', r => back ? r.continue() : (missed++, r.fulfill({ status: 502, body: '' })))
  await (phone(page) ? page.locator('#dock').getByRole('button', { name: 'Search' }) : page.locator('#all')).click()
  await page.locator('#fq').fill('birch'); const found = page.locator('#found')
  await expect(page.locator('.saving')).toContainText('Alcova doesn’t answer right now. Trying again…'); expect(missed).toBeGreaterThan(1); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/away-${test.info().project.name}.png` })
  back = true; await expect(found.locator('.fp').getByText('Ada Birch')).toBeVisible(); await expect(page.locator('.saving')).toBeHidden()
  // What the server itself refuses is said at once, and not asked again.
  await page.unroute('**/api/v1/search*'); let asked = 0; await page.route('**/api/v1/search*', r => (asked++, r.fulfill({ status: 400, json: { error: { code: 'invalid', message: 'Not like that' } } })))
  await page.locator('#fq').fill('ada'); await expect(found).toContainText("Couldn't search: Not like that"); await page.waitForTimeout(1200); expect(asked).toBe(1)
})

test('every page goes on by itself once the server is back', async ({ page }) => {
  test.slow() // it waits for each page on purpose
  await open(page); let back = false
  await page.route('**/api/v1/**', r => back ? r.continue() : r.fulfill({ status: 502, body: '' }))
  const says = page.locator('.saving')
  for (const [at, there] of [['performers', 'Ada Birch'], ['tags', 'Beach'], ['studios', null], ['moments', null], ['health', null], ['settings/plugins', null]] as const) {
    back = false; await page.evaluate(x => { location.hash = '#/' + x }, at); await expect(says, at).toContainText('Alcova doesn’t answer right now. Trying again…', { timeout: 15_000 }); await expect(page.locator('#main'), at).not.toContainText(/502|can't be reached/)
    back = true; await expect(says, at).toBeHidden({ timeout: 9000 }); await expect(page.locator('#main'), at).not.toContainText(/502|can't be reached/)
    if (there) await expect(page.locator('#main').getByText(there).filter({ visible: true }).first()).toBeVisible()
  }
  await noSideScroll(page); back = false
  // A page opened while it is away comes by itself too.
  await page.reload(); await expect(page.getByRole('heading', { name: 'No connection' })).toBeVisible(); back = true; await expect(page.locator('#main h1').filter({ visible: true }).first()).toBeVisible({ timeout: 9000 }); await expect(page.getByRole('heading', { name: 'No connection' })).toHaveCount(0)
})

test('a scene plays, or says why not; Back returns to the same place', async ({ page }) => {
  await open(page)
  await page.evaluate(() => scrollTo(0, 900)); await page.waitForTimeout(200)
  // Cards get their real height as they come near, which can still move the page a little: what counts is where it was left.
  await page.evaluate(() => addEventListener('click', () => { document.body.dataset.left = String(scrollY) }, { capture: true, once: true }))
  const id = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>('.card')].find(c => c.getBoundingClientRect().top > 120 && ![1, 2, 3, 5].includes(+c.dataset.id!))!.dataset.id)
  await page.locator(`.card[data-id="${id}"] .cover`).click()
  await expect(page.locator('.facts2 h1')).toBeVisible()
  await noSideScroll(page)
  const plays = await page.evaluate(() => !!document.createElement('video').canPlayType('video/mp4; codecs="avc1.640033,mp4a.40.2"'))
  // The browsers that test tools bring along can't all play H.264. Then it has to say so, and not just stay black.
  if (plays) {
    const v = page.locator('.player video')
    await v.evaluate((video: HTMLVideoElement) => { video.muted = true })
    await page.getByRole('button', { name: 'Play', exact: true }).click()
    await expect.poll(() => v.evaluate((video: HTMLVideoElement) => video.currentTime), { timeout: 15_000 }).toBeGreaterThan(0.5)
  } else await expect(page.locator('.player .oops')).toContainText("Couldn't play this", { timeout: 15_000 })
  await page.goBack()
  await expect(page.locator('.facts2')).toHaveCount(0)
  const y = await page.evaluate(() => +document.body.dataset.left!); expect(y).toBeGreaterThan(300)
  await expect.poll(() => page.evaluate(y => Math.abs(scrollY - y), y)).toBeLessThan(5)
})

test('a quick moment is saved once at the time it was asked for, or goes to the whole editor, or is forgotten', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4'); const video = page.locator('.player video'); await expect(video).toBeAttached()
  // Not every test browser plays the video, so where it is and whether it plays is played here.
  await video.evaluate((v: HTMLVideoElement) => {
    let paused = false, at = 12.34; const w = window as unknown as { move: (t: number) => void }; w.move = t => (at = t)
    Object.defineProperties(v, { paused: { get: () => paused, configurable: true }, currentTime: { get: () => at, set: (t: number) => { at = t }, configurable: true } })
    v.play = async () => { paused = false; v.dispatchEvent(new Event('play')) }; v.pause = () => { paused = true; v.dispatchEvent(new Event('pause')) }
  })
  const sent: Record<string, unknown>[] = []; let fail = true, answer = () => {}; const asked = new Promise<void>(ok => (answer = ok))
  await page.route('**/api/v1/moments', async r => { if (r.request().method() !== 'POST') return r.fallback(); sent.push(r.request().postDataJSON()); await asked; if (fail) await r.abort(); else await r.fulfill({ status: 201, json: { moment: {}, saved: {} } }) })
  const d = page.getByRole('dialog', { name: 'Quick moment' }), tag = d.getByLabel('Tag', { exact: true }), playing = () => video.evaluate((v: HTMLVideoElement) => !v.paused), add = () => page.locator('.player').getByRole('button', { name: 'Add a moment (a)' }).click()
  // Cancel saves nothing, and the video goes on.
  await page.locator('.player').dispatchEvent('pointermove', { pointerType: 'mouse' }); await add(); await expect(d).toContainText('Moment at 0:12.3'); await expect(tag).toBeFocused(); expect(await playing()).toBe(false); await noSideScroll(page)
  await tag.fill('boa'); await tag.press('Escape'); await expect(d).toHaveCount(0); expect(await playing()).toBe(true); await expect(page).toHaveURL(/#\/scene\/4$/); expect(sent).toEqual([])
  // By key. Without a tag nothing is saved either.
  await page.evaluate(() => (document.activeElement as HTMLElement)?.blur()); await page.keyboard.press('a'); await expect(tag).toBeFocused(); await tag.press('Enter'); await expect(d.getByRole('alert')).toHaveText('Type a tag first')
  await tag.fill('zzz'); await tag.press('Enter'); await expect(d.getByRole('alert')).toHaveText('No tag has that name'); expect(sent).toEqual([])
  // The time is the one it was asked at, also when saving fails first and is tried again.
  await page.evaluate(() => (window as unknown as { move: (t: number) => void }).move(80)); await tag.fill('b'); await expect(d.getByRole('option').first()).toHaveAttribute('aria-selected', 'true')
  await tag.press('ArrowDown'); await expect(d.getByRole('option').nth(1)).toHaveAttribute('aria-selected', 'true'); const second = await d.getByRole('option').nth(1).textContent()
  await tag.press('Enter'); await tag.press('Enter'); await expect.poll(() => sent.length).toBe(1); answer(); await expect(d.getByRole('alert')).toContainText("It isn't saved"); expect(sent).toHaveLength(1); expect(await playing()).toBe(false)
  fail = false; await d.getByRole('button', { name: 'Try again' }).click(); await expect(d).toHaveCount(0); expect(sent).toHaveLength(2); expect(sent[1]).toEqual(sent[0]); expect(sent[1]).toMatchObject({ scene: 4, seconds: 12.3, end: null }); expect(await playing()).toBe(true)
  const tags = ((await (await page.request.get('/api/v1/tags')).json()) as { tags: { id: number; name: string }[] }).tags; expect(sent[1].tags).toEqual([tags.find(t => t.name === second)!.id])
  // Shift and Enter takes the time and the tag to the whole editor, and saves nothing by itself.
  await page.evaluate(() => { (window as unknown as { move: (t: number) => void }).move(33.3); (document.activeElement as HTMLElement)?.blur() }); await page.keyboard.press('a'); await tag.fill('picnic'); await tag.press('Shift+Enter')
  const whole = page.getByRole('dialog', { name: 'Add a moment' }); await expect(d).toHaveCount(0); await expect(whole.getByLabel('Start, time')).toHaveValue('0:33.3'); await expect(whole.locator('.ec')).toHaveText(['Picnic']); expect(sent).toHaveLength(2)
  await whole.getByRole('button', { name: 'Cancel' }).click(); await expect(whole).toHaveCount(0); expect(sent).toHaveLength(2)
})

test('a timed scene opens paused and leaving sends no play report', async ({ page }, info) => {
  await page.addInitScript(() => {
    const play = HTMLMediaElement.prototype.play
    HTMLMediaElement.prototype.play = function () {
      if (this.matches('.player video')) this.dataset.playRequested = 'true'
      return play.call(this)
    }
  })
  await open(page)
  const id = 21 + ['desktop-chromium', 'desktop-firefox', 'android-phone', 'iphone', 'tablet', 'tv'].indexOf(info.project.name)
  const reports: unknown[] = []
  page.on('request', r => { if (r.method() === 'POST' && r.url().endsWith('/me/plays')) reports.push(r.postDataJSON()) })

  // Leave while the playback plan is still pending, before the video can load metadata.
  let release!: () => void
  const pending = new Promise<void>(resolve => { release = resolve })
  await page.route(`**/scenes/${id}/playback`, async route => { await pending; await route.continue() }, { times: 1 })
  const plan = page.waitForRequest(`**/scenes/${id}/playback`)
  await page.goto(`/#/scene/${id}/12`)
  await plan
  const play = page.getByRole('button', { name: 'Play', exact: true }), video = page.locator('.player video')
  await expect(play).toBeVisible()
  await page.goto('/#/scenes')
  await expect(video).toHaveCount(0)
  release()

  await page.goto(`/#/scene/${id}/12`)
  const h264 = await video.evaluate((v: HTMLVideoElement) => !!v.canPlayType('video/mp4; codecs="avc1.640033,mp4a.40.2"'))
  if (h264) {
    await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeCloseTo(12)
    await expect(video).toHaveJSProperty('paused', true)
    await expect(play).toBeVisible()
  }
  expect(await video.getAttribute('data-play-requested')).toBeNull()
  await page.goto('/#/scenes')
  await expect(video).toHaveCount(0)
  expect(reports).toEqual([])

  if (!h264) return
  await page.goto(`/#/scene/${id}/12`)
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeCloseTo(12)
  await play.click()
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(13.5)
  const report = page.waitForResponse(r => r.request().method() === 'POST' && r.url().endsWith('/me/plays'))
  await page.goto('/#/scenes')
  const sent = await report
  expect(sent.ok()).toBe(true)
  const played = sent.request().postDataJSON()
  expect(played).toMatchObject({ scene: id, started: true })
  expect(played.position).toBeGreaterThan(13.5)
  const scene = await page.request.get(`/api/v1/scenes/${id}`)
  expect((await scene.json()).my.resume_at).toBeCloseTo(played.position)
})

test('scene autoplay is remembered and a denied attempt leaves Play usable', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/playback')
  const setting = page.getByRole('switch', { name: 'Play scenes automatically' })
  await expect(setting).toHaveAttribute('aria-checked', 'false')
  await setting.click()
  await page.reload()
  await expect(setting).toHaveAttribute('aria-checked', 'true')

  const h264 = await page.evaluate(() => !!document.createElement('video').canPlayType('video/mp4; codecs="avc1.640033,mp4a.40.2"'))
  if (!h264) return
  await page.goto('/#/settings/sfw')
  await page.getByRole('switch', { name: 'SFW mode', exact: true }).click()
  await page.goto('/#/scene/6')
  const video = page.locator('.player video')
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(0.5)
  await expect(video).toHaveJSProperty('muted', true)
  expect(await video.evaluate(v => getComputedStyle(v).filter)).toContain('blur')

  await page.addInitScript(() => {
    const play = HTMLMediaElement.prototype.play
    HTMLMediaElement.prototype.play = function () {
      if (this.matches('.player video') && !this.dataset.denied) {
        this.dataset.denied = 'true'
        return Promise.reject(new DOMException('Autoplay denied', 'NotAllowedError'))
      }
      return play.call(this)
    }
  })
  await page.reload()
  await expect(video).toHaveAttribute('data-denied', 'true')
  await expect(video).toHaveJSProperty('paused', true)
  await page.getByRole('button', { name: 'Play', exact: true }).click()
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(0.5)
})

test('a favourite shows at once, a slow server is waited for, and one that says no is told', async ({ page }) => {
  await open(page); await page.locator('#main .card a.cover, #main .card .cover').first().click()
  const heart = page.getByRole('button', { name: 'Favourite', exact: true }), note = page.locator('.saving'); await expect(heart).toBeVisible()
  const was = await heart.getAttribute('aria-pressed'), other = String(was !== 'true'); let let_go = () => {}
  await page.route('**/api/v1/me/favorites/**', async r => { await new Promise<void>(done => (let_go = done)); await r.fulfill({ status: 204 }) })
  await heart.click(); await expect(heart).toHaveAttribute('aria-pressed', other); await expect(note).toHaveText('Saving…')
  let_go(); await expect(note).toBeHidden(); await expect(heart).toHaveAttribute('aria-pressed', other)
  await page.unroute('**/api/v1/me/favorites/**'); await page.route('**/api/v1/me/favorites/**', r => r.fulfill({ status: 409, json: { error: { code: 'no', message: 'Made-up reason', field: null } } }))
  await heart.click(); await expect(note).toContainText('Your favourite couldn’t be saved. Made-up reason'); await expect(heart).toHaveAttribute('aria-pressed', other)
  await note.getByRole('button', { name: 'Close' }).click(); await expect(note).toBeHidden()
})

test('ratings and favourites are kept', async ({ page }, info) => {
  const id = 40 + info.parallelIndex
  await open(page, '/'); await page.goto(`/#/scene/${id}`)
  const rating = page.getByRole('slider', { name: 'My rating' }), heart = page.getByRole('button', { name: 'Favourite', exact: true })
  // A rating can be typed to a tenth.
  if ((await rating.inputValue()) !== '73') {
    await page.locator('.rate .score').click(); const f = page.getByRole('textbox', { name: 'My rating out of 10' }); await f.fill('7.3')
    await Promise.all([page.waitForResponse(r => r.url().includes('/me/ratings')), f.press('Enter')])
  }
  if ((await heart.getAttribute('aria-pressed')) === 'false') await Promise.all([page.waitForResponse(r => r.url().includes('/me/favorites')), heart.click()])
  await page.reload()
  await expect(rating).toHaveValue('73'); await expect(page.locator('.rate .score')).toHaveText('7.3/10'); await expect(heart).toHaveAttribute('aria-pressed', 'true')
})

test('a file that is gone is said so', async ({ page }) => {
  await open(page); await page.goto('/#/scene/5')
  await expect(page.locator('.player .oops')).toContainText(/isn't there|missing/, { timeout: 15_000 })
})

test('a quick look at the missing scenes ends when leaving it', async ({ page }) => {
  await open(page)
  await page.evaluate(() => { const v = JSON.parse(sessionStorage['alcova.scenes'] ?? 'null') ?? { sets: [{ chips: [], r: {}, any: {} }], cur: 0, seed: 7 }; sessionStorage['alcova.scenes'] = JSON.stringify({ ...v, q: 'golden', sort: 'title' }) })
  await page.reload()
  const sort = page.locator('.sel select').first()
  await expect(sort).toHaveValue('title'); await expect(total(page)).toHaveText(/^\d{1,2}$/)
  const mine = await total(page).textContent()
  await page.goto('/#/settings/libraries')
  await page.getByRole('button', { name: 'Show them' }).click()
  await expect(total(page)).toHaveText('1'); await expect(sort).toHaveValue('created_at')
  // Still the same look after a reload, and after opening a scene.
  await page.reload(); await expect(sort).toHaveValue('created_at')
  await page.goto('/#/scene/1'); await page.goto('/#/scenes'); await expect(sort).toHaveValue('created_at')
  await page.goto('/#/settings/libraries'); await expect(page.getByRole('button', { name: 'Show them' })).toBeVisible()
  await noSideScroll(page)
  await page.goto('/#/scenes')
  await expect(sort).toHaveValue('title'); await expect(total(page)).toHaveText(mine!)
})

test('SFW mode covers pictures and words', async ({ page }) => {
  await open(page)
  const blur = (s: string) => page.locator(s).first().evaluate(e => getComputedStyle(e).filter)
  expect(await blur('.card .pic img')).toBe('none')
  if (phone(page)) { await page.locator('#dock').getByRole('button', { name: 'Menu' }).click(); await page.locator('#menu .sfwb').click() } else await page.locator('#bar .sfwb').click()
  await expect.poll(() => blur('.card .pic img')).toContain('blur')
  expect(await blur('.card .text')).toContain('blur')
  await page.reload(); await expect(page.locator('.card').first()).toBeVisible()
  expect(await blur('.card .pic img')).toContain('blur')
})

test('a folder on the server can be found and chosen', async ({ page }) => {
  await open(page); await page.goto('/#/settings/libraries')
  await expect(page.locator('.library')).toContainText('150 scenes')
  const path = (await page.locator('.library .path').first().textContent())!, above = path.slice(0, path.lastIndexOf('/'))
  // The first answer comes late, after something was typed and opened: it may not take its place.
  let late: Promise<void> | undefined
  await page.route(/folders\?path=$/, route => (late = new Promise(done => setTimeout(() => route.continue().then(done), 1500))))
  await page.getByRole('button', { name: 'Add folder' }).click()
  await page.getByLabel('Folder on the server').fill(above); await page.getByRole('button', { name: 'Open', exact: true }).click()
  await expect(page.locator('.folders')).toContainText('videos')
  await late; await page.waitForTimeout(300)
  await expect(page.getByLabel('Folder on the server')).toHaveValue(above)
  await page.locator('.folders').getByRole('button', { name: 'videos', exact: true }).click()
  await expect(page.getByLabel('Folder on the server')).toHaveValue(path)
  await noSideScroll(page)
  await page.getByRole('button', { name: 'Use this folder' }).click()
  await expect(page.getByRole('alert')).toContainText('in a library already')
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.locator('.folders')).toHaveCount(0)
})

test('while speed is measured, pages say how long they took', async ({ page }) => {
  const told: { page: string; first_ms: number; done_ms: number }[] = []
  await page.route('**/api/v1/me', async r => { if (r.request().method() !== 'GET') return r.fallback(); const a = await r.fetch(); await r.fulfill({ response: a, json: { ...await a.json(), timings: true } }) })
  await page.route('**/api/v1/server/timings/pages', r => { told.push(r.request().postDataJSON()); return r.fulfill({ status: 204 }) })
  await open(page)
  await expect.poll(() => told.map(t => t.page)).toEqual(['start scenes'])
  await page.goto('/#/tags'); await expect.poll(() => told.map(t => t.page)).toEqual(['start scenes', 'tags'])
  for (const t of told) { expect(t.page).toMatch(/^[a-z/ -]+$/); expect(t.done_ms).toBeGreaterThanOrEqual(t.first_ms); expect(t.done_ms).toBeLessThan(15000) }
})

test('a suite of requests is run again and again, and its report says what became faster', async ({ page }) => {
  // With answers of its own: a real run has the server for itself, and the devices share one.
  const took = (ms: number) => ({ count: 30, median_ms: ms, p95_ms: ms * 2, worst_ms: ms * 3, total_ms: ms * 30 }), none = took(0)
  const tags = { name: 'List of tags', method: 'GET', path: '/tags', limit_ms: 50 }, list = { name: 'Plugin made-up, list', method: 'POST', path: '/plugins/made-up/api/list', body: {} }
  const tested = (asked: object & { name: string }, ms: number, passed: boolean | null, change: object) => ({ asked, passed, error: null, each_ms: [ms], change, took: { request: asked.name, given_up: 0, ...took(ms), waited: none, database: none, outside: took(ms / 2), own: took(ms / 2), sending: none, bytes: 9, queries: [] } })
  const run = (id: number) => ({ id, suite: 0, name: 'Standard', at: 1767225600 + id * 3600, took_s: 9, version: '1.0.0', optimized: true, system: 'linux', threads: 8, scenes: 3, times: 30, disturbed: false, others: 0.1, passed: true, typical_ms: 32 })
  const suites: { id: number; name: string; requests: object[] }[] = [{ id: 0, name: 'Standard', requests: [tags, list] }], runs = [run(1)]; let left = 0; const sent: unknown[] = [], compared: string[] = []
  await page.route('**/api/v1/speed/**', r => {
    const u = new URL(r.request().url()), p = u.pathname.replace('/api/v1/speed', ''), m = r.request().method(), now = () => ({ run: 2, suite: 0, name: 'Standard', settling: false, done: 64 - left * 20, total: 64 })
    if (p === '/suites' && m === 'POST') { const b = r.request().postDataJSON(); sent.push(b); suites.push({ id: 1, ...b }); return r.fulfill({ status: 201, json: suites[1] }) }
    if (p === '/suites') return r.fulfill({ json: suites })
    if (p === '/suites/0/run') { sent.push(r.request().postDataJSON()); left = 2; return r.fulfill({ status: 202, json: now() }) }
    if (p === '/now') { if (left && !--left) runs.unshift(run(2)); return r.fulfill({ json: left ? now() : null }) }
    if (p === '/runs') return r.fulfill({ json: runs })
    if (p === '/history') return r.fulfill({ json: { optimized: true, others: false, runs: [], requests: [] } })
    compared.push(p + u.search)
    return r.fulfill({ json: { ...run(Number(p.split('/').pop())), requests: [tested(tags, 12, true, { before_ms: 24, percent: -50, verdict: 'faster' }), tested(list, 20, null, { before_ms: 20.1, percent: -0.5, verdict: 'same' })] } })
  })
  await open(page); await page.goto('/#/settings/system/speed'); await page.getByRole('button', { name: 'Tests', exact: true }).click()
  await page.getByText('2 requests in Standard').click(); await expect(page.locator('.asks')).toContainText('GET /tags, at most 50 ms')
  await page.getByRole('button', { name: 'Run', exact: true }).click()
  await expect(page.getByRole('progressbar', { name: 'How far it is' })).toBeVisible(); await expect(page.getByRole('button', { name: 'Stop', exact: true })).toBeVisible()
  // It opens by itself once it is done, next to the run before it.
  const report = page.getByRole('region', { name: 'Report' }); await expect(report).toContainText('Passed')
  expect([sent, compared]).toEqual([[{ times: 30 }], ['/runs/2?to=1']])
  await expect(report.getByRole('row', { name: /List of tags/ })).toContainText('−50% faster'); await expect(report.getByRole('row', { name: /Plugin made-up/ })).toContainText('about the same')
  await expect(report.getByRole('group', { name: 'Where the time of this run went' }).getByRole('button', { name: /^Plugin,/ })).toBeVisible(); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/tests-${test.info().project.name}.png`, fullPage: true })
  await report.getByRole('button', { name: 'Close' }).click(); await expect(page.getByRole('table', { name: 'Runs' }).locator('tbody tr')).toHaveCount(2)
  // A suite of one's own begins as a copy.
  await page.getByRole('button', { name: 'Copy and edit' }).click(); const form = page.getByRole('form', { name: 'Suite' })
  await form.getByLabel('Name').fill('Mine'); await form.getByRole('button', { name: 'Remove request 2' }).click()
  await form.getByRole('button', { name: 'Add a request' }).click(); await form.getByLabel('Address').last().fill('/scenes/{scene}'); await form.getByLabel('Limit in milliseconds').last().fill('15'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/suite-${test.info().project.name}.png`, fullPage: true })
  await form.getByRole('button', { name: 'Save', exact: true }).click(); await expect(form).toHaveCount(0)
  expect(sent[1]).toEqual({ name: 'Mine', requests: [tags, { name: '', method: 'GET', path: '/scenes/{scene}', limit_ms: 15 }] })
  await expect(page.getByRole('combobox', { name: 'Suite' })).toHaveValue('1'); await expect(page.getByRole('button', { name: 'Edit', exact: true })).toBeVisible()
})

test('speed tests over time say where a request became faster or slower', async ({ page }) => {
  const at = 1767225600, run = (id: number, version: string, disturbed = false) => ({ id, suite: 0, name: 'Standard', at: at + id * 86400, took_s: 9, version, optimized: true, system: 'linux', threads: 8, scenes: 3, times: 30, disturbed, others: disturbed ? 3 : 0.1, passed: true, typical_ms: 32 })
  const runs = [run(1, '1.0.0'), run(2, '1.0.0'), run(3, '1.0.0', true), run(4, '1.1.0'), run(5, '1.1.0'), run(6, '1.2.0')], clear = (verdict: string, percent: number) => ({ before_ms: 9, percent, verdict })
  const line = (name: string, ms: number[], more: object = {}, changes: Record<number, object> = {}) => ({ asked: { name, method: 'GET', path: '/' + name, ...more }, points: ms.map((v, i) => ({ run: i + 1, ms: v, p95_ms: v * 2, change: changes[i] ?? null })) })
  const release = { optimized: true, others: true, runs, requests: [line('Search', [60, 62, 190, 4.1, 4, 4.2], { limit_ms: 30 }, { 3: clear('faster', -93.4) }), line('List of tags', [11, 12, 30, 11.5, 12, 19], {}, { 5: clear('slower', 58) }), line('A plugin with a name that is rather long, its list', [0.8, 0.82, 1.9, 0.8, 0.81, 0.79])] }
  const opened: string[] = []
  await page.route('**/api/v1/speed/**', r => {
    const u = new URL(r.request().url()), p = u.pathname.replace('/api/v1/speed', '')
    if (p === '/suites') return r.fulfill({ json: [{ id: 0, name: 'Standard', requests: [{ name: 'Search', method: 'GET', path: '/search?q=an' }] }] })
    if (p === '/now') return r.fulfill({ json: null })
    if (p === '/runs') return r.fulfill({ json: runs.toReversed() })
    if (p === '/history') return r.fulfill({ json: u.searchParams.get('optimized') === 'false' ? { optimized: false, others: true, runs: [run(7, '1.2.0')], requests: [] } : release })
    opened.push(p); return r.fulfill({ json: { ...runs[4], requests: [] } })
  })
  await open(page); await page.goto('/#/settings/system/speed'); await page.getByRole('button', { name: 'Tests', exact: true }).click()
  const past = page.getByRole('region', { name: 'Over time' }), row = (name: string) => past.getByRole('listitem').filter({ hasText: name })
  await expect(row('Search')).toContainText(/−93% faster on .*, 1\.1\.0/); await expect(row('Search')).toContainText('4.2 ms'); await expect(row('List of tags')).toContainText(/\+58% slower on .*, 1\.2\.0/); await expect(row('A plugin')).not.toContainText('er on')
  await expect(past.getByText('Disturbed, not counted')).toBeVisible(); await noSideScroll(page)
  const end = (await past.boundingBox())!, list = (await page.getByRole('heading', { name: 'Runs', exact: true }).boundingBox())!; expect(list.y).toBeGreaterThanOrEqual(end.y + end.height)
  if (process.env.SHOT) { await past.scrollIntoViewIfNeeded(); await page.screenshot({ path: `${process.env.SHOT}/past-${test.info().project.name}.png`, fullPage: true }) }
  // All lines show the same run: by key, and by pressing one.
  await past.getByRole('group', { name: /^Times of each request/ }).focus(); await page.keyboard.press('ArrowLeft'); await expect(row('Search').locator('b')).toHaveText('4.0 ms'); await expect(row('List of tags').locator('b')).toHaveText('12 ms')
  const plot = row('Search').getByRole('img'), box = (await plot.boundingBox())!; await plot.click({ position: { x: box.width * 0.41, y: 10 } }); await expect(past).toContainText('disturbed by other work'); await expect(row('List of tags').locator('b')).toHaveText('30 ms')
  await past.getByRole('button', { name: 'Open this run' }).click(); await expect(page.getByRole('region', { name: 'Report' })).toBeVisible(); expect(opened[0]).toBe('/runs/3')
  await past.getByRole('button', { name: 'Development' }).click(); await expect(past).toContainText('There is one run of this kind')
})

test('speed is measured once it is switched on, and the page shows where the time went', async ({ page }) => {
  // The devices share a server, and would switch it under each other, so this has answers of its own.
  let on = false, over = 0; const asked: unknown[] = []
  const took = (ms: number, count = 10) => ({ count, median_ms: ms, p95_ms: ms * 2, worst_ms: ms * 4, total_ms: ms * count })
  const kind = (request: string, ms: number, of: { waited?: number; database?: number; outside?: number; own?: number }, count = 10) => ({ request, given_up: request.includes('frame') ? 3 : 0, ...took(ms, count), waited: took(of.waited ?? 0, count), database: took(of.database ?? 0, count), outside: took(of.outside ?? 0, count), own: took(of.own ?? 0, count), sending: took(0, count), bytes: 9, queries: of.database ? [{ sql: 'SELECT title FROM scenes WHERE id=?', count, total_ms: of.database * count, worst_ms: 9 }] : [] })
  const ones = [{ n: 3, request: 'GET /scenes/{id}', ms: 12 }, { n: 2, request: 'POST /plugins/made-up/api/next', ms: 240 }, { n: 1, request: 'GET /scenes/{id}', ms: 40, status: null }].map(r => ({ at: 1767225600 + r.n, waited_ms: 0, database_ms: 2, outside_ms: 0, own_ms: 3, questions: 1, status: 200, ...r }))
  await page.route('**/api/v1/me', async r => { if (r.request().method() !== 'GET') return r.fallback(); const a = await r.fetch(); await r.fulfill({ response: a, json: { ...await a.json(), timings: on } }) })
  await page.route('**/api/v1/settings', r => { if (r.request().method() !== 'PATCH') return r.fallback(); asked.push(r.request().postDataJSON()); on = !on; return r.fulfill({ json: {} }) })
  await page.route('**/api/v1/server/timings**', r => { if (r.request().method() === 'DELETE') { over++; return r.fulfill({ status: 204 }) } return r.fulfill({ json: { version: '1', optimized: true, system: 'linux', threads: 8, scenes: 3, since: 1767225600, until: 1767229200, pages: [{ page: 'scenes', first: took(40), done: took(180) }, { page: 'tags', first: took(30), done: took(90) }], slow: [],
    requests: [kind('POST /plugins/made-up/api/next', 240, { waited: 60, outside: 170, own: 10 }), kind('GET /scenes/{id}/frame', 90, { outside: 80, own: 5 }), kind('GET /scenes/{id}', 20, { database: 12, own: 8 }, 50)] } }) })
  await page.route('**/api/v1/server/timings/pages', r => r.fulfill({ status: 204 }))
  await page.route('**/api/v1/server/timings/recordings', r => r.fulfill({ json: ones }))
  await page.route('**/api/v1/server/timings/recordings/*', r => r.fulfill({ json: { ...ones.find(o => r.request().url().endsWith('/' + o.n)), spans: [{ part: 'work', from_ms: 1, ms: 10 }, { part: 'database', from_ms: 2, ms: 5, sql: 'SELECT title FROM scenes WHERE id=?' }] } }))
  await open(page); await page.goto('/#/settings/system/speed')
  const flip = page.getByRole('switch', { name: 'Measure speed' }), chart = page.getByRole('group', { name: 'Where the time went' }), table = page.locator('.wide table')
  await expect(flip).toHaveAttribute('aria-checked', 'false'); await expect(chart).toHaveCount(0)
  await flip.click(); await expect(flip).toHaveAttribute('aria-checked', 'true'); expect(asked).toEqual([{ timings: true }])
  const bar = page.getByRole('group', { name: 'Measurements' })
  await expect(bar.getByRole('link', { name: 'Save' })).toHaveAttribute('href', '/api/v1/server/timings?download=true')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/speed-${test.info().project.name}.png`, fullPage: true })
  // Each part has its colour, whatever else in the app is called the same.
  for (const name of [/^Waiting,/, /^Plugin,/, /^Cutting frames,/]) { const c = await chart.getByRole('button', { name }).evaluate(e => { const s = getComputedStyle(e); return [s.backgroundColor, s.position, s.height] }); expect(c[0]).not.toBe('rgba(0, 0, 0, 0)'); expect(c.slice(1)).toEqual(['absolute', '28px']) }
  // Closer at one kind of request, and back.
  const first = chart.getByRole('button', { name: /^GET \/scenes\/\{id\},/ }), width = async () => Math.round((await first.boundingBox())!.width), all = Math.round((await chart.boundingBox())!.width)
  expect(await width()).toBeLessThan(all / 2)
  await first.click(); await expect.poll(width).toBe(all); await expect(chart.getByRole('button', { name: /^SELECT title/ })).toBeVisible()
  await chart.getByRole('button', { name: /^Everything,/ }).click(); await expect.poll(width).toBeLessThan(all / 2)
  // The table goes by what is pressed, and the other way when pressed again.
  const names = () => table.locator('tbody th').allTextContents(), by = (name: string) => table.locator('thead').getByRole('button', { name, exact: true })
  expect(await names()).toEqual(['POST /plugins/made-up/api/next', 'GET /scenes/{id}', 'GET /scenes/{id}/frame'])
  await by('Typical').click(); await expect.poll(names).toEqual(['POST /plugins/made-up/api/next', 'GET /scenes/{id}/frame', 'GET /scenes/{id}'])
  await by('Typical').click(); await expect.poll(names).toEqual(['GET /scenes/{id}', 'GET /scenes/{id}/frame', 'POST /plugins/made-up/api/next'])
  await expect(table.locator('thead th').nth(2)).toHaveAttribute('aria-sort', 'ascending')
  // A kind leads to its recordings, and one of those to what it was busy with.
  await table.getByRole('button', { name: 'POST /plugins/made-up/api/next', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Recordings' })).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(names).toEqual(['POST /plugins/made-up/api/next'])
  await page.getByRole('searchbox', { name: 'Only with' }).fill(''); await expect.poll(async () => (await names()).length).toBe(3)
  // One that nobody waited for says so.
  const left = table.locator('tbody tr', { hasText: 'over 40 ms' }).getByRole('button'); await left.click(); await expect(table).toContainText('Nobody waited for the answer any more'); await left.click()
  const one = table.locator('tbody th button').first(); await one.click(); await expect(one).toHaveAttribute('aria-expanded', 'true')
  const went = page.getByRole('group', { name: 'What this request was busy with' })
  await expect(went.getByRole('button', { name: /^SELECT title/ })).toBeVisible(); await noSideScroll(page)
  // All of it is in sight, also where the table is wider than the screen.
  for (const g of [chart, went]) { const box = (await g.boundingBox())!; for (const b of await g.getByRole('button').all()) { const x = (await b.boundingBox())!; expect(x.x + x.width).toBeLessThanOrEqual(box.x + box.width + 1) } expect(box.x + box.width).toBeLessThanOrEqual(page.viewportSize()!.width) }
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/one-${test.info().project.name}.png`, fullPage: true })
  await one.click(); await expect(went).toHaveCount(0)
  await page.getByRole('button', { name: 'Pages', exact: true }).click(); await expect.poll(names).toEqual(['scenes', 'tags'])
  await bar.getByRole('button', { name: 'Start over' }).click(); await expect.poll(() => over).toBe(1)
  await flip.click(); await expect(flip).toHaveAttribute('aria-checked', 'false'); await expect(chart).toHaveCount(0)
})

test('every settings page fits, and colours change', async ({ page }) => {
  await open(page)
  for (const p of ['look', 'playback', 'sfw', 'taste', 'account', 'help', 'api', 'libraries', 'metadata', 'fields', 'stash', 'work', 'plugins', 'system', 'system/config', 'system/log', 'system/speed']) { await page.goto('/#/settings/' + p); await expect(page.locator('.sbody h2').first()).toBeVisible(); await noSideScroll(page) }
  await page.goto('/#/settings/look')
  const dark = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)
  await page.getByRole('button', { name: 'Light' }).first().click()
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)).not.toBe(dark)
})

test('a setting is found by another word for it, opened, marked, and the search is still there on the way back', async ({ page }) => {
  await open(page); await page.goto('/#/settings')
  const box = page.getByLabel('Find a setting'), hits = page.locator('.snav .hits a')
  await box.fill('cpu'); await expect(hits).toHaveCount(1); await expect(hits).toContainText('How hard may the server work?'); await expect(hits).toContainText('Background work'); await noSideScroll(page)
  await hits.click()
  await expect(page).toHaveURL(/#\/settings\/work\/power$/)
  const row = page.locator('#s-power'); await expect(row).toBeInViewport(); await expect(row).toHaveClass(/foundset/)
  await expect(row.locator('[aria-pressed=true]')).toBeFocused(); await noSideScroll(page)
  await expect(row).not.toHaveClass(/foundset/)
  await expect(box).toHaveValue('cpu')
  // On a phone the results make way for the page, and typing there brings them back.
  if (phone(page)) { await expect(hits).toBeHidden(); await page.goBack() }
  await expect(hits).toBeInViewport()
  await page.goto('/#/settings/look'); await box.fill('timeline'); await expect(hits).toBeInViewport(); await hits.click(); await expect(page.locator('#s-sprites .flip')).toBeFocused()
  await box.focus(); await hits.click(); await expect(page.locator('#s-sprites .flip')).toBeFocused()
  await box.fill('no such thing'); await expect(page.locator('.snav').getByRole('status')).toHaveText('Nothing found for “no such thing”.')
  await box.press('Escape'); await expect(box).toHaveValue(''); await page.goto('/#/settings'); await expect(page.locator('.snav').getByRole('link', { name: 'Background work' })).toBeVisible()
  await box.fill('cpu'); await page.goto('/#/scenes'); await expect(page.getByLabel('Search scenes')).toHaveValue('')
})

test('a plugin and its settings are found by searching, there and from anywhere', async ({ page }) => {
  const nothing = { adds: [], reads: [], store: 0, sites: [], gpu: false }
  const plugin = (id: string, name: string, settings: object, help: object, choices: object) => ({ id, name, version: '1.0.0', state: 'off', problem: null, asks: nothing, granted: null, settings, help, choices, scans: { new_scenes: false, keep: 'ask' }, selection: { query: null, limit: null }, place: 'here', workers: [], media: 0, media_bytes: 0, store_bytes: 0, before: null })
  const all = [plugin('scene-finder', 'Scene Finder', { look_every: '10 seconds', extra_care: false }, { look_every: 'Closer shows more' }, { look_every: ['10 seconds', '1 second'] }), plugin('badge', 'Badge', {}, {}, {})]
  await page.route('**/api/v1/plugins', route => route.fulfill({ json: all }))
  await open(page); await page.goto('/#/settings')
  const box = page.getByLabel('Find a setting'), hits = page.locator('.snav .hits a')
  await box.fill('scenefinder'); await expect(hits.first()).toContainText('Scene Finder'); await expect(hits.first()).toContainText('Plugins'); await noSideScroll(page)
  await hits.first().click(); await expect(page).toHaveURL(/#\/settings\/plugins\/scene-finder$/)
  const card = page.locator('[data-plugin="scene-finder"]'); await expect(card).toBeInViewport(); await expect(card.locator('.phead')).toHaveAttribute('aria-expanded', 'true')
  await page.goto('/#/settings'); await box.fill('look every'); await expect(hits.first()).toContainText('Scene Finder'); await hits.first().click()
  await expect(page.getByRole('combobox', { name: 'Look every' })).toBeFocused(); await expect(page.getByRole('combobox', { name: 'Look every' })).toBeInViewport()
  // From the search over everything too.
  await page.goto('/#/scenes'); await page.keyboard.press('Control+k')
  await page.getByRole('searchbox', { name: 'Search everything' }).fill('extra care')
  await page.locator('#found .fsets a').first().click(); await expect(card.getByRole('switch', { name: 'Extra care' })).toBeFocused(); await noSideScroll(page)
})

test('searching everything finds collections, saved filters, moments, pages and the rows of a plugin', async ({ page }) => {
  await open(page)
  const headers = { origin: new URL(page.url()).origin }, name = 'Lanterns ' + Math.random().toString(36).slice(2, 8)
  const { id } = await (await page.request.post('/api/v1/collections', { headers, data: { name, scenes: [4, 2] } })).json()
  for (const [at, query] of [['performers', { q: '', sort: 'name' }], ['studios', { only: ['something else'] }]] as const) expect((await page.request.post('/api/v1/me/filters', { headers, data: { page: at, name: `${name} ${at}`, query } })).status()).toBe(201)
  const asks = { adds: ['moments'], reads: [], store: 0, sites: [], gpu: false }
  await page.route('**/api/v1/plugins', route => route.fulfill({ json: [{ id: 'finder', name: 'Finder', version: '1.0.0', state: 'on', problem: null, asks, granted: asks, settings: {}, help: {}, choices: {}, scans: { new_scenes: false, keep: 'ask' }, selection: { query: null, limit: null }, place: 'here', workers: [], media: 0, media_bytes: 0, store_bytes: 0, before: null }] }))
  await page.route('**/api/v1/plugins/finder/labels', route => route.fulfill({ json: [] }))
  const box = page.locator('#fq'), part = (h: string) => page.locator('#found section').filter({ has: page.getByRole('heading', { name: h }) })
  const find = async (q: string) => { await (phone(page) ? page.locator('#dock').getByRole('button', { name: 'Search' }) : page.locator('#all')).click(); await box.fill(q) }
  await find(name); await expect(part('Saved filters').getByRole('button')).toHaveCount(2); await noSideScroll(page)
  // One that can't be used says so, and nothing has changed.
  await part('Saved filters').getByRole('button', { name: `${name} studios` }).click(); await expect(page.locator('#found').getByRole('alert')).toContainText('Your current filters are unchanged'); await expect(page.locator('#find')).toBeVisible()
  await part('Saved filters').getByRole('button', { name: `${name} performers` }).click(); await expect(page).toHaveURL(/#\/performers$/); await expect(page.locator('#find')).toHaveCount(0)
  await expect(page.locator('#main .person').first()).toBeVisible()
  await find(name); await part('Collections').getByRole('link').click(); await expect(page).toHaveURL(new RegExp(`#/collection/${id}$`))
  await page.goto('/#/scenes'); await find('duplicates'); await part('Pages').getByRole('link', { name: 'Duplicates' }).click(); await expect(page).toHaveURL(/#\/health\/duplicates$/)
  await page.goto('/#/scenes'); await find('new scenes by itself'); await page.locator('#found .fsets a').first().click(); await expect(page.locator('[data-plugin="finder"]').getByRole('switch', { name: 'Run on new scenes by itself' })).toBeFocused()
  await page.goto('/#/scenes'); await find('finder allowed'); await page.locator('#found .fsets a').first().click(); await expect(page.locator('[data-plugin="finder"] .pmay')).toHaveAttribute('open')
  // A word of a moment finds it, and all of them.
  const { items: [m], total } = await (await page.request.post('/api/v1/moments/query', { headers, data: { limit: 1 } })).json(); expect(total).toBeGreaterThan(0)
  const { total: n } = await (await page.request.post('/api/v1/moments/query', { headers, data: { q: m.title, limit: 1 } })).json()
  await page.goto('/#/scenes'); await find(m.title); await expect(part('Moments').getByRole('link').first()).toHaveAttribute('href', /#\/scene\/\d+\/\d+$/); await noSideScroll(page)
  if (n > 4) { await part('Moments').getByRole('button').click(); await expect(page).toHaveURL(/#\/moments$/); await expect(page.locator('#main .head h1 .n:visible')).toHaveText(String(n)) }
  await page.request.delete(`/api/v1/collections/${id}`, { headers })
  for (const f of await (await page.request.get('/api/v1/me/filters')).json()) if (f.name.startsWith(name)) await page.request.delete('/api/v1/me/filters/' + f.id, { headers })
})

test('settings are searched with the keys alone', async ({ page }) => {
  await open(page); await page.goto('/#/settings'); await expect(page.locator('.settings .head')).toBeVisible()
  const box = page.getByLabel('Find a setting'), hits = page.locator('.snav .hits a')
  await page.keyboard.press('/'); await expect(box).toBeFocused()
  await page.keyboard.type('password'); await expect(hits.first()).toContainText('Password')
  await page.keyboard.press('ArrowDown'); await expect(hits.first()).toBeFocused()
  await page.keyboard.press('ArrowDown'); await expect(hits.nth(1)).toBeFocused()
  await page.keyboard.press('ArrowUp'); await page.keyboard.press('ArrowUp'); await expect(box).toBeFocused()
  await page.keyboard.press('Enter'); await expect(page).toHaveURL(/#\/settings\/account\/password$/)
  await expect(page.locator('#s-password input').first()).toBeFocused()
})

test('a device that shows a code is signed in from the account page, and can be signed out there', async ({ page, request, baseURL }) => {
  const name = 'TV ' + test.info().project.name + Date.now() % 1e6, ask = async (path: string, data: object) => (await request.post(`${baseURL}/api/v1${path}`, { data, headers: { origin: baseURL! } })).json()
  const made = await ask('/pairings', { device: name })
  await page.goto('/#/settings/account/pair'); const row = page.locator('#s-pair'), code = page.getByLabel('Code on the device')
  await expect(code).toBeFocused(); await code.fill('AAA'); await page.keyboard.press('Enter')
  await expect(row.getByRole('alert')).toContainText('No device shows this code')
  // Nothing is signed in by typing the code alone, or by following the device's link.
  await code.fill(made.code.slice(0, 3).toLowerCase() + ' ' + made.code.slice(3)); await row.getByRole('button', { name: 'Next' }).click()
  await expect(row).toContainText(name + ' wants to sign in'); await noSideScroll(page)
  await row.getByRole('button', { name: 'Cancel' }).click(); await expect(code).toHaveValue('')
  await page.goto(made.link.slice(1)); await expect(row).toContainText(name + ' wants to sign in')
  expect((await ask('/pairings/claim', { secret: made.secret })).token).toBeNull()
  await row.getByRole('button', { name: 'Sign in ' + name }).click()
  await expect(row.getByRole('status')).toContainText(name + ' is signed in as')
  const { token } = await ask('/pairings/claim', { secret: made.secret }), me = () => page.evaluate(async t => (await fetch('/api/v1/me', { credentials: 'omit', headers: { authorization: 'Bearer ' + t } })).status, token)
  expect(await me()).toBe(200)
  await page.reload(); const line = page.locator('#s-devices .lines > div').filter({ hasText: name })
  await line.getByRole('button', { name: 'Sign out' }).click(); await expect(line).toHaveCount(0)
  expect(await me()).toBe(401)
})

test('every setting in the search is on its page', async ({ page }) => {
  test.slow(); await open(page)
  for (const s of PARTS.flatMap(p => p.sections)) for (const x of s.settings) {
    if (x.sometimes || x.needs === 'portraits' || x.needs === 'lists' || x.needs === 'app') continue
    await page.goto(`/#/settings/${s.id}/${x.id}`)
    const row = page.locator('#s-' + x.id); await expect(row, `${s.id}/${x.id}`).toContainText(x.name, { ignoreCase: true }); await expect(row, `${s.id}/${x.id}`).toBeInViewport()
  }
  // The phone app has a few of its own, and offers its pages a way to them.
  await page.addInitScript(() => { Object.assign(window, { AlcovaApp: { own() { document.title = 'its own page' }, newer: () => '9.9.9' } }) }); await page.reload()
  for (const x of PARTS.flatMap(p => p.sections).flatMap(s => s.settings).filter(x => x.needs === 'app')) {
    await page.goto('/#/settings/system/' + x.id)
    await expect(page.locator('#s-' + x.id)).toContainText(x.name); await expect(page.locator('#s-' + x.id)).toBeInViewport()
  }
  await expect(page.locator('#s-app-version')).toContainText('Version 9.9.9 of this app is out')
  await page.locator('#s-app-version').getByRole('button', { name: 'Update' }).click(); await expect(page).toHaveTitle('its own page'); await noSideScroll(page)
})

test('a theme applies at once, is kept, and an unknown one falls back', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/look')
  const root = page.locator('html'), bg = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)
  const before = await bg()
  await expect(root).toHaveAttribute('data-theme', 'aurora')
  await page.getByRole('button', { name: /^Ember Near/ }).click()
  await expect(root).toHaveAttribute('data-theme', 'ember')
  await expect.poll(bg).not.toBe(before)
  await noSideScroll(page)
  await page.reload()
  await expect(root).toHaveAttribute('data-theme', 'ember')
  await expect(page.getByRole('button', { name: /^Ember Near/ })).toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('button', { name: /^Aurora .*northern/ }).click()
  await expect.poll(bg).toBe(before)

  await page.evaluate(() => { localStorage.theme = 'from-a-newer-version' })
  await page.reload()
  await expect(root).toHaveAttribute('data-theme', 'aurora')
  await page.evaluate(() => { localStorage.removeItem('theme') })
})

test('it can go on a Home Screen, and what is around the page has its colour', async ({ page }) => {
  await open(page)
  const about = await page.locator('link[rel=manifest]').getAttribute('href'), answer = await page.request.get(about!)
  expect(answer.headers()['content-type']).toContain('application/manifest+json')
  const app = await answer.json(); expect(app).toMatchObject({ name: 'Alcova', display: 'standalone', start_url: '/' })
  for (const src of [await page.locator('link[rel=apple-touch-icon]').getAttribute('href'), ...app.icons.map((i: { src: string }) => i.src)]) expect((await page.request.get(src)).headers()['content-type']).toBe('image/png')
  const same = () => page.evaluate(() => document.querySelector<HTMLMetaElement>('meta[name=theme-color]')!.content === getComputedStyle(document.documentElement).backgroundColor)
  await expect.poll(same).toBe(true)
  const dark = await page.locator('meta[name=theme-color]').getAttribute('content')
  await page.evaluate(() => { localStorage.mode = 'light' }); await page.reload()
  await expect(page.locator('meta[name=theme-color]')).not.toHaveAttribute('content', dark!)
  await expect.poll(same).toBe(true)
  await page.evaluate(() => { localStorage.removeItem('mode') })
})

test('your own theme is made, kept, refused when broken, and removed', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/look')
  const root = page.locator('html'), accent = () => page.evaluate(() => getComputedStyle(document.body).getPropertyValue('--accent').trim())
  const pick = async (what: string, v: string) => { await page.getByRole('button', { name: `Change ${what}`, exact: true }).click(); await page.getByLabel(new RegExp(`^${what}: hex$`, 'i')).fill(v) }
  await page.getByRole('button', { name: 'Make your own' }).click()
  await pick('main', '#ff8a3d')
  await expect.poll(accent).toBe('#ff8a3d')
  const sv = page.getByRole('slider', { name: 'Main: colour' })
  await sv.focus(); await page.keyboard.press('Shift+ArrowLeft')
  await expect.poll(accent).not.toBe('#ff8a3d')
  await page.getByLabel('Main: hex').fill('#ff8a3d')
  // A drag changes it on the way, not only at the end; touch clients here get no pointer events from the mouse.
  if (!(await page.evaluate(() => matchMedia('(pointer:coarse)').matches))) {
    const box = (await sv.boundingBox())!
    await page.mouse.move(box.x + 4, box.y + 4); await page.mouse.down(); await page.mouse.move(box.x + box.width - 4, box.y + 4, { steps: 4 })
    await expect.poll(accent).not.toBe('#ff8a3d')
    await page.mouse.up()
  }
  await page.getByLabel('Main: hex').fill('#ff8a3d')
  await noSideScroll(page)
  await pick('text', '#203038')
  await expect(page.getByRole('status').filter({ hasText: 'Hard to read' })).toContainText('text on background')
  await expect(page.getByRole('button', { name: 'Save and use' })).toBeEnabled()
  await page.getByLabel('Text: hex').fill('#f4f0ea')
  await expect(page.getByText('Hard to read')).toHaveCount(0)
  await page.getByRole('button', { name: 'Save and use' }).click()
  await expect(root).toHaveAttribute('data-theme', 'custom')
  await page.reload()
  await expect(root).toHaveAttribute('data-theme', 'custom')
  await expect.poll(accent).toBe('#ff8a3d')

  await page.getByRole('button', { name: 'Change' }).click()
  await page.getByRole('button', { name: 'Edit as a file' }).click()
  await page.getByLabel('Theme file').fill('alcova-theme = 1\nname = "x"\n[dark]\nbg = "url(https://example.com/a.png)"\n')
  await expect(page.getByRole('alert')).toContainText('bg needs a colour')
  await expect(page.getByRole('button', { name: 'Save and use' })).toBeDisabled()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect.poll(accent).toBe('#ff8a3d')
  await page.getByRole('button', { name: 'Remove' }).click()
  await expect(root).toHaveAttribute('data-theme', 'aurora')
})

test('a card lifts and says what it holds, and a scene page takes a wash from its cover, except in SFW mode', async ({ page }) => {
  await open(page)
  const card = page.locator('#main .grid > .card').filter({ has: page.locator('.holds') }).first()
  await card.locator('a.cover').focus()
  await expect(card.locator('.holds')).toHaveCSS('opacity', '1')
  await expect(card.locator('.holds')).toHaveText(/preview|moment/)
  await card.locator('a.cover').click()
  await expect(page.locator('.wash')).toHaveClass(/in/)
  await expect.poll(() => page.locator('.wash').evaluate(e => +getComputedStyle(e).opacity)).toBeGreaterThan(0.1)
  await noSideScroll(page)
  await page.keyboard.press('Alt+s')
  await expect(page.locator('.wash')).toBeHidden()
  await page.keyboard.press('Alt+s')
})

test('cards are laid out as picked whatever the theme, and shown before they are picked', async ({ page }) => {
  await open(page)
  const root = page.locator('html')
  await page.goto('/#/settings/look')
  await expect(root).toHaveAttribute('data-cards', 'over')
  await page.getByRole('button', { name: /^Onyx/ }).click()
  await expect(root).toHaveAttribute('data-theme', 'onyx'); await expect(root).toHaveAttribute('data-cards', 'over')
  // Focus (or the mouse) shows a layout in the preview before it is picked.
  await page.getByRole('button', { name: 'Glass label', exact: true }).focus()
  await expect(root).toHaveAttribute('data-cards', 'glass')
  await expect(page.locator('.lprev .card')).toHaveCount(3)
  if (!(await page.evaluate(() => matchMedia('(pointer:coarse)').matches))) {
    await page.getByRole('button', { name: 'Big first', exact: true }).hover()
    await expect(root).toHaveAttribute('data-cards', 'big')
  }
  await page.getByRole('button', { name: 'On the picture', exact: true }).focus()
  await expect(root).toHaveAttribute('data-cards', 'over')
  await expect(page.getByRole('button', { name: 'On the picture', exact: true })).toHaveAttribute('aria-pressed', 'true')
})

for (const [name, id] of [['On the picture', 'over'], ['Glass label', 'glass'], ['Big first', 'big'], ['Picture wall', 'wall'], ['List', 'list']]) {
  test(`the card layout ${name} fits, keeps its text and is remembered`, async ({ page }) => {
    await open(page)
    const root = page.locator('html')
    await page.goto('/#/settings/look')
    await page.getByRole('button', { name, exact: true }).click()
    await expect(root).toHaveAttribute('data-cards', id)
    await page.goto('/#/scenes')
    const card = page.locator('#main .grid > .card').first()
    await expect(card).toBeVisible()
    await noSideScroll(page)
    // The text stays on the card, and its links can still be used.
    // Both in one go: a card under the mouse is still rising.
    const { card: c, text: x, pic } = await card.evaluate(e => { const r = (q: string) => { const b = (q ? e.querySelector(q)! : e).getBoundingClientRect(); return { right: b.right, bottom: b.bottom } }; return { card: r(''), text: r('.text'), pic: r('.pic') } })
    expect(x.bottom).toBeLessThanOrEqual(c.bottom + 1)
    expect(pic.right).toBeLessThanOrEqual(c.right + 1)
    await page.reload()
    await expect(root).toHaveAttribute('data-cards', id)
  })
}

test('who left the layout to the theme, as one could in 0.4, keeps what they had', async ({ page }) => {
  await open(page)
  const root = page.locator('html')
  await page.evaluate(() => { localStorage.cards = 'theme'; localStorage.cardsNow = 'below' })
  await page.reload()
  await expect(root).toHaveAttribute('data-cards', 'below')
  await page.goto('/#/settings/look')
  await expect(page.getByRole('button', { name: 'Text below', exact: true })).toHaveAttribute('aria-pressed', 'true')
})

test('the storyboard shows frames that open their place, and SFW mode covers them', async ({ page }) => {
  const sheet = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  await page.route('**/api/v1/scenes/*/sprites', r => r.fulfill({ contentType: 'image/png', body: sheet }))
  await open(page); await page.evaluate(() => { localStorage.cards = 'board' }); await page.goto('/#/scenes'); await page.reload()
  const card = page.locator('#main .grid > .card').first(), frames = card.locator('.frames a').filter({ visible: true })
  await expect(card).toBeVisible(); await noSideScroll(page)
  await expect(frames).toHaveCount(page.viewportSize()!.width > 760 ? 6 : 4)
  await expect(frames.first()).toHaveCSS('background-image', /sprites/)
  const [c, f] = [await card.boundingBox(), await frames.last().boundingBox()]
  expect(f!.x + f!.width).toBeLessThanOrEqual(c!.x + c!.width + 1); expect(f!.y + f!.height).toBeLessThanOrEqual(c!.y + c!.height + 1)
  await page.evaluate(() => { document.documentElement.dataset.sfw = '' })
  await expect(frames.first()).toHaveCSS('background-image', 'none')
  await page.evaluate(() => { delete document.documentElement.dataset.sfw })
  const at = (await frames.last().getAttribute('href'))!; expect(at).toMatch(/^#\/scene\/\d+\/\d+$/)
  await frames.last().click(); await expect(page).toHaveURL(new RegExp(at + '$'))
})

test('the table lines up, sorts by its headings, and lets scenes be selected', async ({ page }) => {
  await open(page); await page.evaluate(() => { localStorage.cards = 'table' }); await page.goto('/#/scenes'); await page.reload()
  const lines = page.locator('#main .grid > .card'), wide = page.viewportSize()!.width > 760, head = page.locator('#main .lhead')
  await expect(lines.first().locator('.c-title')).toBeVisible(); await noSideScroll(page)
  expect((await lines.first().boundingBox())!.height).toBeLessThan(100)
  if (wide) {
    const left = (l: ReturnType<typeof page.locator>) => l.evaluate(e => e.getBoundingClientRect().left)
    expect(Math.abs(await left(head.locator('.c-date')) - await left(lines.first().locator('.c-date')))).toBeLessThan(2)
    const asked = page.waitForRequest(r => /sort/.test(r.url() + (r.postData() ?? '')) && /duration/.test(r.url() + (r.postData() ?? '')))
    await head.getByRole('button', { name: /^Sort by length/ }).click(); await asked
    await expect(head.getByRole('button', { name: /^Sort by length, now/ })).toBeVisible()
    const before = await head.getByRole('button', { name: /^Sort by length/ }).getAttribute('aria-label')
    await head.getByRole('button', { name: /^Sort by length/ }).click()
    await expect(head.getByRole('button', { name: /^Sort by length/ })).not.toHaveAttribute('aria-label', before!)
  } else await expect(head).toBeHidden()
  await page.getByRole('button', { name: 'Select several' }).filter({ visible: true }).click()
  await lines.nth(1).click(); await expect(lines.nth(1)).toHaveClass(/picked1/)
  await expect(page.getByRole('region', { name: 'Selected' }).filter({ visible: true })).toContainText('1 selected')
})

test('cards come in three sizes, and performer and studio lists follow the layout', async ({ page }) => {
  await open(page)
  // Until one is chosen, a phone-sized screen gets large cards.
  await expect(page.locator('html')).toHaveAttribute('data-size', page.viewportSize()!.width <= 760 ? 'large' : 'medium')
  const columns = (sel: string) => page.locator(sel).first().evaluate(e => getComputedStyle(e).gridTemplateColumns.split(' ').length)
  await page.goto('/#/settings/look')
  await page.getByRole('group', { name: 'Size' }).getByRole('button', { name: 'Small' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-size', 'small')
  await page.goto('/#/scenes')
  await expect(page.locator('#main .grid > .card').first()).toBeVisible()
  const small = await columns('#main .grid')
  if (page.viewportSize()!.width <= 760) expect(small).toBe(2)
  await page.goto('/#/settings/look')
  await page.getByRole('group', { name: 'Size' }).getByRole('button', { name: 'Large' }).click()
  await page.goto('/#/scenes')
  await expect(page.locator('#main .grid > .card').first()).toBeVisible()
  expect(await columns('#main .grid')).toBeLessThanOrEqual(small)
  await noSideScroll(page)

  await page.goto('/#/settings/look')
  await page.getByRole('group', { name: 'Size' }).getByRole('button', { name: 'Medium' }).click()
  await page.getByRole('button', { name: 'List', exact: true }).click()
  for (const [at, tile] of [['/#/performers', '.person'], ['/#/studios', '.stl-card']]) {
    await page.goto(at)
    const one = page.locator(`#main ${tile}`).first()
    await expect(one).toBeVisible()
    await noSideScroll(page)
    // In a list the name sits beside the picture.
    const [pic, name] = [await one.locator(':is(.photo,.stl-pics)').boundingBox(), await one.locator(':is(.name,b)').first().boundingBox()]
    expect(name!.x).toBeGreaterThan(pic!.x + pic!.width - 1)
  }
  await page.goto('/#/settings/look')
  await page.getByRole('group', { name: 'Cards' }).getByRole('button', { name: 'On the picture' }).click()
  await page.goto('/#/performers')
  const one = page.locator('#main .person').first(), [pic, name] = [await one.locator('.photo').boundingBox(), await one.locator('.name').boundingBox()]
  expect(name!.y + name!.height).toBeLessThanOrEqual(pic!.y + pic!.height + 1)
})

test('a slow first list shimmers, and an empty one draws the arch', async ({ page }) => {
  await page.route('**/api/v1/scenes/query', async route => { await new Promise(done => setTimeout(done, 1500)); await route.continue() })
  await page.goto('/#/scenes')
  await expect(page.locator('#main .ghost').first()).toBeVisible()
  await expect(page.locator('#main .card').first()).toBeVisible()
  await expect(page.locator('#main .ghost')).toHaveCount(0)
  await page.unroute('**/api/v1/scenes/query')
  await page.locator('#q').fill('nothing is called this')
  await page.keyboard.press('Enter')
  const empty = page.locator('#main .empty')
  await expect(empty).toContainText('Nothing matches')
  await expect(empty.locator('svg path')).toHaveCount(3)
  await noSideScroll(page)
})

test('someone without a photo gets initials that fit their tile, hidden with names in SFW mode', async ({ page }) => {
  // The setup before this gives everyone a photo.
  await page.route('**/api/v1/performers/query', async route => {
    const r = await route.fetch(), found = await r.json()
    for (const p of found.items) if (p.name === 'Dora Vale') p.picture = null
    await route.fulfill({ response: r, json: found })
  })
  await page.goto('/#/performers')
  const tile = page.locator('.person').filter({ hasText: 'Dora Vale' }), letters = tile.locator('.letter b')
  await expect(letters).toHaveText('DV')
  const [box, text, arch] = await tile.evaluate(e => ['.photo', '.letter b', '.letter svg'].map(q => e.querySelector(q)!.getBoundingClientRect().width))
  expect(text).toBeLessThan(box); expect(text).toBeGreaterThan(box * 0.2); expect(arch).toBeGreaterThan(box * 0.9)
  await page.keyboard.press('Alt+s')
  await expect(letters).toBeHidden()
  await page.keyboard.press('Alt+s')
  // Grain is only drawn when picked, or by a theme that has it, with one speck for each pixel of the screen.
  const grain = () => page.evaluate(() => getComputedStyle(document.documentElement, '::before').backgroundColor)
  expect(await grain()).toBe('rgba(0, 0, 0, 0)')
  await page.evaluate(() => { localStorage.backdrop = 'grain'; dispatchEvent(new StorageEvent('storage')) })
  expect(await page.evaluate(() => [getComputedStyle(document.documentElement, '::before').maskImage.slice(0, 15), Math.round(parseFloat(document.documentElement.style.getPropertyValue('--speck')) * devicePixelRatio)])).toEqual(['url("data:image', 256])
  await expect.poll(grain).not.toBe('rgba(0, 0, 0, 0)')
})

test('on Aurora only text that lies on the backdrop has a shadow, not what is written on a button', async ({ page }) => {
  await open(page); await page.goto('/#/health/duplicates/alike'); const button = page.getByRole('button', { name: 'Not duplicates' }).first(); await expect(button).toBeVisible()
  await page.evaluate(() => { const d = document.documentElement.dataset; d.mode = 'dark'; d.bg = 'aurora' })
  await expect(page.locator('main .dp-lead:visible')).not.toHaveCSS('text-shadow', 'none'); await expect(button).toHaveCSS('text-shadow', 'none')
  await button.hover(); await expect(button).toHaveCSS('text-shadow', 'none')
})

test('a backdrop follows the theme until one is picked, and is kept', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/look')
  const root = page.locator('html'), group = page.getByRole('group', { name: 'Backdrop' }), behind = page.locator('.behind:not(.small)')
  await expect(behind).toHaveAttribute('data-kind', 'fells')
  await page.getByRole('button', { name: /^Midnight/ }).click()
  await expect(behind).toHaveAttribute('data-kind', 'crescent')
  await page.getByRole('button', { name: /^High contrast/ }).click()
  await expect(root).toHaveAttribute('data-bg', 'theme')
  await expect(behind).toHaveCount(0)
  await page.getByRole('button', { name: /^Lapis/ }).click()
  await expect(behind).toHaveAttribute('data-kind', 'lapis')
  await group.getByRole('button', { name: 'Layers' }).click()
  await page.getByRole('button', { name: /^Aurora .*northern/ }).click()
  await page.reload()
  await expect(behind).toHaveAttribute('data-kind', 'layers')
  await noSideScroll(page)
  // Panels are glass over a backdrop, and solid without one.
  const pane = () => page.locator('.sets').first().evaluate(e => { const c = getComputedStyle(e).backgroundColor; return /^rgb\(/.test(c) ? 'solid' : 'glass' })
  expect(await pane()).toBe('glass')
  await group.getByRole('button', { name: 'Plain' }).click()
  await expect(behind).toHaveCount(0)
  await expect.poll(pane).toBe('solid')
  await group.getByRole('button', { name: "Theme's choice" }).click()
  await expect(behind).toHaveAttribute('data-kind', 'fells')
})

test('a backdrop with depth shifts as the page scrolls, except on a TV or when asked for less motion', async ({ page }, info) => {
  await open(page)
  await page.goto('/#/settings/look')
  const last = page.locator('.behind:not(.small) .plane').last(), moved = () => last.evaluate(e => (e as SVGElement).style.transform)
  await expect(last).toBeAttached()
  await page.evaluate(() => scrollTo(0, 400))
  if (info.project.name === 'tv') { await page.waitForTimeout(300); expect(await moved()).toBe('') }
  else await expect.poll(moved).toMatch(/translate3d\(0px, -\d/)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await expect.poll(moved).toBe('')
})

test('the northern lights move, but not on a TV, when asked for less motion, or while a video plays', async ({ page }, info) => {
  await open(page)
  const sky = page.locator('.behind:not(.small) canvas'), look = () => sky.evaluate(c => (c as HTMLCanvasElement).toDataURL())
  const moves = async () => { const a = await look(); await page.waitForTimeout(400); return a !== await look() }
  await expect(sky).toBeAttached()
  // What is written right on it has an edge in the page's own colour.
  await expect.poll(() => page.locator('main').evaluate(e => getComputedStyle(e).textShadow)).not.toBe('none')
  // How strong they are can be set.
  expect(await sky.evaluate(c => { const b = c.closest<HTMLElement>('.behind')!, all = getComputedStyle(c).opacity; b.style.setProperty('--much', '0.5'); const half = getComputedStyle(c).opacity; b.style.removeProperty('--much'); return [all, half] })).toEqual(['1', '0.5'])
  // Something is drawn, also where it stands still.
  await expect.poll(() => sky.evaluate(c => (c as HTMLCanvasElement).getContext('2d')!.getImageData(0, 0, (c as HTMLCanvasElement).width, (c as HTMLCanvasElement).height).data.some(x => x > 60))).toBe(true)
  if (info.project.name === 'tv') { expect(await moves()).toBe(false); return }
  await expect.poll(moves).toBe(true)
  // Not every browser here can play the videos, so this one only says that it does.
  await page.evaluate(() => { const v = document.createElement('video'); v.id = 'made-up'; v.hidden = true; document.body.append(v); v.dispatchEvent(new Event('play')) })
  await expect.poll(moves).toBe(false)
  await page.evaluate(() => document.querySelector('#made-up')!.dispatchEvent(new Event('pause')))
  await expect.poll(moves).toBe(true)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await expect.poll(moves).toBe(false)
  // No night sky on a light page, but a sunrise, with clouds that drift as slowly.
  await page.evaluate(() => { localStorage.mode = 'light'; dispatchEvent(new StorageEvent('storage')) })
  await expect(page.locator('.behind:not(.small)')).toHaveAttribute('data-kind', 'daybreak')
  await expect.poll(moves).toBe(false)
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await expect.poll(moves).toBe(true)
})

test('a backdrop is adjusted, and kept', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/look')
  const behind = page.locator('.behind:not(.small)'), drawn = () => behind.locator('path').last().getAttribute('d'), panel = page.getByRole('group', { name: 'Adjust the backdrop' })
  // A theme picked before keeps its look.
  await page.getByRole('button', { name: /^Petrol and lilac/ }).click()
  await expect(behind).toHaveAttribute('data-kind', 'pavilion')
  await page.getByRole('group', { name: 'Backdrop', exact: true }).getByRole('button', { name: 'Arches', exact: true }).click()
  await expect(behind).toHaveAttribute('data-kind', 'arches')
  const ours = await drawn()
  await page.getByRole('button', { name: 'Adjust', exact: true }).click()
  await panel.getByRole('button', { name: 'Drawing 2' }).click()
  await expect.poll(drawn).not.toBe(ours)
  await expect(page.getByRole('group', { name: 'Backdrop', exact: true }).getByRole('button', { name: 'Arches' })).toHaveAttribute('aria-pressed', 'true')
  const planes = behind.locator('.plane')
  await panel.getByRole('slider', { name: 'Arches' }).fill('5')
  await expect(planes).toHaveCount(5)
  await panel.getByRole('button', { name: 'More' }).click()
  await panel.getByRole('button', { name: 'Mirrored' }).click()
  await expect(behind).toHaveClass(/mirrored/)
  await noSideScroll(page)
  const mine = await drawn()
  await page.reload()
  await expect(planes).toHaveCount(5); expect(await drawn()).toBe(mine)
  // Another backdrop has no such settings of its own yet, and one without depth has none at all.
  await page.getByRole('group', { name: 'Backdrop', exact: true }).getByRole('button', { name: 'Facets' }).click()
  await expect(page.getByRole('button', { name: 'Adjust', exact: true })).toHaveCount(0)
  await page.getByRole('group', { name: 'Backdrop', exact: true }).getByRole('button', { name: "Theme's choice" }).click()
  await expect(behind).toHaveAttribute('data-kind', 'pavilion')
})

test('a painted backdrop has layers that shift, a fire that stands still when it should, and only the settings it can have', async ({ page }, info) => {
  await open(page)
  await page.goto('/#/settings/look')
  const behind = page.locator('.behind:not(.small)'), fire = behind.locator('.flickers'),
    // A computer that is slow with it shows no fire that moves, which a busy one here can turn out to be.
    burns = () => fire.evaluate(e => { document.documentElement.classList.remove('slow'); return getComputedStyle(e).animationName !== 'none' })
  await page.getByRole('button', { name: /^Hearth/ }).click()
  await expect(behind).toHaveAttribute('data-kind', 'coals')
  expect(await behind.locator('.plane > i').evaluateAll(all => Promise.all(all.map(e => fetch(/url\("(.+)"\)/.exec(getComputedStyle(e).backgroundImage)![1]).then(r => r.headers.get('content-type')))))).toEqual(['image/webp', 'image/webp'])
  if (info.project.name === 'tv') expect(await burns()).toBe(false)
  else {
    await expect.poll(burns).toBe(true)
    await page.evaluate(() => { const v = document.createElement('video'); v.id = 'made-up'; v.hidden = true; document.body.append(v); v.dispatchEvent(new Event('play')) })
    await expect.poll(burns).toBe(false)
    await page.evaluate(() => document.querySelector('#made-up')!.dispatchEvent(new Event('pause')))
    await expect.poll(burns).toBe(true)
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await expect.poll(burns).toBe(false)
    await page.emulateMedia({ reducedMotion: 'no-preference' })
  }
  // Sparks drift among the trees, and are as still as the fire on a TV.
  await page.getByRole('button', { name: /^Forest/ }).click()
  await expect(behind.locator('.sparks b')).toHaveCount(24)
  expect(await behind.locator('.sparks b').first().evaluate(e => getComputedStyle(e).animationName)).toBe(info.project.name === 'tv' ? 'none' : 'drift')
  if (info.project.name !== 'tv') {
    const at = () => behind.locator('.sparks b').first().evaluate(e => Number(e.getAnimations()[0]?.currentTime ?? 0)), was = await at()
    await expect.poll(async () => { await page.evaluate(() => document.documentElement.classList.remove('slow')); return at() }).toBeGreaterThan(was)
  }
  await page.getByRole('button', { name: /^Egypt/ }).click()
  await expect(behind.locator('.plane')).toHaveCount(3)
  await page.getByRole('button', { name: 'Adjust', exact: true }).click()
  const panel = page.getByRole('group', { name: 'Adjust the backdrop' })
  await expect(panel.getByRole('slider')).toHaveCount(2); await expect(panel.getByRole('button', { name: 'Shuffle' })).toHaveCount(0)
  await panel.getByRole('slider', { name: 'Strength' }).fill('50')
  await expect(behind).toHaveCSS('opacity', '0.5')
  await panel.getByRole('button', { name: 'Mirrored' }).click()
  await page.reload()
  await expect(behind).toHaveClass(/mirrored/); await expect(behind).toHaveCSS('opacity', '0.5')
  await noSideScroll(page)
})

test('a backdrop is set in a theme of your own, and the page shows it before it is kept', async ({ page }) => {
  await open(page)
  await page.goto('/#/settings/look')
  const behind = page.locator('.behind:not(.small)'), planes = behind.locator('.plane')
  await page.getByRole('button', { name: 'Make your own' }).click()
  const editor = page.getByRole('group', { name: 'Your own theme' })
  await editor.getByLabel('Backdrop').selectOption('swell')
  await expect(behind).toHaveAttribute('data-kind', 'swell')
  await editor.getByRole('button', { name: 'Adjust', exact: true }).click()
  await editor.getByRole('slider', { name: 'Waves' }).fill('4')
  await expect(planes).toHaveCount(5)
  await editor.getByRole('button', { name: 'Edit as a file' }).click()
  await expect(editor.getByLabel('Theme file')).toHaveValue(/\[backdrop\]\namount = 4\n/)
  await editor.getByRole('button', { name: 'Save and use' }).click()
  await page.reload()
  await expect(behind).toHaveAttribute('data-kind', 'swell'); await expect(planes).toHaveCount(5)
})

test('several themes of your own are kept, and a file from a newer version still opens', async ({ page }) => {
  await open(page)
  // An earlier version kept one file, under another name.
  await page.evaluate(() => { localStorage.customTheme = 'alcova-theme = 1\nname = "From before"\n[dark]\naccent = "#ff8a3d"\n'; localStorage.theme = 'custom' })
  await page.goto('/#/settings/look'); await page.reload()
  const root = page.locator('html'), accent = () => page.evaluate(() => getComputedStyle(document.body).getPropertyValue('--accent').trim())
  const before = page.getByRole('button', { name: /^From before/ })
  await expect(before).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(accent).toBe('#ff8a3d')

  await page.getByRole('button', { name: 'Make your own' }).click()
  await page.getByRole('button', { name: 'Edit as a file' }).click()
  await page.getByLabel('Theme file').fill('alcova-theme = 1\nname = "Harbour"\nby = "ada"\n[dark]\naccent = "#7fc8ff"\nsparkle = "#fff"\n')
  await expect(page.getByRole('status').filter({ hasText: 'Left out' })).toContainText('[dark] sparkle')
  await page.getByRole('button', { name: 'Save and use' }).click()
  const harbour = page.getByRole('button', { name: /^Harbour/ })
  await expect(harbour).toContainText('By ada')
  await expect.poll(accent).toBe('#7fc8ff')
  await noSideScroll(page)

  await before.click()
  await expect.poll(accent).toBe('#ff8a3d')
  await page.reload()
  await expect(before).toHaveAttribute('aria-pressed', 'true')
  await expect(root).toHaveAttribute('data-theme', 'custom')
  await page.getByRole('button', { name: 'Remove' }).click()
  await expect(before).toHaveCount(0)
  await expect(root).toHaveAttribute('data-theme', 'aurora')
  await harbour.click()
  await page.getByRole('button', { name: 'Change', exact: true }).click()
  await page.getByLabel('Name', { exact: true }).fill('Harbour at night')
  await page.getByRole('button', { name: 'Save and use' }).click()
  await expect(page.getByRole('button', { name: /^Harbour/ })).toHaveCount(1)
  await page.getByRole('button', { name: 'Remove' }).click()
  await expect(page.getByRole('button', { name: 'Download' })).toHaveCount(0)
})

test('shared themes are listed, kept with a tap, and your own can be shared', async ({ page }) => {
  await open(page)
  const file = (name: string, accent: string, more = '') => `alcova-theme = 1\nname = "${name}"\n${more}[dark]\naccent = "${accent}"\n`
  let list: object[] = [
    { id: 'calm-sea', name: 'Calm Sea', by: 'ada', hard: false, file: file('Calm Sea', '#8fd0c4') }, { id: 'faint', name: 'Faint', by: 'bea', hard: true, file: file('Faint', '#7fc8ff') + 'ink = "#222222"\n' },
    { id: 'broken', name: 'Broken', by: 'eve', hard: false, file: file('Broken', 'url(https://example.com/a.png)') },
  ], away = true
  await page.route('**/api/v1/shared-themes', route => (away ? route.fulfill({ status: 500, json: { code: 'internal', message: 'The list of themes can\'t be reached right now' } }) : route.fulfill({ json: list })))
  await page.goto('/#/settings/look'); await page.getByRole('link', { name: 'More themes' }).click()
  await expect(page.getByRole('alert')).toBeVisible()
  away = false; await page.getByRole('button', { name: 'Try again' }).click()
  const calm = page.getByRole('button', { name: /^Calm Sea/ }), accent = () => page.evaluate(() => getComputedStyle(document.body).getPropertyValue('--accent').trim())
  await expect(page.locator('.share1')).toHaveCount(2)
  await expect(page.getByRole('button', { name: /^Faint/ })).toContainText('hard to read')
  await noSideScroll(page)
  await calm.click()
  await expect(calm).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(accent).toBe('#8fd0c4')

  // Shared again with another colour: a tap brings it, in the same place.
  list = [{ id: 'calm-sea', name: 'Calm Sea', by: 'ada', hard: false, file: file('Calm Sea', '#a0e0d0') }]
  await page.reload(); await calm.click()
  await expect.poll(accent).toBe('#a0e0d0')
  await page.getByRole('link', { name: 'Look', exact: true }).last().click()
  const mine = page.getByRole('button', { name: /^Calm Sea/ })
  await expect(mine).toHaveCount(1); await expect(mine).toContainText('By ada')
  // Someone else's theme isn't yours to share, until you made something of it.
  const share = page.getByRole('link', { name: 'Share', exact: true })
  await expect(share).toHaveCount(0)
  await page.getByRole('button', { name: 'Change', exact: true }).click()
  await page.getByLabel('Name', { exact: true }).fill('Calmer Sea'); await page.getByRole('button', { name: 'Save and use' }).click()
  const to = new URL((await share.getAttribute('href'))!)
  expect(to.host).toBe('github.com'); expect(to.searchParams.get('theme')).toContain('name = "Calmer Sea"'); expect(to.searchParams.get('theme')).not.toContain('by =')
  await page.getByRole('button', { name: 'Remove' }).click()
})

test('a new scene is found by other words, filled in, and put back', async ({ page }, { project }) => {
  // One for each kind of client, as all of them change the same library.
  const file = `02${1 + ['desktop-chromium', 'desktop-firefox', 'android-phone', 'iphone', 'tablet', 'tv'].indexOf(project.name)} `
  await open(page)
  if (phone(page)) { await page.getByRole('button', { name: 'Menu' }).click(); await page.locator('#menu').getByRole('link', { name: /^Library/ }).click() } else await page.locator('#bar .pages').getByRole('link', { name: /^New/ }).click()
  await expect(page.getByRole('tab', { name: /^New scenes/ })).toHaveAttribute('aria-selected', 'true')
  await expect(page.locator('.npart', { hasText: 'Not looked up yet' }).locator('.nw')).toHaveCount(1)
  // One scene at a time: this client's file is opened from the list of all that wait.
  const one = page.getByRole('region', { name: new RegExp('^Review ' + file) })
  const choose = async () => {
    const all = page.locator('.iti-all')
    if (await all.count()) {
      if (!(await all.evaluate(d => (d as HTMLDetailsElement).open))) await all.locator('summary').click()
      await all.getByRole('button', { name: file }).click()
    }
    await expect(one).toBeVisible()
  }
  await choose()
  // By its own label: while other clients change the list, a row of theirs may briefly mention this file too.
  const words = page.getByRole('textbox', { name: 'Other words for ' + file })
  await words.fill('golden kites'); await one.getByRole('button', { name: 'Search', exact: true }).click()
  const at = await one.locator('a.nfile').getAttribute('href'), match = one.locator('.cand')
  await expect(one).toContainText('Match 1 of 2')
  if ((await match.textContent())!.includes('part two')) await one.getByRole('button', { name: 'Show the other match' }).click()
  await expect(match).toContainText('Adds Gwen Alder, with details'); await noSideScroll(page)
  // Adele Birch is another name of someone here, which isn't certain enough.
  await expect(match.getByRole('button', { name: 'Yes, use it' })).toBeDisabled()
  await match.getByRole('button', { name: /Ada Birch/ }).click(); await match.getByRole('button', { name: 'Yes, use it' }).click()
  const done = page.locator('.npart', { hasText: 'Filled in' }).locator('.nw').filter({ has: page.locator(`a[href="${at}"]`) })
  await expect(done).toContainText('Chosen by you'); if (process.env.SHOT) await done.screenshot({ path: `${process.env.SHOT}/undo-${test.info().project.name}.png` })
  // Its button is as wide as its word.
  expect(await done.getByRole('button', { name: 'Undo' }).evaluate(x => x.scrollWidth <= x.clientWidth)).toBe(true)
  await done.getByRole('button', { name: 'Undo' }).click()
  await choose(); await expect(one).toContainText(/Match [12] of 2/)
  // Searching by oneself is behind its own button once something was found.
  await expect(words).toHaveCount(0); await one.getByRole('button', { name: 'No, search myself' }).click()
  // As it was, so this can run again.
  await words.fill('zzzzz'); await one.getByRole('button', { name: 'Search', exact: true }).click(); await expect(one).toContainText('Nothing found for those words')
})

test('a scene can be edited, and nothing changes until it is saved', async ({ page }) => {
  await page.goto('/#/scene/1'); await expect(page.locator('.facts2 h1')).toBeVisible()
  const title = await page.locator('.facts2 h1').textContent()
  // On a phone the player stays on top and can cover it while the page settles, so it is pressed from the keyboard.
  const edit = page.getByRole('button', { name: 'Edit', exact: true }); await edit.focus(); await page.keyboard.press('Enter')
  const d = page.getByRole('dialog', { name: 'Edit scene' })
  await d.getByLabel('Title').fill('Something else')
  await d.getByLabel('Add to tags').fill('bea'); await expect(d.locator('.sug button').first()).toBeVisible()
  expect(await d.evaluate(e => { const b = e.querySelector('.ebody')!; return b.scrollWidth - b.clientWidth })).toBeLessThanOrEqual(0)
  await d.getByRole('button', { name: 'Cancel' }).click(); await expect(d).toHaveCount(0)
  await expect(page.locator('.facts2 h1')).toHaveText(title!)
})

test('scenes are put in a collection, opened there in order, taken out and put back', async ({ page }) => {
  // Every kind of client runs at once against the same server, so each makes its own.
  const name = 'Kites ' + Math.random().toString(36).slice(2, 8)
  await open(page); await page.getByRole('button', { name: 'Select several' }).click()
  const cards = page.locator('main .card:visible'), titles = [await cards.nth(2).locator('h3').textContent(), await cards.nth(0).locator('h3').textContent()]
  await cards.nth(2).click(); await cards.nth(0).click()
  const bar = page.getByRole('region', { name: 'Selected' }); await noSideScroll(page); await bar.getByRole('button', { name: 'Collect' }).click()
  const d = page.getByRole('dialog', { name: 'Add to a collection' })
  await d.getByLabel('Find or name a collection').fill(name); const answer = page.waitForResponse(r => /\/collections$/.test(r.url()) && r.request().method() === 'POST'); await d.getByRole('button', { name: `Make “${name}”` }).click(); const made = (await (await answer).json()).run as number
  await expect(d).toHaveCount(0); await expect(bar).toHaveCount(0)
  await expect(page.getByRole('status').filter({ hasText: `Made ${name} with 2 scenes` })).toBeVisible()
  // The page of all, and of this one: in the order they were tapped.
  await page.goto('/#/collections'); await page.getByLabel('Find a collection').fill(name.toUpperCase())
  const tile = page.locator('.kcard:visible'); await expect(tile).toHaveCount(1); await expect(tile).toContainText('2 scenes'); await noSideScroll(page)
  await tile.click(); await expect(page.locator('main h1:visible')).toHaveText(name)
  const inside = page.locator('.kin .card h3'); await expect(inside).toHaveText(titles as string[]); await expect(page.locator('.kin .part')).toHaveText(['1', '2']); await noSideScroll(page)
  // One is taken out, and comes back in its place.
  await page.getByRole('button', { name: 'Select', exact: true }).click(); await page.locator('.kin .card').first().click(); await bar.getByRole('button', { name: 'Take out' }).click()
  await expect(inside).toHaveText([titles[1]!]); const said = page.locator('main .strip:visible'); await expect(said).toContainText('Took out 1 scene')
  await said.getByRole('button', { name: 'Undo' }).click(); await expect(inside).toHaveText(titles as string[])
  // A new name, then deleted and brought back from the page of all.
  await page.getByRole('button', { name: 'Edit', exact: true }).click(); const e = page.getByRole('dialog', { name: 'Edit collection' })
  await e.getByLabel('Name').fill(name + ' two'); await e.getByLabel('About').fill('In the order they were flown'); await e.getByRole('button', { name: 'Save' }).click()
  await expect(page.locator('main h1:visible')).toHaveText(name + ' two'); await expect(page.locator('.khead')).toContainText('In the order they were flown')
  await page.getByRole('button', { name: 'Edit', exact: true }).click(); await e.getByRole('button', { name: 'Delete collection…' }).click(); await e.getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(page).toHaveURL(/#\/collections$/); await expect(said).toContainText(`Deleted ${name} two`); await expect(tile).toHaveCount(0)
  await said.getByRole('button', { name: 'Undo' }).click(); await expect(tile).toHaveCount(1)
  // The change is listed, and can be looked at.
  // Others make collections at the same time, so the list may start with theirs: this one's is opened by its number.
  await page.goto('/#/changes'); await expect(page.locator('.chr', { hasText: 'Made a collection' }).first()).toBeVisible()
  await page.goto('/#/changes/' + made); await expect(page.locator('.chc', { hasText: name }).first()).toContainText('+ ')
  // The longest name wraps on a phone.
  await page.goto('/#/changes'); await page.locator('.chr', { hasText: 'Took scenes out of a collection' }).first().click(); await expect(page.locator('main h1:visible')).toHaveText('Took scenes out of a collection'); await noSideScroll(page)
})

for (const at of ['scenes', 'moments']) test(`a collection is a filter on ${at}`, async ({ page, baseURL }) => {
  await page.goto('/#/' + at); const head = page.locator('#main .head:visible'), n = head.locator('h1 .n').first(), chips = head.locator('.chip'); await expect(n).toHaveText(/\d/)
  const headers = { origin: baseURL! }, side = page.locator('#side'), name = 'Boats ' + Math.random().toString(36).slice(2, 8), all = +(await n.textContent())!.replace(/\D/g, '')
  const { id } = await (await page.request.post('/api/v1/collections', { headers, data: { name, scenes: [4, 2, 9] } })).json()
  const found = async (filter: unknown) => (await (await page.request.post(`/api/v1/${at}/query`, { headers, data: { filter, limit: 1 } })).json()).total as number, inside = await found({ field: 'collections', op: 'any', value: [id] }); expect(inside).toBeGreaterThan(0)
  await page.reload(); await filters(page)
  // Other clients make collections too, so it is looked up where there are many.
  const list = side.locator('section', { has: page.getByRole('heading', { name: 'Collections', exact: true }) }), row = list.locator('li', { hasText: name }); await expect(list.locator('li').first()).toBeVisible()
  if (await list.getByRole('searchbox').count()) await list.getByRole('searchbox').fill(name)
  await expect(row.locator('i')).toHaveText(String(inside)); await row.locator('.yes').click()
  await expect(chips).toHaveText(['Collection: ' + name]); await expect(n).toHaveText(String(inside)); await noSideScroll(page)
  await row.locator('.no').click(); await expect(chips).toHaveText(['Not Collection: ' + name]); await expect(n).toHaveText((all - inside).toLocaleString('en')); await noSideScroll(page)
  await side.getByRole('button', { name: 'Clear', exact: true }).click()
  await side.locator('section', { has: page.getByRole('heading', { name: 'Details missing' }) }).getByRole('button', { name: 'Collection', exact: true }).click(); await expect(chips).toHaveText(['Missing: Collection'])
  expect(await found({ field: 'collections', op: 'is_null' })).toBeLessThanOrEqual(all - inside); await page.request.delete('/api/v1/collections/' + id, { headers })
})

test('everything a filter finds goes in a collection at once', async ({ page, baseURL }) => {
  const name = 'Long ones ' + Math.random().toString(36).slice(2, 8), side = page.locator('#side'), n = page.locator('#main .head:visible h1 .n').first()
  await open(page); await filters(page); await expect(side.getByRole('button', { name: /in a collection…$/ })).toHaveCount(0)
  await side.getByLabel('Length from').fill('30'); await side.getByLabel('Length from').press('Tab'); await expect(page.locator('#main .head .chip:visible, #side .chip:visible').first()).toHaveText('Length 30 min or more')
  const put = side.getByRole('button', { name: /^Put all \d+ in a collection…$/ }); await expect(put).toBeVisible(); await noSideScroll(page)
  const many = (await n.textContent())!; await expect(put).toHaveText(`Put all ${many} in a collection…`); await put.click()
  const d = page.getByRole('dialog', { name: 'Add to a collection' }); await expect(d.getByRole('heading')).toHaveText(`Add ${many} scenes to a collection`)
  await d.getByLabel('Find or name a collection').fill(name); await d.getByRole('button', { name: `Make “${name}”` }).click(); await expect(d).toHaveCount(0)
  await expect(page.locator('main .strip:visible')).toContainText(`Made ${name} with ${many} scenes`)
  const mine = ((await (await page.request.get('/api/v1/collections')).json()) as { id: number; name: string; scenes: number }[]).find(k => k.name === name)!; expect(mine.scenes).toBe(+many)
  await page.request.delete('/api/v1/collections/' + mine.id, { headers: { origin: baseURL! } })
})

test('a scene shows its collections, and a collection plays from the start or where someone was', async ({ page, baseURL }) => {
  const name = 'Tides ' + Math.random().toString(36).slice(2, 8), two = name + ' two'
  await open(page); const headers = { origin: baseURL! }
  const ids = ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { sort: 'duration', desc: true, limit: 3 } })).json()).items as { id: number }[]).map(s => s.id)
  const { id } = await (await page.request.post('/api/v1/collections', { headers, data: { name, scenes: ids } })).json()
  // A question in the middle of a part is this person's own, and other clients watch too: the answer is made up here.
  const go = (next: object | null) => page.route(new RegExp(`/collections/${id}$`), async r => { const x = await r.fetch(); await r.fulfill({ response: x, json: { ...await x.json(), next } }) })
  await go(null); await page.goto('/#/collection/' + id)
  await expect(page.getByRole('link', { name: /^Continue/ })).toHaveCount(0)
  await page.getByRole('link', { name: 'Play from the start' }).click()
  await expect(page).toHaveURL(new RegExp(`#/scene/${ids[0]}/0/play$`)); await expect(page.locator('.facts2 h1')).toBeVisible()
  await page.unrouteAll(); await go({ scene: ids[1], part: 2, at: 65.4 }); await page.goto('/#/scenes'); await page.reload(); await page.goto('/#/collection/' + id)
  await expect(page.getByRole('link', { name: 'Continue with 2 from 1:05' })).toHaveAttribute('href', `#/scene/${ids[1]}/65/play`)
  // Step by step through it, from the first to the last and back.
  await page.goto('/#/scene/' + ids[0]); const turn = page.getByRole('navigation', { name, exact: true }), next = turn.getByRole('link', { name: 'Next in ' + name }), before = turn.getByRole('link', { name: 'Previous in ' + name })
  await expect(turn).toContainText('1 of 3'); await expect(before).toHaveCount(0); await noSideScroll(page); await next.click()
  await expect(page).toHaveURL(new RegExp(`#/scene/${ids[1]}$`)); await expect(turn).toContainText('2 of 3'); await next.click(); await expect(turn).toContainText('3 of 3'); await expect(next).toHaveCount(0)
  await before.click(); await expect(page).toHaveURL(new RegExp(`#/scene/${ids[1]}$`)); await expect(turn.getByRole('link', { name: name + ', 2 of 3' })).toHaveAttribute('href', '#/collection/' + id)
  // From a scene: a link to it, another made in the same step, and out of it again.
  await page.goto('/#/scene/' + ids[2]); const mine = page.locator('.incol')
  await expect(mine.getByRole('link', { name, exact: true })).toHaveAttribute('href', '#/collection/' + id)
  const d = page.getByRole('dialog', { name: 'Add to a collection' }), box = d.getByLabel('Find or name a collection')
  await mine.getByRole('button', { name: 'Add to a collection' }).click(); await box.fill(two); await box.press('Enter')
  await expect(mine.getByRole('link', { name: two })).toBeVisible(); await noSideScroll(page)
  await mine.getByRole('button', { name: 'Undo' }).click(); await expect(mine.getByRole('link', { name: two })).toHaveCount(0)
  await mine.getByRole('button', { name: 'Add to a collection' }).click(); await box.fill(name); await d.getByRole('button', { name: new RegExp(name) }).click()
  await expect(mine).toContainText('Taken out of ' + name); await expect(mine.getByRole('link', { name })).toHaveCount(0)
})

for (const kind of ['scene', 'performer']) test(`custom fields of a ${kind} are shown, changed and put back`, async ({ page, baseURL }, { project }) => {
  // Every kind of client has one of its own, as they all run at once.
  const id = 1 + ['desktop-chromium', 'desktop-firefox', 'android-phone', 'iphone', 'tablet', 'tv'].indexOf(project.name), at = `/api/v1/custom/${kind}/${id}`, headers = { origin: baseURL! }, page_text = 'Kept in the attic, behind the kites. '.repeat(20).trim()
  // Without those of the test below, which has them on the same few performers.
  const saved = async () => Object.fromEntries(((await (await page.request.get(at)).json()) as { field: string; value: unknown }[]).filter(f => !/^(rack|owner) /.test(f.field)).map(f => [f.field, f.value]))
  await page.request.patch(at, { headers, data: { fields: { ...Object.fromEntries(Object.keys(await saved()).map(k => [k, null])), shelf: 4, code: '5', notes: page_text, page: 'https://example.org/kites' } } })
  await page.goto(`/#/${kind}/${id}`); const box = page.locator('section.custom'), value = (n: string) => box.locator('dl > div', { has: page.getByText(n, { exact: true }) }).locator('dd')
  await expect(value('shelf')).toHaveText('4'); await expect(value('page').getByRole('link')).toHaveAttribute('href', 'https://example.org/kites'); await noSideScroll(page)
  await expect(value('notes')).not.toHaveText(page_text); await box.getByRole('button', { name: 'Show all of notes' }).click(); await expect(value('notes')).toHaveText(page_text)
  // A number stays a number and a text a text. A new one is typed at the end, and one is taken away.
  const d = page.getByRole('dialog', { name: 'Edit custom fields' }); await box.getByRole('button', { name: 'Edit fields' }).click()
  await d.getByLabel('Value of shelf').fill('6'); await d.getByLabel('Value of code').fill('7'); await d.getByRole('button', { name: 'Remove page' }).click(); await d.getByRole('button', { name: 'Another field' }).click()
  const last = d.locator('.cname').last(); await expect(last).toBeFocused(); await d.getByLabel(/^Value of field/).fill('3.5'); await d.getByRole('button', { name: 'Save' }).click(); await expect(d.getByRole('alert')).toHaveText('Give every field a name')
  await last.fill('weight'); await noSideScroll(page); await d.getByRole('button', { name: 'Save' }).click(); await expect(d).toHaveCount(0)
  await expect(value('weight')).toHaveText('3.5'); expect(await saved()).toEqual({ shelf: 6, code: '7', notes: page_text, weight: 3.5 })
  await box.getByRole('button', { name: 'Undo' }).click(); await expect(value('shelf')).toHaveText('4'); expect(await saved()).toEqual({ shelf: 4, code: '5', notes: page_text, page: 'https://example.org/kites' })
})

test('a custom field is described, hidden, removed everywhere and put back', async ({ page, baseURL }, { project }) => {
  // A field for each kind of client, on a scene the tests above don't use.
  const field = 'crate ' + project.name, name = 'Attic ' + project.name, headers = { origin: baseURL! }, id = 11 + ['desktop-chromium', 'desktop-firefox', 'android-phone', 'iphone', 'tablet', 'tv'].indexOf(project.name)
  const put = (value: number | null) => page.request.patch(`/api/v1/custom/scene/${id}`, { headers, data: { fields: { [field]: value } } })
  await put(4); await open(page); await page.goto('/#/settings/fields')
  const all = page.getByRole('group', { name: 'Fields of scenes' }), row = (n: string) => all.locator('.lines > div', { hasText: n }), said = page.getByRole('status')
  await expect(row(field)).toContainText('1 scene · numbers · such as 4'); await all.getByRole('button', { name: `Edit ${field}`, exact: true }).click()
  await all.getByLabel('Show as').fill(name); await all.getByLabel('What it is for').fill('Counted from the left'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/fields-${project.name}.png`, fullPage: true })
  await all.getByRole('button', { name: 'Save' }).click(); await expect(row(name)).toContainText('Counted from the left'); await expect(row(name)).toContainText(field)
  // It is called that on the scene, and hidden it waits behind a button.
  const box = page.locator('section.custom'), shown = box.locator('dt', { hasText: name })
  await page.goto('/#/scene/' + id); await expect(shown).toContainText('Counted from the left'); if (process.env.SHOT) await box.screenshot({ path: `${process.env.SHOT}/field-${project.name}.png` })
  await page.goto('/#/settings/fields'); await all.getByRole('button', { name: `Edit ${name}`, exact: true }).click(); await all.getByRole('switch', { name: `Hide ${name}` }).click(); await all.getByRole('button', { name: 'Save' }).click(); await expect(row(name)).toContainText('Hidden')
  await page.goto('/#/scene/' + id); const more = box.getByRole('button', { name: 'Show 1 hidden' }); await expect(more).toBeVisible(); await expect(shown).toHaveCount(0); await more.click(); await expect(shown).toBeVisible()
  // Removed from everything only when asked twice, and back again.
  const mine = async () => ((await (await page.request.get(`/api/v1/custom/scene/${id}`)).json()) as { field: string; value: unknown }[]).find(f => f.field === field)?.value
  await page.goto('/#/settings/fields'); const remove = async () => { await all.getByRole('button', { name: `Edit ${name}`, exact: true }).click(); await all.getByRole('button', { name: 'Remove everywhere…' }).click(); await all.getByRole('button', { name: 'Remove it' }).click() }
  await remove(); await expect(said.filter({ hasText: `Removed ${name} from 1 scene` })).toBeVisible(); expect(await mine()).toBeUndefined(); await noSideScroll(page)
  await page.locator('.strip:visible').getByRole('button', { name: 'Undo' }).click(); await expect(row(name)).toBeVisible(); expect(await mine()).toBe(4)
  await remove(); const gone = page.getByRole('group', { name: 'Removed from scenes' }); await gone.getByRole('button', { name: `Delete ${name}`, exact: true }).click(); await gone.getByRole('button', { name: 'Delete for good' }).click(); await expect(gone.getByText(name)).toHaveCount(0)
  expect(await mine()).toBeUndefined()
})

test('a collection is put in another order, gets another picture, and plays on', async ({ page, baseURL }, { project }) => {
  const name = 'Waves ' + Math.random().toString(36).slice(2, 8), headers = { origin: baseURL! }; await open(page)
  const ids = ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { sort: 'duration', desc: true, limit: 4 } })).json()).items as { id: number }[]).map(s => s.id)
  const { id } = await (await page.request.post('/api/v1/collections', { headers, data: { name, scenes: ids } })).json(), [a, b, c, d] = ids
  const saved = async () => ((await (await page.request.get(`/api/v1/collections/${id}/scenes`)).json()).items as { id: number }[]).map(s => s.id)
  await page.goto('/#/collection/' + id); await page.getByRole('button', { name: 'Order', exact: true }).click()
  const rows = page.locator('li[data-row]'), row = (i: number) => page.locator(`li[data-row="${i}"]`), shown = () => rows.evaluateAll(l => l.map(x => +(x as HTMLElement).dataset.row!)); await expect(rows).toHaveCount(4); await noSideScroll(page)
  // With a number, with the keys, and by dragging. Each is saved, and the last can be undone.
  const number = row(d).getByRole('spinbutton'); await number.fill('1'); await number.press('Enter'); await number.blur(); await expect.poll(saved).toEqual([d, a, b, c]); await expect.poll(shown).toEqual([d, a, b, c])
  // What can be changed is one line, and so are what was done and Undo, on a phone too.
  const tops = await page.getByRole('group', { name: 'Change this collection' }).getByRole('button').evaluateAll(l => l.map(b => Math.round(b.getBoundingClientRect().top))); expect(tops.length).toBeGreaterThan(2); expect(new Set(tops).size).toBe(1)
  await expect(page.getByRole('status').filter({ hasText: 'Moved to 1' })).toBeVisible(); expect((await page.getByRole('status').filter({ hasText: 'Moved to 1' }).boundingBox())!.height).toBeLessThan(75); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/coll-${project.name}.png` })
  await row(d).locator('.grip').focus(); await page.keyboard.press('ArrowDown'); await expect.poll(saved).toEqual([a, d, b, c]); await expect(row(d).locator('.grip')).toBeFocused()
  await row(c).scrollIntoViewIfNeeded(); await row(a).evaluate(e => e.scrollIntoView({ block: 'center' })); const from = (await row(a).locator('.grip').boundingBox())!, to = (await row(d).boundingBox())!
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2); await page.mouse.down(); await page.mouse.move(from.x + 20, to.y + to.height / 2, { steps: 4 }); await expect.poll(shown).toEqual([d, a, b, c]); await page.mouse.up()
  await expect.poll(saved).toEqual([d, a, b, c]); const said = page.locator('main .strip:visible'); await expect(said).toContainText('Moved to 2'); await said.getByRole('button', { name: 'Undo' }).click(); await expect.poll(shown).toEqual([a, d, b, c])
  await page.getByRole('button', { name: 'Done', exact: true }).click(); await expect(page.locator('.kin .card')).toHaveCount(4)
  // The picture of another scene, and that of the first again.
  const looks = async () => (await (await page.request.get('/api/v1/collections/' + id)).json()) as { picture: string; picture_chosen: boolean }
  await page.getByRole('button', { name: 'Select', exact: true }).click(); await page.locator(`.kin .card[data-id="${b}"]`).click(); await noSideScroll(page); await page.getByRole('button', { name: 'Use as picture' }).click(); await expect.poll(async () => (await looks()).picture_chosen).toBe(true)
  await page.getByRole('button', { name: 'Edit', exact: true }).click(); await page.getByRole('button', { name: 'Use its first scene’s picture' }).click(); await expect.poll(async () => (await looks()).picture_chosen).toBe(false)
  // At the end of a part the next is offered: stopped, chosen, or by itself.
  const end = () => page.locator('.player video').dispatchEvent('ended'), on = page.getByRole('region', { name: 'Next part' })
  await page.locator(`.kin .card[data-id="${a}"] .cover`).click(); await expect(page).toHaveURL(new RegExp(`#/scene/${a}$`)); await expect(page.locator('.player')).toBeVisible(); await end()
  await expect(on).toContainText('2 of 4'); await expect(on.getByRole('button', { name: 'Play now' })).toBeFocused(); await noSideScroll(page); await on.getByRole('button', { name: 'Stop' }).click(); await expect(on).toHaveCount(0)
  await end(); await on.getByRole('button', { name: 'Play now' }).click(); await expect(page).toHaveURL(new RegExp(`#/scene/${d}/0/play$`)); await expect(on).toHaveCount(0)
  if (project.name === 'desktop-chromium') { await expect(page.locator('.turn').first()).toContainText('2 of 4'); await end(); await expect(page).toHaveURL(new RegExp(`#/scene/${b}/0/play$`), { timeout: 15_000 }) }
  // Opened from elsewhere, a scene that ends has simply ended.
  await page.goto('/#/scenes'); await page.goto('/#/scene/' + a); await expect(page.locator('.player')).toBeVisible(); await expect(page.locator('.turn').first()).toBeVisible(); await end(); await page.waitForTimeout(300); await expect(on).toHaveCount(0)
  await page.request.delete('/api/v1/collections/' + id, { headers })
})

test('a row dragged while the list is read again stays where it was put', async ({ page, baseURL }) => {
  // High enough that no row is near the edge, where the page moves along with a drag.
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 1000 })
  const headers = { origin: baseURL! }; await open(page)
  const [a, b, c, d] = ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { sort: 'duration', desc: true, limit: 4 } })).json()).items as { id: number }[]).map(s => s.id)
  const { id } = await (await page.request.post('/api/v1/collections', { headers, data: { name: 'Tides ' + Math.random().toString(36).slice(2, 8), scenes: [d, a, b, c] } })).json()
  const saved = async () => ((await (await page.request.get(`/api/v1/collections/${id}/scenes`)).json()).items as { id: number }[]).map(s => s.id)
  await page.goto('/#/collection/' + id); await page.getByRole('button', { name: 'Order', exact: true }).click()
  const rows = page.locator('li[data-row]'), row = (i: number) => page.locator(`li[data-row="${i}"]`), shown = () => rows.evaluateAll(l => l.map(x => +(x as HTMLElement).dataset.row!)); await expect(rows).toHaveCount(4)
  // The list that is read again after one move comes while the next row is dragged already: the drag stays, and is saved.
  const list = (u: URL) => u.pathname.endsWith(`/collections/${id}/scenes`); let slow = 0
  await page.route(list, async r => { slow++; await new Promise(f => setTimeout(f, 700)); await r.continue() })
  const held = page.waitForResponse(r => list(new URL(r.url()))); await row(d).locator('.grip').focus(); await page.keyboard.press('ArrowDown'); await expect.poll(() => slow).toBe(1); await expect.poll(shown).toEqual([a, d, b, c])
  // The bar that says so pushes the rows down, so they are measured together once they stay where they are.
  await expect(page.locator('main .strip:visible')).toContainText('Moved to 2'); let was = ''
  const tops = () => rows.evaluateAll(l => l.map(x => { const r = x.getBoundingClientRect(), g = x.querySelector('.grip')!.getBoundingClientRect(); return { x: g.x, y: r.y, width: g.width, height: r.height } }))
  await expect.poll(async () => { const now = JSON.stringify(await tops()), same = now === was; was = now; return same }, { intervals: [150] }).toBe(true)
  const [f2, t2] = await tops(); await page.mouse.move(f2.x + f2.width / 2, f2.y + f2.height / 2); await page.mouse.down(); await page.mouse.move(f2.x + 20, t2.y + t2.height / 2, { steps: 4 }); await expect.poll(shown).toEqual([d, a, b, c])
  await held; await page.waitForTimeout(200); expect(await shown()).toEqual([d, a, b, c]); await page.mouse.up(); await page.unroute(list, undefined); await expect.poll(saved).toEqual([d, a, b, c]); await expect.poll(shown).toEqual([d, a, b, c]);
  await page.request.delete('/api/v1/collections/' + id, { headers })
})

for (const [kind, at, list, card] of [['scene', '/#/scenes', 'scenes', '#main .card[data-id]:visible'], ['performer', '/#/performers', 'performers', '.person[data-id]:visible']] as const) test(`${list} are filtered by their custom fields`, async ({ page, baseURL }, { project }) => {
  // A field of its own for every kind of client, as they all run at once.
  const shelf = 'rack ' + project.name, owner = 'owner ' + project.name, ids = kind === 'scene' ? [21, 22, 23] : [4, 5, 6], headers = { origin: baseURL! }
  const put = (id: number, fields: object) => page.request.patch(`/api/v1/custom/${kind}/${id}`, { headers, data: { fields } })
  await put(ids[0], { [shelf]: 3, [owner]: 'Edda' }); await put(ids[1], { [shelf]: 8, [owner]: 'Birch' }); await put(ids[2], { [shelf]: 12 })
  await page.goto(at); await expect(page.locator(card).first()).toBeVisible(); await filters(page)
  const side = page.locator('#side'), box = kind === 'scene' ? side.locator('.cnd-in') : side.getByRole('region', { name: /a condition$/ }), n = side.locator('h2 .n'), chip = (t: string) => side.locator('.chip', { hasText: t })
  const ask = async (field: string) => { if (kind === 'performer') { await side.getByRole('button', { name: 'Add a condition' }).click(); await box.getByRole('searchbox', { name: 'Find a field' }).fill(field); await box.getByRole('button', { name: field, exact: true }).click(); return } await side.getByLabel('Find a filter').fill(field); await side.locator('.finds').getByRole('button', { name: field, exact: true }).click() }
  await ask(shelf); await box.getByLabel('Value', { exact: true }).fill('7.5'); await expect(box.getByText('2 would match')).toBeVisible(); await noSideScroll(page)
  await box.getByRole('button', { name: 'Add', exact: true }).click(); await expect(n).toHaveText('2')
  await ask(owner); await box.getByLabel('How').selectOption('is empty'); await box.getByRole('button', { name: 'Add', exact: true }).click(); await expect(n).toHaveText('1')
  // Tapped, it is changed, and never turned around.
  await chip(`${shelf} at least 7.5`).getByTitle('Change').click(); await expect(box.getByLabel('Value', { exact: true })).toHaveValue('7.5'); await box.getByLabel('Value', { exact: true }).fill('2'); await box.getByRole('button', { name: 'Change', exact: true }).click(); await expect(chip(`${shelf} at least 2`)).toBeVisible()
  await chip(`${owner} is empty`).getByRole('button', { name: /^Remove/ }).click(); await expect(n).toHaveText('3')
  // Saved and opened again, it is the same and can still be changed.
  const saved = side.getByRole('group', { name: 'Saved filters' }), title = `On a rack ${kind} ${project.name}`, button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await chip(`${shelf} at least 2`).getByRole('button', { name: /^Remove/ }).click(); await expect(n).not.toHaveText('3'); await button(title).click()
  // On a small screen the panel makes way for what it found.
  if (page.viewportSize()!.width < 1080) { await expect(side.locator('.x')).toBeHidden(); await filters(page) }
  await expect(n).toHaveText('3')
  await chip(`${shelf} at least 2`).getByTitle('Change').click(); await box.getByLabel('How').selectOption('between'); await box.getByLabel('From').fill('4'); await box.getByLabel('To').fill('9'); await box.getByRole('button', { name: 'Change', exact: true }).click(); await expect(n).toHaveText('1')
  if (!await button('Manage ' + title).isVisible()) await saved.getByRole('button', { name: 'Saved filters' }).click()
  await button('Manage ' + title).click(); await button('Delete').click()
  for (const id of ids) await put(id, { [shelf]: null, [owner]: null })
})

test('captions beside a video are offered, shown one after another, and remembered', async ({ page }) => {
  await open(page)
  const of = async (n: string) => ((await (await page.request.post('/api/v1/scenes/query', { headers: { origin: new URL(page.url()).origin }, data: { q: n, limit: 50 } })).json()).items as { id: number; title: string }[]).find(s => s.title.endsWith(' ' + n))!.id
  const id = await of('8'), showing = () => page.locator('.player video').evaluate((v: HTMLVideoElement) => [...v.textTracks].filter(t => t.mode === 'showing').map(t => t.label)), button = page.getByRole('button', { name: 'Captions (c)' })
  // Not every test browser plays the video; asking it to play is enough.
  const start = () => page.locator('.player video').dispatchEvent('play')
  await page.goto('/#/scene/' + id); await expect(page.locator('.player')).toBeVisible(); await expect(button).toHaveCount(0); await start(); await expect(button).toBeVisible(); expect(await showing()).toEqual([]); await noSideScroll(page)
  await button.click(); await expect.poll(showing).toEqual(['German, forced']); await expect(page.locator('.jump')).toHaveText('German, forced')
  await page.keyboard.press('c'); await expect.poll(showing).toEqual(['English'])
  await expect.poll(() => page.locator('.player video').evaluate((v: HTMLVideoElement) => [...v.textTracks].flatMap(t => (t.mode === 'showing' ? [...(t.cues ?? [])].map(c => (c as VTTCue).text) : [])))).toEqual(['Hello from the harbour'])
  // The language chosen is on again the next time, until captions are turned off.
  await page.reload(); await expect(page.locator('.player')).toBeVisible(); await start(); await expect.poll(showing).toEqual(['English'])
  await button.click(); await expect.poll(showing).toEqual([]); await expect(page.locator('.jump')).toHaveText('Captions off')
  await page.reload(); await expect(page.locator('.player')).toBeVisible(); await start(); await expect(button).toBeVisible(); expect(await showing()).toEqual([])
  // A scan has noted which videos have some.
  const some = await (await page.request.post('/api/v1/scenes/query', { headers: { origin: new URL(page.url()).origin }, data: { filter: { field: 'captions', op: 'eq', value: true } } })).json()
  expect(some.items.map((s: { id: number }) => s.id)).toEqual([id])
})

test('several scenes can be chosen, and what to find for them', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'Select several' }).click()
  const bar = page.getByRole('region', { name: 'Selected' }); await expect(bar).toContainText('Tap the scenes you want')
  const cards = page.locator('main .card'); await cards.nth(0).click(); await cards.nth(1).click()
  await expect(bar).toContainText('2 selected'); await expect(cards.nth(0)).toHaveClass(/picked1/); await expect(page).toHaveURL(/#\/$|\/$/)
  await bar.getByRole('button', { name: /^All / }).click(); await expect(bar).toContainText(await total(page).textContent() + ' selected')
  await bar.getByRole('button', { name: 'Find details' }).click()
  const d = page.getByRole('dialog', { name: 'Find details' })
  await d.getByRole('button', { name: 'Performers' }).click(); await expect(d.getByRole('group', { name: /Performers you/ })).toHaveCount(0)
  expect(await d.evaluate(e => { const b = e.querySelector('.ebody')!; return b.scrollWidth - b.clientWidth })).toBeLessThanOrEqual(0)
  await d.getByRole('button', { name: 'Cancel' }).click(); await noSideScroll(page)
  await bar.getByRole('button', { name: 'Stop selecting' }).click(); await expect(bar).toHaveCount(0)
  await cards.nth(0).locator('.cover').click(); await expect(page.locator('.facts2 h1')).toBeVisible()
})

test('some scenes are chosen from any number on, and all between two', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'Select several' }).click()
  const bar = page.getByRole('region', { name: 'Selected' }), cards = page.locator('main .card[data-id]'), on = page.locator('main .card.picked1'), all = Number((await total(page).textContent())!.replace(/\D/g, ''))
  await bar.getByRole('button', { name: 'Some…' }).click(); await noSideScroll(page); if (process.env.SHOT) await bar.screenshot({ path: `${process.env.SHOT}/some-${test.info().project.name}.png` })
  await bar.getByLabel('How many').fill('3'); await bar.getByLabel('From number').fill('5'); await bar.getByRole('button', { name: 'Select', exact: true }).click()
  await expect(bar).toContainText('3 selected'); for (const i of [4, 5, 6]) await expect(cards.nth(i)).toHaveClass(/picked1/); await expect(on).toHaveCount(3)
  // The next time it goes on after them, and adds to what is chosen.
  await bar.getByRole('button', { name: 'Some…' }).click(); await expect(bar.getByLabel('From number')).toHaveValue('8'); await bar.getByLabel('How many').fill('2'); await page.keyboard.press('Enter'); await expect(bar).toContainText('5 selected')
  // Past the end there is nothing, and near it only what is left.
  await bar.getByRole('button', { name: 'Some…' }).click(); await bar.getByLabel('From number').fill(String(all + 1)); await bar.getByRole('button', { name: 'Select', exact: true }).click(); await expect(bar.getByRole('alert')).toHaveText(`There are only ${all}`)
  await bar.getByRole('button', { name: 'Back' }).click(); await bar.getByRole('button', { name: 'Stop selecting' }).click(); await expect(on).toHaveCount(0)
  // All between two: Shift on a computer, a finger that stays on a phone.
  await page.getByRole('button', { name: 'Select several' }).click(); await cards.nth(0).click(); await expect(bar).toContainText('another for all between'); await noSideScroll(page)
  if (test.info().project.use.hasTouch) {
    await cards.nth(3).scrollIntoViewIfNeeded(); await cards.nth(3).dispatchEvent('pointerdown', { pointerId: 77, pointerType: 'touch', isPrimary: true, bubbles: true }); await expect(bar).toContainText('4 selected')
    await cards.nth(3).dispatchEvent('pointerup', { pointerId: 77, pointerType: 'touch', isPrimary: true, bubbles: true }); await cards.nth(3).dispatchEvent('click'); await expect(bar).toContainText('4 selected')
  } else await cards.nth(3).click({ modifiers: ['Shift'] })
  await expect(on).toHaveCount(4); await expect(bar).toContainText('4 selected')
})

test('performers can be selected in the displayed order or from any number on', async ({ page }) => {
  const people = Array.from({ length: 642 }, (_, i) => ({
    id: i + 1, name: `Example ${String([3, 1, 4, 2][i] ?? i + 1).padStart(3, '0')}`, died: false, my: {}, scenes: 0,
  }))
  const byName = [...people].sort((a, b) => a.name.localeCompare(b.name))
  const portions: [number, number][] = []
  await page.route('**/api/v1/performers/query', async route => {
    const { sort, offset = 0, limit = 60 } = route.request().postDataJSON()
    if (limit !== 60) portions.push([offset, limit])
    await route.fulfill({ json: { total: people.length, items: (sort === 'name' ? byName : people).slice(offset, offset + limit) } })
  })
  await page.goto('/#/performers')
  const select = page.getByRole('button', { name: 'Select several' })
  const bar = page.getByRole('region', { name: 'Selected' })
  const cards = page.locator('main .person[data-id]'), picked = page.locator('main .person.picked1')
  const card = (id: number) => cards.and(page.locator(`[data-id="${id}"]`))
  const touch = test.info().project.use.hasTouch
  const hold = async (id: number) => {
    await card(id).scrollIntoViewIfNeeded()
    await card(id).dispatchEvent('pointerdown', { pointerId: 77, pointerType: 'touch', isPrimary: true, bubbles: true })
  }
  const release = (id: number) => card(id).dispatchEvent('pointerup', { pointerId: 77, pointerType: 'touch', isPrimary: true, bubbles: true })
  await expect(cards.first()).toHaveAttribute('data-id', '1')
  await select.click(); await card(1).click()
  await expect(bar).toContainText('another for all between'); await noSideScroll(page)
  await page.locator('.head .sel select:visible').selectOption('name')
  await expect(cards.first()).toHaveAttribute('data-id', '2')
  if (touch) await hold(5)
  else await card(5).click({ modifiers: ['Shift'] })
  await expect(bar).toContainText('3 selected')
  await expect(card(3)).toHaveClass(/picked1/); await expect(card(2)).not.toHaveClass(/picked1/)
  if (touch) { await release(5); await hold(2) }
  else await card(2).click({ modifiers: ['Shift'] })
  await expect(picked).toHaveCount(5)
  if (touch) { await release(2); await card(2).tap(); await expect(picked).toHaveCount(4) }
  await bar.getByRole('button', { name: 'Stop selecting' }).click()
  await expect(picked).toHaveCount(0)
  await select.click()

  const some = bar.getByRole('button', { name: 'Some…' }), submit = bar.getByRole('button', { name: 'Select', exact: true })
  const from = bar.getByLabel('From number'), count = bar.getByLabel('How many')
  await some.click(); await noSideScroll(page)
  await count.fill('40'); await from.fill('100'); await submit.click()
  await expect(bar).toContainText('40 selected')
  await some.click(); await expect(from).toHaveValue('140'); await expect(count).toHaveValue('40'); await submit.click()
  await expect(bar).toContainText('80 selected')
  await some.click(); await expect(from).toHaveValue('180'); await from.fill('640'); await submit.click()
  await expect(bar).toContainText('83 selected')
  expect(portions).toEqual([[99, 40], [139, 40], [639, 3]])
})

test('a handle beside a long list goes anywhere in it, and what is in sight stays put', async ({ page }) => {
  await open(page); const asked: { offset?: number; limit?: number }[] = []; page.on('request', r => { if (r.url().endsWith('/scenes/query')) asked.push(r.postDataJSON()) })
  await page.getByLabel('Sort', { exact: true }).selectOption('date'); const q = { sort: 'date', desc: true }
  const origin = new URL(page.url()).origin, post = async (path: string, data: object) => (await page.request.post('/api/v1' + path, { data, headers: { origin } })).json()
  const all: { id: number }[] = (await post('/scenes/query', { ...q, limit: 500 })).items, places: { name: string; first: number }[] = (await post('/scenes/places', q)).places
  const cards = page.locator('main .grid:visible .card[data-id]'), handle = page.getByRole('slider', { name: 'Place in the list' }), ids = () => cards.evaluateAll(l => l.map(c => +(c as HTMLElement).dataset.id!))
  await expect.poll(async () => (await ids())[0]).toBe(all[0].id)
  // It shows once someone goes down the list, and says where that is.
  await page.evaluate(() => scrollTo(0, 900)); await expect(handle).toHaveAttribute('aria-valuetext', / of 150$/); await expect(page.locator('.jumps')).toHaveCSS('opacity', '1'); await noSideScroll(page)
  const label = page.locator('.jumps .where'); await expect(label).toBeHidden()
  await expect.poll(() => handle.getAttribute('aria-valuetext')).toMatch(/^([A-Z][a-z]{2} )?\d{4}, \d+ of 150$/)
  // Dragged near the end: only that part is loaded.
  asked.length = 0; await page.evaluate(() => scrollBy(0, 60)); await expect(page.locator('.jumps')).toHaveCSS('opacity', '1'); const b = (await handle.boundingBox())!, line = (await page.locator('.jumps').boundingBox())!, x = b.x + b.width / 2
  await page.mouse.move(x, b.y + b.height / 2); await page.mouse.down(); await page.mouse.move(x, line.y + line.height * 0.5, { steps: 4 }); await page.mouse.move(x, line.y + line.height * 0.8, { steps: 4 })
  await expect(page.locator('.jumps .year').first()).toBeVisible(); await expect(label).toContainText(' of 150'); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/jump-${test.info().project.name}.png` })
  await page.mouse.up(); await expect.poll(() => asked.some(a => (a.offset ?? 0) > 90)).toBe(true)
  await expect.poll(async () => Number((await handle.getAttribute('aria-valuenow')))).toBeGreaterThan(90)
  // Whatever is loaded is one piece of the list, in its order.
  const piece = async () => { const l = await ids(), i = all.findIndex(s => s.id === l[0]); expect(l).toEqual(all.slice(i, i + l.length).map(s => s.id)); return i }
  await expect.poll(piece).toBeGreaterThanOrEqual(0)
  // Upwards the rest comes back, without moving what is in sight.
  await page.evaluate(() => { const w = window as unknown as { jump: number }; w.jump = 0; const top = () => { const c = [...document.querySelectorAll<HTMLElement>('main .grid .card[data-id]')].find(c => c.getBoundingClientRect().top > 100 && c.offsetParent); return c ? [c.dataset.id!, c.getBoundingClientRect().top + 0] as const : null }; let was = top(), y = scrollY; const tick = () => { if (was) { const c = document.querySelector<HTMLElement>(`main .grid .card[data-id="${was[0]}"]`); const by = scrollY - y; if (c && Math.abs(by) < 1) w.jump = Math.max(w.jump, Math.abs(c.getBoundingClientRect().top - was[1])) } was = top(); y = scrollY; requestAnimationFrame(tick) }; tick() })
  for (let i = 0; i < 60 && (await piece()) > 0; i++) { await page.evaluate(() => scrollBy(0, -500)); await page.waitForTimeout(60) }
  expect(await piece()).toBe(0); expect(await page.evaluate(() => (window as unknown as { jump: number }).jump), 'moved by itself').toBeLessThan(40)
  // With keys it goes from one part to the next, and to the ends.
  await handle.focus(); await page.keyboard.press('Home'); await expect(handle).toHaveAttribute('aria-valuenow', '1'); await page.keyboard.press('ArrowDown')
  await expect(handle).toHaveAttribute('aria-valuenow', String(places[1].first + 1)); await page.keyboard.press('End'); await expect.poll(async () => (await ids()).at(-1)).toBe(all.at(-1)!.id)
  // A long name fits in its label.
  await handle.blur(); await page.evaluate(() => scrollTo(0, 0)); await expect(page.locator('.jumps')).toHaveCSS('opacity', '0')
  await page.getByLabel('Sort', { exact: true }).selectOption('duration'); await expect.poll(() => page.evaluate(() => scrollY)).toBe(0); await page.evaluate(() => scrollTo(0, 900)); await handle.focus(); await page.keyboard.press('ArrowDown')
  await expect(label).toContainText(' min'); expect(await label.evaluate(e => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
  const h = (await handle.boundingBox())!, had = await handle.getAttribute('aria-valuenow'); await page.mouse.move(h.x + 22, h.y + h.height / 2); await page.mouse.down(); await page.mouse.move(h.x + 22, h.y + h.height / 2 + 60, { steps: 3 }); await expect(handle).not.toHaveAttribute('aria-valuenow', had!)
  if (process.env.SHOT) { await page.waitForTimeout(600); await page.screenshot({ path: `${process.env.SHOT}/long-${test.info().project.name}.png` }) } await page.mouse.up()
  // Another order starts at its top.
  await handle.blur()
  await page.evaluate(() => scrollTo(0, 0)); await page.getByLabel('Sort', { exact: true }).selectOption('title'); await expect.poll(() => page.evaluate(() => scrollY)).toBe(0); await expect(handle).toHaveAttribute('aria-valuenow', '1')
})

// On a Mac the scrollbar shows for a moment after scrolling, on top of the page. Tried there before a release.
test('with a mouse, the bar of the handle can be taken right after scrolling', async ({ browser, baseURL }, { project }) => {
  test.skip(project.name !== 'iphone', 'once, in the engine of Safari')
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json', viewport: { width: 1280, height: 800 }, isMobile: false, hasTouch: false, deviceScaleFactor: 1, userAgent: undefined }), page = await context.newPage()
  await open(page); const handle = page.getByRole('slider', { name: 'Place in the list' }); await page.evaluate(() => scrollTo(0, 900)); await expect(handle).not.toHaveAttribute('aria-valuenow', '1')
  // Without the phone's settings, which a new page would take over from the project.
  expect(await page.evaluate(() => matchMedia('(hover:hover)').matches)).toBe(true)
  const b = (await handle.locator('i').boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2, had = Number(await handle.getAttribute('aria-valuenow'))
  await page.evaluate(() => scrollBy(0, 1)); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x, y + 90, { steps: 3 }); await expect.poll(async () => Number(await handle.getAttribute('aria-valuenow'))).toBeGreaterThan(had); await page.mouse.up()
  await noSideScroll(page); await context.close()
})

test('work of one kind shows as a bar that moves while it works, and waiting work as a line', async ({ page }) => {
  const snapshot = { running: [
    { id: 21, kind: 'pictures', only: 'cards', name: 'Paper kite.mp4', since: 1, done: null, files: null, pictures: { moments_made: 1, moments_total: 2 }, parts: [] },
  ], failed: [], failed_total: 0, waiting: [{ kind: 'pictures', only: 'cards', count: 2, done: 1 }, { kind: 'pictures', only: null, count: 3, done: 0 }], paused: false, recent: [] as object[] }
  await page.route('**/api/v1/jobs', route => route.fulfill({ json: snapshot }))
  await page.goto('/#/settings/work')
  const bar = page.getByRole('progressbar', { name: 'Making small moment pictures' })
  // One ended, one halfway, of four.
  await expect(bar).toHaveAttribute('aria-valuenow', '38')
  const active = page.locator('.lines[aria-live]')
  await expect(active).toContainText('1 of 4 scenes')
  await expect(active).toContainText('1 of 2 moments ready')
  await expect(active).toContainText('3 scenes need pictures')
  await expect(page.getByRole('progressbar')).toHaveCount(1)
  await noSideScroll(page)
})

test('work follows the snapshot after reconnect and keeps picture outcomes distinct', async ({ page }) => {
  const snapshot = { running: [
    { id: 11, kind: 'pictures', name: 'Paper kite.mp4', since: 1, done: null, files: null, pictures: null, parts: [] },
    { id: 12, kind: 'pictures', name: 'Blue window.mp4', since: 1, done: null, files: null, pictures: null, parts: [] },
  ], failed: [], failed_total: 0, waiting: [], paused: false, recent: [] as object[] }
  let reopen = () => {}
  const reconnect = new Promise<void>(resolve => { reopen = resolve })
  let finish = () => {}
  const finished = new Promise<void>(resolve => { finish = resolve })
  let connections = 0
  await page.route('**/api/v1/events', async route => {
    connections++
    if (connections === 2) await reconnect
    if (connections >= 3) await finished
    await route.fulfill({ contentType: 'text/event-stream', body: 'retry: 400\ndata: {"library":1}\n\n' })
  })
  await page.route('**/api/v1/jobs', route => route.fulfill({ json: snapshot }))
  await page.goto('/#/performers')
  const indicator = page.getByRole('link', { name: /work is running/i }).first()
  await indicator.click()
  await expect(page).toHaveURL(/#\/settings\/work$/)
  const active = page.locator('.lines[aria-live]')
  await expect(active).toContainText('Paper kite.mp4')
  await expect(active).toContainText('Blue window.mp4')
  await expect(active).toContainText('Preparing pictures')
  await noSideScroll(page)

  snapshot.running.shift()
  Object.assign(snapshot.running[0], { pictures: { moments_made: 0, moments_total: 0 }, parts: [{ name: 'cover', seconds: 1, note: null }] })
  snapshot.recent = [{ id: 11, kind: 'pictures', name: 'Paper kite.mp4', ok: false, at: 2, seconds: 1, parts: [] }]
  reopen()
  await expect(active).toContainText('cover ready')
  await expect(active).toContainText('Blue window.mp4')
  await expect(active).not.toContainText('Paper kite.mp4')
  await expect(active).not.toContainText(/%| of /)
  await expect(page.locator(".done1 b")).toContainText(/Picture work\s*· didn't work/)

  snapshot.running = []
  snapshot.recent.unshift({ id: 12, kind: 'pictures', name: 'Blue window.mp4', ok: true, at: 3, seconds: 2, parts: [] })
  finish()
  await expect(active).toContainText('Nothing to do')
  await expect(indicator).toHaveCount(0)
  await expect(page.getByText('Picture work finished')).toBeVisible()
})

test('work of a plugin says which one, what it does, to what, how far it is, where, and what came of it', async ({ page }) => {
  const by = { plugin: 'finder', name: 'Finder', task: 'moments' }, blank = { kind: 'plugin', files: null, pictures: null, parts: [], only: 'finder:moments' }
  let far = 0.4
  const job = () => ({ ...blank, id: 31, by, name: 'Paper kite.mp4', title: 'Paper kite', cover: null, scene: 4, performer: null, machine: 'Attic', since: 1, done: far, left: 130, note: 'Looking through the video', glimpse: null })
  const lists = { plugin: 'lister', name: 'Lister', task: 'recommendations' }
  await page.route('**/api/v1/jobs', route => route.fulfill({ json: { running: [job()], waiting: [{ kind: 'plugin', only: 'finder:moments', count: 6, done: 3, by }, { kind: 'plugin', only: 'lister:recommendations', count: 1, done: 0, by: lists, held: 'no_machine' }], paused: false, failed_total: 1,
    failed: [{ id: 30, kind: 'plugin', by, name: 'Blue window.mp4', title: null, scene: 5, performer: null, error: 'The video ends early' }],
    recent: [{ id: 29, kind: 'plugin', by, name: 'Silver road.mp4', title: 'Silver road', scene: 6, performer: null, machine: null, result: 'found 6 moments and 2 tags', ok: true, at: Math.floor(Date.now() / 1000) - 120, seconds: 95, parts: [{ name: 'Looking through the video', seconds: 80, note: null }, { name: 'Looking at places and clothes', seconds: 14, note: null }] }] } }))
  await page.goto('/#/settings/work'); const active = page.locator('.lines[aria-live]')
  await expect(active).toContainText('Finder is going through videos'); await expect(active).toContainText('3 of 10 scenes'); await expect(active).toContainText('Looking through the video'); await expect(active).toContainText('40% · about 2 min left · on Attic')
  await expect(active.getByRole('link', { name: 'Paper kite' })).toHaveAttribute('href', '#/scene/4'); await expect(active).toContainText('1 person to find recommendations for'); await noSideScroll(page)
  await expect(active).toContainText('No machine is chosen to do this'); await expect(active.getByRole('link', { name: 'Choose one' })).toHaveAttribute('href', '#/settings/plugins/lister')
  // Every line has its own place, below the bar and inside its row, and the time stays in its card.
  expect(await active.locator('.batch').first().evaluate(e => { const r = (q: string) => e.querySelector(q)!.getBoundingClientRect(), row = r('.now'), text = r('.now .what'); return row.top >= r('.meter').bottom && text.top >= row.top - 1 && text.bottom <= row.bottom + 1 }), 'lines overlap').toBe(true)
  expect(await page.locator('.done1 time').evaluate(e => e.getBoundingClientRect().right <= e.closest('.set1')!.getBoundingClientRect().right)).toBe(true)
  // It moves while the page is open, without anything else having changed.
  far = 0.8; await expect(active).toContainText('80%')
  await page.getByText('Show which').click(); await expect(page.locator('details .lines')).toContainText("Finder couldn't go through a video"); await expect(page.locator('details .lines')).toContainText('The video ends early')
  const did = page.locator('.done1'); await expect(did).toContainText('Found 6 moments and 2 tags'); await expect(did).toContainText('Finder went through a video'); await expect(did).toContainText('Looking at places and clothes 14 s'); await expect(did).toContainText('1 min 35 s'); await expect(did.getByRole('link', { name: 'Silver road' })).toHaveAttribute('href', '#/scene/6'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/work-${test.info().project.name}.png`, fullPage: true })
})

test('a plugin that cannot start says why, and is tried again when asked, on its own page and under background work', async ({ page }) => {
  const by = { plugin: 'finder', name: 'Finder', task: 'moments' }, asks = { adds: ['moments'], reads: ['scene.video'], store: 0, sites: [], gpu: false }
  let cant: object | null = { why: 'It stopped before it was ready', last: "No module named 'example'", missing: false, machine: 'Attic', next: Math.floor(Date.now() / 1000) + 290, asleep: false }, tries = 0
  await page.route('**/api/v1/jobs', route => route.fulfill({ json: { running: [], waiting: [{ kind: 'plugin', only: 'finder:moments', count: 6, done: 0, by, ...(cant ? { held: 'cant_start', cant } : {}) }], paused: false, failed_total: 0, failed: [], recent: [] } }))
  await page.route('**/api/v1/plugins', route => route.fulfill({ json: [{ id: 'finder', name: 'Finder', version: '1.0.0', state: 'on', problem: null, asks, granted: asks, settings: {}, help: {}, choices: {}, scans: { new: false, keep: 'ask' }, selection: { query: {}, limit: null }, media: 0, media_bytes: 0, store_bytes: 0, place: 'away', workers: [], source: null, before: null, runtime: null, trial: false, cant }] }))
  await page.route('**/api/v1/plugins/finder/labels', route => route.fulfill({ json: [] }))
  await page.route('**/api/v1/plugins/finder/try', route => { tries++; cant = null; return route.fulfill({ status: 204 }) })
  await page.goto('/#/settings/work'); const said = page.getByRole('note').filter({ hasText: 'so its work waits' })
  await expect(said).toContainText('Finder can’t start on Attic'); await expect(said).toContainText("No module named 'example'"); await expect(said).toContainText('in about 5 minutes'); await noSideScroll(page)
  await expect(page.locator('.lines[aria-live]')).toContainText('6 scenes')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/cant-work-${test.info().project.name}.png` })
  await said.getByRole('link', { name: 'Its settings' }).click()
  const card = page.locator('[data-plugin="finder"]'); await expect(card.getByRole('note').filter({ hasText: 'so its work waits' })).toContainText('Finder can’t start on Attic'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/cant-settings-${test.info().project.name}.png` })
  await card.getByRole('button', { name: 'Try now' }).click(); await expect(card.getByRole('button', { name: 'Try now' })).toHaveCount(0); expect(tries).toBe(1)
  // One that isn't set up on this server isn't started there, and says what else there is.
  cant = { why: "It needs Python 3.12, which isn't set up for it here", last: null, missing: true, machine: null, next: Math.floor(Date.now() / 1000) + 20, asleep: false }
  await page.goto('/#/settings/work'); await page.reload(); await expect(said).toContainText('Finder isn’t set up on this server'); await expect(said).toContainText('let it run on a worker machine'); await expect(said).toContainText('in less than a minute')
})
test('work of a plugin that indexes videos has words of its own, and any other says whose it is', async ({ page }) => {
  const work = (task: string, name: string) => ({ kind: 'plugin', only: `${name.toLowerCase()}:${task}`, by: { plugin: name.toLowerCase(), name, task } })
  const eyes = work('frame-embeddings', 'Eyes'), odd = work('something-new', 'Oddity')
  const job = { ...eyes, id: 41, name: 'Paper kite.mp4', title: 'Paper kite', cover: null, scene: 4, performer: null, machine: 'Attic', since: 1, done: null, left: null, note: null, glimpse: null, files: null, pictures: null, parts: [] }
  const ended = { name: 'Blue window.mp4', title: null, scene: 5, performer: null, machine: null, result: null, at: 2, seconds: 1, parts: [] }
  await page.route('**/api/v1/jobs', route => route.fulfill({ json: { running: [job], waiting: [{ ...eyes, count: 6, done: 3 }, { ...odd, count: 2, done: 0 }], paused: false, failed_total: 1,
    failed: [{ ...eyes, id: 40, name: 'Silver road.mp4', title: null, scene: 6, performer: null, error: 'The video ends early' }], recent: [{ ...ended, ...eyes, id: 39, ok: true }, { ...ended, ...odd, id: 38, ok: false }] } }))
  await page.goto('/#/settings/work'); const active = page.locator('.lines[aria-live]'), did = page.locator('.done1')
  await expect(active).toContainText('Eyes is indexing what videos look like'); await expect(active).toContainText('3 of 10 scenes')
  await expect(active).toContainText('Oddity is working'); await expect(active).toContainText('2 jobs to do'); await expect(active).not.toContainText('Plugin work')
  await expect(did).toContainText('Eyes indexed a video'); await expect(did).toContainText("Oddity couldn't finish a job")
  await page.getByText('Show which').click(); await expect(page.locator('details .lines')).toContainText("Eyes couldn't index a video"); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/work2-${test.info().project.name}.png` })
})

test('the log shows what the server did, and can be filtered', async ({ page }) => {
  await page.goto('/#/settings/work'); await expect(page.locator('.sbody h2').first()).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Recently done' })).toBeVisible()
  await page.getByRole('link', { name: 'The whole log' }).click()
  const log = page.getByRole('log', { name: 'Log lines' })
  await expect(log.locator('.l').first()).toBeVisible()
  await page.getByRole('searchbox', { name: 'Only lines with' }).fill('made pictures nothing-like-this')
  await expect(log).toContainText('No lines with these words')
  await page.getByRole('searchbox', { name: 'Only lines with' }).fill('pictures')
  await expect(log.locator('.l').first()).toContainText('pictures'); await noSideScroll(page)
  await page.getByRole('group', { name: 'Which lines' }).getByRole('button', { name: 'Errors' }).click()
  await expect(page.getByRole('switch', { name: 'Follow new lines' })).toBeVisible()
})

test('the changes made are listed, and each run has its own page', async ({ page }) => {
  await page.goto('/#/changes'); await expect(page.getByRole('tab', { name: 'Changes' })).toHaveAttribute('aria-selected', 'true'); await noSideScroll(page)
  const first = page.locator('.chr').first()
  if (await first.count()) { await first.click(); await expect(page.getByRole('group', { name: 'Show' })).toBeVisible(); await noSideScroll(page); await page.getByRole('link', { name: 'All changes' }).click(); await expect(page.getByRole('tab', { name: 'Changes' })).toHaveAttribute('aria-selected', 'true') }
})

test('the files of the app come packed, for who takes that', async ({ page }) => {
  await page.goto('/#/scenes'); const file = new URL((await page.locator('script[src*="/assets/"]').first().getAttribute('src'))!, page.url()).href
  const ask = async (how: string) => { const r = await page.request.get(file, { headers: { 'accept-encoding': how } }); expect(r.headers()['content-type']).toContain('javascript'); expect(r.headers()['cache-control']).toContain('immutable'); return [r.headers()['content-encoding'], await r.text()] }
  const [none, plain] = await ask('identity'); expect(none).toBeUndefined()
  for (const how of ['gzip', 'br']) expect(await ask(how), how).toEqual([how, plain])
  expect((await ask('gzip, deflate, br'))[0]).toBe('br')
})

test('a list opened before comes back at once, and starts loading when its link is pressed', async ({ page }) => {
  const asked: string[] = []
  // The first page of each; the next ones load as the list is scrolled.
  page.on('request', r => { if (/\/api\/v1\/(performers\/query|studios|tags)$/.test(new URL(r.url()).pathname) && !r.postData()?.includes('"offset"')) asked.push(new URL(r.url()).pathname) })
  await page.goto('/#/performers'); await expect(page.locator('a.person').first()).toBeVisible()
  await page.goto('/#/scenes'); await expect(page.locator('main .card').first()).toBeVisible()
  const before = asked.length
  await page.goto('/#/performers'); await expect(page.locator('a.person').first()).toBeVisible()
  expect(asked.length, 'nothing changed, so nothing is asked again').toBe(before)
  // Pressing a link starts the list before the press ends.
  await page.goto('/#/scenes'); await expect(page.locator('main .card').first()).toBeVisible()
  const link = page.locator('a[href="#/studios"]').filter({ visible: true }).first()
  if (await link.count()) {
    await link.hover(); await page.mouse.down()
    await expect.poll(() => asked.includes('/api/v1/studios')).toBe(true)
    await page.mouse.up(); await expect(page.locator('a.stl-card').first()).toBeVisible()
  }
})

test('performers are listed, found and rated, and each has a page with their scenes', async ({ page }, info) => {
  await open(page)
  await (phone(page) ? page.locator('#dock') : page.locator('#bar')).getByRole('link', { name: 'Performers' }).click()
  await expect(page.locator('main h1:visible')).toHaveText(/^Performers/); await expect(page.locator('.person').first()).toBeVisible(); await noSideScroll(page)
  await page.locator('.head .sel select:visible').selectOption('name'); await expect(page.locator('.person .name').first()).toHaveText('Ada Birch')
  await page.getByRole('searchbox', { name: 'Find a performer' }).fill('cleo'); await expect(page.locator('.person')).toHaveCount(1)
  await page.locator('.person').click()
  await expect(page.locator('.id h1')).toHaveText('Cleo Marsh'); await noSideScroll(page)
  await expect(page.locator('.sizes')).toContainText('36DD'); await expect(page.locator('.sizes')).toContainText('Fake'); await expect(page.locator('.facts').nth(1)).toContainText('Breast typeFake'); await expect(page.locator('.facts').first()).toContainText('Born')
  await expect(page.locator('.hero ~ .grid .card').first()).toBeVisible()
  await page.getByRole('button', { name: 'Filter scenes' }).click(); await expect(page.locator('.chip', { hasText: 'Cleo Marsh' }).first()).toBeAttached()
  // Every kind of client runs at once against the same server, so each rates someone of its own.
  const id = 1 + info.parallelIndex
  await page.goto(`/#/performer/${id}`); const name = await page.locator('.id h1').textContent()
  const rating = page.getByRole('slider', { name: 'My rating' }), heart = page.getByRole('button', { name: 'Favourite', exact: true })
  // Tapping the fourth star gives 8 of 10.
  if ((await rating.inputValue()) !== '80') {
    const stars = page.locator('.stars5'), b = (await stars.boundingBox())!, position = { x: b.width * 0.79, y: b.height / 2 }
    await Promise.all([page.waitForResponse(r => r.url().includes('/me/ratings')), phone(page) ? stars.tap({ position }) : stars.click({ position })])
  }
  if ((await heart.getAttribute('aria-pressed')) === 'false') await Promise.all([page.waitForResponse(r => r.url().includes('/me/favorites')), heart.click()])
  await page.reload(); await expect(rating).toHaveValue('80'); await expect(page.locator('.rate .score')).toHaveText('8/10'); await expect(heart).toHaveAttribute('aria-pressed', 'true')
  await page.goto('/#/performers'); await page.getByRole('searchbox', { name: 'Find a performer' }).fill(''); await filters(page); await page.locator('#side').getByRole('checkbox', { name: 'Favourites' }).check(); await closeFilters(page)
  await expect(page.locator('.person', { hasText: name! }).locator('.stars')).toHaveText('★ 8')
})

test('Filter is in the same place on every page, and opens the filters of what is listed', async ({ page }) => {
  await page.goto('/#/performer/3'); await expect(page.locator('.id h1')).toBeVisible()
  const button = () => page.locator(phone(page) ? '#dfilter' : '#filter')
  if (page.viewportSize()!.width < 1080 || phone(page)) { await button().click(); await expect(page).toHaveURL(/#\/scenes$/); await expect(page.locator('#side h2')).toBeInViewport() }
  await page.goto('/#/performers'); await filters(page); await expect(page.locator('#side')).toContainText('Favourites'); await closeFilters(page)
})

test('performer sort reversal keeps the filter and can be reopened', async ({ page }, info) => {
  await page.goto('/#/performers')
  const head = page.locator('#main .head:visible')
  const sort = head.getByRole('combobox', { name: 'Sort' })
  const direction = head.getByRole('button', { name: /^Sort direction/ })
  const names = page.locator('.person .name')
  await page.getByRole('searchbox', { name: 'Find a performer' }).fill('Bir')
  await expect(names).toHaveText(['Ada Birch'])
  await page.getByRole('searchbox', { name: 'Find a performer' }).fill('a')
  await sort.selectOption('name')
  await expect(names.first()).toHaveText('Ada Birch')
  await direction.press('Enter')
  const reversed = ['Edda Frost', 'Dora Vale', 'Cleo Marsh', 'Bea Linden', 'Ada Birch']
  await expect(names).toHaveText(reversed)
  await filters(page)
  const saved = page.locator('#side').getByRole('group', { name: 'Saved filters' })
  const title = 'Reverse names ' + info.project.name + ' ' + info.retry
  await saved.getByRole('button', { name: 'Save current filter' }).click()
  await saved.getByLabel('Filter name').fill(title)
  await saved.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(saved.getByRole('button', { name: title, exact: true })).toHaveAttribute('aria-pressed', 'true')
  await closeFilters(page)
  await page.reload()
  await expect(direction).toHaveAccessibleName('Sort direction: descending')
  await sort.selectOption('age')
  await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  await filters(page)
  await saved.getByRole('button', { name: 'Saved filters' }).click()
  await saved.getByRole('button', { name: title, exact: true }).click()
  await expect(direction).toHaveAccessibleName('Sort direction: descending')
  await expect(sort).toHaveValue('name')
  await expect(names).toHaveText(reversed)
})

test('tags are turned around within what they are in, and what is above them stays there', async ({ page }) => {
  await page.goto('/#/tags'); const head = page.locator('#main .head:visible'), direction = head.getByRole('button', { name: /^Sort direction/ }), sort = head.getByRole('combobox', { name: 'Sort' })
  const tags = (await (await page.request.get('/api/v1/tags')).json()).tags as { id: number; name: string; scenes: number; parents: number[]; category: string | null }[]
  await expect(direction).toHaveAccessibleName('Sort direction: descending'); await direction.click(); await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  // Those with as many go by name, whichever way it goes.
  const few = [...tags].sort((a, b) => a.scenes - b.scenes || a.name.localeCompare(b.name)), group = page.locator('.tgroup').first(), every = group.getByRole('button', { name: 'Show all' })
  if (await every.count()) await every.click()
  const seen = await group.locator('.tile b').allTextContents(); expect(seen.length).toBeGreaterThan(5); expect(seen).toEqual(few.map(t => t.name).filter(n => seen.includes(n)))
  // The head holds a lot here: nothing in it lies over anything else.
  expect(await head.evaluate(h => { const all = [...h.children].map(e => e.getBoundingClientRect()).filter(r => r.width && r.height); return all.filter((a, i) => all.some((b, j) => j > i && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1)).length })).toBe(0)
  // In the tree the open ones stay open, and children change places under their parent.
  await head.getByRole('button', { name: 'Tree' }).click(); await sort.selectOption('name'); await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  const tree = page.getByRole('tree', { name: 'Tags' }), bycat = page.getByLabel('Under their categories'); if (await bycat.count()) await bycat.uncheck()
  const parent = tags.find(t => tags.filter(c => c.parents.includes(t.id)).length > 1)!, kids = tags.filter(c => c.parents.includes(parent.id)).map(c => c.name).sort((a, b) => a.localeCompare(b))
  const rows = () => tree.locator('.tname b').allTextContents(), below = async () => { const l = await rows(), i = l.indexOf(parent.name); return l.slice(i + 1).filter(n => kids.includes(n)) }
  // It may be below something itself.
  for (let i = 0; i < 4 && !(await tree.getByRole('button', { name: 'Open ' + parent.name, exact: true }).count()); i++) await tree.getByRole('button', { name: /^Open / }).first().click()
  await tree.getByRole('button', { name: 'Open ' + parent.name, exact: true }).click(); expect(await below()).toEqual(kids)
  await direction.click(); await expect.poll(below).toEqual([...kids].reverse()); await expect(tree.getByRole('button', { name: 'Close ' + parent.name, exact: true })).toBeVisible()
  await page.reload(); await expect(direction).toHaveAccessibleName('Sort direction: descending'); await expect.poll(below).toEqual([...kids].reverse()); await noSideScroll(page)
  await sort.selectOption('moments'); await expect(direction).toHaveAccessibleName('Sort direction: descending'); await sort.selectOption('name'); await expect(direction).toHaveAccessibleName('Sort direction: ascending')
})

test('the filters of performers are found by typing, show how much is chosen, and a tap on a choice goes to it', async ({ page }) => {
  await page.goto('/#/performers'); const people = page.locator('.person'); await expect(people.first()).toBeVisible(); await filters(page)
  const side = page.locator('#side'), find = side.getByLabel('Find a filter'), finds = side.locator('.finds'), chip = side.locator('.picked .chip'), part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: new RegExp('^\\s*' + name) }) })
  // By its name, by another word for it, by its part, and by what can be chosen in it.
  await find.fill('height'); await expect(finds.getByLabel('Height, cm from')).toBeVisible(); await find.fill('bra'); await expect(finds.getByLabel('Cup from')).toBeVisible(); await find.fill('looks'); await expect(finds.getByRole('group', { name: 'Tattoos' })).toBeVisible()
  await find.fill('fak'); await expect(finds.getByRole('button')).toHaveText(['Fake']); await noSideScroll(page)
  await find.press('Enter'); await expect(chip).toHaveText(['Breasts: Fake']); await find.press('Enter'); await expect(chip).toHaveCount(1)
  // Enter chooses nothing that wasn't named.
  await find.fill('butt'); await find.press('Enter'); await expect(chip).toHaveCount(1)
  await find.fill('nothing like this'); await expect(finds.getByRole('status')).toBeVisible(); await find.press('Escape'); await expect(finds).toHaveCount(0)
  await expect(part('Body').getByLabel('1 chosen')).toBeVisible(); const fake = side.getByRole('group', { name: 'Breasts', exact: true, includeHidden: true }).getByRole('button', { name: 'Fake', includeHidden: true }); await expect(fake).toBeHidden()
  await chip.getByRole('button', { name: 'Breasts: Fake', exact: true }).click(); await expect(fake).toBeFocused(); await expect(chip).toHaveCount(1)
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(part('Body').getByLabel('1 chosen')).toHaveCount(0); await closeFilters(page)
})

test('performers are found by the studio, tags and more of a scene they are in', async ({ page }, info) => {
  await page.goto('/#/performers'); const people = page.locator('.person'); await expect(people.first()).toBeVisible(); await filters(page)
  const side = page.locator('#side'), chip = side.locator('.picked .chip'), n = page.locator('#main .head:visible h1 .n'), headers = { origin: new URL(page.url()).origin }, everyone = (await n.textContent())!
  const part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: new RegExp('^\\s*' + name) }) }).last()
  const facets = async (filter: object | null) => (await (await page.request.post('/api/v1/scenes/facets', { headers, data: { filter, limit: 500 } })).json()) as { studios: { id: number; name: string }[]; tags: { id: number; name: string }[] }
  const found = async (in_scenes: object) => String(((await (await page.request.post('/api/v1/performers/query', { headers, data: { in_scenes, limit: 1 } })).json()) as { total: number }).total)
  const studio = (await facets(null)).studios.at(-1)!, made = { field: 'studio', op: 'any', value: [studio.id], children: true }
  // Found by typing, and chosen with Enter.
  const find = side.getByLabel('Find a filter'); await find.fill(studio.name); await expect(side.locator('.finds li .what').first()).toHaveText(studio.name); await find.press('Enter')
  await expect(chip).toHaveText(['Scene: ' + studio.name]); await expect(n).toHaveText(await found({ all: [made] })); await find.fill('')
  // What else can be chosen is what scenes of that studio have, and one scene has to have all of it.
  const tag = (await facets(made)).tags[0], row = part('Tags of the scene').locator('li').first(); await expect(row.locator('.what')).toHaveText(tag.name); await row.locator('.yes').click()
  await expect(chip).toHaveText(['Scene: ' + studio.name, 'Scene: ' + tag.name]); await expect(n).toHaveText(await found({ all: [{ field: 'tags', op: 'any', value: [tag.id], children: true }, made] })); await expect(part('Their scenes').getByLabel('2 chosen')).toBeVisible(); await noSideScroll(page)
  await side.getByLabel('Length, min from').fill('1'); await side.getByLabel('Length, min from').press('Tab'); await expect(chip).toHaveCount(3); await side.getByLabel('Not watched yet', { exact: true }).check(); await expect(chip).toHaveCount(4); const kept = await chip.allInnerTexts(), total = (await n.textContent())!
  // A tap goes to where it was chosen, and changes nothing.
  await chip.getByRole('button', { name: 'Scene: ' + studio.name, exact: true }).click(); await expect(part('Studios').locator('li').first().locator('.yes')).toBeFocused(); await expect(chip).toHaveCount(4)
  // Saved, and the same after a reload.
  const title = `In scenes ${info.project.name} ${info.retry}`, saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(chip).toHaveCount(0); await expect(n).toHaveText(everyone); await button(title).click(); await expect(chip).toHaveText(kept); await expect(n).toHaveText(total)
  await page.reload(); await filters(page); await expect(chip).toHaveText(kept); await expect(n).toHaveText(total)
  for (const f of (await (await page.request.get('/api/v1/me/filters')).json() as { id: number; name: string }[]).filter(f => f.name === title)) await page.request.delete('/api/v1/me/filters/' + f.id, { headers })
})

for (const at of ['studios', 'tags'] as const) test(`${at} are found by the scenes they have, and who is in them`, async ({ page }, info) => {
  await page.goto('/#/' + at); const side = page.locator('#side'), n = page.locator('#main .head:visible h1 .n'), chip = side.locator('.picked .chip'), headers = { origin: new URL(page.url()).origin }
  await expect(n).toHaveText(/\d/); await filters(page); const everything = (await n.textContent())!, part = (name: string) => side.locator('details').filter({ has: page.locator('summary', { hasText: new RegExp('^\\s*' + name) }) }).last()
  const all = ((l: { id: number; parent: number | null }[] | { tags: { id: number; parent: null }[] }) => ('tags' in l ? l.tags : l))(await (await page.request.get('/api/v1/' + at)).json())
  // What scenes that fit have. A studio is there too when only one below it has such a scene.
  const want = async (filter: object) => {
    const f = (await (await page.request.post('/api/v1/scenes/facets', { headers, data: { filter, limit: 5000 } })).json()) as Record<string, { id: number }[]>, ids = new Set<number>()
    for (const x of f[at]) for (let i: number | null | undefined = x.id; i != null && !ids.has(i); i = at === 'studios' ? all.find(s => s.id === i)?.parent : null) ids.add(i)
    return String(ids.size)
  }
  const row = part('Performers').locator('li').last(), name = (await part('Performers').locator('li .what').first().textContent())!, who = ((await (await page.request.post('/api/v1/scenes/facets', { headers, data: { limit: 5000 } })).json()) as { performers: { id: number; name: string }[] }).performers.find(p => p.name === name)!
  await expect(row).toBeVisible(); await part('Performers').locator('li .yes').first().click(); await expect(chip).toHaveText(['Scene: ' + name]); const one = { field: 'performers', op: 'any', value: [who.id], children: false }; await expect(n).toHaveText(await want({ all: [one] }))
  // One scene has to fit all of it.
  await side.getByLabel('Year of the scene from').fill('2018'); await side.getByLabel('Year of the scene from').press('Tab'); await expect(chip).toHaveCount(2); await expect(n).toHaveText(await want({ all: [one, { field: 'date', op: 'gte', value: '2018' }] })); await expect(part('Their scenes').getByLabel('2 chosen')).toBeVisible(); await noSideScroll(page)
  await part('With a performer who is…').getByLabel('Performer’s age from').fill('20'); await part('With a performer who is…').getByLabel('Performer’s age from').press('Tab'); await expect(chip).toHaveCount(3); await expect(n).toHaveText(await want({ all: [one, { field: 'date', op: 'gte', value: '2018' }, { performer: { age: [20, null] } }] })); const total = (await n.textContent())!, chips = await chip.allInnerTexts()
  const title = `Scenes of ${at} ${info.project.name} ${info.retry}`, saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await expect(chip).toHaveCount(0); await expect(n).toHaveText(everything)
  // The numbers can be the same with and without it, so what was chosen is waited for.
  await button(title).click(); await expect(chip).toHaveText(chips); await expect(n).toHaveText(total)
  await page.reload(); await expect(n).toHaveText(total); await filters(page); await expect(chip).toHaveText(chips)
  for (const f of (await (await page.request.get('/api/v1/me/filters')).json() as { id: number; name: string }[]).filter(f => f.name === title)) await page.request.delete('/api/v1/me/filters/' + f.id, { headers })
})

test('filters of studios are saved, and come back with the search and the order', async ({ page }, info) => {
  await page.goto('/#/studios'); const names = page.locator('.stl-card b:visible'), side = page.locator('#side'), chip = side.locator('.picked .chip'), sort = page.locator('#main .head:visible').getByRole('combobox', { name: 'Sort' }), box = page.locator('#q')
  await expect(names.first()).toBeVisible(); const title = `Studios ${info.project.name} ${info.retry}`, saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  await sort.selectOption('name'); await box.fill('a'); await filters(page); await side.getByLabel('Not linked to a database').check(); await side.getByLabel('Its own scenes from').fill('1'); await expect(chip).toHaveCount(2); const was = await names.allInnerTexts()
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await side.getByRole('button', { name: 'Clear', exact: true }).click(); await closeFilters(page); await box.fill(''); await sort.selectOption('scenes'); await page.reload(); await expect(names.first()).toBeVisible()
  await filters(page); await button('Saved filters').click(); await button(title).click()
  await expect(box).toHaveValue('a'); await expect(sort).toHaveValue('name'); await expect(names).toHaveText(was)
  await filters(page); await expect(chip).toHaveText(['Not linked to a database', 'Its own scenes 1 or more']); await noSideScroll(page)
  for (const f of (await (await page.request.get('/api/v1/me/filters')).json() as { id: number; name: string }[]).filter(f => f.name.endsWith(title))) await page.request.delete('/api/v1/me/filters/' + f.id, { headers: { origin: new URL(page.url()).origin } })
})

test('a saved filter of studios that this page can’t show leaves what is chosen alone', async ({ page }, info) => {
  await page.goto('/#/studios'); await expect(page.locator('.stl-card:visible').first()).toBeVisible(); const side = page.locator('#side'), name = `Unknown ${info.project.name} ${info.retry}`, headers = { origin: new URL(page.url()).origin }
  const made = await page.request.post('/api/v1/me/filters', { headers, data: { page: 'studios', name, query: { only: ['something else'] } } }); expect(made.status()).toBe(201)
  await filters(page); await side.getByLabel('Not linked to a database').check(); const saved = side.getByRole('group', { name: 'Saved filters' })
  await saved.getByRole('button', { name: 'Saved filters', exact: true }).click(); await saved.getByRole('button', { name, exact: true }).click(); await expect(saved.getByRole('alert')).toContainText('unchanged'); await expect(side.locator('.picked .chip')).toHaveText(['Not linked to a database'])
  await page.request.delete('/api/v1/me/filters/' + (await made.json() as { id: number }).id, { headers })
})

test('performers are filtered by anything about them', async ({ page }) => {
  await page.goto('/#/performers'); await expect(page.locator('.person').first()).toBeVisible()
  await filters(page); const side = page.locator('#side')
  await side.locator('summary', { hasText: 'Looks' }).click(); await side.getByLabel('Height, cm from').fill('175'); await side.getByLabel('Height, cm from').press('Enter')
  await expect(page.locator('.person')).toHaveCount(2)
  await side.locator('summary', { hasText: 'Body' }).click(); await side.getByRole('group', { name: 'Breasts', exact: true }).getByRole('button', { name: 'Fake' }).click()
  await expect(page.locator('.person .name')).toHaveText(['Cleo Marsh'])
  await side.getByRole('button', { name: 'Clear' }).click(); await expect(page.locator('.person')).toHaveCount(6)
  await noSideScroll(page); await closeFilters(page)
})

test('tags are shown in groups and as a tree, filtered, and each has a page', async ({ page }) => {
  await page.goto('/#/tags'); await expect(page.locator('.tile').first()).toBeVisible()
  await expect(page.locator('main h1:visible')).toContainText('15')
  await page.getByRole('button', { name: 'Tree' }).click()
  const tree = page.getByRole('tree', { name: 'Tags' })
  const toggle = tree.getByRole('button', { name: 'Open Place' })
  expect(await page.evaluate(() => Array.from(document.styleSheets).flatMap(s => Array.from(s.cssRules))
    .filter((r): r is CSSStyleRule => r instanceof CSSStyleRule && r.selectorText === 'button.twist::before')
    .map(r => r.style.borderTopStyle))).toEqual(['solid'])
  // A theme extension may override the border color in a later rule.
  await page.addStyleTag({ content: 'button.twist::before { border-color: gray }' })
  expect(await toggle.evaluate(el => {
    const s = getComputedStyle(el, '::before')
    return [s.borderTopWidth, s.borderRightWidth, s.borderBottomWidth, s.borderLeftWidth]
  })).toEqual(['0px', '2px', '2px', '0px'])
  await expect(tree.getByRole('treeitem').filter({ hasText: 'Beach' })).toHaveCount(0)
  await tree.getByRole('button', { name: 'Open Place' }).click()
  await expect(tree.getByRole('treeitem').filter({ hasText: 'Beach' })).toBeVisible()
  await expect(tree.getByRole('treeitem').filter({ hasText: 'Place' }).first()).toContainText('with those below')
  // Words show what fits and what is above it.
  await page.getByLabel('Find a tag').fill('seaside')
  await expect(tree.getByRole('treeitem')).toHaveText([/Place/, /Beach.*also Seaside/])
  // A tag below two others is found in both places.
  await page.getByLabel('Find a tag').fill('city')
  await expect(tree.getByRole('treeitem')).toHaveText([/Mood/, /City/, /Place/, /City/])
  await page.getByLabel('Find a tag').fill('')
  await filters(page); await page.locator('#side').getByLabel('With moments').check()
  await expect(page.locator('main h1:visible')).toContainText('3'); await noSideScroll(page); await closeFilters(page)
  await page.goto('/#/tag/2'); await expect(page.locator('.tline h1')).toHaveText('Beach')
  await expect(page.locator('.crumbs')).toContainText('Place'); await expect(page.locator('.aka')).toContainText('Seaside')
  await expect(page.locator('.card:visible').first()).toBeVisible(); await noSideScroll(page)
  await page.locator('.crumbs a', { hasText: 'Place' }).click(); await expect(page.locator('.tline h1')).toHaveText('Place')
  await expect(page.locator('.trel')).toContainText('Forest')
  // Filter on a tag's page opens the filters of the tags.
  await page.locator(phone(page) ? '#dfilter' : '#filter').click(); await expect(page).toHaveURL(/#\/tags$/); await expect(page.locator('#side')).toContainText('Place in the tree')
  await closeFilters(page); await page.goBack(); await expect(page.locator('.tline h1')).toHaveText('Place')
  const all = Number(await page.locator('.head .n').last().innerText())
  await page.getByLabel('With the tags below it').uncheck(); await expect(page.locator('.head .n').last()).not.toHaveText(String(all))
})

test('tags are filtered by where they are in the tree, their other names and how much they are used', async ({ page }, info) => {
  await open(page); type T = { name: string; scenes: number; total: number; moments: number; aliases: string[]; id: number; parents: number[]; children: number[] }
  const all = ((await (await page.request.get('/api/v1/tags')).json()) as { tags: T[] }).tags, place = all.find(t => t.name === 'Place')!
  const side = page.locator('#side'), n = page.locator('#main .head:visible h1 .n'), chip = side.locator('.picked .chip'), clear = () => side.getByRole('button', { name: 'Clear', exact: true }).click()
  await page.goto('/#/tags'); await expect(n).toHaveText(String(all.length)); await filters(page)
  // Below Place, in groups and in the tree, where Place itself is only there to show where they are.
  const below = all.filter(t => place.children.includes(t.id)); expect(below.length).toBeGreaterThan(1)
  await side.getByLabel('Anywhere below a tag').fill('place'); await side.locator('.tpick .sug button').first().click()
  await expect(chip).toHaveText(['Below Place']); await expect(n).toHaveText(String(below.length)); await noSideScroll(page)
  await page.getByRole('group', { name: 'View' }).getByRole('button', { name: 'Tree', includeHidden: true }).dispatchEvent('click')
  const rows = page.locator('.tree .trow[data-id]'); await expect(rows.filter({ hasNot: page.locator('xpath=self::*[contains(@class,"dim")]') }).first()).toBeAttached()
  await expect(page.locator(`.tree .trow.dim[data-id="${place.id}"]`)).toHaveCount(1); await expect(n).toHaveText(String(below.length))
  await page.getByRole('group', { name: 'View' }).getByRole('button', { name: 'Groups', includeHidden: true }).dispatchEvent('click')
  // Saved, and the same after a reload.
  await side.getByLabel('Scenes with the tag itself from').fill('30'); const both = below.filter(t => t.scenes >= 30).length
  await expect(chip).toHaveText(['Below Place', 'Scenes with the tag itself 30 or more']); await expect(n).toHaveText(String(both))
  const saved = side.getByRole('group', { name: 'Saved filters' }), title = `Under Place ${info.project.name} ${info.retry}`, button = (name: string) => saved.getByRole('button', { name, exact: true })
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await clear(); await expect(n).toHaveText(String(all.length)); await expect(side.getByLabel('Scenes with the tag itself from')).toHaveValue('')
  await page.reload(); await filters(page); await button('Saved filters').click(); await button(title).click(); await expect(n).toHaveText(String(both))
  await filters(page); await expect(chip).toHaveText(['Below Place', 'Scenes with the tag itself 30 or more']); await clear()
  const mine = (await (await page.request.get('/api/v1/me/filters')).json()) as { id: number; name: string }[]; await page.request.delete('/api/v1/me/filters/' + mine.find(f => f.name === title)!.id, { headers: { origin: new URL(page.url()).origin } })
  // Scenes only through a tag below, and other names.
  await side.getByLabel('Scenes only through tags below from').fill('1'); await expect(n).toHaveText(String(all.filter(t => t.total > t.scenes).length)); await clear()
  await side.getByLabel('Moments from').fill('1'); await expect(n).toHaveText(String(all.filter(t => t.moments > 0).length)); await clear()
  await side.getByLabel('With other names', { exact: true }).check(); await expect(n).toHaveText(String(all.filter(t => t.aliases.length).length)); await closeFilters(page)
  await page.getByLabel('Find a tag', { exact: true }).first().fill('seaside'); await expect(n).toHaveText('1'); await expect(page.locator('.tile')).toContainText('also Seaside')
})

test("a scene's moments show their own picture, also one that is made a little later", async ({ page }) => {
  await page.clock.install()
  const list: { id: number; seconds: number }[] = (await (await page.request.get('/api/v1/scenes/4')).json()).moments_list, m = list[0]
  let ready = false; const asked: string[] = []
  await page.route(`**/api/v1/moments/${m.id}/picture?*`, r => {
    asked.push(r.request().url())
    return ready ? r.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"/>' }) : r.fulfill({ status: 404 })
  })
  const pic = page.locator('.mk').first().locator('.pic')
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Moments' }).click(); await pic.scrollIntoViewIfNeeded()
  // It isn't there yet, and no other picture is shown in its place. On a slow computer it may have been asked for again by now.
  await expect.poll(() => asked.length).toBeGreaterThan(0); expect(new URL(asked[0]).searchParams.get('at')).toBe(String(m.seconds)); await expect(pic.locator('.cut9')).toHaveCount(0)
  // One that never comes is given up after a few times.
  await expect.poll(async () => { await page.clock.runFor(8100); return pic.locator('img').count() }, { timeout: 15_000, intervals: [200] }).toBe(0); expect(asked).toHaveLength(5)
  // Asked again on the next visit, where it comes a little later.
  await page.reload(); await pic.scrollIntoViewIfNeeded(); await expect.poll(() => asked.length).toBeGreaterThan(5)
  ready = true
  await expect.poll(async () => { await page.clock.runFor(1100); return pic.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth) }).toBeGreaterThan(0); expect(asked.length).toBeGreaterThan(6)
})

test('a moment pressed while its picture is asked for again still plays', async ({ page }) => {
  await page.route('**/api/v1/moments/*/picture?*', r => r.fulfill({ status: 404 }))
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Moments' }).click(); const go = page.locator('.mkgo').first(); await go.scrollIntoViewIfNeeded(); await expect(go.locator('img')).toBeAttached()
  await page.evaluate(() => { const w = window as unknown as { hits: number }; w.hits = 0; addEventListener('click', e => { if ((e.target as Element).closest('.mkgo')) w.hits++ }, true) })
  const b = (await go.locator('.pic').boundingBox())!, old = (await go.locator('img').elementHandle())!; await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2); await page.mouse.down()
  await expect.poll(() => old.evaluate(e => e.isConnected)).toBe(false); await page.mouse.up()
  expect(await page.evaluate(() => (window as unknown as { hits: number }).hits)).toBe(1)
})

test('files that are there more than once, and those without a fingerprint, can be asked for', async ({ page }) => {
  const side = page.locator('#side'), box = side.locator('.cnd'), many = async (field: string, value: boolean) => String((await (await page.request.post('/api/v1/scenes/query', { data: { filter: { field, op: 'eq', value }, limit: 0 }, headers: { origin: new URL(page.url()).origin } })).json()).total)
  await open(page); await filters(page)
  for (const [typed, how, field] of [['duplicate', 'yes', 'duplicate'], ['perceptual', 'no', 'looks']]) {
    await side.getByLabel('Find a filter').fill(typed); await side.locator('.finds .cnd-row').first().click()
    await box.getByLabel('How', { exact: true }).selectOption({ label: how }); await expect(box.locator('.hint2')).toContainText('would match'); await box.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(page.locator('#side h2 .n')).toHaveText(await many(field, how === 'yes')); await noSideScroll(page); await side.getByRole('button', { name: 'Clear' }).click()
  }
})

test('a moment is found by the tags of its scene, apart from its own', async ({ page }) => {
  const n = page.locator('#main .head h1 .n:visible'), side = page.locator('#side'), all = async (filter: unknown) => (await (await page.request.post('/api/v1/moments/query', { data: { filter, limit: 0 }, headers: { origin: new URL(page.url()).origin } })).json()).total as number
  await page.goto('/#/moments'); await expect(n).toHaveText('150'); await filters(page)
  const own = side.locator('section').filter({ has: page.getByRole('heading', { name: 'Moment tags', exact: true }) }), its = side.locator('section').filter({ has: page.getByRole('heading', { name: 'Tags of the scene', exact: true }) })
  const first = its.locator('li .yes').first(), name = (await first.locator('.what').innerText()).trim(), count = Number(await first.locator('i').innerText())
  await first.click(); await expect(page.locator('#side h2 .n')).toHaveText(String(count)); await expect(own.locator('li.in')).toHaveCount(0); await expect(its.locator('li.in')).toHaveCount(1); await noSideScroll(page)
  await closeFilters(page); await expect(page.locator('#main .head:visible .chip')).toHaveText('Scene: ' + name); await expect(n).toHaveText(String(count))
  await filters(page); await own.getByRole('button', { name: /^Bicycle/ }).click(); await expect(own.locator('li.in')).toHaveCount(1)
  const names = (await (await page.request.post('/api/v1/moments/facets', { data: { limit: 500 }, headers: { origin: new URL(page.url()).origin } })).json()) as Record<string, { id: number; name: string }[]>
  const id = (l: string, x: string) => ({ field: l === 'tags' ? 'tags' : 'scene.tags', op: 'any', value: [names[l].find(t => t.name === x)!.id], children: true })
  await expect(page.locator('#side h2 .n')).toHaveText(String(await all({ all: [id('tags', 'Bicycle'), id('scene_tags', name)] })))
})

test('moments are listed and filtered by their own tags, and open their scene at that time', async ({ page }) => {
  const n = page.locator('#main .head h1 .n:visible')
  await page.goto('/#/moments'); await expect(page.locator('#main .card:visible').first()).toBeVisible()
  await expect(n).toHaveText('150')
  await filters(page); await page.locator('#side').getByRole('button', { name: /^Bicycle/ }).click()
  await expect(page.locator('#side h2 .n')).toHaveText('50'); await noSideScroll(page); await closeFilters(page)
  // Stash's picture of it, and a cover for those that have none yet.
  const one = page.locator('.mark1[data-id="41"]')
  await one.scrollIntoViewIfNeeded()
  await expect(one.locator('img')).toHaveJSProperty('complete', true)
  expect(await one.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0)
  await expect(one).toContainText('Bicycle'); await expect(one.locator('.len')).toHaveText('0:10')
  await one.locator('a.cover').click(); await expect(page).toHaveURL(/#\/scene\/4\/10$/)
  const video = page.locator('.player video')
  if (await video.evaluate((v: HTMLVideoElement) => !!v.canPlayType('video/mp4; codecs="avc1.640033,mp4a.40.2"'))) {
    await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeCloseTo(10)
    await expect(video).toHaveJSProperty('paused', true)
    await page.getByRole('tab', { name: 'Moments' }).click(); await page.locator('.mkgo').first().click()
    await expect.poll(() => video.evaluate((v: HTMLVideoElement) => [v.paused, v.currentTime < 10])).toEqual([false, true])
  }
  await page.goBack(); await expect(n).toHaveText('50')
  // The scenes keep their own filters.
  await page.goto('/#/scenes'); await expect(total(page)).toHaveText('150')
})

for (const [at, first, second, chips, sort, other] of [
  ['scenes', 'Not watched yet', 'Favourites', ['Not watched yet', 'Favourites'], 'title', 'scenes'],
  ['moments', 'Not watched yet', 'Favourite scenes', ['Not watched yet', 'Favourite scenes'], 'title', 'markers'],
  ['performers', 'Favourites', 'Men', ['Favourites', 'Not men'], 'name', 'performers'],
  ['tags', 'Used once', 'Without a category', ['Used once', 'Without a category'], 'name', 'tags'],
] as const) test(`filters are removed, cleared and saved the same way on ${at}`, async ({ page }, info) => {
  await open(page); await page.goto('/#/' + at)
  const side = page.locator('#side'), head = page.locator('#main .head:visible').first(), chip = side.locator('.picked .chip'), n = page.locator(phone(page) ? '#dcount' : '#count')
  const saved = side.getByRole('group', { name: 'Saved filters' }), button = (name: string) => saved.getByRole('button', { name, exact: true })
  const direction = head.getByRole('button', { name: /^Sort direction/ }), title = `Two of ${at} ${info.project.name} ${info.retry}`
  await head.getByRole('combobox', { name: 'Sort' }).selectOption(sort)
  await direction.click(); await expect(direction).toHaveAccessibleName('Sort direction: descending')
  await page.locator('#q').fill('a')
  const kept = async () => { await expect(page.locator('#q')).toHaveValue('a'); await expect(head.getByRole('combobox', { name: 'Sort' })).toHaveValue(sort); await expect(direction).toHaveAccessibleName('Sort direction: descending') }
  await filters(page)
  await side.getByLabel(first, { exact: true }).click(); await side.getByLabel(second, { exact: true }).click()
  await expect(chip).toHaveText([...chips]); await expect(head.locator('.chip')).toHaveCount(2); await expect(n).toHaveText('2'); await noSideScroll(page)
  await button('Save current filter').click(); await saved.getByLabel('Filter name').fill(title); await button('Save').click(); await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await button('Saved filters').click()
  // One goes, the other stays, and the focus goes on to it.
  await chip.first().getByRole('button', { name: 'Remove ' + chips[0], exact: true }).click()
  await expect(chip).toHaveText([chips[1]]); await expect(n).toHaveText('1'); await expect(chip.getByRole('button', { name: 'Remove ' + chips[1], exact: true })).toBeFocused()
  await expect(side.getByLabel(first, { exact: true })).not.toBeChecked(); await expect(saved.getByText('Edited')).toBeVisible(); await kept()
  await side.getByRole('button', { name: 'Clear', exact: true }).click()
  await expect(chip).toHaveCount(0); await expect(n).toHaveCount(0); await kept()
  expect(await page.evaluate(() => !!document.activeElement?.closest('#side,#filter'))).toBe(true)
  // The saved one is as it was.
  await button('Saved filters').click(); await button(title).click(); await expect(n).toHaveText('2'); await kept()
  await filters(page); await expect(chip).toHaveText([...chips]); await expect(saved.getByText('Edited')).toHaveCount(0)
  // Also from the head of the list, where nothing else is open.
  await closeFilters(page); await head.getByRole('button', { name: 'Remove ' + chips[0], exact: true }).click(); await head.getByRole('button', { name: 'Remove ' + chips[1], exact: true }).click()
  await expect(head.locator('.chip')).toHaveCount(0); await expect(page.locator(phone(page) ? '#dfilter' : '#filter:visible,#side .x:visible,.saved .toggle:visible').first()).toBeVisible()

  // One with a condition this page has no control for stays as it is: shown as a whole, or refused without touching what is chosen.
  const headers = { origin: new URL(page.url()).origin }, name = 'Unknown ' + title
  const query = at === 'performers' ? { sort: 'name', hair: ['Teal'] } : { q: '', sort: at === 'tags' ? 'name' : 'created_at', filter: { all: [{ field: at === 'tags' ? 'name' : 'title', op: 'contains', value: 'a' }] } }
  const made = await page.request.post('/api/v1/me/filters', { headers, data: { page: other, name, query } }); expect(made.status()).toBe(201)
  await filters(page); await button('Saved filters').click(); await button(name).click()
  if (at !== 'tags') { await expect(n).toHaveText('1'); await filters(page); await expect(chip).toHaveText([at === 'performers' ? 'Hair: Teal' : name]) }
  else { await expect(saved.getByRole('alert')).toContainText('Your current filters are unchanged'); await kept() }
  const all = await (await page.request.get('/api/v1/me/filters')).json() as { id: number; name: string; query: unknown }[]
  expect(all.find(f => f.name === name)!.query).toEqual(query)
  for (const f of all.filter(f => f.name.endsWith(title))) await page.request.delete('/api/v1/me/filters/' + f.id, { headers })
})

test('performers who lack something are found, picked all at once, and leave the list once it is filled in', async ({ page }) => {
  await open(page)
  const headers = { origin: new URL(page.url()).origin }, ask = async (missing: string[]) => (await (await page.request.post('/api/v1/performers/query', { headers, data: { missing, limit: 500 } })).json()) as { total: number; items: { id: number }[] }
  const chip = page.locator('#main .head:visible .chip'), people = page.locator('.person'), lacks = page.locator('#side').getByRole('group', { name: 'Details missing' })
  await page.goto('/#/performers'); await expect(people.first()).toBeVisible(); await filters(page)
  for (const [name, missing] of [['Photo', ['photo']], ['Birthday', ['photo', 'birthdate']], ['Database link', ['photo', 'birthdate', 'database']]] as const) {
    await lacks.getByRole('button', { name, exact: true }).click(); await expect(lacks.getByRole('button', { name, exact: true })).toHaveAttribute('aria-pressed', 'true')
    await expect(chip).toHaveCount(missing.length); await expect(people).toHaveCount((await ask([...missing])).total)
  }
  await expect(chip).toHaveText(['Missing: Photo', 'Missing: Birthday', 'Missing: Database link']); await noSideScroll(page)
  await page.locator('#side').getByRole('button', { name: 'Clear', exact: true }).click(); await lacks.getByRole('button', { name: 'Birthday', exact: true }).click(); await closeFilters(page)
  const n = (await ask(['birthdate'])).total; await expect(chip).toHaveText(['Missing: Birthday']); await expect(people).toHaveCount(n)
  await page.reload(); await expect(chip).toHaveText(['Missing: Birthday']); await expect(people).toHaveCount(n)
})

test('saved filters keep editable choices across reloads', async ({ page }, info) => {
  await open(page)
  // A first try that stopped halfway leaves its filters behind, and a name can be used only once.
  const headers = { origin: new URL(page.url()).origin }, names = ['Watch later ', 'Old filter '].map(n => n + info.project.name)
  for (const f of (await (await page.request.get('/api/v1/me/filters')).json()) as { id: number; name: string }[]) if (names.some(n => f.name === n || f.name === n + ' again')) await page.request.delete('/api/v1/me/filters/' + f.id, { headers })
  const head = page.locator('#main .head:visible')
  const direction = head.getByRole('button', { name: /^Sort direction/ })
  await head.getByRole('combobox', { name: 'Sort' }).selectOption('date')
  await direction.click()
  await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  await filters(page)
  const side = page.locator('#side'), saved = side.getByRole('group', { name: 'Saved filters' })
  const button = (name: string) => saved.getByRole('button', { name, exact: true })
  const title = 'Watch later ' + info.project.name, renamed = title + ' again'
  await side.getByLabel('Not watched yet', { exact: true }).check()
  await button('Save current filter').click()
  await saved.getByLabel('Filter name').fill(title)
  await button('Save').click()
  await expect(button(title)).toHaveAttribute('aria-pressed', 'true')
  await button('Manage ' + title).click(); await button('Rename').click()
  await saved.getByLabel('Filter name').fill(renamed); await button('Rename').click()
  await expect(button(renamed)).toBeVisible()
  await side.getByLabel('Favourites', { exact: true }).check()
  await button('Manage ' + renamed).click(); await button('Update').click(); await button('Update').click()
  await expect(button(renamed)).toHaveAttribute('aria-pressed', 'true')
  await side.getByRole('button', { name: 'Clear', exact: true }).click()
  await page.reload(); await filters(page)
  await button('Saved filters').click(); await button(renamed).click()
  await filters(page)
  await expect(side.getByLabel('Not watched yet', { exact: true })).toBeChecked()
  await expect(side.getByLabel('Favourites', { exact: true })).toBeChecked()
  await button('Saved filters').click()
  await button('Manage ' + renamed).click(); await button('Delete').click(); await button('Delete').click()
  await expect(button('Saved filters')).toBeEnabled()
  await expect(button(renamed)).toHaveCount(0)
  await closeFilters(page)
  await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  await noSideScroll(page)

  const legacy = 'Old filter ' + info.project.name
  const created = await page.request.post('/api/v1/me/filters', {
    headers: { origin: new URL(page.url()).origin },
    data: { page: 'scenes', name: legacy, query: { sort: 'title' } },
  })
  expect(created.status()).toBe(201)
  await page.reload(); await filters(page)
  await button('Saved filters').click(); await button(legacy).click()
  await expect(head.getByRole('combobox', { name: 'Sort' })).toHaveValue('title')
  await expect(direction).toHaveAccessibleName('Sort direction: ascending')
  await page.request.delete('/api/v1/me/filters/' + (await created.json()).id, {
    headers: { origin: new URL(page.url()).origin },
  })
})

test('a plugin says what it may do before it is on, and the portraits it makes move as this device chooses', async ({ page }, info) => {
  // The made-up library has no plugin, so the server's answers are played here.
  const asks = { adds: ['portrait-clip'], reads: ['performer.photo'], store: 10_000_000, sites: [], gpu: false }
  let p = { id: 'portraits', name: 'Moving portraits', version: '1.0.0', state: 'off', asks, granted: null as typeof asks | null, media: 0, media_bytes: 0, store_bytes: 0, problem: null, settings: { fps: 15 }, help: { fps: 'Frames a second' }, place: 'here', workers: [] as number[], selection: { query: { sort: 'scenes' }, limit: null as number | null } }
  await page.route('**/api/v1/plugins**', async route => {
    const r = route.request()
    if (r.method() === 'PUT') { const b = r.postDataJSON(); if (b.on != null) p = { ...p, state: b.on ? 'on' : 'off', granted: b.on ? asks : p.granted }; if (b.selection) p = { ...p, selection: b.selection }; if (b.place) p = { ...p, place: b.place }; if (b.workers) p = { ...p, workers: b.workers } }
    await route.fulfill({ json: r.method() === 'GET' ? [p] : p })
  })
  let machines: { id: number; name: string; created_at: number; seen_at: number | null; job: number | null; joined: boolean; state: string | null; system: object; asleep: boolean; wakes: boolean; waking: string | null; folders?: object[]; load?: object | null }[] = []
  await page.route('**/api/v1/workers', async route => {
    const r = route.request()
    if (r.method() === 'POST') { machines = [{ id: 1, name: r.postDataJSON().name, created_at: 0, seen_at: null, job: null, joined: false, state: null, system: {}, asleep: false, wakes: false, waking: null }]; return route.fulfill({ json: { id: 1, name: r.postDataJSON().name, code: 'MADEUP1234', until: 0, path: '/api/v1/work/join/MADEUP1234' } }) }
    await route.fulfill({ json: machines })
  })
  // Everyone hears which plugins are on, so the setting it needs shows, marked as the plugin's.
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json()
    await route.fulfill({ response: r, json: { ...j, made_by: p.state === 'on' ? [{ kind: 'portrait-clip', plugin: p.id, name: p.name }] : [] } })
  })
  // A plugin job that runs, with its own picture and note.
  const glimpse = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  await page.route('**/api/v1/jobs/7/glimpse**', route => route.fulfill({ body: glimpse, contentType: 'image/png' }))
  await page.route('**/api/v1/jobs', async route => {
    const r = await route.fetch(), j = await r.json()
    await route.fulfill({ response: r, json: { ...j, running: [{ id: 7, kind: 'plugin', only: null, name: null, title: null, cover: null, since: 0, done: 0.4, files: null, pictures: null, parts: [], note: 'Painting out the background', glimpse: '/api/v1/jobs/7/glimpse?n=2' }] } })
  })
  // Its own address opens the page at it, with what turns it on at hand.
  await page.goto('/#/settings/plugins/portraits')
  const row = page.locator('[data-plugin="portraits"]')
  await expect(row.getByRole('button', { name: 'Allow and turn on' })).toBeFocused(); await expect(row).toBeInViewport()
  await expect(row).toContainText('Frames a second')
  await expect(row).toContainText("Reads performers' photos"); await expect(row).toContainText('Reaches no other sites'); await noSideScroll(page)
  await row.getByRole('button', { name: 'Allow and turn on' }).click()
  await expect(row.getByRole('button', { name: 'Turn off' })).toBeVisible()
  await row.getByRole('spinbutton', { name: 'At most this many performers' }).fill('20'); await row.getByRole('spinbutton', { name: 'At most this many performers' }).press('Tab')
  await expect.poll(() => p.selection.limit).toBe(20)
  // Its heavy work can go to worker machines, which are added under Background work.
  await row.getByRole('group', { name: 'Where it runs' }).getByRole('button', { name: 'Elsewhere' }).click()
  await expect(row).toContainText('Only on the worker machines picked below'); await expect(row).toContainText('No worker machines yet')

  // There, while it works, its own picture and note show. A machine added there gets a line to run on it, once.
  await page.goto('/#/settings/work')
  await expect(page.getByRole('img', { name: 'Painting out the background' })).toBeVisible()
  await page.getByRole('textbox', { name: 'Name' }).fill('Upstairs'); await page.getByRole('button', { name: 'Add worker machine' }).click()
  await expect(page.getByRole('status')).toContainText(/curl -fsSL http:\/\/.+\/api\/v1\/work\/join\/MADEUP1234 \| sh/); await expect(page.locator('.sbody')).toContainText('Waiting for its setup line to run'); await noSideScroll(page)
  // Each system has its line, and the new ones say that they are.
  const runs = page.getByRole('group', { name: 'What Upstairs runs' }), told = page.getByRole('status')
  await runs.getByRole('button', { name: 'Windows (beta)' }).click()
  await expect(told).toContainText(/irm 'http:\/\/.+\/api\/v1\/work\/join\/MADEUP1234\?on=windows' \| iex/); await expect(told).toContainText('in PowerShell'); await expect(told).toContainText('little tested'); await noSideScroll(page)
  if (process.env.SHOT) { await told.scrollIntoViewIfNeeded(); await page.screenshot({ path: `${process.env.SHOT}/systems-${info.project.name}.png` }) }
  await runs.getByRole('button', { name: 'Mac (beta)' }).click()
  await expect(told).toContainText(/curl .+ \| sh/); await expect(told).toContainText('Apple chip')

  // One that sleeps doesn't say it is ready, but how waking it goes.
  machines = [{ ...machines[0], joined: true, state: 'Ready', seen_at: 1, asleep: true, wakes: true, waking: "Couldn't wake it: no answer" }]
  await page.reload()
  await expect(page.locator('#s-machines')).toContainText("Couldn't wake it: no answer"); await expect(page.locator('#s-machines')).toContainText('Alcova wakes it when a job needs it')
  await expect(page.locator('#s-machines')).not.toContainText('Ready'); await noSideScroll(page)
  // One that has the library too says whether it finds it.
  const has = (there: string, found: boolean | null) => ({ here: '/mnt' + there, there, found })
  await page.route('**/api/v1/server/load', route => route.fulfill({ json: { load: { cpu: 0.31, memory_used: 11e9, memory_total: 16e9, gpu: null, at: 0 } } }))
  machines = [{ ...machines[0], asleep: false, waking: null, load: { cpu: 0.124, memory_used: 8e9, memory_total: 32e9, gpu: { busy: 0.87, memory_used: 5e9, memory_total: 8e9 }, at: 0 }, folders: [has('/media/videos', true), has('/media/a-long-name-for-a-folder/of/videos', false)] }]
  await page.reload()
  // How busy it is, and this server, which has no graphics card to speak of.
  const busy = page.getByRole('group', { name: 'How busy Upstairs is' }), own = page.locator('#s-busy')
  await expect(busy.getByRole('meter', { name: 'Processor' })).toHaveAttribute('aria-valuenow', '12'); await expect(busy).toContainText('8.0 GB of 32 GB')
  await expect(busy.getByRole('meter', { name: 'Graphics card' })).toHaveAttribute('aria-valuenow', '87'); await expect(page.locator('#s-machines')).toContainText('Awake · Ready')
  await expect(own.getByRole('meter')).toHaveCount(2)
  if (process.env.SHOT) { await page.locator('#s-machines').scrollIntoViewIfNeeded(); await page.screenshot({ path: `${process.env.SHOT}/load-${info.project.name}.png` }) }
  await expect(page.locator('#s-machines')).toContainText('Reads /media/videos itself'); await expect(page.locator('#s-machines')).toContainText("Can't find /media/a-long-name-for-a-folder/of/videos, so files are copied"); await noSideScroll(page)

  // The plugin picks it.
  await page.goto('/#/settings/plugins')
  await row.getByRole('switch', { name: 'Use Upstairs' }).click()
  await expect.poll(() => p.workers).toEqual([1]); await noSideScroll(page)

  // A scene's own file plays the part of the first performer's clip.
  const type = 'video/mp4; codecs="avc1.640033"'
  const plan = await page.evaluate(async () => (await fetch('/api/v1/scenes/4/playback', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ hevc: false, ac3: false, height: 0, direct: true }) })).json())
  expect(plan.how, JSON.stringify(plan)).toBe('direct')
  await page.route('**/api/v1/performers/query', async route => {
    const r = await route.fetch(), j = await r.json()
    if (j.items[0]) j.items[0].clip = { src: plan.url, type }
    await route.fulfill({ response: r, json: j })
  })
  await page.goto('/#/settings/playback')
  await expect(page.locator('.set1', { hasText: 'Moving portraits' }).getByRole('link', { name: 'Moving portraits' })).toHaveAttribute('title', 'Made by the Moving portraits plugin')
  await page.getByRole('button', { name: 'Never' }).click()
  await page.goto('/#/performers'); const first = page.locator('.person').first()
  await expect(first.locator('.photo')).toBeVisible(); await first.hover()
  await expect(first.locator('video')).toHaveCount(0)
  await page.goto('/#/settings/playback'); await page.getByRole('button', { name: 'Always' }).click()
  await page.goto('/#/performers'); await expect(first.locator('.photo')).toBeVisible()
  if (await page.evaluate(t => !!document.createElement('video').canPlayType(t), type)) await expect(first.locator('video.clip.on')).toBeVisible()
  else await expect(first.locator('video')).toHaveCount(0)
  await noSideScroll(page)
})

test('moments a plugin found wait below the scene until someone adds them or says no', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  const all = [{ id: 1, label: 'jump', tag: { id: 3, name: 'Jumping over a rather long and high fence' }, seconds: 1, end: 3, sure: 0.93 }, { id: 2, label: 'Somersault', tag: null, seconds: 2, end: null, sure: 0.31 }, { id: 3, label: 'run', tag: { id: 4, name: 'Running' }, seconds: 4, end: null, sure: null }]
  let left: typeof all = [], looking = 'no', asked = 0, undone = 0
  const sent: Record<string, number[]>[] = []
  const found = () => ({ plugin: 'Finder', looking, done: looking === 'working' ? 0.4 : null, error: null, at: looking === 'done' ? 1 : null, moments: left, tags: [] })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json()
    await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/scenes/4/found/look', route => { looking = 'working'; asked = 0; return route.fulfill({ json: found() }) })
  await page.route('**/api/v1/scenes/4/found', async route => {
    const r = route.request()
    if (r.method() === 'GET') { if (looking === 'working' && ++asked > 1) { looking = 'done'; left = all } return route.fulfill({ json: found() }) }
    const b = r.postDataJSON(); sent.push(b)
    left = b.reopen ? all.filter(m => left.includes(m) || b.reopen.includes(m.id)) : left.filter(m => ![...(b.add ?? []), ...(b.refuse ?? [])].includes(m.id))
    await route.fulfill({ json: { run: b.add?.length ? 77 : null, added: b.add?.length ?? 0, tags: 0, found: found() } })
  })
  await page.route('**/api/v1/runs/77/undo', route => { undone++; left = all; return route.fulfill({ json: {} }) })
  // The Moments page lists the scenes where some wait, and goes to them.
  await page.route('**/api/v1/moments/found?*', async route => {
    const s = await (await page.request.post('/api/v1/scenes/query', { data: { limit: 14 }, headers: { origin: new URL(page.url()).origin } })).json(), n = +new URL(route.request().url()).searchParams.get('offset')!
    await route.fulfill({ json: { plugin: 'Finder', total: 14, moments: 28, tags: 0, at: 1, ids: s.items.map((x: { id: number }) => x.id), scenes: s.items.slice(n, n + (n ? 12 : 6)).map((scene: object) => ({ scene, found: 2, tags: 0 })) } })
  })
  await page.goto('/#/moments'); const wait = page.getByRole('region', { name: 'Found moments' })
  await expect(wait.getByRole('heading')).toHaveText('Finder found 28 moments in 14 scenes'); await expect(wait.getByRole('listitem')).toHaveCount(6)
  await wait.getByRole('button', { name: 'Show more' }).click(); await expect(wait.getByRole('listitem')).toHaveCount(14); await noSideScroll(page)
  await expect(wait.getByRole('link').first()).toHaveAttribute('href', /#\/scene\/\d+\/found$/)
  await page.goto('/#/scene/4/found')
  const box = page.locator('.found'); await expect(box).toBeInViewport()
  await box.getByRole('button', { name: 'Run Finder' }).click()
  await expect(box.getByRole('status')).toHaveText('Finder is going through the video'); await expect(box.locator('.far')).toHaveText('40%'); await expect(box.getByRole('progressbar')).toBeVisible()
  await expect(box.getByRole('heading', { level: 3 })).toHaveText('3 moments to look at'); await noSideScroll(page)
  // What it isn't sure of is there, but has to be chosen.
  await expect(box.getByRole('checkbox', { name: 'Add Somersault at 0:02' })).not.toBeChecked(); await expect(box).toContainText('31% sure'); await expect(box.getByRole('button', { name: 'Choose a tag' })).toHaveCount(1)
  // Playing one goes there and answers nothing.
  await box.getByRole('button', { name: 'Play Running at 0:04' }).click(); expect(sent).toEqual([])
  // A no can be taken back.
  await box.getByRole('button', { name: 'Not Somersault at 0:02' }).click()
  await expect(box.getByRole('heading', { level: 3 })).toHaveText('2 moments to look at'); await box.getByRole('button', { name: 'Undo' }).click()
  await expect(box.getByRole('heading', { level: 3 })).toHaveText('3 moments to look at')
  // Only those chosen are added, and undoing brings them back.
  await box.getByRole('button', { name: 'Add 2 moments' }).click()
  await expect(box.getByRole('status')).toContainText('Added 2 moments'); await expect(box.getByRole('heading', { level: 3 })).toHaveText('1 moment to look at'); await noSideScroll(page)
  await box.getByRole('button', { name: 'Undo' }).click(); await expect(box.getByRole('heading', { level: 3 })).toHaveText('3 moments to look at')
  expect([sent, undone]).toEqual([[{ refuse: [2], refuse_tags: [] }, { reopen: [2], reopen_tags: [] }, { add: [1, 3], add_tags: [] }], 1])

  // The administrator chooses which tag a word of the plugin's adds.
  let tag: { id: number; name: string } | null = null; const put: unknown[] = []
  await page.route('**/api/v1/plugins', route => route.fulfill({ json: [{ id: 'finder', name: 'Finder', version: '1.0.0', state: 'on', asks: { adds: ['moments'], reads: ['scene.video'], store: 0, sites: [], gpu: false }, granted: { adds: ['moments'], reads: ['scene.video'], store: 0, sites: [], gpu: false }, media: 0, media_bytes: 0, store_bytes: 0, problem: null, settings: {}, help: {}, place: 'here', workers: [], selection: { query: {}, limit: null }, scans: { new_scenes: false, keep: 'ask' } }] }))
  await page.route('**/api/v1/plugins/finder/labels', route => { if (route.request().method() === 'PUT') { put.push(route.request().postDataJSON()); tag = { id: 3, name: 'Chosen' } } return route.fulfill({ json: [{ label: 'Somersault', tag }] }) })
  await page.goto('/#/settings/plugins'); const row = page.locator('[data-plugin="finder"]')
  await row.getByText('What it may do').click(); await expect(row).toContainText('Reads the video of the scenes it goes through')
  await row.getByText('What its words mean').click(); await expect(row).toContainText('No tag')
  await row.getByRole('button', { name: 'Change the tag for Somersault' }).click(); await noSideScroll(page)
  await row.getByRole('textbox', { name: 'Tag for Somersault' }).fill('a'); await row.locator('.sug button').first().click()
  await expect(row).toContainText('Chosen'); expect(Object.keys(put[0] as object)).toEqual(['Somersault'])
})

test('what a plugin found in many scenes is gone through one after the other', async ({ page }) => {
  test.slow() // Many steps: on a busy machine WebKit needs more than the usual time for all of them.
  // The made-up library has no plugin, so the server's answers are played here.
  type M = { id: number; label: string; tag: { id: number; name: string } | null; seconds: number; end: number | null; sure: number | null }
  const m = (scene: number, n: number, sure: number | null): M => ({ id: scene * 10 + n, label: 'run', tag: { id: 4, name: 'Running' }, seconds: n, end: null, sure })
  const all: Record<number, { moments: M[]; tags: { label: string; tag: null; sure: null }[] }> = { 4: { moments: [m(4, 1, 0.9), m(4, 2, 0.3)], tags: [] }, 6: { moments: [], tags: [{ label: 'Harbour', tag: null, sure: null }] }, 8: { moments: [m(8, 1, 0.9), m(8, 3, null)], tags: [] } }
  const wait = structuredClone(all), sent: unknown[] = [], undone: unknown[] = []; let left = 1
  const found = (i: number) => ({ plugin: 'Finder', looking: 'done', done: null, error: null, at: 1, ...wait[i] })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/moments/scan', route => route.fulfill({ json: { plugin: 'Finder', left, keep: 'ask', queued: 0, scanned: 0, without: 0 } }))
  await page.route('**/api/v1/moments/found?*', route => { const ids = [4, 6, 8].filter(i => wait[i].moments.length + wait[i].tags.length); return route.fulfill({ json: { plugin: 'Finder', total: ids.length, moments: ids.reduce((n, i) => n + wait[i].moments.length, 0), tags: ids.reduce((n, i) => n + wait[i].tags.length, 0), at: 50, scenes: [], ids } }) })
  await page.route(/\/api\/v1\/scenes\/(4|6|8)\/found$/, route => {
    const i = +route.request().url().split('/').at(-2)!
    if (route.request().method() === 'GET') return route.fulfill({ json: found(i) })
    const b = route.request().postDataJSON(); sent.push({ scene: i, ...b })
    if (b.reopen) wait[i] = structuredClone(all[i])
    else { const gone = [...b.add, ...b.refuse, ...b.add_tags, ...b.refuse_tags]; wait[i] = { moments: wait[i].moments.filter(x => !gone.includes(x.id)), tags: wait[i].tags.filter(x => !gone.includes(x.label)) } }
    return route.fulfill({ json: { run: b.add?.length || b.add_tags?.length ? 77 : null, added: b.add?.length ?? 0, tags: b.add_tags?.length ?? 0, found: found(i) } })
  })
  await page.route('**/api/v1/runs/77/undo', route => { undone.push(route.request().postDataJSON()); return route.fulfill({ json: { scenes: 1 } }) })
  // While it runs it says how many are left; at the end, what came of it.
  await page.goto('/#/scenes'); const strip = page.locator('.strip')
  await expect(strip).toContainText('Finder has 1 scene left to go through'); left = 0
  await expect(strip).toContainText('Finder found 4 moments and 1 tag in 3 scenes', { timeout: 10_000 }); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/walk0-${test.info().project.name}.png` })
  await strip.getByRole('button', { name: 'Go through them' }).click()
  const bar = page.getByRole('region', { name: 'Going through what Finder found' }), head = page.locator('.found h3')
  await expect(page).toHaveURL(/#\/scene\/4\/found$/); await expect(bar.getByRole('status')).toHaveText('1 of 3'); await expect(head).toHaveText('2 moments to look at'); await noSideScroll(page)
  if (process.env.SHOT) { await page.waitForTimeout(1500); await page.screenshot({ path: `${process.env.SHOT}/walk1-${test.info().project.name}.png` }) }
  // There is room for the pictures between the player and the bar, and the menu is back afterwards.
  const inView = () => expect.poll(() => page.evaluate(() => { const top = Math.max(0, document.querySelector('.stage')!.getBoundingClientRect().bottom), p = document.querySelector('.found li .pic')?.getBoundingClientRect(), b = document.querySelector('.walk')!.getBoundingClientRect().top; return !!p && p.top >= top && p.bottom <= b })).toBe(true)
  await inView()
  // Other ticks than it came with.
  const ticks = page.locator('.fpick input'); await page.locator('.fpick').nth(0).click(); await page.locator('.fpick').nth(1).click()
  await expect(ticks.nth(0)).not.toBeChecked(); await expect(ticks.nth(1)).toBeChecked()
  // What has no tick is refused with it, and the next scene is there.
  await bar.getByRole('button', { name: 'Add 1 and go on' }).click()
  await expect(page).toHaveURL(/#\/scene\/6\/found$/); await expect(bar.getByRole('status')).toHaveText('2 of 3'); await expect(head).toHaveText('1 tag to look at')
  // It is still there after a reload, and Undo goes back to the scene before.
  await page.reload(); await expect(bar.getByRole('status')).toHaveText('2 of 3')
  await bar.getByRole('button', { name: 'Undo' }).click(); await expect(page).toHaveURL(/#\/scene\/4\/found$/); await expect(head).toHaveText('2 moments to look at')
  await inView(); await expect(ticks.nth(0)).not.toBeChecked(); await expect(ticks.nth(1)).toBeChecked()
  await expect(page.locator('.found')).toContainText('Taken back.')
  await page.keyboard.press('g'); await expect(page).toHaveURL(/#\/scene\/6\/found$/)
  await expect(head).toHaveText('1 tag to look at'); await bar.getByRole('button', { name: 'Later' }).click()
  // There is one way back: to a scene left for later there is nothing to undo.
  await expect(page).toHaveURL(/#\/scene\/8\/found$/); await expect(bar.getByRole('button', { name: 'Undo' })).toHaveCount(0); await bar.getByRole('button', { name: 'Back' }).click()
  await expect(page).toHaveURL(/#\/scene\/6\/found$/); await expect(bar.getByRole('button', { name: 'Undo' })).toBeVisible(); await expect(bar.getByRole('button', { name: 'Back' })).toHaveCount(0); await bar.getByRole('button', { name: 'Later' }).click()
  await expect(page).toHaveURL(/#\/scene\/8\/found$/); await expect(head).toHaveText('2 moments to look at'); await bar.getByRole('button', { name: 'None of these' }).click()
  // At the end it says what came of it, and goes back to what was left.
  await expect(bar.getByRole('status')).toHaveText('1 left for laterAdded 1 moment'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/walk2-${test.info().project.name}.png` })
  // Undo there shows them again too, though the page got shorter meanwhile.
  await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' })); await bar.getByRole('button', { name: 'Undo' }).click()
  await expect(head).toHaveText('2 moments to look at'); await inView(); await bar.getByRole('button', { name: 'None of these' }).click()
  await expect(bar.getByRole('status')).toHaveText('1 left for laterAdded 1 moment')
  await bar.getByRole('button', { name: 'Go through it' }).click(); await expect(head).toHaveText('1 tag to look at'); await bar.getByRole('button', { name: 'Add 1 and go on' }).click()
  await expect(bar.getByRole('status')).toHaveText('That was allAdded 1 moment and 1 tag'); await bar.getByRole('button', { name: 'Done' }).click()
  await expect(page).toHaveURL(/#\/moments$/); await expect(bar).toHaveCount(0)
  const add = { scene: 4, add: [42], add_tags: [], refuse: [41], refuse_tags: [] }, none = { scene: 8, add: [], add_tags: [], refuse: [81, 83], refuse_tags: [], run: 77 }
  expect(sent).toEqual([{ ...add, run: null }, { scene: 4, reopen: [41], reopen_tags: [] }, { ...add, run: 77 }, none, { scene: 8, reopen: [81, 83], reopen_tags: [] }, none, { scene: 6, add: [], add_tags: ['Harbour'], refuse: [], refuse_tags: [], run: 77 }])
  expect(undone).toEqual([{ scenes: [4], changed: true }])
  // One's way back isn't every scene, and what was seen isn't said again.
  await page.goBack(); await expect(page).toHaveURL(/#\/scenes$/); await expect(strip).toHaveCount(0)
})

test('coming back to a scene that was answered says so, and it can be taken back there', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  const all = [{ id: 1, label: 'run', tag: { id: 4, name: 'Running' }, seconds: 1, end: null, sure: 0.9 }], wait: Record<number, typeof all> = { 4: all, 6: all }, undone: unknown[] = []; let refuses = true
  const found = (i: number) => ({ plugin: 'Finder', looking: 'done', done: null, error: null, at: 1, moments: wait[i], tags: [] })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route(/\/api\/v1\/scenes\/(4|6)\/found$/, route => {
    const i = +route.request().url().split('/').at(-2)!, get = route.request().method() === 'GET'; if (!get) wait[i] = []
    return route.fulfill({ json: get ? found(i) : { run: 77, added: 1, tags: 0, found: found(i) } })
  })
  await page.route('**/api/v1/runs/77/undo', route => { if (refuses) return route.fulfill({ status: 500, json: { error: { code: 'x', message: 'It broke', field: null } } }); undone.push(route.request().postDataJSON()); wait[4] = all; return route.fulfill({ json: { scenes: 1 } }) })
  await page.addInitScript(() => { sessionStorage.walk ??= JSON.stringify({ ids: [4, 6], run: null, did: [] }) })
  await page.goto('/#/scene/4/found')
  const bar = page.getByRole('region', { name: 'Going through what Finder found' }), head = page.locator('.found h3'), here = page.locator('.found .strip')
  await bar.getByRole('button', { name: 'Add 1 and go on' }).click(); await expect(page).toHaveURL(/#\/scene\/6\/found$/)
  await page.evaluate(() => location.replace('#/scene/4/found')); await expect(page).toHaveURL(/#\/scene\/4\/found$/)
  await expect(here).toContainText('Added 1 moment here'); await noSideScroll(page)
  // If it can't be taken back, the bar says why, as that is always on the screen.
  await here.getByRole('button', { name: 'Undo' }).click(); await expect(bar.getByRole('alert')).toContainText('It broke'); await noSideScroll(page); refuses = false
  await here.getByRole('button', { name: 'Undo' }).click(); await expect(head).toHaveText('1 moment to look at'); await expect(here).toHaveCount(0)
  await expect(bar.getByRole('button', { name: 'Add 1 and go on' })).toBeVisible(); expect(undone).toEqual([{ scenes: [4], changed: true }])
})

test('what a plugin found is corrected before it is added, and its words get tags', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  let tag: { id: number; name: string } | null = null; const sent: unknown[] = [], gave: unknown[] = []
  const all = () => [{ id: 1, label: 'run', tag: { id: 4, name: 'Running' }, seconds: 4, end: 9, sure: 0.9 }, { id: 2, label: 'Somersault', tag, seconds: 20, end: null, sure: 0.31 }]
  let left = [1, 2]; const found = () => ({ plugin: 'Finder', looking: 'done', done: null, error: null, at: 1, moments: all().filter(m => left.includes(m.id)), tags: [] })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/scenes/4/found', route => { if (route.request().method() === 'POST') { const b = route.request().postDataJSON(); sent.push(b); left = left.filter(i => !b.add.includes(i)); return route.fulfill({ json: { run: 77, added: b.add.length, tags: 0, found: found() } }) } return route.fulfill({ json: found() }) })
  await page.route('**/api/v1/moments/found/tags', route => { const b = route.request().postDataJSON(); if (!b.count) { gave.push(b); tag = { id: 9, name: 'Somersault' } } return route.fulfill({ json: { run: null, before: 34 } }) })
  await page.goto('/#/scene/4/found'); const box = page.locator('.found')
  // Its time and tags are set in the same editor as any moment's, and it is added like that.
  await box.getByRole('button', { name: 'Correct Somersault at 0:20' }).click(); const edit = page.getByRole('dialog', { name: 'Correct it' })
  const far = edit.getByRole('slider', { name: 'Start, far' }); for (let i = 0; i < 5; i++) await far.press('ArrowLeft'); await edit.getByRole('button', { name: 'Add an end' }).click(); await edit.getByRole('textbox', { name: 'Title' }).fill('A roll'); await noSideScroll(page)
  await edit.getByRole('button', { name: 'Save' }).click(); await expect(edit).toHaveCount(0); expect(sent).toEqual([])
  const roll = box.getByRole('listitem').filter({ hasText: 'A roll' }); await expect(roll).toContainText('0:15–0:25'); await expect(roll).toContainText('Corrected'); await expect(roll.getByRole('checkbox')).toBeChecked()
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/fix-${test.info().project.name}.png` })
  if (process.env.SHOT) { await roll.scrollIntoViewIfNeeded(); await page.evaluate(() => scrollBy(0, 200)); await page.waitForTimeout(500); await page.screenshot({ path: `${process.env.SHOT}/pen-${test.info().project.name}.png` }) }
  await box.getByRole('button', { name: 'Add 2 moments' }).click(); await expect(box.getByRole('status')).toContainText('Added 2 moments')
  expect(sent).toEqual([{ add: [1, 2], add_tags: [], change: { 2: { seconds: 15, end: 25, title: 'A roll', tags: [] } } }])
  // A word without a tag gets one where it is seen, also on what was added before.
  left = [1, 2]; await page.reload(); await box.getByRole('button', { name: 'Choose a tag' }).click(); const pick = page.getByRole('dialog', { name: 'A tag for Somersault' })
  await expect(pick.getByRole('checkbox', { name: 'Also the 34 already added without a tag' })).toBeChecked(); await expect(pick.getByRole('textbox', { name: 'Use a tag you have' })).toBeVisible(); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/tag-${test.info().project.name}.png` })
  await pick.getByRole('button', { name: 'Make the tag Somersault' }).click(); await expect(pick).toHaveCount(0); await expect(box.getByRole('button', { name: 'Choose a tag' })).toHaveCount(0)
  expect(await page.evaluate(() => [...document.querySelectorAll('.found use')].filter(u => !document.querySelector(u.getAttribute('href')!)).map(u => u.getAttribute('href')))).toEqual([])
  expect(gave).toEqual([{ words: { Somersault: null }, added: true }])
})

test('tags a plugin found for the whole scene are chosen beside its moments', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  const fits = [{ label: 'Harbour', tag: { id: 5, name: 'Harbour' }, sure: null }, { label: 'Lantern room', tag: null, sure: 0.8 }, { label: 'Night', tag: { id: 6, name: 'Night' }, sure: 0.2 }]
  const all = [{ id: 1, label: 'jump', tag: { id: 3, name: 'Jumping' }, seconds: 1, end: 3, sure: 0.93 }, { id: 2, label: 'Somersault', tag: null, seconds: 2, end: null, sure: 0.31 }, { id: 3, label: 'run', tag: { id: 4, name: 'Running' }, seconds: 4, end: null, sure: null }]
  let left = all, labels = fits; const sent: Record<string, (number | string)[]>[] = []
  const found = () => ({ plugin: 'Finder', looking: 'done', done: null, error: null, at: 1, moments: left, tags: labels })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/scenes/4/found', route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: found() })
    const b = route.request().postDataJSON(); sent.push(b); const gone = [...(b.add ?? []), ...(b.refuse ?? []), ...(b.add_tags ?? []), ...(b.refuse_tags ?? [])]
    labels = b.reopen_tags?.length ? fits : labels.filter(x => !gone.includes(x.label)); left = left.filter(m => !gone.includes(m.id))
    return route.fulfill({ json: { run: b.add_tags?.length ? 77 : null, added: b.add?.length ?? 0, tags: b.add_tags?.length ?? 0, found: found() } })
  })
  // One that isn't there yet says so.
  await page.goto('/#/scene/4/found'); const box = page.locator('.found'), tags = box.getByRole('group', { name: 'Tags for the scene' })
  await expect(box.getByRole('heading', { level: 3 })).toHaveText('3 moments and 3 tags to look at'); await expect.poll(() => page.evaluate(() => { const h = document.querySelector('.fnew')!.getBoundingClientRect(), s = document.querySelector('.stage')!, over = getComputedStyle(s).position === 'sticky' ? s.getBoundingClientRect().bottom : 0; return h.top >= over && h.bottom <= innerHeight }), 'not behind the player').toBe(true)
  await expect(tags.getByRole('button', { pressed: true })).toHaveText(['Harbour', 'Lantern roomnew tag']); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/tags-${test.info().project.name}.png` })
  await tags.getByRole('button', { name: 'Not Harbour' }).click(); await expect(box.getByRole('status')).toContainText("It won't be proposed again"); await box.getByRole('button', { name: 'Undo' }).click(); await expect(tags.getByRole('button', { name: 'Harbour', exact: true })).toBeVisible()
  await tags.getByRole('button', { name: 'Night', exact: true }).click(); await box.getByRole('button', { name: 'Add 2 moments and 3 tags' }).click(); await expect(box.getByRole('status')).toContainText('Added 2 moments and 3 tags'); await expect(tags).toHaveCount(0)
  expect(sent).toEqual([{ refuse: [], refuse_tags: ['Harbour'] }, { reopen: [], reopen_tags: ['Harbour'] }, { add: [1, 3], add_tags: ['Harbour', 'Lantern room', 'Night'] }])
})

test('tracks a plugin made show below the player, and the intro is skipped to where each person chose', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here. Scene 4 is long enough to have an intro.
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') { const b = route.request().postDataJSON().settings; if ('skip_to' in b) chosen = b.skip_to; if ('skip_intro' in b) itself = b.skip_intro; return route.fulfill({ status: 204 }) }
    const r = await route.fetch(), j = await r.json()
    await route.fulfill({ response: r, json: { ...j, settings: { ...j.settings, skip_to: chosen, skip_intro: itself }, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  let chosen: string[] | null = null, itself = false, hand: number | null = null
  const row = (label: string, first: number, start = false) => ({ label, tag: null, blocks: [[first, first + 2]], scores: [0, 40, 90, 95, -1, 20], first, start })
  const rows = [row('Walking', 9), row('Jumping over a rather long and high fence', 12, true), ...['Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'].map((l, i) => row(l, 14 + i))]
  await page.route('**/api/v1/scenes/4/tracks', route => {
    const all = rows.map(({ start, ...r }) => ({ ...r, skip_to: chosen ? chosen.includes(r.label) : start })), first = all.filter(r => r.skip_to).map(r => r.first)
    return route.fulfill({ json: { plugin: 'Finder', spacing: 4, skip: hand ?? (first.length ? Math.min(...first) : null), by_hand: hand != null, rows: all } })
  })
  await page.route('**/api/v1/scenes/4/found', route => route.fulfill({ json: { plugin: 'Finder', looking: 'done', done: null, error: null, at: 1, moments: [], tags: [] } }))
  await page.route('**/api/v1/moments/words', route => route.fulfill({ json: rows.map(r => ({ label: r.label, tag: null })) }))
  await page.route('**/api/v1/scenes/4/intro', route => { hand = route.request().postDataJSON().seconds; return route.fulfill({ status: 204 }) })
  await page.goto('/#/scene/4')
  const box = page.locator('.vmore'), line = page.locator('.vline'), video = page.locator('.player video'), skip = page.locator('.player').getByRole('button', { name: 'Skip intro' }), at = () => video.evaluate((v: HTMLVideoElement) => v.currentTime)
  const shot = async (name: string) => { if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${name}-${test.info().project.name}.png`, fullPage: true }) }
  // One line stays with the video whichever part is open. Its own part has a name for each colour, and the lanes are one tap away.
  await expect(skip).toBeVisible(); await expect(line).toBeVisible(); await expect(box).toBeHidden(); expect((await line.boundingBox())!.height).toBeLessThan(80); await shot('about')
  if (phone(page)) { await page.evaluate(() => scrollTo(0, 400)); await expect(line).toBeInViewport({ ratio: 1 }); await page.evaluate(() => scrollTo(0, 0)) }
  await page.getByRole('tab', { name: 'Finder' }).click()
  await expect(box.getByRole('group', { name: 'What is in it' }).getByRole('button', { name: /^Play / })).toHaveCount(9); await expect(box.locator('.arow')).toHaveCount(0); await noSideScroll(page)
  expect((await box.boundingBox())!.height).toBeLessThan(190); await shot('line')
  await box.getByRole('button', { name: 'All lanes' }).click(); await expect(box.locator('.arow')).toHaveCount(9); await noSideScroll(page); await shot('lanes')
  // The button shows from the start until there, and goes there.
  // The WebKit used here has no H.264, so there the video stays at its start.
  const plays = await video.evaluate((v: HTMLVideoElement) => !!v.canPlayType('video/mp4; codecs="avc1.640033,mp4a.40.2"'))
  await expect(skip).toBeVisible()
  if (plays) {
    await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.readyState)).toBeGreaterThan(0)
    await skip.click(); await expect.poll(at).toBeGreaterThanOrEqual(11.9); await expect(skip).toBeHidden()
    await video.evaluate((v: HTMLVideoElement) => { v.pause(); v.currentTime = 1 }); await expect(skip).toBeVisible()
  }
  // Another choice of one's own.
  await box.getByRole('button', { name: 'Intro…' }).click(); const intro = page.getByRole('dialog', { name: 'Skip intro' }); await noSideScroll(page)
  await expect(intro.getByRole('radio', { name: 'What Finder suggests' })).toBeChecked(); await intro.getByRole('radio', { name: 'Those I choose' }).check()
  await intro.getByRole('checkbox', { name: 'Walking' }).click()
  await expect.poll(() => chosen).toEqual(['Jumping over a rather long and high fence', 'Walking']); await expect(intro.getByRole('checkbox', { name: 'Walking' })).toBeChecked(); await expect(intro.getByRole('status')).toHaveText('It goes to 0:09.')
  await shot('intro'); await noSideScroll(page)
  // Or by hand for this scene, and back to what was found.
  if (plays) { await video.evaluate((v: HTMLVideoElement) => { v.currentTime = 6 }); await intro.getByRole('button', { name: 'Ends here, at 0:06' }).click(); await expect(intro.getByRole('status')).toHaveText('It goes to 0:06, set by hand.'); expect(hand).toBe(6); await intro.getByRole('button', { name: 'As Finder found it' }).click(); await expect(intro.getByRole('status')).toHaveText('It goes to 0:09.'); expect(hand).toBe(null); await video.evaluate((v: HTMLVideoElement) => { v.currentTime = 1 }) }
  await intro.getByRole('switch', { name: 'Skip it by itself' }).click(); await expect.poll(() => itself).toBe(true); await intro.getByRole('button', { name: 'Close' }).click(); await expect(intro).toHaveCount(0)
  await expect(skip).toBeVisible()
  if (!plays) return
  await page.evaluate(() => (document.activeElement as HTMLElement)?.blur()); await page.keyboard.press('s')
  await expect.poll(at).toBeGreaterThanOrEqual(8.9); expect(await at()).toBeLessThan(12)
  // By itself as it plays from the start, with a way back. Offering to go on from before goes first, so that is taken away here.
  await page.route('**/api/v1/scenes/4', async route => { const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, my: { ...j.my, resume_at: 0 } } }) })
  await page.reload(); await expect(skip).toBeVisible(); await video.evaluate((v: HTMLVideoElement) => v.play()); await expect.poll(at).toBeGreaterThanOrEqual(8.9)
  const again = page.locator('.player').getByRole('button', { name: 'Play the intro' }); await again.click(); await expect.poll(at).toBeLessThan(8); await expect(again).toHaveCount(0)
})

test('a scene says why it waits for a plugin, can be stopped, and tells when the plugin has changed', async ({ page }) => {
  let state: Record<string, unknown> = { looking: 'no' }, stopped = 0
  const found = () => ({ plugin: 'Finder', looking: 'no', changed: false, paused: false, ahead: 0, done: null, note: null, error: null, at: null, moments: [], tags: [], ...state })
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/scenes/4/tracks', route => route.fulfill({ json: { plugin: 'Finder', spacing: 4, skip: null, by_hand: false, rows: [], upto: null } }))
  await page.route('**/api/v1/scenes/4/found', route => route.fulfill({ json: found() }))
  await page.route('**/api/v1/scenes/4/found/look', route => {
    if (route.request().method() === 'DELETE') { stopped++; if (state.looking === 'waiting') state = { looking: 'no', at: 1 }; return route.fulfill({ status: 204 }) }
    state = { looking: 'waiting', ahead: 3 }; return route.fulfill({ json: found() })
  })
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Finder' }).click()
  const box = page.locator('.found'), says = box.locator('.going').getByRole('status'), stop = box.getByRole('button', { name: 'Stop' })
  await box.getByRole('button', { name: 'Run Finder' }).click(); await expect(says).toHaveText('Waiting for 3 other scenes')
  state = { looking: 'waiting', held: 'asleep', ahead: 3 }; await expect(says).toHaveText('The machine that runs Finder is asleep or off, so this waits'); await expect(box.getByRole('progressbar')).toHaveCount(0); await expect(page.getByRole('tab', { name: 'Finder' })).not.toContainText('%'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/waits-${test.info().project.name}.png` })
  state = { looking: 'waiting', paused: true }; await expect(says).toHaveText('Work in the background is paused, so this waits')
  await stop.click(); await expect(box.locator('.going')).toHaveCount(0); expect(stopped).toBe(1); await expect(box.locator('.fend')).not.toContainText('has changed since')
  // One that is running ends at its next step, and says so until then.
  await box.getByRole('button', { name: 'Run again' }).click(); await expect(stop).toBeVisible(); state = { looking: 'working', done: 0.4, note: 'Looking' }; await expect(says).toHaveText('Looking')
  await stop.click(); await expect(box.getByRole('button', { name: 'Stopping' })).toBeDisabled(); state = { looking: 'no', at: 1, changed: true }
  await expect(box.locator('.going')).toHaveCount(0); await expect(box.locator('.fend')).toContainText('has changed since'); await noSideScroll(page)
})

test('what is seen beside what happens has its own names and lanes, and a moment says which kind it is', async ({ page }) => {
  const row = (label: string, a: number, b: number, more = {}) => ({ label, tag: null, blocks: [[a, b]], scores: [0, 40, 90, 95, 60, 20], first: a, skip_to: false, color: '#ff8800', detail: false, ...more }), sent: unknown[] = []
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/scenes/4/tracks', route => route.fulfill({ json: { plugin: 'Finder', spacing: 4, skip: null, by_hand: false, rows: [row('Walking', 4, 12), row('Running', 12, 18), row('A hat with a rather long name', 2, 9, { scores: [], color: null, detail: true }), row('Boots', 6, 16, { scores: [], color: null, detail: true })] } }))
  const m = { id: 1, seconds: 12, end: 18, label: 'Running', tag: { id: 3, name: 'Running' }, sure: 0.9, more: [{ label: 'Uphill', tag: { id: 5, name: 'Uphill' } }, { label: 'Barefoot', tag: null }] }
  await page.route('**/api/v1/scenes/4/found', route => { const w = route.request().method() === 'POST'; if (w) sent.push(route.request().postDataJSON()); const f = { plugin: 'Finder', looking: 'done', changed: false, paused: false, ahead: 0, done: null, error: null, at: 1, moments: w ? [] : [m], tags: [] }; return route.fulfill({ json: w ? { run: 77, added: 1, tags: 0, found: f } : f }) })
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Finder' }).click(); const box = page.locator('.vmore')
  // The one line is only of what happens.
  await expect(page.locator('.vline .tmost > span')).toHaveCount(2); await expect(box.getByRole('group', { name: 'What is in it' }).getByRole('button')).toHaveCount(2)
  await expect(box.getByRole('group', { name: 'Also seen' }).getByRole('button')).toHaveCount(2); await noSideScroll(page)
  await box.getByRole('button', { name: 'All lanes' }).click(); await expect(box.locator('.arow')).toHaveCount(4); await expect(box.locator('.arow .aname > span')).toHaveText(['Walking', 'Running', 'A hat with a rather long name', 'Boots']); await expect(box.getByText('Also seen')).toHaveCount(1); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/detail-${test.info().project.name}.png`, fullPage: true })
  await expect(page.locator('.found .fmore')).toHaveText('Uphill, Barefoot'); await page.getByRole('button', { name: 'Add 1 moment' }).click(); await expect(page.getByRole('status').filter({ hasText: 'Added 1 moment' })).toBeVisible(); expect(sent).toEqual([{ add: [1], add_tags: [] }])
})

test('results show every scene a plugin went through, what came of it, and what waits can be answered there', async ({ page }) => {
  const real = await page.request.get('/api/v1/scenes/4').then(r => r.json()), length = 100
  const card = (id: number, title: string) => ({ ...real, id, title, duration: length, moments: 0 }), none = { open: 0, added: 0, refused: 0 }, line = [{ from: 0, to: 40, name: 'Walking', color: '#ff8800' }, { from: 40, to: 90, name: 'A rather long name for a thing', color: '#5b9dff' }]
  const base = { at: 1, error: null, tags: none, line, sure: [], unsure: [], sure_tags: [], unsure_tags: [], run: null }
  const all = [{ ...base, scene: card(4, 'The first of them with quite a long title that has to fit somewhere'), moments: { open: 3, added: 0, refused: 0 }, words: [{ label: 'walk', tag: { id: 3, name: 'Walking' }, n: 2 }, { label: 'Leap', tag: null, n: 1 }], sure: [1, 2], unsure: [3] },
    { ...base, scene: card(5, 'Added before'), moments: { open: 0, added: 5, refused: 0 }, words: [{ label: 'Leap', tag: null, n: 5 }], run: 70 }, { ...base, scene: card(6, 'Without anything'), moments: none, words: [], line: [] }, { ...base, scene: card(7, 'Broken'), moments: none, words: [], line: [], error: 'The video ended early' }]
  const asked: string[] = [], sent: unknown[] = []
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/moments/results?*', route => {
    const q = new URL(route.request().url()).searchParams, show = q.get('show'), label = q.get('label'); asked.push(`${show} ${label ?? ''}`.trim())
    const fits = all.filter(i => (show === 'all' || (show === 'waiting' && i.moments.open) || (show === 'added' && i.moments.added) || (show === 'nothing' && i.scene.id === 6) || (show === 'failed' && i.error)) && (!label || i.words.some(w => w.label === label)))
    return route.fulfill({ json: { plugin: 'Finder', scenes: { all: 4, waiting: 1, added: 1, nothing: 1, failed: 1 }, moments: { open: 3, added: 5, refused: 0 }, tags: none, words: [{ label: 'Leap', tag: null, n: 2 }, { label: 'walk', tag: { id: 3, name: 'Walking' }, n: 1 }], total: fits.length, items: +q.get('offset')! ? [] : fits } })
  })
  await page.route('**/api/v1/scenes/4/found', route => { if (route.request().method() === 'GET') return route.fallback(); sent.push(route.request().postDataJSON()); return route.fulfill({ json: { run: 77, added: 2, tags: 0, found: {} } }) })
  await page.route('**/api/v1/runs/*/undo', route => { sent.push(route.request().url().split('/v1')[1]); return route.fulfill({ status: 204 }) })
  await page.goto('/#/results'); const list = page.getByRole('list', { name: 'Scenes' }), rows = list.getByRole('listitem'), one = rows.first(), tabs = page.getByRole('group', { name: 'Which scenes' })
  await expect(page.getByRole('heading', { name: 'Finder results' })).toBeVisible(); await expect(rows).toHaveCount(4); await expect(page.locator('.rsum')).toHaveText('4 scenes · 5 moments added · 3 moments waiting'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/results-${test.info().project.name}.png`, fullPage: true })
  await expect(one).toContainText('3 moments wait'); await expect(rows.nth(2)).toContainText('Nothing found'); await expect(rows.nth(3)).toContainText('The video ended early')
  // What it is sure of is added from here, what is left waits on, and it can be taken back.
  await one.getByRole('button', { name: 'Add 2 moments' }).click(); await expect(one.getByRole('status')).toHaveText('Added 2 moments'); await expect(one).toContainText('2 moments added · 1 moment waits'); await expect(page.locator('.rsum')).toContainText('7 moments added · 1 moment waiting')
  await one.getByRole('button', { name: 'Undo' }).click(); await expect(one.getByRole('button', { name: 'Add 2 moments' })).toBeVisible(); await expect(page.locator('.rsum')).toContainText('5 moments added · 3 moments waiting')
  expect(sent).toEqual([{ add: [1, 2], add_tags: [], refuse: [], refuse_tags: [], run: null }, '/runs/77/undo'])
  // Only some of them, and only those with one thing.
  await tabs.getByRole('button', { name: /^Failed/ }).click(); await expect(rows).toHaveCount(1); await expect(rows).toContainText('Broken'); await tabs.getByRole('button', { name: /^All/ }).click(); await expect(rows).toHaveCount(4)
  await page.getByLabel('Only scenes with').selectOption({ label: 'Walking (1)' }); await expect(rows).toHaveCount(1); expect(asked.at(-1)).toBe('all walk'); await noSideScroll(page)
  // A tap on the line goes to that place, and coming back finds the list as it was.
  const l = one.getByRole('link', { name: /^Timeline of The first/ }), b = (await l.boundingBox())!; await l.click({ position: { x: b.width / 2, y: b.height / 2 } }); await expect(page).toHaveURL(/#\/scene\/4\/(49|50|51)$/)
  await page.goBack(); await expect(rows).toHaveCount(1); await expect(page.getByLabel('Only scenes with')).toHaveValue('walk')
})

test('what a plugin is unsure of is gone through one at a time, with its times set on the pictures', async ({ page, browserName }) => {
  test.slow() // Many steps, and exact frames: on a busy machine WebKit needs more than the usual time for all of them.
  // The made-up library has no plugin, so the server's answers are played here. The videos and their frames are real. The WebKit used here has no H.264, so the video isn't looked at there.
  const card = async (id: number) => ({ ...(await page.request.get('/api/v1/scenes/' + id).then(r => r.json())), id, duration: 24, title: id === 4 ? 'A scene with quite a long title that has to fit somewhere on a phone' : 'Another', moments: 0 }), first = await card(4), other = await card(6)
  const leap = { label: 'leap', tag: { id: 4, name: 'Leaping' }, more: [] }, run = { label: 'Run', tag: null, more: [{ label: 'Fast', tag: null }] }
  const all = [{ scene: first, moment: { ...leap, id: 41, seconds: 8, end: 14, sure: 0.42 } }, { scene: first, moment: { ...leap, id: 42, seconds: 18, end: 21, sure: 0.31 } }, { scene: other, moment: { ...run, id: 61, seconds: 3, end: null, sure: 0.2 } }]
  let open = [41, 42, 61]; const sent: Record<string, unknown>[] = [], asked: string[] = []
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/moments/found/unsure?*', route => {
    const q = new URL(route.request().url()).searchParams, label = q.get('label'), fits = all.filter(m => open.includes(m.moment.id) && (!label || m.moment.label === label)); asked.push(`${label ?? ''} ${q.get('scene') ?? ''}`.trim())
    return route.fulfill({ json: { plugin: 'Finder', total: fits.length, words: [{ label: 'leap', tag: leap.tag, n: 2 }, { label: 'Run', tag: null, n: 1 }], moments: fits.slice(+q.get('offset')!) } })
  })
  await page.route(/\/api\/v1\/scenes\/(4|6)\/found$/, route => {
    if (route.request().method() === 'GET') return route.continue()
    const b = route.request().postDataJSON(); sent.push({ scene: +route.request().url().split('/').at(-2)!, ...b })
    open = [...open.filter(i => ![...(b.add ?? []), ...(b.refuse ?? [])].includes(i)), ...(b.reopen ?? []), ...(b.take_back ?? [])]
    return route.fulfill({ json: { run: b.add ? 77 : null, added: b.add?.length ?? 0, tags: 0, found: {} } })
  })
  await page.goto('/#/results/unsure')
  const word = page.getByRole('heading', { level: 1 }), where = page.locator('.rvtop [role=status]'), video = page.locator('.rvstage video.on'), start = page.getByRole('slider', { name: 'Start' }), end = page.getByRole('slider', { name: 'End' }), plays = async (from: number, to: number) => { if (browserName !== 'webkit') await expect.poll(() => video.evaluate((v: HTMLVideoElement, [from, to]) => v.muted && !v.paused && v.currentTime >= from && v.currentTime < to, [from, to])).toBe(true) }, b = (name: string) => page.getByRole('button', { name, exact: true })
  await expect(word).toHaveText('Leaping?'); await expect(where).toHaveText('1 of 3'); await expect(page.locator('.rvsay')).toContainText('42% sure')
  // All of it plays by itself, silent, from its start, and the pictures are there without a tap.
  await plays(7.9, 14.2)
  const cells = page.locator('.rvcells button'), n = await cells.count(); expect(n).toBeGreaterThan(3); await expect(page.locator('.rvcells img')).toHaveCount(n); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/unsure-${test.info().project.name}.png` })
  for (const name of ['No', 'Later', 'Yes']) await expect(b(name)).toBeInViewport({ ratio: 1 })
  const row = (await page.locator('.rvtimes').boundingBox())!, act = (await page.locator('.rvact').boundingBox())!; expect(row.y + row.height, 'the buttons cover nothing').toBeLessThanOrEqual(act.y)
  // The end is a press away, and then it begins again. A picture plays from there, and a pause stays where it is.
  await page.getByRole('button', { name: 'End 0:14' }).click(); await plays(10.9, 14.2); await plays(7.9, 10.5)
  await cells.first().click(); await plays(4.1, 7.8)
  await page.getByRole('button', { name: 'Pause' }).click(); if (browserName !== 'webkit') await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.paused && !v.seeking && v.currentTime > 4.05)).toBe(true)
  // A line is moved with the keys, or dragged. Where it is shows above it only meanwhile.
  await start.focus(); await page.keyboard.press('ArrowRight'); await expect(start).toHaveAttribute('aria-valuenow', '8.5'); await expect(page.getByRole('button', { name: /^Start 0:08/ })).toBeVisible()
  const e = (await end.boundingBox())!, strip = (await page.locator('.rvstrip').boundingBox())!
  await page.mouse.move(e.x + e.width / 2, e.y + e.height / 2); await page.mouse.down(); await page.mouse.move(strip.x + strip.width * 0.6, e.y + e.height / 2, { steps: 4 }); await expect(end.locator('em')).toBeVisible(); await page.mouse.up(); await expect(end.locator('em')).toHaveCount(0)
  const to = +(await end.getAttribute('aria-valuenow'))!; expect(to).toBeGreaterThan(10); expect(to).toBeLessThan(13); await expect(page.locator('.rvsay')).toContainText('Corrected')
  await b('Yes').click(); await expect(where).toHaveText('2 of 3'); await plays(17.9, 21.2)
  // The next is in another scene; without an end there is one line.
  await b('No').click(); await expect(word).toHaveText('Run?'); await expect(end).toHaveCount(0); await plays(2.9, 13.2); await expect(page.locator('.rvsay')).toContainText('Fast'); await noSideScroll(page)
  // Two fingers on a touchpad go anywhere in the video, also past the pictures, which widen then. It stays still there, and a line can be put there.
  if (!test.info().project.use.isMobile) {
    const stage = (await page.locator('.rvstage').boundingBox())!, value = async (l: typeof start) => +(await l.getAttribute('aria-valuenow'))!, last = await cells.last().getAttribute('title')
    const slide = async (by: number, times: number) => { await page.mouse.move(stage.x + stage.width / 2, stage.y + stage.height / 2); for (let k = 0; k < times; k++) await page.mouse.wheel(by, 0); await expect(page.locator('.jhud')).toBeHidden() }
    await slide(-300, 6); await b('Start here').click(); await expect.poll(() => value(start)).toBeLessThan(2.9); if (browserName !== 'webkit') await plays(0, 5)
    await slide(400, 14); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/unsure3-${test.info().project.name}.png` })
    await expect(b('Start here')).toBeEnabled(); await b('End here').click(); expect(await value(end)).toBeGreaterThan(17); expect(await cells.last().getAttribute('title')).not.toBe(last)
  }
  // Undo takes back one answer, not everything in the scene.
  await b('Undo').click(); await expect(where).toHaveText('2 of 3'); await expect(word).toHaveText('Leaping?'); await b('Undo').click(); await expect(where).toHaveText('1 of 3'); await expect(start).toHaveAttribute('aria-valuenow', '8.5')
  await page.keyboard.press('y'); await expect(where).toHaveText('2 of 3'); await page.keyboard.press('n'); await expect(where).toHaveText('3 of 3'); await page.keyboard.press('l')
  await expect(page.getByRole('status')).toHaveText('1 added · 1 refused · 1 left for later'); await expect(page.getByRole('list', { name: 'How often it was right' })).toHaveText(/Leaping\s*1 of 2/); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/unsure2-${test.info().project.name}.png` })
  const yes = { scene: 4, add: [41], change: { 41: { seconds: 8.5, end: to, title: null, tags: [4] } } }, no = { scene: 4, refuse: [42], run: 77 }
  expect(sent).toEqual([{ ...yes, run: null }, no, { scene: 4, reopen: [42], run: 77 }, { scene: 4, take_back: [41], run: 77 }, { ...yes, run: 77 }, no])
  // What was left comes again, and only one word or scene can be asked for.
  await page.getByRole('button', { name: 'Go through it' }).click(); await expect(where).toHaveText('1 of 1'); open = [41, 42, 61]
  await page.getByLabel('Which word').selectOption({ label: 'Leaping (2)' }); await expect(where).toHaveText('1 of 2'); await expect(word).toHaveText('Leaping?'); expect(asked.at(-1)).toBe('leap')
  await page.goto('/#/results/unsure/6'); await expect.poll(() => asked.at(-1)).toBe('6'); await page.getByRole('link', { name: 'Back to the scene' }).click(); await expect(page).toHaveURL(/#\/scene\/6\/found$/)
})

test('a look that is stopped leaves the timeline from before, and only one that is done draws it anew', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  let looking = 'done', upto: number | null = null
  const found = () => ({ plugin: 'Finder', looking, changed: false, paused: false, ahead: 0, done: looking === 'working' ? 0.4 : null, note: null, error: null, at: 1, moments: [], tags: [] })
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } }) })
  await page.route('**/api/v1/scenes/4/tracks', route => route.fulfill({ json: { plugin: 'Finder', spacing: 1, skip: null, by_hand: false, upto, rows: ['Run', 'Jump'].map((label, i) => ({ label, scores: null, blocks: [[i, i + 1]], first: i, most: 9, color: null, lane: true, tag: null })) } }))
  await page.route('**/api/v1/scenes/4/found', route => route.fulfill({ json: found() }))
  await page.route('**/api/v1/scenes/4/found/look', route => { if (route.request().method() === 'DELETE') { looking = 'no'; upto = null; return route.fulfill({ status: 204 }) } looking = 'waiting'; return route.fulfill({ json: found() }) })
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Finder' }).click()
  const box = page.locator('.found'), stop = box.getByRole('button', { name: 'Stop' }), again = box.getByRole('button', { name: 'Run again' }), line = page.locator('.vline')
  await expect(line).toBeVisible()
  // Every way it was drawn, from here on.
  await page.evaluate(() => { const w = window as unknown as { drawn: string[] }; w.drawn = []; new MutationObserver(() => { const l = document.querySelector('.vline'); if (l) for (const c of ['live', 'fresh']) if (l.classList.contains(c)) w.drawn.push(c) }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['class'] }) })
  const drawn = () => page.evaluate(() => (window as unknown as { drawn: string[] }).drawn)
  // Stopped while it waited: nothing moves.
  await again.click(); await stop.click(); await expect(box.locator('.fend')).toContainText('Stopped. This is from before')
  await page.waitForTimeout(1500); expect(await drawn()).toEqual([]); await noSideScroll(page)
  // Stopped halfway: what was there before is back at once.
  await again.click(); looking = 'working'; upto = 1; await expect(line).toHaveClass(/live/)
  await stop.click(); await expect(line).not.toHaveClass(/live/); await page.waitForTimeout(1500); expect(await drawn()).not.toContain('fresh')
  // One that gets to the end is drawn.
  await again.click(); looking = 'working'; upto = 1; await expect(line).toHaveClass(/live/); looking = 'done'; upto = null
  await expect.poll(drawn).toContain('fresh'); await expect(box.locator('.fend')).not.toContainText('Stopped')
})

test('For you lists what one hasn’t watched, says why, and follows a new favourite', async ({ page }) => {
  await open(page)
  // Whoever is in the most scenes that weren't watched, asked of the server itself.
  const api = (method: string, path: string) => page.evaluate(async ([m, p]) => { const r = await fetch('/api/v1' + p, { method: m }); return r.status === 200 ? r.json() : null }, [method, path])
  const before = await api('GET', '/me/for-you?limit=100'), had = new Set(before.items.flatMap((x: { reasons: { item: { id: number } }[] }) => x.reasons.map(r => r.item.id)))
  const who = before.items.flatMap((x: { scene: { performers: { id: number; name: string }[] } }) => x.scene.performers).find((p: { id: number }) => !had.has(p.id))
  test.skip(!who, 'everyone here is a favourite already')
  await page.getByRole('button', { name: /^Menu/ }).click(); await page.locator('#menu').getByRole('link', { name: 'For you' }).click()
  const main = page.locator('#main'), first = main.locator('.pick').first()
  await expect(main.getByRole('heading', { name: 'For you' })).toBeVisible(); await expect(first.locator('.card')).toBeVisible(); await noSideScroll(page)
  await api('PUT', `/me/favorites/performer/${who.id}`)
  try {
    await page.reload(); await expect(main.getByRole('link', { name: `Favourite: ${who.name}` }).first()).toBeVisible(); await noSideScroll(page)
    // More come while scrolling, each once.
    const total = (await api('GET', '/me/for-you?limit=1')).total
    await expect(async () => { await main.locator('.pick').last().scrollIntoViewIfNeeded(); expect(await main.locator('.pick').count()).toBe(total) }).toPass({ timeout: 20_000 })
    expect(new Set(await main.locator('.pick .card').evaluateAll(l => l.map(c => (c.closest('a') ?? c.querySelector('a'))?.getAttribute('href')))).size).toBe(total)
  } finally { await api('DELETE', `/me/favorites/performer/${who.id}`) }
})

/** A page of lists by a plugin that isn't there: its answers are played here. What it was asked for is given back. */
async function lister(page: Page, start: 'off' | 'ready', empty = false) {
  await open(page)
  const base = await page.evaluate(async () => (await fetch('/api/v1/me/for-you?limit=40')).json()), all = base.items.map((x: { scene: object }) => x.scene)
  // The made-up library has no plugin, so its answers are played here.
  let state = start, asks = 0
  const asked: boolean[] = [], lanes = [{ id: 'for-you', name: 'For you', about: 'A bit of everything.', total: 6 }, { id: 'best-bets', name: 'Best bets', about: 'The strongest matches you haven’t watched.', total: 3 }, { id: 'dormant', name: 'Dormant', about: '', total: 0 }]
  await page.route(/\/api\/v1\/me\/for-you/, async route => {
    const r = route.request()
    if (r.method() === 'PUT') { const { on } = r.postDataJSON(); asked.push(on); state = on ? 'building' : 'off'; asks = 0; return route.fulfill({ json: by() }) }
    if (state === 'building' && ++asks > 2) state = 'ready'
    if (state !== 'ready' || empty) return route.fulfill({ json: { ...base, by: by() } })
    const lane = new URL(r.url()).searchParams.get('lane') ?? 'for-you', of = lane === 'for-you' ? all.slice(0, 6) : all.slice(6, 9)
    const reasons = [{ why: 'like_performer', item: { id: 1, name: 'Someone with a rather long name' }, rating: null }, { why: 'liked_before', item: { id: 1, name: 'x' }, rating: null }, { why: 'tag', item: { id: 2, name: 'Picnic' }, rating: null }]
    await route.fulfill({ json: { total: of.length, offset: 0, revision: lane.length, items: of.map((scene: object, i: number) => ({ scene, reasons: i ? [] : reasons })), lanes, lane, by: by() } })
  })
  const by = () => ({ plugin: 'lister', name: 'Lister', state, done: state === 'building' ? 0.42 : null, at: state === 'ready' ? Math.floor(Date.now() / 1000) - 60 : null, error: null })
  // The page and its entry in the menu are called after the plugin.
  await page.route(/\/api\/v1\/me$/, async route => { const r = await route.fetch(); await route.fulfill({ json: { ...await r.json(), made_by: [{ kind: 'recommendations', plugin: 'lister', name: 'Lister' }] } }) })
  await page.reload()
  await page.getByRole('button', { name: /^Menu/ }).click(); await page.locator('#menu').getByRole('link', { name: 'Lister' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Lister')
  return asked
}

test('a plugin tries what suits the hardware, and one press uses it', async ({ page }) => {
  await open(page)
  const asks = { adds: ['moments'], reads: ['scene.video'], store: null, sites: [], gpu: true }, choices = { model: ['Fast', 'Accurate', 'Large'], look_every: ['10 seconds', '5 seconds', '2 seconds', '1 second'] }
  let settings = { model: 'Fast', look_every: '10 seconds' } as Record<string, string>, step = 0, refuse = false
  const options = choices.model.flatMap((model, i) => choices.look_every.map((look_every, j) => ({ settings: { model, look_every }, seconds: 40 + i * 20 + j * 100 })))
  const plugin = () => ({ id: 'finder', name: 'Finder', version: '1.0.0', state: 'on', problem: null, asks, granted: asks, settings, help: {}, choices, trial: true, scans: { new_scenes: false, keep: 'ask' }, selection: { query: {}, limit: null }, media: 0, media_bytes: 0, store_bytes: 0, place: 'away', workers: [], source: null, before: null, runtime: null })
  const trial = (x: object) => ({ state: 'no', done: null, note: null, held: null, error: null, tried: [], ...x })
  await page.route('**/api/v1/plugins', route => route.fulfill({ json: [plugin()] }))
  await page.route('**/api/v1/plugins/finder', route => { if (refuse) return route.fulfill({ status: 400, json: { error: { code: 'invalid', message: 'Not now', field: null } } }); settings = { ...settings, ...route.request().postDataJSON().settings }; return route.fulfill({ json: plugin() }) })
  await page.route('**/api/v1/plugin-sources', route => route.fulfill({ json: { file: 'plugins.toml', problem: null, sources: [] } }))
  await page.route('**/api/v1/plugins/finder/trial', route => {
    if (route.request().method() === 'POST') { step = 1; return route.fulfill({ json: trial({ state: 'waiting' }) }) }
    if (step) step++
    return route.fulfill({ json: !step ? trial({}) : step === 2 ? trial({ state: 'waiting', held: 'asleep' }) : step === 3 ? trial({ state: 'running', done: 0.42, note: 'Trying the large model' })
      : trial({ tried: [{ machine: 'A worker machine with a rather long name', with: 'the graphics card', at: Math.floor(Date.now() / 1000) - 5, options, suggested: 8 }] }) })
  })
  await page.goto('/#/settings/plugins/finder..speed')
  const row = page.locator('[id="s-finder..speed"]'), tried = page.locator('.tried1')
  await expect(row).toContainText('What suits this hardware'); await row.getByRole('button', { name: 'Try the speed' }).click()
  await expect(row).toContainText('asleep or off'); await expect(row.getByRole('status')).toContainText('Trying the large model, 42%'); await expect(row.getByRole('button', { name: 'Stop' })).toBeVisible()
  await expect(tried).toContainText('Model Large, look every 10 seconds'); await expect(tried).toContainText('With the graphics card, an hour of video takes about 80 s'); await noSideScroll(page)
  await tried.getByRole('button', { name: 'Use this' }).click(); await expect(tried).toContainText('In use'); expect(settings).toEqual({ model: 'Large', look_every: '10 seconds' })
  await expect(page.getByLabel('Model', { exact: true })).toHaveValue('Large')
  // Any other of them can be taken as well.
  await expect(tried.getByRole('columnheader')).toHaveText(['Look every', 'Fast', 'Accurate', 'Large']); await expect(tried.getByRole('row')).toHaveCount(5); await expect(tried.locator('td button')).toHaveText(['40 s', '60 s', '80 ssuggested', '140 s', '160 s', '3 min', '4 min', '4 min', '5 min', '6 min', '6 min', '6 min']); await noSideScroll(page)
  const one = tried.getByRole('button', { name: /^Model Fast, look every 1 second/ })
  await one.click(); await expect(tried.getByRole('button', { name: 'Use this' })).toBeVisible(); expect(settings).toEqual({ model: 'Fast', look_every: '1 second' })
  // What is in use stands out, and that it was set is said in sight of where it was pressed.
  await expect(one).toHaveAttribute('aria-pressed', 'true'); await expect(tried.locator('td [aria-pressed=true]')).toHaveCount(1)
  const said = tried.getByRole('status'); await expect(said).toHaveText('Set: model Fast, look every 1 second. It counts from the next scene on')
  // Above the table, so no bar at the bottom covers it.
  expect((await said.boundingBox())!.y).toBeLessThan((await tried.getByRole('table').boundingBox())!.y); await noSideScroll(page)
  refuse = true; await tried.getByRole('button', { name: /^Model Large, look every 5 seconds/ }).click(); await expect(tried.getByRole('alert')).toHaveText('Not now'); await expect(one).toHaveAttribute('aria-pressed', 'true')
})

test('a plugin makes lists for whoever asks', async ({ page }) => {
  const asked = await lister(page, 'off')
  const box = page.getByRole('region', { name: 'Lister' }), main = page.locator('#main'), cards = main.locator('.pick')
  // Nothing is made without a yes, and the simple list is there all along.
  await expect(box.getByRole('heading')).toHaveText('Lister can make lists for you'); await expect(cards.first()).toBeVisible(); await noSideScroll(page); expect(asked).toEqual([])
  await box.getByRole('button', { name: 'Make lists for me' }).click()
  await expect(box.getByRole('status')).toContainText('making your first lists, 42%'); await expect(cards.first()).toBeVisible()
  const lists = main.getByRole('navigation', { name: 'Lists' })
  await expect(lists.getByRole('link')).toHaveText(['For you 6', 'Best bets 3'], { timeout: 15_000 }); await expect(cards).toHaveCount(6); await noSideScroll(page)
  await expect(cards.first().locator('.why1')).toContainText('Like Someone with a rather long name, You liked it before, Picnic')
  await lists.getByRole('link', { name: 'Best bets' }).click()
  await expect(cards).toHaveCount(3); await expect(main).toContainText('The strongest matches'); await expect(lists.getByRole('link', { name: 'Best bets' })).toHaveAttribute('aria-current', 'page')
  await page.goBack(); await expect(cards).toHaveCount(6)
})

test('a plugin that knows nothing of someone yet leaves the simple list, and says so at the top', async ({ page }) => {
  await lister(page, 'ready', true)
  const main = page.locator('#main')
  await expect(main.locator('.pick').first()).toBeVisible(); await expect(main.getByRole('navigation', { name: 'Lists' })).toHaveCount(0)
  await expect(main.getByText('Lister has nothing to go by yet')).toBeInViewport(); await expect(main.locator('.made1')).toContainText('Lister last looked'); await noSideScroll(page)
})

test('a plugin stops making lists when they say so', async ({ page }) => {
  const asked = await lister(page, 'ready')
  const box = page.getByRole('region', { name: 'Lister' }), main = page.locator('#main')
  // A no is asked twice, as it deletes.
  await main.getByRole('button', { name: 'Turn off' }).click(); expect(asked).toEqual([])
  await main.getByRole('button', { name: /Delete my lists/ }).click(); await expect(box.getByRole('heading')).toHaveText('Lister can make lists for you'); expect(asked).toEqual([false])
})

test('a long list keeps its length as it comes into sight', async ({ page }) => {
  // What isn't in sight has a guessed height. A wrong guess moves everything while someone scrolls or taps.
  for (const at of ['scenes', 'performers', 'moments']) {
    await page.goto('/#/' + at); await expect(page.locator(at === 'performers' ? '#main .person' : '#main .card').nth(3)).toBeAttached()
    const list = page.locator(at === 'performers' ? '#main .people:visible' : '#main .grid:visible').first(), size = () => list.evaluate(e => ({ high: e.scrollHeight, n: e.childElementCount }))
    await expect.poll(() => list.evaluate(e => (e as HTMLElement).style.getPropertyValue('--guess'))).not.toBe('')
    const was = await size(); await page.evaluate(() => scrollTo(0, innerHeight * 2)); await page.waitForTimeout(300); const now = await size()
    // More are added at the end meanwhile: a card's share is what counts.
    expect(Math.abs(now.high / now.n - was.high / was.n) / (was.high / was.n), at).toBeLessThan(0.04)
  }
})

test('plugins are installed from a source, updated with a yes to what is new, taken back and uninstalled', async ({ page }) => {
  // The made-up library has no plugin and no source, so the server's answers are played here.
  const asks = (gpu = false) => ({ adds: ['moments'], reads: ['scene.video'], store: 2_000_000, sites: [] as string[], gpu }), address = 'https://plugins.example.org/alcova.toml', sent: string[] = []
  const one = (version: string, state: string, before: string | null, gpu = false) => ({ id: 'finder', name: 'Finder', version, state, asks: asks(gpu), granted: state === 'on' ? asks(gpu) : null, media: 0, media_bytes: 0, store_bytes: 1000, problem: null, settings: {}, help: {}, choices: {}, place: 'here', workers: [], selection: { query: {} }, scans: { new_scenes: false, keep: 'ask' }, source: address, before, runtime: 'python-3.12' })
  const offer = (x: object) => ({ id: 'finder', name: 'Finder', version: '1.0.0', about: 'Finds moments in a video.', changes: '', page: null, asks: asks(), offer: 'install', cant: null, withdrawn: null, ...x })
  let have: ReturnType<typeof one>[] = [], list = [offer({}), offer({ id: 'badge', name: 'A badge with a rather long name that has to fit on a phone', offer: 'no', cant: 'It needs a newer Alcova' })], read_at = 1000, looks = 0
  const sources = () => ({ file: '/data/a/rather/long/path/for/a/server/plugins.toml', problem: null, sources: [{ address, name: 'Example plugins', built_in: false, read_at, problem: null, plugins: list }, { address: 'https://plugins.example.org/own.toml', name: 'Badges', built_in: true, read_at, problem: null, plugins: [offer({ id: 'own-badges', name: 'Own badges' })] }] })
  await page.route('**/api/v1/plugin-sources**', route => { if (route.request().method() === 'POST') { looks++; read_at = Math.floor(Date.now() / 1000) - 60 } return route.fulfill({ json: sources() }) })
  await page.route('**/api/v1/plugins/finder/labels', route => route.fulfill({ json: [] }))
  await page.route(/\/api\/v1\/plugins(\/finder(\/(install|back))?)?$/, route => {
    const r = route.request(), what = r.url().split('/').pop()!, b = r.postDataJSON()
    if (r.method() !== 'GET') sent.push(`${r.method()} ${what} ${JSON.stringify(b)}`)
    if (what === 'install') { have = [have[0]?.state === 'on' ? one(b.version, 'on', have[0].version, b.allow) : one(b.version, 'off', null)]; list = [offer({ version: b.version, offer: 'same' }), list[1]] }
    else if (what === 'back') have = [one('1.0.0', 'on', null)]
    else if (r.method() === 'PUT') have = [{ ...have[0], state: b.on ? 'on' : 'off', granted: b.on ? have[0].asks : null }]
    else if (r.method() === 'DELETE') { have = []; list = [offer({}), list[1]]; return route.fulfill({ status: 204 }) }
    return route.fulfill({ json: r.method() === 'GET' ? have : have[0] })
  })
  const shot = async (name: string) => { if (!process.env.SHOT) return; for (const mode of ['dark', 'light']) { await page.evaluate(m => { document.documentElement.dataset.mode = m }, mode); await page.screenshot({ path: `${process.env.SHOT}/plugins-${name}-${mode}-${test.info().project.name}.png`, fullPage: true }) } }
  await open(page); await page.goto('/#/settings/plugins')
  // The list is from long ago, so it is read again by itself, while the page is there already.
  const main = page.locator('.sbody'), card = main.locator('[data-plugin="finder"]'), offered = main.locator('[data-offer="finder"]')
  await expect(offered).toContainText('Finds moments in a video.'); await expect.poll(() => looks).toBe(1); await expect(main).toContainText('Looked 1 minute ago')
  await expect(offered).toContainText('From Example plugins'); await expect(main.locator('[data-offer="own-badges"]')).toContainText('One of Alcova’s own'); await expect(main.getByText('Comes with Alcova', { exact: true })).toHaveCount(1)
  await expect(main.locator('[data-offer="badge"]')).toContainText('It needs a newer Alcova'); await expect(main.locator('[data-offer="badge"]').getByRole('button')).toHaveCount(0)
  await offered.getByText('What it may do').click(); await expect(offered).toContainText('Reaches no other sites'); await expect(main).toContainText('never from this page'); await noSideScroll(page); await shot('new')
  // Installed, it is off, open, and says what it asks for.
  await offered.getByRole('button', { name: 'Install Finder' }).click()
  await expect(main.getByRole('status')).toContainText('Finder is installed'); await expect(offered).toHaveCount(0); await expect(card).toContainText('It needs Python 3.12 on this server')
  await card.getByRole('button', { name: 'Allow and turn on' }).click(); await expect(card.getByRole('button', { name: 'Turn off' })).toBeVisible()
  // An update that asks for more says what, before anything happens.
  list = [offer({ version: '1.1.0', offer: 'update', changes: 'Finds more, sooner.', asks: asks(true) }), list[1]]
  await main.getByRole('button', { name: 'Check for updates' }).click(); await expect(main).toContainText('1 update')
  await expect(card).toContainText('Finder 1.1.0 is here'); await expect(card).toContainText('It asks for more: Uses the graphics card'); await noSideScroll(page); await shot('update')
  await card.getByRole('button', { name: 'Allow and update' }).click(); await expect(main.getByRole('status')).toHaveText('Finder is 1.1.0 now, and still on.')
  expect(sent.at(-1)).toBe(`POST install ${JSON.stringify({ source: address, version: '1.1.0', allow: true })}`)
  await card.getByRole('button', { name: 'Go back to 1.0.0' }).click(); await expect(main.getByRole('status')).toHaveText('Finder is back at 1.0.0.')
  // A version its source took back keeps running, and says so.
  list = [offer({ version: '1.0.1', offer: 'update', withdrawn: 'It could stop halfway.' }), list[1]]
  await main.getByRole('button', { name: 'Check for updates' }).click(); await expect(card.getByRole('note')).toContainText('It could stop halfway.'); await expect(card.getByRole('button', { name: 'Update', exact: true })).toBeVisible(); await shot('withdrawn')
  // Uninstalling says what goes, and asks once.
  await card.getByRole('button', { name: 'Uninstall' }).click(); const sure = card.getByRole('alertdialog')
  await expect(sure).toContainText('What it keeps and its program and settings go with it. Moments you added stay.'); await noSideScroll(page); await shot('uninstall')
  await sure.getByRole('button', { name: 'Keep' }).click(); await expect(sure).toHaveCount(0)
  await card.getByRole('button', { name: 'Uninstall' }).click(); await sure.getByRole('button', { name: 'Uninstall' }).click()
  await expect(card).toHaveCount(0); await expect(offered).toBeVisible(); expect(sent.slice(-2)).toEqual(['PUT finder {"on":false}', 'DELETE finder null'])
})

test('a scene’s page shows one part at a time, and opens where one was', async ({ page }) => {
  await open(page); await page.goto('/#/scene/4')
  const tab = (name: string | RegExp) => page.getByRole('tab', { name }), part = page.getByRole('tabpanel')
  await expect(tab('About')).toHaveAttribute('aria-selected', 'true'); await expect(part).toHaveCount(1); await expect(page.locator('.marks')).toHaveCount(0); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/about-${test.info().project.name}.png`, fullPage: true })
  await tab(/^Moments/).click(); await expect(part).toHaveAccessibleName(/^Moments/); await expect(page.locator('.marks .mk').first()).toBeVisible();
  // They fill rows, and none is out of sight at the side.
  const boxes = await page.locator('.marks .mk').evaluateAll(l => l.map(e => { const r = e.getBoundingClientRect(); return { l: r.left, r: r.right, t: r.top } })); expect(boxes.length).toBeGreaterThan(1); expect(boxes[1].t).toBe(boxes[0].t); for (const x of boxes) { expect(x.l).toBeGreaterThanOrEqual(0); expect(x.r).toBeLessThanOrEqual(page.viewportSize()!.width) }
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/grid-${test.info().project.name}.png`, fullPage: true })
  await expect(page.locator('.tagged')).toHaveCount(0); await noSideScroll(page)
  // The arrow keys go through them, and round; the video doesn't move with it.
  const at = () => page.locator('.player video').evaluate((v: HTMLVideoElement) => v.currentTime), was = await at()
  await page.keyboard.press('ArrowRight'); await expect(tab('About')).toBeFocused(); await expect(part).toHaveAccessibleName('About'); await expect(part.locator('.file')).toBeVisible()
  await page.keyboard.press('End'); await expect(tab(/^Moments/)).toHaveAttribute('aria-selected', 'true'); expect(await at()).toBeLessThan(was + 9)
  // The next scene opens at the same part.
  await page.goto('/#/scene/5'); await expect(tab(/^Moments/)).toHaveAttribute('aria-selected', 'true')
  await page.reload(); await expect(tab(/^Moments/)).toHaveAttribute('aria-selected', 'true')
})

test('a plugin’s page is drawn from blocks: numbers, bars, lines, changes, names and scenes', async ({ page }) => {
  await open(page)
  const scenes = await page.evaluate(async () => (await (await fetch('/api/v1/me/for-you?limit=3')).json()).items.map((x: { scene: object }) => x.scene))
  const tag = (id: number, name: string) => ({ kind: 'tag', id, name }), long = 'A tag with a name that is far too long for a phone, and then some', quarters = ['Jan 2025', 'Apr 2025', 'Jul 2025', 'Oct 2025']
  const made = { id: 'insights', name: 'Insights', about: 'From 120 scenes you watched.', sections: [
    { blocks: [{ block: 'numbers', numbers: [{ label: 'Plays', value: 1234, unit: 'count' }, { label: 'Of your library', value: 0.42, unit: 'share' }, { label: 'First play', value: 1700000000, unit: 'date' }] }] },
    { title: 'What you watch most', about: 'Its share of your watching.', blocks: [{ block: 'lines', unit: 'share', points: quarters, rows: [{ thing: tag(1, 'Picnic'), values: [0.1, 0.2, null, 0.5], value: 0.31, note: 'you said so' }, { thing: tag(2, long), values: [0.4, null, 0.3, 0.05], value: 0.2 }] }] },
    { title: 'What sets you apart', blocks: [{ block: 'bars', unit: 'share', series: ['What you watch', 'Your library'], rows: [{ thing: tag(1, 'Picnic'), values: [0.5, 0.1], note: '5.0×' }, { label: long, values: [0.034, 0.25] }] }] },
    { title: 'Lately', blocks: [{ block: 'changes', unit: 'share', rows: [{ thing: tag(1, 'Picnic'), from: 0.1, to: 0.3 }, { thing: tag(2, long), from: 0.4, to: 0.2 }] }, { block: 'text', text: 'Compared with everything before.' }] },
    { title: 'Then and never', blocks: [{ block: 'things', title: 'Not for you', tone: 'bad', things: [{ thing: tag(3, 'Rain'), note: '2 plays' }, { thing: { kind: 'performer', id: 1, name: long } }] }] },
    { title: 'Rediscovered', blocks: [{ block: 'scenes', scenes: scenes.map((s: { id: number }) => ({ id: s.id, note: 'Came back after 8 months' })) }] }] }
  let there = true
  await page.route(/\/api\/v1\/me$/, async route => { const r = await route.fetch(); await route.fulfill({ json: { ...await r.json(), pages: [{ plugin: 'lister', id: 'insights', name: 'Insights' }] } }) })
  await page.route('**/api/v1/me/pages/lister/insights', route => there ? route.fulfill({ json: { page: made, by: 'Lister', at: Math.floor(Date.now() / 1000) - 60, scenes } }) : route.fulfill({ status: 404, json: { title: 'Not found', status: 404 } }))
  await page.reload()
  await page.getByRole('button', { name: /^Menu/ }).click(); await page.locator('#menu').getByRole('link', { name: 'Insights' }).click()
  const main = page.locator('#main'), part = (name: string) => main.getByRole('region', { name })
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Insights'); await noSideScroll(page)
  // The way to its lists keeps its words on a phone too, inside the button and on the screen.
  const back = main.getByRole('link', { name: 'Lister', exact: true }), fits = await back.evaluate(e => ({ inside: e.scrollWidth <= e.clientWidth, right: e.getBoundingClientRect().right <= innerWidth }))
  expect(fits).toEqual({ inside: true, right: true }); await expect(back).toHaveText('Lister')
  await expect(main.locator('.nums dd')).toHaveText(['1,234', '42%', '14 Nov 2023'])
  // Every bar says its number, and both of a row are on one scale.
  const bars = part('What sets you apart'); await expect(bars.locator('.bar b')).toHaveText(['What you watch: 50%', 'Your library: 10%', 'What you watch: 3.4%', 'Your library: 25%'])
  const widths = await bars.locator('.room i').evaluateAll(l => l.map(e => e.getBoundingClientRect().width)); expect(widths[0] / widths[1]).toBeCloseTo(5, 0); expect(widths[0] / widths[3]).toBeCloseTo(2, 0)
  await expect(bars.getByRole('link', { name: 'Picnic' })).toHaveAttribute('href', '#/tag/1')
  await expect(part('Lately').locator('.moves b').first()).toHaveText(/10% → ?to 30%/); await expect(part('Then and never').getByRole('link').first()).toHaveText(/Rain\s*2 plays/)
  await expect(part('Rediscovered').locator('.card')).toHaveCount(3); await expect(part('Rediscovered')).toContainText('Came back after 8 months')
  // Going over one line shows the same time in all of them. Keys do too, and a gap says it can't tell.
  const lines = part('What you watch most'), said = lines.locator('li > b'); await expect(said).toHaveText(['31%', '20%']); await expect(lines.locator('.when')).toHaveText('Jan 2025 to Oct 2025')
  await lines.getByRole('group').focus(); await page.keyboard.press('ArrowLeft'); await expect(lines.locator('.when')).toHaveText('Oct 2025'); await expect(said).toHaveText(['50%', '5.0%'])
  await page.keyboard.press('ArrowLeft'); await expect(said).toHaveText(['–', '30%'])
  const plot = lines.locator('.plot').first(); await plot.scrollIntoViewIfNeeded(); const box = (await plot.boundingBox())!
  await plot.dispatchEvent('pointermove', { clientX: box.x + 1, clientY: box.y + 5 }); await expect(said).toHaveText(['10%', '40%']); await expect(lines.locator('.when')).toHaveText('Jan 2025')
  // The name, the line and the number are beside each other.
  const row = await lines.locator('li').first().evaluate(e => [...e.children].map(c => { const r = c.getBoundingClientRect(); return { left: r.left, right: r.right, middle: Math.round(r.top + r.height / 2) } }))
  expect(row[0].right).toBeLessThanOrEqual(row[1].left); expect(row[1].right).toBeLessThanOrEqual(row[2].left); expect(Math.abs(row[0].middle - row[1].middle)).toBeLessThan(3)
  await plot.dispatchEvent('pointerleave'); await expect(said).toHaveText(['31%', '20%'])
  // Gone since, it says so.
  there = false; await page.reload(); await expect(main).toContainText('This page isn’t there')
})

test('someone or a scene with the same link twice can be edited', async ({ page }) => {
  // Databases do say a link twice, and both are kept as they came.
  const twice = ['https://example.com/a', 'https://example.com/b', 'https://example.com/a']
  for (const [kind, name] of [['performers', 'Edit performer'], ['scenes', 'Edit scene']]) {
    await page.route(new RegExp(`/api/v1/${kind}/1$`), async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...await r.json(), links: twice } }) })
    await page.goto(`/#/${kind.slice(0, -1)}/1`); await page.getByRole('button', { name: 'Edit', exact: true }).click()
    const gone = page.getByRole('dialog', { name }).getByRole('button', { name: 'Remove https://example.com/a' }); await expect(gone).toHaveCount(2)
    await gone.first().click(); await expect(gone).toHaveCount(1); await page.getByRole('dialog', { name }).getByRole('button', { name: 'Close', exact: true }).first().click()
    const leave = page.getByRole('button', { name: /Leave|Discard|Throw/ }); if (await leave.count()) await leave.first().click()
  }
})

test('each plugin is a card of its own that says whether it is on, and a setting can be a choice', async ({ page }) => {
  const asks = { adds: ['moments'], reads: ['scene.video'], store: 0, sites: [], gpu: false }, long = 'A line that is long enough to need two rows on a phone, so that it pushes at the switch beside it'
  const one = (id: string, name: string, state: string, more = {}) => ({ id, name, version: '1.2.0', state, asks, granted: asks, media: 0, media_bytes: 0, store_bytes: 0, problem: null, settings: {}, help: {}, choices: {}, place: 'here', workers: [], selection: { query: {}, limit: null }, scans: { new_scenes: false, keep: 'ask' }, ...more })
  let all = [one('finder', 'Finder', 'on', { settings: { graphics_card: true, model: 'Fast' }, help: { graphics_card: long, model: long }, choices: { model: ['Fast', 'Accurate', 'Large'] } }), one('lister', 'Lister', 'off'), one('newer', 'Newer', 'waiting')]
  const put: unknown[] = []
  await page.route('**/api/v1/plugins**', route => {
    if (route.request().method() !== 'PUT') return route.fulfill({ json: all })
    const b = route.request().postDataJSON(); put.push(b); all = all.map(p => p.id === 'finder' ? { ...p, settings: { ...p.settings, ...b.settings }, scans: b.scans ?? p.scans } : p); return route.fulfill({ json: all[0] })
  })
  await page.route('**/api/v1/plugins/finder/labels', route => route.fulfill({ json: [] }))
  await open(page); await page.goto('/#/settings/plugins')
  const card = (id: string) => page.locator(`[data-plugin="${id}"]`), head = (id: string) => card(id).getByRole('button', { expanded: id === 'newer' }).first()
  // All are in sight at once, with their state. Only the one that needs something is open.
  await expect(head('finder')).toContainText(/Finder.*On$/); await expect(head('lister')).toContainText(/Lister.*Off$/); await expect(head('newer')).toContainText(/Newer.*Needs your OK$/)
  await expect(card('newer').getByRole('button', { name: 'Allow the new version' })).toBeVisible(); await expect(card('finder').getByRole('switch')).toHaveCount(0); await noSideScroll(page)
  await head('finder').click()
  await expect(card('finder')).toContainText('go to its Finder tab')
  const flip = card('finder').getByRole('switch', { name: 'Graphics card' }); await expect(flip).toBeVisible(); await noSideScroll(page)
  const [box, knob] = await flip.evaluate(e => [e.getBoundingClientRect(), e.querySelector('i')!.getBoundingClientRect()].map(r => ({ left: r.left, right: r.right, width: r.width })))
  expect(box.width).toBeCloseTo(50, 0); expect(knob.right).toBeLessThanOrEqual(box.right); expect(knob.left).toBeGreaterThanOrEqual(box.left)
  const model = card('finder').getByRole('combobox', { name: 'Model' }); await expect(model).toHaveValue('Fast'); expect((await model.boundingBox())!.width, 'room for its words').toBeGreaterThan(90)
  await model.selectOption('Large'); await expect.poll(() => put).toEqual([{ settings: { model: 'Large' } }]); await expect(model).toHaveValue('Large')
  // How it goes about scenes: new ones by itself, and what happens to what it finds.
  put.length = 0; await card('finder').getByRole('switch', { name: 'Run on new scenes by itself' }).click(); await expect(card('finder').getByRole('switch', { name: 'Run on new scenes by itself' })).toBeChecked()
  const keep = card('finder').getByRole('combobox', { name: 'Moments and tags it finds' }); await expect(keep).toHaveValue('ask'); await keep.selectOption('Add what it is sure of'); await expect(card('finder')).toContainText('The rest waits in the scene'); await noSideScroll(page)
  expect(put).toEqual([{ scans: { new_scenes: true, keep: 'ask' } }, { scans: { new_scenes: true, keep: 'sure' } }]); if (process.env.SHOT) await card('finder').screenshot({ path: `${process.env.SHOT}/settings-${test.info().project.name}.png` })
})

test('new covers and photos can be made sharper by themselves, and what that made cannot be thrown away by accident', async ({ page }) => {
  const asks = { adds: ['better-picture'], reads: ['picture'], store: 0, sites: [], gpu: true }, put: unknown[] = []
  let p = { id: 'sharp', name: 'Sharp', version: '1.2.0', state: 'on', asks, granted: asks, media: 12, media_bytes: 5e6, store_bytes: 0, problem: null, settings: {}, help: {}, choices: {}, place: 'here', workers: [], selection: { query: {}, limit: null } as Record<string, unknown>, scans: { new_scenes: false, keep: 'ask' } }
  await page.route('**/api/v1/plugins**', route => { if (route.request().method() === 'PUT') { const b = route.request().postDataJSON(); put.push(b); p = { ...p, selection: b.selection } } return route.fulfill({ json: route.request().method() === 'PUT' ? p : [p] }) })
  await open(page); await page.goto('/#/settings/plugins'); const card = page.locator('[data-plugin="sharp"]') // The only one there is open already.
  const covers = card.getByRole('combobox', { name: 'New covers' }), photos = card.getByRole('combobox', { name: 'New photos of performers' })
  await expect(covers).toHaveValue('no'); await expect(photos).toHaveValue('no'); await noSideScroll(page)
  await covers.selectOption('Improve all'); await expect(covers).toHaveValue('all'); await photos.selectOption('Improve small ones'); await expect(photos).toHaveValue('small')
  expect(put).toEqual([{ selection: { query: {}, limit: null, covers: 'all' } }, { selection: { query: {}, limit: null, covers: 'all', photos: 'small' } }])
  if (process.env.SHOT) await card.screenshot({ path: `${process.env.SHOT}/itself-${test.info().project.name}.png` })
  await expect(card.getByRole('button', { name: /^Free/ })).toHaveCount(0)
  await card.getByRole('button', { name: 'Uninstall', exact: true }).click(); await expect(card.getByRole('alertdialog')).toContainText('The way back to the originals'); await expect(card.getByRole('alertdialog')).toContainText('that are in use stay')
})

test('chosen scenes, a studio and a collection can be scanned at once, after saying how many', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  let left = 0; const sent: Record<string, unknown>[] = [], counted: Record<string, unknown>[] = []
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/moments/scan', route => {
    const m = route.request().method(), b = m === 'POST' ? route.request().postDataJSON() : null, queued = b ? (b.again ? 3 : 2) : 0
    if (m === 'DELETE') left = 0
    if (b?.count) counted.push(b)
    if (b && !b.count) { sent.push(b); left = queued }
    return route.fulfill({ json: { plugin: 'Finder', left, keep: 'ask', queued, scanned: b ? 1 : 0, without: b ? 1 : 0 } })
  })
  const box = page.getByRole('dialog', { name: 'Run Finder' }), strip = page.getByText(/left to go through$/)
  await page.goto('/#/scenes'); await page.getByRole('button', { name: 'Select several' }).click()
  for (const i of [0, 1, 2]) await page.locator('.grid .card').nth(i).click()
  await page.locator('#bulk').getByRole('button', { name: 'Run Finder' }).click()
  await expect(box).toContainText('On 2 of 3 scenes'); await expect(box).toContainText('1 scene has no video it can go through'); await noSideScroll(page); expect(sent).toEqual([])
  await box.getByLabel('At most this many scenes').fill('1'); await expect.poll(() => counted.at(-1)?.limit).toBe(1); await box.getByLabel('At most this many scenes').fill(''); await expect.poll(() => counted.at(-1)?.limit).toBeUndefined()
  await box.getByRole('checkbox').check(); await expect(box).toContainText('On 3 scenes'); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/many-${test.info().project.name}.png` })
  expect((await box.boundingBox())!.height, 'no taller than what it says').toBeLessThan(420); await box.getByRole('button', { name: 'Run on 3 scenes' }).click(); await expect(box).toHaveCount(0); await expect(page.locator('#bulk')).toHaveCount(0)
  await expect(strip).toHaveText('Finder has 3 scenes left to go through'); expect([(sent[0].scenes as number[]).length, sent[0].again]).toEqual([3, true]); await noSideScroll(page)
  await page.getByRole('status').filter({ hasText: 'left to go through' }).getByRole('button', { name: 'Stop' }).click(); await expect(strip).toHaveCount(0)
  // Everything of a studio, and a collection, each on its own page.
  const post = (path: string, data: object) => page.request.post('/api/v1' + path, { data, headers: { origin: new URL(page.url()).origin } })
  const s = await (await post('/scenes/query', { limit: 5 })).json(), studio = s.items.find((x: { studio?: { id: number } }) => x.studio)!.studio.id, k = await (await post('/collections', { name: 'To scan ' + test.info().project.name, scenes: s.items.slice(0, 2).map((x: { id: number }) => x.id) })).json()
  for (const [url, key] of [['/#/studio/' + studio, 'query'], ['/#/collection/' + k.id, 'collection']]) {
    await page.goto(url); await page.getByRole('button', { name: 'Run Finder' }).click(); await box.getByRole('button', { name: 'Run on 2 scenes' }).click()
    await expect(strip).toHaveText('Finder has 2 scenes left to go through'); expect(sent.at(-1)).toHaveProperty(key); await noSideScroll(page)
  }
  await page.request.delete('/api/v1/collections/' + k.id, { headers: { origin: new URL(page.url()).origin } })
})

test('a scan shows what it finds as it goes, each thing has its colour, and going over it shows the place', async ({ page }) => {
  // The made-up library has no plugin, so the server's answers are played here.
  const length = 60, step = 2, L = ['Walking', 'Running', 'Jumping', 'Swimming', 'Climbing'], C = ['#ffb81f', '#5b9dff', '#ff5fa2', '#2dd4bf', '#b98cff'], B = [[[4, 14], [40, 48]], [[12, 26]], [[24, 38]], [[36, 42]], [[46, 58]]]
  const tracks = (upto: number | null) => ({ plugin: 'Finder', spacing: step, skip: null, upto, rows: L.map((label, i) => {
    const blocks = B[i].filter(b => b[0] < (upto ?? 99)).map(([a, b]) => [a, Math.min(b, upto ?? 99)])
    return { label, tag: null, color: C[i], blocks, scores: Array.from({ length: (upto ?? length) / step }, (_, k) => B[i].some(([a, b]) => k * step >= a && k * step < b) ? 88 + ((k * 7) % 12) : (k * 13 + i * 5) % 24), first: blocks[0]?.[0] ?? null, skip_to: false }
  }).filter(r => r.blocks.length) })
  let looking = 'no', at = 0
  const moments = B.flatMap((all, i) => all.map(([a, b], k) => ({ id: i * 10 + k + 1, label: L[i], tag: k ? null : { id: 3 + i, name: L[i] }, seconds: a, end: b, sure: i === 3 ? 0.4 : 0.9 })))
  const found = () => ({ plugin: 'Finder', looking, done: looking === 'working' ? at / length : null, note: looking === 'working' ? 'Looking through the video with the graphics card' : null, error: null, at: looking === 'done' ? 1 : null, moments: looking === 'done' ? moments : [], tags: [] })
  await page.route('**/api/v1/me', async route => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }] } })
  })
  await page.route('**/api/v1/scenes/4', async route => { const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, duration: length } }) })
  await page.route('**/api/v1/scenes/4/found/look', route => { looking = 'working'; return route.fulfill({ json: found() }) })
  await page.route('**/api/v1/scenes/4/found', route => route.fulfill({ json: found() }))
  await page.route('**/api/v1/scenes/4/tracks', route => route.fulfill({ json: looking === 'no' ? { ...tracks(null), rows: [] } : tracks(looking === 'working' ? at || null : null) }))
  await page.goto('/#/scene/4')
  const box = page.locator('.found'), rows = box.locator('.arow'), pad = box.getByRole('slider', { name: 'Go through what is in the video' })
  await page.getByRole('tab', { name: 'Finder' }).click(); await expect(box).toContainText('Finder can go through this video'); await expect(pad).toHaveCount(0); at = 16
  await box.getByRole('button', { name: 'Run Finder' }).click()
  await expect(box.getByRole('status')).toHaveText('Looking through the video with the graphics card'); await expect(box.locator('.far')).toHaveText('27%'); await expect(page.getByRole('tab', { name: 'Finder' })).toContainText('27%')
  await expect(box.getByRole('button', { name: /^Play / })).toHaveCount(2); await box.getByRole('button', { name: 'All lanes' }).click(); await expect(rows).toHaveCount(2); await expect(box.locator('.tscan')).toBeVisible()
  await expect(box.getByRole('button', { name: 'Intro…' })).toHaveCount(0); at = 40
  await expect(rows).toHaveCount(4); await expect(box.locator('.ahead p')).toHaveText('4 found so far'); await noSideScroll(page)
  looking = 'done'
  await expect(rows).toHaveCount(5); await expect(box.locator('.tscan')).toHaveCount(0); await expect(box.getByRole('heading', { level: 3 })).toHaveText('6 moments to look at'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/found-${test.info().project.name}.png`, fullPage: true })
  // Looking again is over before the page could ask how far it is: it is played back all the same, and a touch ends that.
  // (The browser only holds on to real fingers.)
  let quick = 0; await page.evaluate(() => { Element.prototype.setPointerCapture = () => {} })
  await page.route('**/api/v1/scenes/4/found/look', route => { quick = 1; return route.fulfill({ json: { ...found(), looking: 'working', done: 0, moments: [] } }) })
  await box.getByRole('button', { name: 'Run again' }).click(); await expect(box.locator('.tscan')).toBeVisible(); expect(quick).toBe(1)
  await box.getByRole('slider', { name: 'Go through what is in the video' }).dispatchEvent('pointerdown', { pointerId: 9, pointerType: 'touch', button: 0, clientX: 0, clientY: 0 })
  await expect(box.locator('.tscan')).toHaveCount(0); await expect(rows).toHaveCount(5)
  await pad.dispatchEvent('pointercancel', { pointerId: 9, pointerType: 'touch' })
  // The row, the line for the whole video, the player and the found moments have the same colour.
  await expect(rows.nth(1).locator('rect').first()).toHaveCSS('fill', 'rgb(91, 157, 255)'); await expect(box.locator('li').nth(2).locator('.fpick span')).toHaveCSS('background-color', 'rgb(91, 157, 255)')
  await expect(page.locator('.vline .tmost span')).toHaveCount(6); expect(await page.locator('.player .acts').evaluate(e => e.style.background)).toContain('91, 157, 255')
  // Going over it shows the place and what is there; the video goes there when one lets go.
  const peeks = page.locator('.tpeek'), asked: string[] = []; page.on('request', q => { if (q.url().includes('/play') || q.url().includes('/frame?')) asked.push(q.url()) })
  await pad.evaluate(e => { const r = e.getBoundingClientRect(); scrollBy({ top: r.top + r.height / 2 - innerHeight * 0.72, behavior: 'instant' }) }); const b = (await pad.boundingBox())!, y = b.y + b.height / 2, finger = { pointerId: 5, pointerType: 'touch', isPrimary: true, button: 0 }
  const place = (t: number) => ({ ...finger, clientX: b.x + (b.width * t) / length, clientY: y })
  await pad.dispatchEvent('pointerdown', place(5)); await expect(peeks).toContainText('0:05'); await expect(peeks).toContainText('Walking')
  // It is neither under the finger nor off the screen.
  const seen = await peeks.evaluate((p, y) => { const r = p.getBoundingClientRect(); return { clear: r.bottom <= y - 20 || r.top >= y + 20, inside: r.top >= 0 && r.left >= 0 && r.right <= innerWidth } }, y)
  expect(seen).toEqual({ clear: true, inside: true })
  // Another pointer meanwhile, such as a mouse that lies there, changes nothing.
  await pad.dispatchEvent('pointermove', { ...place(50), pointerId: 1, pointerType: 'mouse' }); await expect(peeks).toContainText('0:05')
  await pad.dispatchEvent('pointermove', place(30)); await expect(peeks).toContainText('0:30'); if (phone(page)) { await expect(page.locator('.tpeek .pic')).toHaveCount(0); await expect(page.locator('.player .jreal')).toBeVisible(); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/lanefinger-${test.info().project.name}.png` }) } await expect(peeks).toContainText('Jumping'); await noSideScroll(page)
  await expect.poll(() => asked.some(u => /frame\?at=(29\.9|30|30\.1)&exact=true$/.test(u))).toBe(true)
  // Small steps ask for frames close by.
  await expect(async () => { for (const t of [33, 30]) await pad.dispatchEvent('pointermove', place(t)); expect(asked.some(u => u.endsWith('&near=true'))).toBe(true) }).toPass()
  await expect(peeks).toContainText('0:30')
  await pad.dispatchEvent('pointerup', place(30)); await expect(peeks).toHaveCount(0); await expect(pad).toHaveAttribute('aria-valuetext', /0:/)
  // Scrolling the page with a finger that starts on it goes nowhere.
  await pad.dispatchEvent('pointerdown', place(50)); await pad.dispatchEvent('pointercancel', place(50)); await expect(peeks).toHaveCount(0)
  // On the line with the video the frame shows in the video, and a finger that is called back leaves it where it was.
  const top = page.getByRole('slider', { name: 'What is in the video', exact: true }), big = page.locator('.player .jreal'); await page.evaluate(() => scrollTo(0, 0)); const l = (await top.boundingBox())!, on = (t: number) => ({ ...finger, clientX: l.x + (l.width * t) / length, clientY: l.y + l.height / 2 })
  await top.dispatchEvent('pointerdown', on(30)); await expect(page.locator('.vline .tpeek')).toContainText('Jumping'); await expect(page.locator('.vline .tpeek .pic')).toHaveCount(0); await expect(big).toBeVisible(); await noSideScroll(page)
  // The finger doesn't cover it: it is above the line, whole and on top.
  const pop = (await page.locator('.vline .tpeek').boundingBox())!; expect(pop.y + pop.height).toBeLessThanOrEqual(l.y - 20); expect(pop.y).toBeGreaterThanOrEqual(0); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/finger-${test.info().project.name}.png` })
  await top.dispatchEvent('pointercancel', on(30)); await expect(big).toBeHidden(); await expect(page.locator('.tpeek')).toHaveCount(0)
  await top.dispatchEvent('pointerdown', on(20)); await top.dispatchEvent('pointerup', on(20)); await expect(page.locator('.tpeek')).toHaveCount(0); await expect(top).toHaveAttribute('aria-valuetext', /^0:(20|19|21)/)
  await box.getByRole('button', { name: /^Play Running at/ }).first().focus()
})

test('what a scene is takes little room below the video on a phone', async ({ page, browserName }) => {
  await open(page)
  await page.route('**/api/v1/scenes/4', async route => { const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, my: { ...j.my, plays: 0, resume_at: 21 } } }) })
  await page.goto('/#/scene/4'); const facts = page.locator('.facts2'), on = page.locator('.player').getByRole('button', { name: 'Resume at 0:21' }), who = facts.locator('.cast a')
  await expect(on).toBeVisible(); await expect(who.first()).toContainText(/\d at the time$/); await expect(facts.getByRole('button', { name: 'Edit' })).toBeVisible(); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/head-${test.info().project.name}.png` })
  if (!phone(page)) return
  // Going on from where one stopped is on the video, and hides neither its line nor the button to play. This WebKit can't play the video, and then it isn't offered.
  if (browserName !== 'webkit') {
    const [b, p, l] = [(await on.boundingBox())!, (await page.locator('.player .big').boundingBox())!, (await page.locator('.player .line').boundingBox())!]
    expect(b.x + b.width).toBeLessThanOrEqual(p.x); expect(b.y + b.height).toBeLessThanOrEqual(l.y + 4)
  }
  // The date and the length share a line, and so do two performers, with a portrait one can recognise.
  const y = async (l: typeof on) => { const b = (await l.boundingBox())!; return Math.round(b.y + b.height / 2) }
  expect(Math.abs((await y(facts.locator('.from'))) - (await y(facts.locator('.quick'))))).toBeLessThan(4); expect(await y(who.nth(1))).toBe(await y(who.first())); expect((await who.first().locator('.photo').boundingBox())!.height).toBeGreaterThan(64); expect((await facts.boundingBox())!.height).toBeLessThan(240)
  if (browserName !== 'webkit') { await on.click(); await expect(on).toBeHidden() }
})

test('quick settings in the menu change colours and SFW mode, and leave it open', async ({ page }) => {
  await open(page); await page.getByRole('button', { name: /^Menu/ }).click(); const menu = page.locator('#menu'), html = page.locator('html')
  for (const [name, mode] of [['Light', 'light'], ['Dark', 'dark']]) { await menu.getByRole('button', { name, exact: true }).click(); await expect(html).toHaveAttribute('data-mode', mode) }
  await menu.getByRole('button', { name: 'Auto', exact: true }).click(); await expect(menu.getByRole('button', { name: 'Auto', exact: true })).toHaveAttribute('aria-pressed', 'true')
  await menu.getByRole('button', { name: 'SFW mode' }).click(); await expect(html).toHaveAttribute('data-sfw', ''); await expect(menu).toBeVisible(); await noSideScroll(page)
  // Everything in it fits, also on a narrow phone.
  if (phone(page)) await page.setViewportSize({ width: 360, height: 640 })
  expect(await menu.evaluate(m => m.scrollWidth - m.clientWidth)).toBeLessThanOrEqual(0)
  // Settings is a line like the others, right under Library.
  await expect(menu.getByRole('region', { name: 'Library and settings' }).getByRole('link')).toHaveText([/^Library/, 'Settings'])
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/menu2-${test.info().project.name}.png` })
  await menu.getByRole('link', { name: 'Settings' }).click(); await expect(menu).toBeHidden()
  // Help is a button of the menu, so Settings doesn't list it as well. Looking for it there still finds it.
  await expect(page.locator('.snav').getByRole('link', { name: /^Look/ })).toBeVisible(); await expect(page.locator('.snav').getByRole('link', { name: /^Help/ })).toHaveCount(0)
  await page.getByLabel('Find a setting').fill('help'); await expect(page.locator('.snav .hits a[href^="#/settings/help"]').first()).toBeVisible()
  await page.getByRole('button', { name: /^Menu/ }).click(); await menu.getByRole('link', { name: 'Help', exact: true }).click(); await expect(menu).toBeHidden(); await expect(page.locator('.sbody h2')).toHaveText('Help')
})

test('a plugin has one line in the menu, under its own name', async ({ page }) => {
  await open(page)
  await page.route(/\/api\/v1\/me$/, async route => { const r = await route.fetch(); await route.fulfill({ json: { ...await r.json(), made_by: [{ kind: 'recommendations', plugin: 'lister', name: 'Lister' }], pages: [{ plugin: 'lister', id: 'insights', name: 'Insights' }, { plugin: 'other', id: 'one', name: 'One' }, { plugin: 'other', id: 'two', name: 'Two' }], screens: [{ plugin: 'other', id: 'three', name: 'Three', icon: 'chart' }, { plugin: 'other', id: 'four', name: 'Four', icon: 'chart' }] } }) })
  // Its program gets ready while someone chooses, once for all its pages. That it takes a while is nobody's concern.
  const started: string[] = []; await page.route(/\/api\/v1\/plugins\/[^/]+\/start$/, async r => { started.push(r.request().url().split('/').at(-2)!); await new Promise(ok => setTimeout(ok, 1500)); await r.fulfill({ status: 204 }) })
  await page.reload(); await page.getByRole('button', { name: /^Menu/ }).click(); await expect.poll(() => started).toEqual(['other']); await page.waitForTimeout(600); await expect(page.locator('.saving')).toBeHidden()
  await expect(page.locator('#menu').getByRole('region', { name: 'Plugins' }).getByRole('link')).toHaveText(['Lister', 'One'])
})

test('settings that moved open by their old address, and System has tabs', async ({ page }) => {
  await open(page)
  for (const [old, now] of [['devices', 'account/devices'], ['people', 'taste/genders'], ['keys', 'api/keys'], ['look/autoplay', 'playback/autoplay'], ['log', 'system/log']]) { await page.goto('/#/settings/' + old); await expect(page).toHaveURL(new RegExp(`#/settings/${now}$`)) }
  const tabs = page.getByRole('tablist', { name: 'System' }), tab = (name: string) => tabs.getByRole('tab', { name })
  await expect(tab('Log')).toHaveAttribute('aria-selected', 'true'); await expect(page.locator('.sbody h2')).toHaveText('System')
  await tab('Signing in').click(); await expect(page).toHaveURL(/#\/settings\/system$/); await expect(page.getByRole('switch', { name: 'Ask for a password' })).toBeVisible()
  await tab('Signing in').press('ArrowRight'); await expect(tab('Config file')).toBeFocused(); await noSideScroll(page)
})

test('someone who isn’t an administrator only has their own settings', async ({ page }) => {
  await page.route(/\/api\/v1\/me$/, async route => { const r = await route.fetch(); await route.fulfill({ json: { ...await r.json(), administrator: false } }) })
  await open(page); await page.goto('/#/settings'); const menu = page.locator('.snav')
  await expect(menu.getByRole('heading')).toHaveText(['Yours']); await expect(menu.locator('div a')).toHaveCount(8)
})

test('the menu says in how many scenes a plugin’s moments wait, counted when it opens', async ({ page }) => {
  let total = 12
  await page.route(/\/api\/v1\/me$/, async route => { const r = await route.fetch(); await route.fulfill({ json: { ...await r.json(), made_by: [{ kind: 'moments', plugin: 'finder', name: 'Finder' }, { kind: 'recommendations', plugin: 'lister', name: 'Lister' }] } }) })
  await page.route('**/api/v1/moments/found?limit=0', route => route.fulfill({ json: { plugin: 'Finder', total, moments: total * 2, tags: 0, at: 1, scenes: [], ids: null } }))
  await open(page); const menu = page.locator('#menu'), press = () => page.getByRole('button', { name: /^Menu/ }).click()
  await press(); await expect(menu.getByRole('link', { name: 'Finder' })).toContainText('12 to check'); await noSideScroll(page)
  total = 0; await page.keyboard.press('Escape'); await expect(menu).toBeHidden(); await press(); await expect(menu.getByRole('link', { name: 'Finder' })).not.toContainText('to check')
  await page.goto('/#/settings/taste/lists'); await expect(page.locator('#s-lists')).toContainText('Lister makes them'); await noSideScroll(page)
})

test('a page a plugin describes follows what is chosen, from the player and with any kind of remote', async ({ page }, info) => {
  // The made-up library has no plugin, so the server's part is played here. Its rules are tested with the server.
  await open(page); const headers = { origin: new URL(page.url()).origin }
  const cards = (await (await page.request.post('/api/v1/scenes/query', { headers, data: { sort: 'title', limit: 40 } })).json()).items as { id: number; title: string; missing: boolean }[]
  type T = { scene: number; at: number }
  const asked: { values: Record<string, unknown>; more?: { offset: number }; draws: string[] }[] = [], same = (a: T) => (b: T) => a.scene === b.scene && a.at === b.at
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), made_by: [{ kind: 'screens', plugin: 'alike', name: 'Alike' }], screens: [{ plugin: 'alike', id: 'like', name: 'Example search', icon: 'alike', offers: [{ name: 'Example search', places: ['player', 'moment'], set: 'like' }] }] } }) })
  await page.route('**/api/v1/screens/alike/like/query', route => {
    const b = route.request().postDataJSON(); asked.push(b)
    const v = { like: [] as T[], unlike: [] as T[], ...b.values }
    if (b.press) { v.like = v.like.filter((x: T) => !same(b.press.thing)(x)); v.unlike = v.unlike.filter((x: T) => !same(b.press.thing)(x)); if (b.press.action === 0) v.like.push(b.press.thing); if (b.press.action === 1) v.unlike.push(b.press.thing) }
    const values = Object.fromEntries(Object.entries(v).filter(([, x]) => x && (!Array.isArray(x) || x.length))), times = (l: T[]) => l.map(t => ({ ...t, title: cards.find(c => c.id === t.scene)!.title, picture: `/api/v1/scenes/${t.scene}/frame?at=${t.at}`, problem: null }))
    const all = cards.filter(c => ![...v.like, ...v.unlike].some((t: T) => t.scene === c.id)), from = b.more?.offset ?? 0
    const main = v.like.length ? [{ block: 'moments', id: 'main.0', things: all.slice(from, from + 12).map(scene => ({ scene, at: 65, picture: null })), actions: [{ name: 'More', icon: 'plus' }, { name: 'Less', icon: 'minus' }], next: from + 12 < all.length ? from + 12 : null, problem: null }] : [{ block: 'text', id: 'start.0', text: 'Choose something to begin.' }]
    return route.fulfill({ json: { id: 'like', name: 'Example search', about: 'What looks alike', by: 'Alike', shape: 'explore', values, main, controls: b.more ? [] : [{ block: 'chosen', id: 'controls.0', title: 'More like', times: times(v.like) }, { block: 'chosen', id: 'controls.1', title: 'Less like', times: times(v.unlike) }, { block: 'filter', id: 'controls.2', title: 'Only in', value: 'filter', now: v.filter ?? null }] } })
  })
  // It is in the menu, and says how to begin.
  await page.goto('/#/screen/alike/like'); await page.reload()
  await expect(page.getByRole('heading', { name: 'Example search', level: 1 })).toBeVisible(); await expect(page.getByText('Choose something to begin.')).toBeVisible()
  // It is offered near the title, with the time the video is at. The player's own bar stays as it is.
  const of = cards.find(c => !c.missing)!
  await page.goto(`/#/scene/${of.id}`)
  const offer = page.locator('.facts2').getByRole('button', { name: 'Example search' }); await expect(offer.locator('use')).toHaveAttribute('href', /#i-alike$/); await noSideScroll(page)
  await expect(page.locator('.player').getByRole('button', { name: 'Example search' })).toHaveCount(0)
  if (process.env.SHOT) { await page.waitForTimeout(500); await page.screenshot({ path: `${process.env.SHOT}/alike0-${info.project.name}.png` }) }
  await offer.click()
  await expect(page).toHaveURL(/#\/screen\/alike\/like\/.+/)
  const things = page.locator('.thing'); await expect(things.first()).toBeVisible()
  if (process.env.SHOT) { await page.waitForTimeout(500); await page.screenshot({ path: `${process.env.SHOT}/alike-${info.project.name}.png` }) }
  expect(asked.at(-1)).toMatchObject({ values: { like: [{ scene: of.id }] }, draws: expect.arrayContaining(['moments', 'scenes']) })
  await expect(things.first().locator('a.cover')).toHaveAttribute('href', /#\/scene\/\d+\/65$/); await noSideScroll(page)
  // The rest comes by itself.
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight)); await expect.poll(() => things.count()).toBeGreaterThan(12)
  await page.evaluate(() => scrollTo(0, 0))
  // Less like the first: it goes from the results to that list. On a TV only with arrows and OK.
  const title = (await things.first().locator('h3').textContent())!, less = things.first().getByRole('button', { name: /^Less: / })
  if (info.project.name === 'tv') {
    await things.first().locator('a.cover').focus()
    await page.keyboard.press('ArrowDown'); await expect(things.first().getByRole('button', { name: /^More: / })).toBeFocused()
    await page.keyboard.press('ArrowRight'); await expect(less).toBeFocused(); await page.keyboard.press('Enter')
  } else await less.click()
  await expect(things.first().locator('h3')).not.toHaveText(title)
  const beside = page.viewportSize()!.width >= 1080, choices = page.getByRole('complementary', { name: 'Choices' })
  // Without the choices beside them, what the results are compared with shows above them, and opens the choices.
  const chosen = page.getByRole('button', { name: 'What was chosen' })
  if (beside) await expect(chosen).toBeHidden(); else { await expect(choices).toBeHidden(); await expect(chosen.locator('img')).toHaveCount(2); await chosen.click() }
  const out = choices.getByRole('region', { name: 'Less like' }).getByRole('button', { name: `Take out ${title}` })
  await expect(out).toBeVisible(); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/alike2-${info.project.name}.png` })
  await out.click(); await expect(choices.getByRole('region', { name: 'Less like' })).toHaveCount(0)
  await expect(choices.getByLabel('Only in')).toHaveValue('')
  if (!beside) { await page.keyboard.press('Escape'); await expect(choices).toBeHidden() }
  await expect(things.first().locator('h3')).toHaveText(title)
  // Back undoes a step, as each is an address of its own, and a page opened from its address is the same.
  await page.goBack(); await expect(things.first().locator('h3')).not.toHaveText(title)
  await page.reload(); await expect(things.first()).toBeVisible(); await expect(things.first().locator('h3')).not.toHaveText(title)
})

test('a list of a plugin that is still empty can be added to from its page', async ({ page }, info) => {
  await open(page); const kinds: { id: string; name: string }[] = [], asked: string[] = []; let down = true
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => { const kind = route.request().postDataJSON().values.kind; return route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: kind ? { kind } : {}, controls: [{ block: 'pick', id: 'controls.0', title: 'Kind', value: 'kind', from: { ask: 'kinds', list: 'kinds', id: 'id', name: 'name', new: 'add-kind' }, now: kind ?? null }], main: [{ block: 'review', id: 'main.0', ask: { next: 'next', choices: 'choices', save: 'save' }, key: 'choice', with: kind ? { kind } : {}, waits: !kind }] } }) })
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'kinds') return route.fulfill({ json: { kinds } })
    // The first time it is added, but the answer is lost.
    if (name === 'add-kind') { asked.push(b.request); if (!kinds.some(k => k.id === b.request)) kinds.push({ id: b.request, name: b.name }); if (down) { down = false; return route.fulfill({ status: 502, json: { error: { code: 'plugin_failed', message: 'The plugin didn’t answer' } } }) } return route.fulfill({ json: {} }) }
    return route.fulfill({ json: name === 'next' ? { items: [] } : { groups: [], sets: [] } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const form = page.getByRole('form', { name: 'Add to Kind' }), add = form.getByRole('button', { name: 'Add' }), list = page.getByRole('combobox', { name: 'Kind' })
  await expect(add).toBeDisabled(); await form.getByLabel('New name').fill(' Hats '); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/new-${info.project.name}.png` })
  await add.focus(); await page.keyboard.press('Enter'); await expect(form.getByRole('alert')).toContainText('didn’t answer')
  await add.focus(); await page.keyboard.press('Enter'); await expect(form).toHaveCount(0)
  await expect(list.locator('option:checked')).toHaveText('Hats'); await expect(page.getByText('Nothing more to look at for now.')).toBeVisible(); expect(kinds).toHaveLength(1); expect(asked[1]).toBe(asked[0])
  // With something in the list it is a button beside it.
  const more = page.getByRole('button', { name: 'Add to Kind' }); await more.focus(); await page.keyboard.press('Enter'); await form.getByLabel('New name').fill('Kites'); await page.keyboard.press('Enter')
  await expect(list.locator('option:checked')).toHaveText('Kites'); await expect(list.locator('option')).toHaveCount(3); await noSideScroll(page)
})
test('a list of a plugin goes with the tags: found in their tree, linked only when asked', async ({ page }, info) => {
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const tag = (id: number, name: string, parents: number[], children: number[], more = {}) => ({ id, name, parents, children, aliases: [], picture: null, category: 'Wear', group: 'SCENE', scenes: 3, total: 3, moments: 0, performers: 0, ...more })
  const tags = [tag(1, 'Clothes', [], [2]), tag(2, 'Hats', [1], [3, 4]), tag(3, 'Red hat', [2], [], { aliases: ['Crimson cap'] }), tag(4, 'Straw hat', [2], []), tag(5, 'Kites', [], [], { category: null, group: null })]
  const kinds: { id: string; name: string; tag: number | null; alone?: boolean; parents: string[] }[] = [['a', 'Clothes'], ['b', 'Crimson cap'], ['c', 'Kites'], ['d', 'Mine']].map(([id, name]) => ({ id, name, tag: null, parents: id === 'd' ? ['a'] : [] })), links: [string, number | null][] = []
  let lost = true
  await page.route('**/api/v1/tags', route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: { tags, categories: [] } })
    const { name } = route.request().postDataJSON(), had = tags.find(t => t.name === name); if (had) return route.fulfill({ status: 400, json: { error: { code: 'invalid', field: 'name', message: 'There is a tag of this name already' } } })
    const id = 100 + tags.length; tags.push(tag(id, name, [], [], { category: null, group: null, total: 0, scenes: 0 }))
    // The first time it is made, but the answer is lost.
    if (lost) { lost = false; return route.fulfill({ status: 502, json: { error: { code: 'down', message: 'No answer' } } }) }
    return route.fulfill({ json: { id, run: 1, tags: { tags, categories: [] } } })
  })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => { const kind = route.request().postDataJSON().values.kind; return route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: kind ? { kind } : {}, controls: [{ block: 'pick', id: 'controls.0', title: 'Kind', value: 'kind', from: { ask: 'kinds', list: 'kinds', id: 'id', name: 'name', new: 'add-kind', tag: 'tag', parents: 'parents', link: 'link-kind', alone: 'alone' }, now: kind ?? null }], main: [{ block: 'review', id: 'main.0', ask: { next: 'next', choices: 'choices', save: 'save' }, key: 'choice', with: kind ? { kind } : {}, waits: !kind }] } }) })
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'kinds') return route.fulfill({ json: { kinds } })
    if (name === 'add-kind') { kinds.push({ id: b.request, name: b.name, tag: b.tag ?? null, parents: [] }); return route.fulfill({ json: {} }) }
    if (name === 'link-kind') { links.push([b.id, b.tag]); Object.assign(kinds.find(k => k.id === b.id)!, { tag: b.tag, alone: b.alone ?? false }); return route.fulfill({ json: {} }) }
    return route.fulfill({ json: name === 'next' ? { items: [] } : { groups: [], sets: [] } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const now = page.getByRole('button', { name: /^Kind:/ }), box = page.getByRole('dialog', { name: 'Kind' }), find = box.getByRole('textbox'), mine = box.getByRole('tree', { name: 'In the list' }), theirs = box.getByRole('tree', { name: 'Tags' }), at = (t: Locator, n: string) => t.getByRole('treeitem').filter({ hasText: n })
  await press(now); await expect(mine.getByRole('treeitem')).toHaveCount(3); await press(mine.getByRole('button', { name: 'Open Clothes' })); await expect(at(mine, 'Mine')).toBeVisible()
  // The same name is linked together, but for what is taken out. Nothing was linked before.
  expect(links).toEqual([]); await press(box.getByRole('button', { name: 'Check' })); await expect(box.getByRole('checkbox')).toHaveCount(2); const kites = box.getByRole('checkbox', { name: /Kites/ }); await kites.focus(); await page.keyboard.press('Space')
  await press(box.getByRole('button', { name: 'Link 1' })); await expect(mine).toBeVisible(); expect(links).toEqual([['a', 1]])
  // The tags in their tree, under their categories. One by another name is asked about first.
  await press(box.getByRole('button', { name: 'All tags' })); for (const n of ['Scene', 'Wear', 'Clothes', 'Hats']) await press(theirs.getByRole('button', { name: `Open ${n}`, exact: true }))
  await expect(at(theirs, 'Clothes')).toContainText('In the list'); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/tree-${info.project.name}.png` })
  await noSideScroll(page); await press(theirs.getByRole('button', { name: 'Red hat' })); await expect(box.getByText('Is it the same as the tag', { exact: false })).toContainText('Clothes › Hats › Red hat'); await press(box.getByRole('button', { name: 'Yes, link them' }))
  await expect(now).toContainText('Red hat'); await expect(page.getByText('Stands for the tag')).toContainText('Clothes › Hats › Red hat'); expect(links).toEqual([['a', 1], ['b', 3]])
  // It is under the item of the nearest tag above it.
  await press(now); await expect(at(mine, 'Red hat')).toHaveAttribute('style', /--d: ?1/)
  // A tag nobody added: typed, seen where it is, and added with its tag.
  await find.fill('straw'); await expect(at(theirs, 'Hats')).toBeVisible(); await press(theirs.getByRole('button', { name: 'Straw hat' })); await expect(now).toContainText('Straw hat'); expect(kinds.at(-1)).toMatchObject({ name: 'Straw hat', tag: 4 })
  // One of their own without a tag gets one later, and gives it back.
  await press(now); await find.fill('Mine'); await press(mine.getByRole('button', { name: 'Mine' })); await expect(page.getByText('Not linked to a tag')).toBeVisible(); await press(page.getByRole('button', { name: 'Link…' }))
  const give = page.getByRole('dialog', { name: 'A tag for Mine' }); await give.getByRole('textbox').fill('hats'); await press(give.getByRole('button', { name: 'Hats', exact: true })); await expect(page.getByText('Stands for the tag')).toContainText('Clothes › Hats')
  await press(page.getByRole('button', { name: 'Unlink' })); await expect(page.getByText('Not linked to a tag')).toBeVisible(); expect(links.slice(-2)).toEqual([['d', 2], ['d', null]])
  await press(now); await find.fill('Something else'); await press(box.getByRole('button', { name: 'Add only here, without a tag' })); await expect(now).toContainText('Something else'); expect(kinds.at(-1)!.tag).toBe(null); await noSideScroll(page)
  // Or a new name becomes a tag as well, once, also when the answer was lost.
  await press(now); await find.fill('Paper kites'); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/newtag-${info.project.name}.png` }); await press(box.getByRole('button', { name: 'Add “Paper kites” as a new tag' })); await expect(now).toContainText('Paper kites'); await expect(page.getByText('Stands for the tag')).toContainText('Paper kites')
  expect(tags.filter(t => t.name === 'Paper kites')).toHaveLength(1); expect(kinds.at(-1)).toMatchObject({ name: 'Paper kites', tag: tags.at(-1)!.id })
  // What was added only here isn't asked about again. The others are gone through: a new tag, a tag there is, or none.
  expect(kinds.find(k => k.name === 'Something else')!.alone).toBe(true); kinds.push({ id: 'e', name: 'Other', tag: null, parents: [] }, { id: 'f', name: 'Drawn', tag: null, parents: [] }); await page.reload()
  await press(now); await press(box.getByRole('button', { name: 'Go through them' })); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/loose-${info.project.name}.png` })
  await press(box.getByRole('button', { name: 'Make the tag Mine' })); await expect(box.getByRole('button', { name: 'Link Mine' })).toHaveCount(0); expect(kinds.find(k => k.id === 'd')!.tag).toBe(tags.find(t => t.name === 'Mine')!.id)
  await press(box.getByRole('button', { name: 'Link Other' })); const other = page.getByRole('dialog', { name: 'A tag for Other' }); await other.getByRole('textbox').fill('hats'); await press(other.getByRole('button', { name: 'Hats', exact: true }))
  expect(links.at(-1)).toEqual(['e', 2]); await press(box.getByRole('button', { name: 'Keep Drawn only here' })); await expect(box.getByText('None are left to go through.')).toBeVisible(); expect(kinds.find(k => k.id === 'f')!.alone).toBe(true); await expect(now).toContainText('Paper kites')
})
test('a plugin’s review page: pictures come as they pass a check, and it says how far that is', async ({ page }, info) => {
  await open(page); let left = 3, passed: number[] = [], note = '', refuse = false, cold = true
  const next: { check: boolean }[] = [], page1 = (check: string) => ({ id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: { check }, controls: [{ block: 'choice', id: 'controls.0', title: 'Check with AI first', value: 'check', of: ['Off', 'On'] }],
    main: [{ block: 'review', id: 'main.0', ask: { next: 'next', choices: 'choices', save: 'save', skip: 'skip' }, key: 'choice', with: {}, next_with: { check: check === 'On' }, waits: false }] })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: page1(route.request().postDataJSON().values.check ?? 'Off') }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 9"><rect width="16" height="9" fill="#567"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON() as { check: boolean; waiting: { scene: number }[] }
    if (name === 'choices') return route.fulfill({ json: { groups: [], sets: [{ name: 'A kite', says: { kite: 'yes' } }] } })
    if (name === 'save' && refuse) return new Promise(r => setTimeout(r, 700)).then(() => route.fulfill({ status: 409, json: { error: { code: 'refused', message: 'Someone changed it' } } }))
    if (name !== 'next') return route.fulfill({ json: { receipt: 'x' } })
    next.push(b)
    // The first look took too long: the page asks again by itself.
    if (cold) return route.fulfill({ json: { items: [], unavailable: true } })
    if (!b.check) return route.fulfill({ json: { items: [] } })
    const had = new Set(b.waiting.map(w => w.scene))
    return route.fulfill({ json: { items: passed.filter(s => !had.has(s)).map(s => ({ views: [{ scene: s, at: 10 }] })), checking: { done: 3 - left, left, ...(note ? { note } : {}) } } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  await expect(page.getByText('Getting ready.')).toBeVisible(); cold = false
  await expect(page.getByText('Nothing more to look at for now.')).toBeVisible(); const how = page.getByRole('status').filter({ hasText: 'Checked' }); await expect(how).toHaveCount(0)
  await page.getByLabel('Check with AI first').selectOption('On')
  await expect(how).toContainText('Checked 0, 3 to go'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/check-${info.project.name}.png` })
  // It asks now and then, not all the time.
  const n = next.length; await page.waitForTimeout(1000); expect(next.length - n).toBeLessThanOrEqual(1)
  left = 1; passed = [901]
  await expect(page.getByRole('img', { name: /The scene at/ })).toBeVisible(); await expect(how).toContainText('Checked 2, 1 to go'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/passed-${info.project.name}.png` })
  // Refused after something else was chosen: its picture doesn't come up among other ones.
  refuse = true; const how2 = page.getByLabel('Check with AI first'), one = page.getByRole('button', { name: 'A kite' }); await expect(one).toBeEnabled(); await one.focus(); await page.keyboard.press('Enter'); await how2.selectOption('Off')
  await expect(page.getByRole('alert')).toContainText('Someone changed it'); await expect(page.getByRole('img', { name: /The scene at/ })).toHaveCount(0)
  refuse = false; await how2.selectOption('On'); await expect(page.getByRole('img', { name: /The scene at/ })).toBeVisible()
  left = 0; note = 'No vision model is on.'; await expect(how).toHaveCount(0)
  // Done with it, and why there is nothing.
  const pack = page.getByRole('button', { name: 'A kite' }); await expect(pack).toBeEnabled(); await pack.focus(); await page.keyboard.press('Enter')
  await expect(page.getByText('No vision model is on.')).toBeVisible()
})
test('a plugin’s review page: it says where it begins, looks under other tags, and goes on by the first yes', async ({ page }, info) => {
  await open(page); const tv = info.project.name === 'tv', press = async (b: Locator) => { if (tv) { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const tag = (id: number, name: string) => ({ id, name, aliases: [], parents: [], scenes: 1, total: 1, moments: 0 })
  const next: { tags?: number[]; waiting: { scene: number }[] }[] = []; let yes = 0, n = 100
  await page.route('**/api/v1/tags', async route => { const r = await route.fetch(); const all = await r.json(); await route.fulfill({ response: r, json: { ...all, tags: [...all.tags, { ...all.tags[0], ...tag(9001, 'Paper kites') }, { ...all.tags[0], ...tag(9002, 'Windy days') }] } }) })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: {}, controls: [], main: [{ block: 'review', id: 'main.0', ask: { next: 'next', choices: 'choices', save: 'save' }, key: 'choice', with: {}, next_with: {}, waits: false,
    start: { mode: 'mode', names: { tags: 'Tagged scenes', any: 'All scenes', wait: 'Learning', alike: 'Similar pictures' }, first: ['tags', 'any'], soon: ['wait'], tags: 'tags', say: 'Find one clear example' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 9"><rect width="16" height="9" fill="#567"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'choices') return route.fulfill({ json: { groups: [], sets: [{ name: 'A kite', says: { kite: 'yes' } }, { name: 'No kite', says: { kite: 'no' } }] } })
    if (name === 'save') { if (b.says.kite === 'yes') yes++; return route.fulfill({ json: { receipt: b.request } }) }
    next.push(b)
    const tags = b.tags ?? [9001], some = () => Array.from({ length: 6 }, () => ({ views: [{ scene: ++n, at: yes ? 20 : 10 }] }))
    // After the yes it first has to learn.
    if (yes && yes++ < 3) return route.fulfill({ json: { items: [], mode: 'wait', tags: [] } })
    return route.fulfill({ json: { items: some(), mode: yes ? 'alike' : tags.length ? 'tags' : 'any', tags } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const from = page.getByRole('group', { name: 'Look under these tags first' }), pack = (name: string) => page.getByRole('button', { name })
  await whole(page.getByAltText(/^The scene at/));
  await expect(page.getByText('Find one clear example')).toBeVisible(); await expect(page.getByText('Tagged scenes')).toBeVisible(); expect(next[0].tags).toBeUndefined()
  await press(from.getByRole('button', { name: 'Another tag' })); await page.getByLabel('A tag to look under').fill('windy'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/first-${info.project.name}.png` })
  await press(page.getByRole('button', { name: /^Windy days/ })); await expect.poll(() => next.at(-1)?.tags).toEqual([9001, 9002]); expect(next.at(-1)!.waiting).toEqual([])
  for (const t of ['Paper kites', 'Windy days']) await press(from.getByRole('button', { name: `Don’t look under ${t}` }))
  await expect(page.getByText('All scenes')).toBeVisible(); expect(next.at(-1)!.tags).toEqual([]); await expect(from.getByRole('button', { name: 'Start from a tag' })).toBeVisible()
  // A no teaches it little. After a yes the one on the screen stays, and those behind it are other ones.
  await expect(pack('No kite')).toBeEnabled(); await page.waitForTimeout(400); await press(pack('No kite')); await expect(pack('A kite')).toBeEnabled(); await page.waitForTimeout(400); await press(pack('A kite'))
  const link = page.getByRole('link', { name: /Open the scene at/ }), was = await link.getAttribute('href')
  await expect.poll(() => yes, { timeout: 12000 }).toBeGreaterThan(3); await page.waitForTimeout(300)
  await expect(link).toHaveAttribute('href', was!); await expect(page.getByText('All scenes')).toBeVisible()
  await expect(pack('No kite')).toBeEnabled(); await page.waitForTimeout(400); await press(pack('No kite'))
  await expect(page.getByText('Similar pictures')).toBeVisible(); await expect(link).toHaveAttribute('href', /\/20$/); await expect(from).toHaveCount(0); await expect(page.getByText('Find one clear example')).toHaveCount(0)
  await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/alike-${info.project.name}.png` })
})
test('a plugin’s review page: one short round about two things that can’t be together, which then ends', async ({ page }, info) => {
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const shot = async (n: string) => { await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${n}-${info.project.name}.png` }) }
  let apart: string[] = []; const drawn: object[] = [], said: { scene: number; says: object }[] = [], skipped: number[] = []; let asked = 0
  await page.route('**/api/v1/tags', async route => { const r = await route.fetch(); const all = await r.json(), tag = (id: number, name: string) => ({ ...all.tags[0], id, name, aliases: [], parents: [] }); await route.fulfill({ response: r, json: { ...all, tags: [...all.tags, tag(9001, 'Paper things'), tag(9002, 'Flying things')] } }) })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: {}, controls: [], main: [{ block: 'review', id: 'main.0', ask: { next: 'next', choices: 'choices', save: 'save', skip: 'skip', undo: 'undo' }, key: 'thing', with: { thing: 'kite' }, next_with: { order: 'round' }, waits: false,
    against: { by: 'order', is: 'round', ask: 'things', list: 'things', id: 'thing', name: 'name', field: 'apart', parents: 'under', tag: 'tag', draw: 'round', send: 'against', tags: 'tags' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 9"><rect width="16" height="9" fill="#567"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON(), give = (json: object) => route.fulfill({ json })
    if (name === 'things') return give({ things: [{ thing: 'kite', name: 'Kites', apart, under: ['fly', 'paper'] }, { thing: 'ball', name: 'Balls', under: ['fly'] }, { thing: 'hat', name: 'Hats' }, { thing: 'fly', name: 'Flying', tag: 9002 }, { thing: 'paper', name: 'Paper', tag: 9001 }] })
    if (name === 'round') { drawn.push(b); return give({ items: [1, 2, 3].map(i => ({ scene: 900 + i, at: 10, tag: 9001 })) }) }
    if (name === 'save') { said.push({ scene: b.scene, says: b.says }); return give({ receipt: b.request }) }
    if (name === 'skip') { skipped.push(b.scene); return give({ receipt: b.request }) }
    if (name === 'undo') { skipped.pop(); return give({}) }
    asked++; return give({ items: [], groups: [], sets: [] })
  })
  const card = page.getByRole('region', { name: 'One round' }), begin = card.getByRole('button', { name: 'Begin' }), seeds = card.getByRole('group', { name: 'Look under these tags' }), where = page.getByRole('region', { name: 'Picture' }).getByRole('status'), go = async () => { await page.goto('/#/screen/sorter/sort'); await page.reload() }
  const say = async (name: string) => { const b = page.getByRole('button', { name, exact: info.project.name !== 'desktop-chromium' && info.project.name !== 'desktop-firefox' }); await expect(b).toBeEnabled(); await page.waitForTimeout(400); await press(b) }
  await go(); await expect(page.getByText('Say first what this can’t be together with')).toBeVisible()
  apart = ['ball', 'hat']; await go(); await expect(card.getByRole('heading')).toHaveText('Kites or Balls?'); await card.getByLabel('Or which').selectOption('hat'); await expect(card.getByRole('heading')).toHaveText('Kites or Hats?'); await card.getByLabel('Or which').selectOption('ball')
  // What only this one is under comes first. Another tag can be chosen instead.
  await expect(seeds).toHaveText('Paper thingsFlying things'); await shot('round-begin'); await press(seeds.getByRole('button', { name: 'Don’t look under Paper things' })); await expect(begin).toBeDisabled(); await card.getByLabel('A tag to look under').fill('paper th'); await press(card.getByRole('button', { name: /^Paper things/ })); await press(begin)
  await expect(where).toHaveText('1 of 3'); expect(drawn).toEqual([{ thing: 'kite', against: 'ball', tags: [9002, 9001] }]); await expect(page.getByRole('button', { name: 'Save' })).toHaveCount(0); await shot('round'); await say('Kites')
  await expect(where).toHaveText('2 of 3'); await expect.poll(() => said).toEqual([{ scene: 901, says: { kite: 'yes', ball: 'no' } }])
  // The same ones after a reload. One that is skipped takes a place, until that is taken back.
  await go(); await expect(where).toHaveText('2 of 3'); await say('Skip'); await expect(where).toHaveText('3 of 3'); await expect.poll(() => skipped).toEqual([902]); await say('Undo'); await expect(where).toHaveText('2 of 3'); await say('Neither'); await expect(where).toHaveText('3 of 3'); await say('Both')
  const end = page.getByText('That was all of this round: 3 pictures.'); await expect(end).toBeVisible(); await expect.poll(() => said.length).toBe(3); expect(said.slice(1).map(s => s.says)).toEqual([{ kite: 'no', ball: 'no' }, { kite: 'yes', ball: 'yes' }]); await shot('round-end')
  await go(); await expect(end).toBeVisible(); await page.waitForTimeout(500); expect([drawn.length, asked]).toEqual([1, 0])
})

test('a plugin’s review page: what is probably in a picture comes first, one thing with its details each, and a switch says what is a detail', async ({ page }, info) => {
  test.slow()
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const saved: { scene: number; says: Record<string, string> }[] = [], marks: object[] = [], dressed: { button: string[]; picture: { scene: number; at: number; part: number[] } | null }[] = []; let part = false, many = 0
  const from = { ask: 'kinds', list: 'kinds', id: 'id', name: 'name', tag: 'tag', link: 'link-kind', mark: 'mark-kind', note: 'note', marks: [{ field: 'part', name: 'Only a part of something else' }] }
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: { kind: 'toys' }, controls: [{ block: 'pick', id: 'controls.0', title: 'Sort by', value: 'kind', from, now: 'toys' }], main: [{ block: 'review', id: 'main.0', key: 'choice', tally: 'tally', with: { kind: 'toys' }, ask: { next: 'next', choices: 'choices', save: 'save', picture: 'dress' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="#789"/></svg>' }))
  const look = (scene: number) => ({ pictures: [{ scene, at: 5, part: [0.25, 0, 0.75, 0.5] }] }), kite = { name: 'Red kite + Tail', says: { kite: 'yes', tail: 'yes' }, ...look(911) }, plain = { name: 'Red kite', says: { kite: 'yes' }, ...look(912) }, ball = { name: 'Blue ball', says: { ball: 'yes' } }
  const tally = () => ({ counts: [{ name: 'Yes', n: 1200 + saved.length, of: 2400 }, { name: 'No', n: 2 }], say: 'Find more' })
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'kinds') return route.fulfill({ json: { kinds: [{ id: 'toys', name: 'Toys', tag: null, part, note: '12 yes' }] } })
    if (name === 'dress') { dressed.push(b); return route.fulfill({ json: {} }) }
    if (name === 'mark-kind') { marks.push({ id: b.id, part: b.part }); part = b.part; return route.fulfill({ json: {} }) }
    if (name === 'choices') return route.fulfill({ json: { groups: [{ name: '', choices: [{ choice: 'kite', name: 'Red kite' }, { choice: 'ball', name: 'Blue ball' }, { choice: 'tail', name: 'Tail' }, ...Array.from({ length: many }, (_, i) => ({ choice: `t${i}`, name: `Thing ${i}` }))] }], sets: [{ name: 'A toy', says: { toys: 'yes' } }, { name: 'No toy', says: { toys: 'no' } }], tally: tally() } })
    if (name === 'next') { const had = new Set([...saved, ...b.waiting].map(s => s.scene)); return route.fulfill({ json: { items: [901, 902, 903].filter(s => !had.has(s)).map(scene => ({ views: [{ scene, at: 10, ...(scene === 901 ? { likely: [kite, plain, ball] } : scene === 902 ? { likely: [ball, kite] } : {}) }] })) } }) }
    saved.push(b); return route.fulfill({ json: { receipt: b.request, tally: tally() } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const likely = page.getByRole('group', { name: 'Probably in this picture' }), at = (n: number) => expect(page.locator('.look > .pic.ready img')).toHaveAttribute('src', new RegExp(`scenes/${n}/frame`)), save = page.getByRole('button', { name: /^Save/ }), mine = page.getByRole('list', { name: 'Your answer so far' })
  await at(901); await expect(likely.getByRole('button')).toHaveText([/^Red kite \+ Tail/, /^Red kite/, /^Blue ball/]); await noSideScroll(page)
  const [a, b, c] = [0, 1, 2].map(i => likely.getByRole('button').nth(i))
  // Each has its own small picture, or a place for one. How far it is shows beside them.
  await expect(a.locator('img')).toHaveAttribute('src', /scenes\/911\/frame\?at=5.*&part=0\.25,0,0\.75,0\.5/); await expect(c.locator('.pic')).toBeVisible(); await expect(c.locator('img')).toHaveCount(0); expect(await a.evaluate(e => e.querySelector('.pic')!.getBoundingClientRect().width / e.getBoundingClientRect().width)).toBeGreaterThan(.98)
  const far = page.getByRole('group', { name: 'How far it is' }); await expect(far).toContainText(/Yes\s*1,200 of 2,400/); await expect(far).toContainText('Find more')
  // A part of the picture goes on a button, which shows it at once. One that isn't there yet is found by name.
  const dress = page.getByRole('button', { name: 'Use on a button' }), dialog = page.getByRole('dialog', { name: 'Picture for a button' }), framed = dialog.locator('.frame1 i')
  await press(dress); await expect(framed).toBeVisible(); await expect(dialog.getByRole('button', { name: 'Use this part' })).toBeDisabled()
  const before = (await framed.boundingBox())!; expect(before.width / before.height).toBeCloseTo(4 / 3, 1); await press(dialog.getByRole('button', { name: 'Left' })); expect((await framed.boundingBox())!.x).toBeLessThan(before.x)
  await dialog.getByRole('slider', { name: 'Size' }).fill('30'); expect((await framed.boundingBox())!.width).toBeCloseTo(before.width / 2, 0)
  if (info.project.name !== 'tv') { const f = (await dialog.locator('.frame1').boundingBox())!; await dialog.locator('.frame1').click({ position: { x: f.width * .9, y: f.height * .1 } }); const c = (await framed.boundingBox())!; expect(c.x + c.width).toBeCloseTo(f.x + f.width, 0); expect(c.y).toBeCloseTo(f.y, 0) }
  await dialog.getByLabel('Find another button').fill('tail'); await expect(dialog.getByRole('button', { name: 'Tail', exact: true })).toBeVisible(); await press(dialog.getByRole('button', { name: 'Blue ball' })); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/button-${info.project.name}.png` })
  await press(dialog.getByRole('button', { name: 'Use this part' })); await expect(dialog).toHaveCount(0); expect(dressed).toMatchObject([{ button: ['ball'], picture: { scene: 901, at: 10 } }]); expect(dressed[0].picture!.part).toHaveLength(4)
  await expect(c.locator('img')).toHaveAttribute('src', new RegExp(`scenes/901/frame\\?at=10&exact=true&part=${dressed[0].picture!.part.join(',')}`))
  // What a button has is cut anew from its own picture, starting where it was cut.
  const own = dialog.getByRole('button', { name: 'The one it has' })
  await press(dress); await expect(own).toHaveCount(0); await press(dialog.getByRole('button', { name: 'Red kite + Tail', exact: true })); await press(own); await expect(dialog.locator('.frame1 img')).toHaveAttribute('src', /scenes\/911\/frame/); await expect(framed).toBeVisible()
  const whole = (await dialog.locator('.frame1').boundingBox())!, cut = (await framed.boundingBox())!; expect((cut.x + cut.width / 2 - whole.x) / whole.width).toBeCloseTo(.5, 1); expect(cut.width / whole.width).toBeCloseTo(.5, 1); expect(cut.y).toBeCloseTo(whole.y, 0)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/recrop-${info.project.name}.png` })
  await press(dialog.getByRole('button', { name: 'Right' })); await press(dialog.getByRole('button', { name: 'Use this part' })); await expect(dialog).toHaveCount(0); expect(dressed[1]).toMatchObject({ picture: { scene: 911, at: 5 } }); expect(dressed[1].picture!.part![0]).toBeGreaterThan(.25)
  // Automatic takes away one from an earlier visit too, and there is nothing left to cut.
  await press(dress); await press(dialog.getByRole('button', { name: 'Red kite', exact: true })); await expect(own).toBeVisible(); await press(dialog.getByRole('button', { name: 'Automatic' })); await expect(b.locator('img')).toHaveCount(0)
  await press(dress); await press(dialog.getByRole('button', { name: 'Red kite', exact: true })); await expect(own).toHaveCount(0); await press(dialog.getByRole('button', { name: 'Close' })); dressed.splice(2, 1)
  await press(dress); await press(dialog.getByRole('button', { name: 'Blue ball' })); await press(dialog.getByRole('button', { name: 'Automatic' })); await expect(c.locator('img')).toHaveCount(0); expect(dressed[2]).toMatchObject({ button: ['ball'], picture: null })
  // Two things in one picture. A button with details says all of them, and nothing moves.
  const was = await b.boundingBox(); await press(a); await press(c); await expect(a).toHaveAttribute('aria-pressed', 'true'); await expect(b).toHaveAttribute('aria-pressed', 'false'); await expect(mine.getByRole('listitem')).toHaveCount(3); expect((await b.boundingBox())!.width).toBeCloseTo(was!.width, 0)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/likely-${info.project.name}.png` })
  await press(b); await expect(a).toHaveAttribute('aria-pressed', 'false'); await expect(mine.getByRole('listitem')).toHaveCount(2); await press(a); await press(save)
  await expect.poll(() => saved[0]).toMatchObject({ scene: 901, says: { kite: 'yes', tail: 'yes', ball: 'yes' } })
  // The next picture has its own, where the first keeps its place though another is likelier, and one that nothing is known about has none.
  await at(902); await expect(far).toContainText('1,201'); await expect(likely.getByRole('button')).toHaveText([/^Red kite \+ Tail/, /^Blue ball/]); await page.waitForTimeout(400); await press(page.getByRole('button', { name: /^No toy/ })); await at(903); await expect(likely).toHaveCount(0)
  // A long list is folded below what is likely, and searched by name.
  many = 40; saved.length = 0; await page.reload(); await at(901); const fold = page.getByRole('button', { name: 'All 43 choices' }), one = page.getByRole('group', { name: 'Choices', exact: true })
  await expect(one).toHaveCount(0); await press(fold); await expect(one.getByRole('button')).toHaveCount(43); await page.getByLabel('Find a choice').fill('thing 7'); await press(one.getByRole('button', { name: 'Thing 7' })); await expect(mine).toContainText('Thing 7'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/likely2-${info.project.name}.png` })
  await press(save); await at(902); await expect(one).toHaveCount(1); await page.waitForTimeout(400); await press(page.getByRole('button', { name: /^No toy/ })); await at(903)
  const box = page.getByRole('checkbox', { name: 'Only a part of something else' }); await expect(box).not.toBeChecked(); if (info.project.name === 'tv') { await box.focus(); await page.keyboard.press('Space') } else await box.click()
  await expect(box).toBeChecked(); expect(marks).toEqual([{ id: 'toys', part: true }]); await noSideScroll(page)
  await press(page.getByRole('button', { name: 'Sort by: Toys' })); await expect(page.getByRole('dialog').getByRole('treeitem')).toContainText('12 yes')
})

test('a plugin’s review page: what is nearly certain is only confirmed, by the button that saves', async ({ page }, info) => {
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const saved: { scene: number; says: Record<string, string> }[] = []
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: {}, controls: [], main: [{ block: 'review', id: 'main.0', key: 'choice', with: {}, ask: { next: 'next', choices: 'choices', save: 'save' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="#789"/></svg>' }))
  const no = { name: 'No kite', says: { kite: 'no' } }, kite = { name: 'Red kite', says: { kite: 'yes' } }, likely: Record<number, object[]> = { 901: [{ ...no, sure: 0.97 }, kite], 902: [{ ...kite, sure: 0.8 }, no], 903: [{ ...kite, sure: 0.99 }, no] }
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'choices') return route.fulfill({ json: { groups: [{ name: '', choices: [{ choice: 'kite', name: 'Red kite' }] }], sets: [] } })
    if (name === 'next') { const had = new Set([...saved, ...b.waiting].map(s => s.scene)); return route.fulfill({ json: { items: [901, 902, 903].filter(s => !had.has(s)).map(scene => ({ views: [{ scene, at: 10, likely: likely[scene] }] })) } }) }
    saved.push(b); return route.fulfill({ json: { receipt: b.request } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const at = (n: number) => expect(page.locator('.look > .pic.ready img')).toHaveAttribute('src', new RegExp(`scenes/${n}/frame`)), save = page.getByRole('button', { name: /^Save/ }), kind = page.getByRole('group', { name: 'Probably in this picture' }).getByRole('button', { name: /^Red kite/ })
  await at(901); await expect(save).toHaveText('Save: No kite'); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sure-${info.project.name}.png` })
  // What is chosen instead goes first.
  await press(kind); await expect(save).toHaveText(/^Save\s1$/); await press(kind); await expect(save).toHaveText('Save: No kite'); await page.waitForTimeout(400); await press(save)
  await expect.poll(() => saved[0]).toMatchObject({ scene: 901, says: { kite: 'no' } })
  // Less certain has to be chosen.
  await at(902); await expect(save).toHaveText('Save'); await expect(save).toBeDisabled(); await press(kind); await press(save)
  await at(903); await expect(save).toHaveText('Save: Red kite'); await page.waitForTimeout(400); await press(save); await expect.poll(() => saved.map(s => s.says)).toEqual([{ kite: 'no' }, { kite: 'yes' }, { kite: 'yes' }])
})

test('a plugin’s review page: the answers to one question are under the thumb, and holding shows what else it could be', async ({ page }, info) => {
  test.slow(); await open(page); const tv = info.project.name === 'tv', press = async (b: Locator) => { if (tv) { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const saved: { scene: number; says: Record<string, string> }[] = []
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: { kind: 'rk' }, controls: [], main: [{ block: 'review', id: 'main.0', key: 'choice', with: { choice: 'rk' }, ask: { next: 'next', choices: 'choices', save: 'save', skip: 'skip', undo: 'undo' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="#789"/></svg>' }))
  const pictures = [{ scene: 911, at: 5 }], thing = (choice: string, name: string, ...parents: string[]) => ({ choice, name, parents, pictures }), more = ['cup', 'hat', 'bag', 'car', 'pen', 'mug']
  const choices = [thing('red', 'Red things'), thing('kite', 'Kites'), thing('rk', 'Red kite', 'red', 'kite'), thing('bk', 'Blue kite', 'kite'), thing('gk', 'Green kite', 'kite'), ...more.map(m => thing(`r${m}`, `Red ${m}`, 'red')), thing('tail', 'Tail')]
  const kite = { name: 'Red kite', says: { rk: 'yes' }, pictures }
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON()
    if (name === 'choices') return route.fulfill({ json: { groups: [{ name: '', choices }], sets: [{ name: 'Red kite', says: { rk: 'yes' } }, { name: 'No Red kite', says: { rk: 'no' } }, { name: 'Unsure', says: { rk: 'unsure' } }] } })
    if (name === 'next') { const had = new Set([...saved, ...b.waiting].map(s => s.scene)); return route.fulfill({ json: { items: [901, 902, 903, 904, 905].filter(s => !had.has(s)).map(scene => ({ views: [{ scene, at: 10, likely: [scene === 902 ? { ...kite, sure: .95 } : kite] }] })) } }) }
    saved.push(b); return route.fulfill({ json: { receipt: b.request } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  const at = (n: number) => expect(page.locator('.look > .pic.ready img')).toHaveAttribute('src', new RegExp(`scenes/${n}/frame`)), bar = page.getByRole('group', { name: 'Answer', exact: true }), yes = bar.getByRole('button', { name: 'Yes, Red kite' }), no = bar.getByRole('button', { name: 'No Red kite' }), save = bar.getByRole('button', { name: /^Save/ })
  const like = page.getByRole('dialog', { name: /Red kite$/ }), kites = page.getByRole('group', { name: 'Probably in this picture' }).getByRole('button', { name: /^Red kite/ })
  // Nothing to scroll to: they are in sight from the start, and one tap goes on.
  await at(901); await expect(yes).toBeInViewport({ ratio: 1 }); await expect(no).toBeInViewport({ ratio: 1 }); await expect(save).toHaveCount(0); await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/bar-${info.project.name}.png` })
  // A second tap right after isn't an answer to the next picture. The clock stands still, so that a slow computer is no later.
  await page.evaluate(() => { const t = performance.now(); performance.now = () => t })
  await press(no); await at(902); await expect.poll(() => saved[0]).toMatchObject({ scene: 901, says: { rk: 'no' } })
  await press(yes); await page.waitForTimeout(300); await at(902); expect(saved).toHaveLength(1); await page.evaluate(() => { delete (performance as { now?: unknown }).now }); await page.waitForTimeout(400)
  // What is nearly certain stands out in its place.
  await expect(yes).toHaveClass(/main/); await expect(save).toHaveCount(0); await press(yes); await at(903); await expect(yes).not.toHaveClass(/main/)
  // With something chosen it is added to that, and all is saved together.
  await press(kites); await press(no); await expect(save).toHaveText(/^Save\s1$/); await press(kites); await press(kites)
  if (tv) return
  // Held, a suggestion has the others of the one kind on one side, and of the other on the other.
  const mid = async (b: Locator) => { const r = (await b.boundingBox())!; return [r.x + r.width / 2, r.y + r.height / 2] as const }
  const hold = async (b: Locator) => { await b.scrollIntoViewIfNeeded(); await page.mouse.move(...(await mid(b))); await page.mouse.down(); await expect(like).toBeVisible() }, slide = async (name: string) => { await page.mouse.move(...(await mid(like.getByRole('button', { name, exact: true }))), { steps: 4 }); await page.mouse.up(); await expect(like).toHaveCount(0) }
  const mine = page.getByRole('list', { name: 'Your answer so far' })
  await expect(mine).toHaveCount(0); await hold(kites); await expect(like.locator('.head1')).toHaveText(['Red things', 'Kites']); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/beside-${info.project.name}.png` })
  const [cup, blue] = [await mid(like.getByRole('button', { name: 'Red cup' })), await mid(like.getByRole('button', { name: 'Blue kite' }))]; expect(cup[0]).toBeLessThan(blue[0]); await slide('Blue kite'); await expect(mine).toHaveText(/Blue kite/); await expect(mine.getByRole('listitem')).toHaveCount(1); await press(save)
  await expect.poll(() => saved[2]).toMatchObject({ scene: 903, says: { bk: 'yes' } })
  // No, but this one instead. The rest of a long side is behind More.
  await at(904); await hold(no); await slide('Green kite'); await press(save); await expect.poll(() => saved[3]).toMatchObject({ scene: 904, says: { rk: 'no', gk: 'yes' } })
  // The other mouse button opens it to stay.
  await at(905); await kites.click({ button: 'right' }); await expect(like).toBeVisible(); await like.getByRole('button', { name: 'More' }).click(); await like.getByRole('button', { name: 'Red pen' }).click(); await expect(mine).toHaveText(/Red pen/)
})

test('a plugin’s review page: a group opens as a wheel, by holding it and sliding or by a tap', async ({ page }, info) => {
  test.slow()
  await open(page); const tv = info.project.name === 'tv', press = async (b: Locator) => { if (tv) { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: { id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: {}, controls: [], main: [{ block: 'review', id: 'main.0', key: 'choice', with: {}, ask: { next: 'next', choices: 'choices', save: 'save' } }] } }))
  await page.route('**/api/v1/scenes/*/frame?*', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="#789"/></svg>' }))
  const thing = (choice: string, name: string, ...parents: string[]) => ({ choice, name, parents, ...(choice === 'ball' ? {} : { pictures: [{ scene: 911, at: 5 }] }) })
  const choices = [thing('toy', 'Toys'), thing('kite', 'Kites', 'toy'), thing('ball', 'Blue ball', 'toy'), thing('doll', 'Doll', 'toy'), thing('red', 'Red kite', 'kite'), thing('box', 'Box kite', 'kite'), thing('food', 'Food'), ...Array.from({ length: 10 }, (_, i) => thing(`f${i}`, `Fruit number ${i}`, 'food'))]
  await page.route('**/api/v1/plugins/sorter/api/*', route => { const name = route.request().url().split('/').pop()!; return route.fulfill({ json: name === 'choices' ? { groups: [{ name: '', choices }], sets: [] } : name === 'next' ? { items: [{ views: [{ scene: 901, at: 10 }] }] } : { receipt: 'r' } }) })
  await page.goto('/#/screen/sorter/sort'); await page.reload(); await expect(page.locator('.look > .pic.ready img')).toBeVisible()
  const groups = page.getByRole('group', { name: 'Groups' }), wheel = page.getByRole('dialog', { name: /^What is below/ }), mine = page.getByRole('list', { name: 'Your answer so far' }), toys = groups.getByRole('button', { name: 'Toys' }), inside = (name: string) => wheel.getByRole('button', { name, exact: true })
  // Only what is on top is a group. A tap opens it, the middle is the group itself, and one with more below it opens that.
  await expect(groups.getByRole('button')).toHaveText(['Toys', 'Food']); await noSideScroll(page)
  await press(toys); await expect(wheel.getByRole('button')).toHaveText(['Toys', 'Kites', 'Blue ball', 'Doll']); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/wheel-${info.project.name}.png` })
  await press(inside('Kites')); await expect(wheel.getByRole('button')).toHaveText(['Kites', 'Red kite', 'Box kite']); await page.keyboard.press('Escape'); await expect(inside('Doll')).toBeVisible()
  if (tv) { await inside('Toys').focus(); await page.keyboard.press('ArrowUp'); await expect(inside('Kites')).toBeFocused(); await page.keyboard.press('ArrowDown'); await expect(inside('Toys')).toBeFocused() }
  await press(inside('Doll')); await expect(wheel).toHaveCount(0); await expect(mine).toContainText('Doll'); await press(toys); await press(inside('Toys')); await expect(mine.getByRole('listitem')).toHaveCount(2)
  // More than fit come on another page, and all of it stays on the screen.
  await press(groups.getByRole('button', { name: 'Food' })); await expect(wheel.getByRole('button')).toHaveCount(9)
  const size = page.viewportSize()!; for (const b of await wheel.getByRole('button').all()) { const r = (await b.boundingBox())!; expect(r.x).toBeGreaterThanOrEqual(-6); expect(r.y).toBeGreaterThanOrEqual(-6); expect(r.x + r.width).toBeLessThanOrEqual(size.width + 6); expect(r.y + r.height).toBeLessThanOrEqual(size.height + 6) }
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/wheel2-${info.project.name}.png` })
  await press(inside('More')); await expect(inside('Fruit number 9')).toBeVisible(); await page.keyboard.press('Escape'); await expect(wheel).toHaveCount(0)
  if (tv) return
  // Held, it follows the finger until it is let go.
  const mid = async (b: Locator) => { const r = (await b.boundingBox())!; return [r.x + r.width / 2, r.y + r.height / 2] as const }
  const cdp = info.project.name === 'android-phone' ? await page.context().newCDPSession(page) : undefined
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', p?: readonly [number, number]) => cdp!.send('Input.dispatchTouchEvent', { type, touchPoints: p ? [{ x: p[0], y: p[1] }] : [] })
  const down = async (p: readonly [number, number]) => { if (cdp) await touch('touchStart', p); else { await page.mouse.move(...p); await page.mouse.down() } }
  const to = async (p: readonly [number, number]) => { if (cdp) await touch('touchMove', p); else await page.mouse.move(...p, { steps: 4 }) }, up = async () => { if (cdp) await touch('touchEnd'); else await page.mouse.up() }
  await toys.scrollIntoViewIfNeeded(); await down(await mid(toys)); await expect(wheel).toBeVisible(); await to(await mid(inside('Blue ball'))); await expect(wheel.locator('.over1')).toHaveText('Blue ball'); await up()
  await expect(wheel).toHaveCount(0); await expect(mine).toContainText('Blue ball'); await expect(mine.getByRole('listitem')).toHaveCount(3)
  // Resting on one opens it, also while it is held.
  await down(await mid(toys)); await expect(wheel).toBeVisible(); await to(await mid(inside('Kites'))); await expect(inside('Red kite')).toBeVisible(); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/wheel3-${info.project.name}.png` })
  // Near an edge the wheel moves in, so the finger may be on one already. It counts from when it moves.
  await to(await mid(inside('Kites'))); await to(await mid(inside('Red kite'))); await up(); await expect(wheel).toHaveCount(0); await expect(mine).toContainText('Red kite'); await expect(mine.getByRole('listitem')).toHaveCount(4)
  // Again right after the last one, and long enough for what the last one left to be over.
  await down(await mid(toys)); await expect(wheel).toBeVisible(); await page.waitForTimeout(400); await to(await mid(inside('Toys'))); await to(await mid(inside('Doll'))); await expect(wheel.locator('.over1')).toHaveText('Doll'); await up(); await expect(mine.getByRole('listitem')).toHaveCount(3)
  await down(await mid(toys)); await expect(wheel).toBeVisible(); await to(await mid(inside('Doll'))); await up(); await expect(mine.getByRole('listitem')).toHaveCount(4)
  // Let go where it was, it stays open. Let go outside, nothing is chosen.
  await down(await mid(toys)); await expect(wheel).toBeVisible(); await up(); await expect(inside('Doll')).toBeVisible(); await page.keyboard.press('Escape'); await expect(wheel).toHaveCount(0)
  await down(await mid(toys)); await expect(wheel).toBeVisible(); const far = (await mid(inside('Toys')))[1] > size.height / 2 ? 2 : size.height - 2; await to([size.width / 2, far]); await expect(wheel.locator('.over1')).toHaveText('Let go to close'); await up(); await expect(wheel).toHaveCount(0); await expect(mine.getByRole('listitem')).toHaveCount(4)
})

/** A plugin with a list and what was answered about each of it, played here. The pictures are drawn boxes. */
async function listed(page: Page, project: string, tag: number | null = null) {
  await open(page); const tv = project === 'tv', press = async (b: Locator) => { if (tv) { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  type Says = Record<string, string>
  const things = [['kite', 'Kites', []], ['red', 'Red kites', ['kite']], ['ball', 'Balls', []]].map(([thing, name, parents]) => ({ thing: thing as string, name: name as string, parents: parents as string[], apart: [] as string[], about: '', rev: 1, away: false, tag: thing === 'kite' ? tag : null })), sent: { name: string; body: Record<string, unknown> }[] = []
  let answers = Array.from({ length: 30 }, (_, n) => ({ scene: 901 + n, at: 10, says: { [n % 3 ? 'kite' : 'red']: 'yes', ...(n === 1 ? { ball: 'no' } : {}) } as Says, revision: 1 })), fail = false
  const receipts = new Map<string, typeof answers>(), is = (a: Says, t: string) => a[t] ?? (t === 'kite' && a.red === 'yes' ? 'yes' : undefined), counts = (t: string) => Object.fromEntries(['yes', 'no'].map(w => [w, answers.filter(a => is(a.says, t) === w).length]))
  const from = { ask: 'things', list: 'things', id: 'thing', name: 'name', ...(tag == null ? {} : { tag: 'tag', link: 'link-thing', new: 'add-thing' }), parents: 'parents', revision: 'rev', counts: 'counts', about: 'about', edit: 'save-thing', away: { ask: 'retire', field: 'away' }, join: { preview: 'preview', ask: 'join', undo: 'undo' }, apart: { ask: 'keep-apart', field: 'apart' } }
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }, { plugin: 'sorter', id: 'things', name: 'Things', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/*/query', route => {
    const { thing, order = 'Last first' } = route.request().postDataJSON().values, sorting = route.request().url().includes('/sort/')
    return route.fulfill({ json: { id: sorting ? 'sort' : 'things', name: sorting ? 'Sort pictures' : 'Things', about: '', by: 'Sorter', shape: 'read', values: { ...(thing ? { thing } : {}), order }, controls: [], main: sorting ? [{ block: 'text', id: 'main.0', text: `Sorting ${thing}` }] : [
      { block: 'list', id: 'main.0', title: 'Things', value: 'thing', from, now: thing ?? null, opens: { name: 'Sort by it', screen: 'sort', value: 'thing' } },
      { block: 'answers', id: 'main.1', ask: { list: 'given', choices: 'names', save: 'change', undo: 'undo' }, key: 'thing', with: thing ? { thing } : {}, at: 'given', says: ['yes', 'no'], waits: !thing, order: { value: 'order', of: ['Last first', 'Odd first'], now: order, order: order === 'Odd first' ? 'odd' : 'last' } }] } })
  })
  await page.route('**/api/v1/scenes/*/frame?**', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360"><rect width="640" height="360" fill="#668"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON(), one = things.find(t => t.thing === b.thing)
    if (name === 'things') return route.fulfill({ json: { things: things.filter(t => b.away || !t.away).map(t => ({ ...t, counts: counts(t.thing) })) } })
    if (name === 'names') return route.fulfill({ json: { groups: [{ name: '', choices: things }] } })
    if (name === 'given') { const all = answers.filter(a => is(a.says, b.thing) === b.says), l = b.order === 'odd' ? [...all].reverse() : all, n = Number(b.after ?? 0); return route.fulfill({ json: { given: l.slice(n, n + b.count), more: n + b.count < l.length ? String(n + b.count) : null } }) }
    if (name === 'preview') return route.fulfill({ json: { moved: 10, disagree: 1 } })
    if (fail) { fail = false; return route.fulfill({ status: 502, json: { error: { code: 'plugin_failed', message: 'The plugin didn’t answer' } } }) }
    sent.push({ name, body: b })
    if (name === 'undo') { answers = receipts.get(b.receipt)!; return route.fulfill({ json: {} }) }
    receipts.set(b.request, answers)
    if (name === 'change') { answers = answers.map(a => (a.scene === b.scene ? { ...a, revision: a.revision + 1, says: Object.fromEntries(Object.entries({ ...a.says, ...b.says }).filter(([k]) => !b.clear?.includes(k))) as Says } : a)); const { says, revision } = answers.find(a => a.scene === b.scene)!; return route.fulfill({ json: { receipt: b.request, rating: { says, revision } } }) }
    if (name === 'add-thing') things.push({ ...things[0], thing: 'more', name: b.name, tag: b.tag }); else if (name === 'save-thing') Object.assign(one!, { name: b.name, about: b.about, rev: one!.rev + 1 }); else if (name === 'keep-apart') { for (const t of things) t.apart = t === one ? b.with : b.with.includes(t.thing) ? [...new Set([...t.apart, one!.thing])] : t.apart.filter(x => x !== one!.thing); one!.rev++ } else if (name === 'retire') Object.assign(one!, { away: b.away, rev: one!.rev + 1 })
    return route.fulfill({ json: { receipt: b.request } })
  })
  const shot = async (n: string) => { await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${n}-${project}.png` }) }
  const given = page.getByRole('region', { name: 'What was answered' }), shots = given.locator('.shot2'), undo = given.getByRole('button', { name: /^Undo/ }), one = page.getByRole('region', { name: 'Kites', exact: true }), about = one.getByLabel('What counts, and what doesn’t'), list = page.getByRole('region', { name: 'Things' }), rows = list.getByRole('link')
  return { press, sent, shot, given, shots, undo, one, about, list, rows, failing: () => (fail = true) }
}
/** Nothing of a picture is cut off: what someone is asked about may be at its edge. */
const whole = (img: Locator) => expect.poll(() => img.evaluate(i => { const a = i.getBoundingClientRect(), b = i.parentElement!.getBoundingClientRect(); return a.height > 20 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1 && a.left >= b.left - 1 && a.right <= b.right + 1 })).toBe(true)
test('a plugin learns, and people say what is in pictures it never saw', async ({ page }, info) => {
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const shot = async (n: string) => { await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${n}-${info.project.name}.png` }) }
  const TOTAL = 4, STATES = ['sample', 'measure', 'label', 'fit', 'check', 'ready'], ask = { list: 'learned', start: 'learn', step: 'on', stop: 'halt', draw: 'draw', next: 'next', answer: 'answer', undo: 'undo', result: 'result' }
  let runs: Record<string, unknown>[] = [], at = 0, said: string[] = [], drawn = 0, short = true, lost = false, wait = true, paused = true; const goes: object[] = [], sent: string[] = [], words = new Set<string>()
  const run = () => ({ run: runs.length, state: STATES[at], done: 3, total: 9, note: at === 2 && wait ? 'waiting' : 'ok' }), round = () => ({ round: 1, run: runs.length, state: drawn < 2 ? 'drawing' : said.length === TOTAL ? 'done' : 'open', done: said.length, total: TOTAL })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'exam', name: 'Learn and exam', offers: [] }] } }) })
  // Alcova goes on with it by itself, so each look finds it further.
  await page.route('**/api/v1/screens/sorter/exam/learn', route => { goes.push(route.request().postDataJSON()); return route.fulfill({ json: { paused } }) })
  await page.route('**/api/v1/screens/sorter/exam/query', route => {
    const { thing } = route.request().postDataJSON().values
    return route.fulfill({ json: { id: 'exam', name: 'Learn and exam', about: '', by: 'Sorter', shape: 'review', values: thing ? { thing } : {}, controls: [{ block: 'pick', id: 'controls.0', title: 'About', value: 'thing', from: { ask: 'things', list: 'things', id: 'thing', name: 'name', about: 'about' }, now: thing ?? null }], main: [{ block: 'exam', id: 'main.0', ask, key: 'thing', with: thing ? { thing } : {}, waits: !thing }] } })
  })
  await page.route('**/api/v1/scenes/*/frame?**', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360"><rect width="640" height="360" fill="#668"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON(), give = (json: object) => route.fulfill({ json })
    if (name === 'things') return give({ things: [{ thing: 'kite', name: 'Kites', about: 'On a string' }] })
    if (name === 'learned') { if (goes.length && at < 5 && !(at === 2 && wait)) at++; else if (drawn) drawn++ }
    if (name === 'learned') return give({ runs: runs.length ? [run()] : [], rounds: drawn ? [round()] : [] })
    if (name === 'learn') { if (short) { short = false; return give({ run: 1, state: 'blocked', done: 0, total: 0, note: 'answers', answers: { yes: 30, no: 4, minimum: 20, short: 'no' } }) } runs = [{}, {}]; at = 0; return give(run()) }
    if (name === 'draw') { drawn++; return give(round()) }
    if (name === 'next') return give({ done: said.length, total: TOTAL, items: [1, 2, 3, 4].slice(said.length, said.length + 3).map(item => ({ item, scene: 900 + item, at: 10 })) })
    if (name === 'answer') {
      if (!words.has(b.request)) { expect(b.item).toBe(said.length + 1); words.add(b.request); said.push(b.answer); sent.push(b.answer) }
      if (lost) { lost = false; return route.fulfill({ status: 502, json: { error: { code: 'plugin_failed', message: 'The plugin didn’t answer' } } }) }
      return give(round())
    }
    if (name === 'undo') { expect(b.done).toBe(said.length); said.pop(); return give(round()) }
    return give({ verdict: 'pass', judged: 24, precision: 0.875, low: 0.7, high: 0.95, recall: 0.1, sure: 312, excluded: 1, bands: [{ band: 'sure', yes: 21, no: 3, unsure: 1 }] })
  })
  const main = page.getByRole('main'), says = page.getByRole('group', { name: 'Answer' }), yes = says.getByRole('button', { name: 'Yes' }), undo = says.getByRole('button', { name: 'Undo' }), where = page.getByRole('region', { name: 'Exam' }).getByRole('status')
  await page.goto('/#/screen/sorter/exam'); await page.reload(); await expect(main.getByText('Choose something above to begin.')).toBeVisible()
  await page.goto(`/#/screen/sorter/exam/${encodeURIComponent('{"thing":"kite"}')}`); await expect(page.getByRole('heading', { name: 'Teach it Kites' })).toBeVisible()
  // Too few answers: it says which are missing.
  await press(page.getByRole('button', { name: 'Start learning' })); await expect(main.getByText('It needs 16 more no.')).toBeVisible(); await shot('exam-short')
  await press(page.getByRole('button', { name: 'Try again' })); const learning = page.getByRole('region', { name: 'Learning' })
  await expect(learning.getByRole('status')).toContainText('Background work is paused'); await expect(learning.getByRole('status')).toContainText('You can close this page'); expect(goes).toEqual([{ run: 2, draw: false }])
  paused = false; await page.reload(); await expect(learning.getByRole('status')).toContainText('busy with other work', { timeout: 15000 }); await expect(learning.locator('[aria-current=step]')).toContainText('more pictures'); await shot('exam-learns')
  // Left and come back to: it goes on from there.
  wait = false; await page.reload(); await expect(page.getByRole('heading', { name: 'Ready for the exam' })).toBeVisible({ timeout: 20000 }); await shot('exam-ready')
  await press(page.getByRole('button', { name: 'Start the exam' })); await expect(where).toHaveText('1 of 4', { timeout: 10000 }); expect(goes.at(-1)).toEqual({ run: 2, draw: true }); await expect(page.getByRole('heading', { name: 'Kites?' })).toBeVisible(); await expect(yes).toBeEnabled(); await expect(undo).toBeDisabled(); await whole(page.getByAltText(/^The scene at/)); await shot('exam-asks')
  await press(yes); await expect(where).toHaveText('2 of 4'); await expect(undo).toBeEnabled(); await press(undo); await expect(where).toHaveText('1 of 4'); await expect(yes).toBeEnabled()
  // An answer whose reply was lost is sent again, and counts once.
  lost = true; await page.waitForTimeout(400); await press(says.getByRole('button', { name: 'No' })); await expect(page.getByRole('alert')).toContainText('Trying again'); await expect(page.getByRole('alert')).toHaveCount(0, { timeout: 10000 })
  for (const n of [2, 3, 4]) { await expect(where).toHaveText(`${n} of 4`); await expect(yes).toBeEnabled(); await page.waitForTimeout(400); if (n === 3) await page.keyboard.press('u'); else await press(yes) }
  const result = page.getByRole('region', { name: 'Result' }); await expect(result.getByRole('heading')).toHaveText('Passed'); await expect(result).toContainText('right in 21 of 24 pictures'); await expect(result).toContainText('between 70% and 95%'); await expect(result).toContainText('sure about 312 of the videos'); expect(sent).toEqual(['yes', 'no', 'yes', 'unsure', 'yes']); await shot('exam-result')
})

test('someone tells two things apart that look alike, without hearing why a picture is there', async ({ page }, info) => {
  await open(page); const press = async (b: Locator) => { if (info.project.name === 'tv') { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  const shot = async (n: string) => { await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${n}-${info.project.name}.png` }) }
  let panel: { run: number; peer: string; done: number; total: number; state: string; signs?: object } | undefined, lost = false; const said: string[] = [], words = new Set<string>()
  const compare = { start: 'compare', next: 'c-next', answer: 'c-answer', undo: 'c-undo', result: 'c-result' }, ask = { list: 'learned', start: 'learn', step: 'on', stop: 'halt', draw: 'draw', next: 'next', answer: 'answer', undo: 'undo', result: 'result', compare }
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'exam', name: 'Learn and exam', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/exam/query', route => route.fulfill({ json: { id: 'exam', name: 'Learn and exam', about: '', by: 'Sorter', shape: 'review', values: { thing: 'kite' }, controls: [{ block: 'pick', id: 'controls.0', title: 'About', value: 'thing', from: { ask: 'things', list: 'things', id: 'thing', name: 'name', about: 'about' }, now: 'kite' }], main: [{ block: 'exam', id: 'main.0', ask, key: 'thing', with: { thing: 'kite' }, waits: false }] } }))
  await page.route('**/api/v1/scenes/*/frame?**', route => route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360"><rect width="640" height="360" fill="#668"/></svg>' }))
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON(), give = (json: object) => route.fulfill({ json }), now = () => (panel = { ...panel!, done: said.length, state: said.length === 3 ? 'done' : 'open' })
    if (name === 'things') return give({ things: [{ thing: 'kite', name: 'Kites', about: '' }] })
    if (name === 'learned') return give({ runs: [{ run: 3, state: 'blocked', done: 0, total: 0, note: 'limit', answers: { yes: 30, no: 30, minimum: 20, short: 'none', apart: [{ class: 'ball', name: 'Balls', pair: true }, { class: 'hat', name: 'Hats', pair: false }] }, ...(panel ? { panel } : {}) }], rounds: [] })
    if (name === 'compare') { expect(b).toMatchObject({ run: 3, peer: 'ball', signs: { target: 'A string', peer: 'It is round' } }); panel = { run: 3, peer: 'ball', done: 0, total: 3, state: 'open', signs: b.signs }; return give(panel) }
    if (name === 'c-next') return give({ done: said.length, total: 3, items: [1, 2, 3].slice(said.length).map(item => ({ item, scene: 900 + item, at: 10 })) })
    if (name === 'c-answer') { if (!words.has(b.request)) { expect(b.item).toBe(said.length + 1); words.add(b.request); said.push(b.answer) } if (lost) { lost = false; return route.fulfill({ status: 502, json: { error: { code: 'plugin_failed', message: 'The plugin didn’t answer' } } }) } return give(now()) }
    if (name === 'c-undo') { expect(b.done).toBe(said.length); said.pop(); return give(now()) }
    return give({ groups: [{ part: 'check', pool: 40, studios: 2, cells: [{ answer: 'target', n: 1 }, { answer: 'peer', n: 1 }] }, { part: 'train', pool: 9, studios: 1, cells: [{ answer: 'both', n: 1 }] }] })
  })
  await page.goto(`/#/screen/sorter/exam/${encodeURIComponent('{"thing":"kite"}')}`); await page.reload()
  const card = page.getByRole('region', { name: 'Look-alikes' }); await expect(card.getByRole('heading')).toHaveText('Kites or Balls?'); await card.getByLabel('How can you see it is Kites?').fill('A string'); await card.getByLabel('How can you see it is Balls?').fill('It is round'); await shot('compare-begin'); await press(card.getByRole('button', { name: 'Compare them' }))
  const main = page.getByRole('region', { name: 'Compare' }), what = main.getByRole('group', { name: 'What is in this picture?' }), where = main.getByRole('status'), undo = main.getByRole('button', { name: /^Undo/ })
  // A second tap on the same spot right after the first doesn't count, so the test goes at a person's pace.
  const say = async (a: string) => { await expect(what.getByRole('button', { name: a })).toBeEnabled(); await page.waitForTimeout(400); await press(what.getByRole('button', { name: a })) }
  await expect(where).toHaveText('1 of 3'); await expect(undo).toBeDisabled(); await whole(page.getByAltText(/^The scene at/)); await expect(what.getByRole('button', { name: 'Kites' })).toContainText('A string'); await expect(what.getByRole('button', { name: 'Balls' })).toContainText('It is round'); await shot('compare'); await say('Kites')
  await expect(where).toHaveText('2 of 3'); await press(undo); await expect(where).toHaveText('1 of 3')
  // By keys, and with a reply that got lost: it still counts once.
  await expect(what.getByRole('button', { name: 'Balls' })).toBeEnabled(); lost = true; await page.waitForTimeout(400); await page.keyboard.press('2'); await expect(main.getByRole('alert')).toContainText('Trying again'); await expect(where).toHaveText('2 of 3', { timeout: 10000 })
  // Left and come back to, it goes on.
  await press(page.getByRole('button', { name: 'Go on later' })); await expect(card).toContainText('1 of 3 pictures'); await press(card.getByRole('button', { name: 'Go on' })); await expect(where).toHaveText('2 of 3')
  for (const n of [2, 3]) { await expect(where).toHaveText(`${n} of 3`); await say('Both') }
  await expect(main).toContainText('Taken at random from its shortlist: 1 Kites, 1 Balls.'); await expect(main).toContainText('It learns nothing from these answers'); expect(said).toEqual(['peer', 'both', 'both']); await shot('compare-done')
})

test('a plugin’s list: look through it, and change one', async ({ page }, info) => {
  const { press, sent, shot, given, shots, one, about, list, rows, failing } = await listed(page, info.project.name)
  await page.goto('/#/screen/sorter/things'); await page.reload()
  // One line in the menu leads to all pages of a plugin, so they are beside each other here.
  await expect(page.getByRole('navigation', { name: 'Pages' }).getByRole('link')).toHaveText(['Sort pictures', 'Things'])
    await expect(rows).toHaveCount(2); await expect(list.getByRole('link', { name: 'Kites, 30 yes, 0 no' })).toBeVisible(); await press(list.getByRole('button', { name: 'Open Kites' })); await expect(rows).toHaveCount(3); await shot('things')
  await page.getByRole('combobox', { name: 'Order' }).selectOption('Fewest yes'); await expect(rows).toHaveText([/^Balls/, /^Red kites/, /^Kites/])
  await page.getByLabel('Find in Things').fill('red'); await expect(rows).toHaveCount(1); await page.getByLabel('Find in Things').fill(''); await press(list.getByRole('link', { name: /^Kites/ }))
  // One of them: its numbers, what it means, and every picture that was said yes to.
  await expect(shots.first()).toBeVisible(); await expect(given.getByRole('group', { name: 'Answers' }).getByRole('button')).toHaveText(['Yes 30', 'No 0'])
  await about.fill('On a string'); failing(); await press(one.getByRole('button', { name: 'Save' })); await expect(page.getByRole('alert')).toContainText('didn’t answer'); await expect(about).toHaveValue('On a string')
  await press(one.getByRole('button', { name: 'Save' })); await expect(one.getByRole('button', { name: 'Save' })).toHaveCount(0); expect(sent.at(-1)).toMatchObject({ name: 'save-thing', body: { thing: 'kite', name: 'Kites', about: 'On a string', rev: 1 } }); await shot('thing')
  await expect(async () => { await shots.last().scrollIntoViewIfNeeded(); expect(await shots.count()).toBe(30) }).toPass()
})

test('one of a plugin’s list is put away and taken back, or joined with another and parted again', async ({ page }, info) => {
  const { press, sent, shot, one, about, rows } = await listed(page, info.project.name)
  await page.goto('/#/screen/sorter/things/' + encodeURIComponent('{"thing":"kite"}')); await page.reload()
  await press(one.getByRole('button', { name: 'Put away' })); await press(one.getByRole('button', { name: 'Take it back' })); await expect(about).toBeVisible()
  await press(one.getByRole('button', { name: 'Join with another…' })); await one.getByLabel('Kites becomes part of').selectOption('Balls'); await expect(one).toContainText('10 answers move to Balls. The two disagree on 1 picture'); await press(one.getByRole('button', { name: 'Join them' }))
  await expect(page.getByRole('region', { name: 'Balls', exact: true })).toBeVisible(); expect(sent.at(-1)).toMatchObject({ name: 'join', body: { from: 'kite', into: 'ball', fromRevision: 3, intoRevision: 1 } }); await press(page.getByRole('status').getByRole('button', { name: 'Undo' })); await expect(one).toBeVisible(); expect(sent.at(-1)!.name).toBe('undo'); await shot('joined')
  // Back leads through what was looked at, and the plugin's other page opens with this one chosen.
  await press(one.getByRole('link', { name: 'Sort by it' })); await expect(page.getByText('Sorting kite')).toBeVisible(); await page.goBack(); await press(page.getByRole('link', { name: 'All of them' })); await expect(rows.first()).toBeVisible()
})
test('two of a plugin’s list are said to be never both, and that is taken back', async ({ page }, info) => {
  const { press, sent, shot, one } = await listed(page, info.project.name)
  await page.goto('/#/screen/sorter/things/' + encodeURIComponent('{"thing":"kite"}')); await page.reload()
  // What is under it isn't offered: a red kite is always a kite.
  const both = one.getByRole('group', { name: 'Can’t be both' }), add = both.getByRole('combobox'); await expect(add.getByRole('option')).toHaveText(['Add one…', 'Balls'])
  await add.selectOption('Balls'); await expect(both.getByRole('listitem')).toHaveText(['Balls']); expect(sent.at(-1)).toMatchObject({ name: 'keep-apart', body: { thing: 'kite', with: ['ball'], rev: 1 } }); await expect(add).toHaveCount(0); await shot('apart')
  // The other says so too, and either can take it back.
  await page.goto('/#/screen/sorter/things/' + encodeURIComponent('{"thing":"ball"}')); const other = page.getByRole('region', { name: 'Balls', exact: true }).getByRole('group', { name: 'Can’t be both' })
  await press(other.getByRole('button', { name: 'Take out Kites' })); await expect(other.getByRole('listitem')).toHaveCount(0); expect(sent.at(-1)!.body).toMatchObject({ thing: 'ball', with: [] })
})
test('one of a plugin’s list that stands for a tag goes by its name, and gives it examples', async ({ page }, info) => {
  await open(page); const tag = (await (await page.request.get('/api/v1/tags')).json()).tags[0] as { id: number; name: string }, kept: unknown[] = []
  const { press, sent, shot, shots } = await listed(page, info.project.name, tag.id)
  await page.route(`**/api/v1/tags/${tag.id}/examples`, route => { kept.push(route.request().postDataJSON()); return route.fulfill({ json: { examples: [], most: 12 } }) })
  await page.goto('/#/screen/sorter/things/' + encodeURIComponent('{"thing":"kite"}')); await page.reload()
  // The name is the tag's to change. The description is the plugin's.
  const one = page.getByRole('region', { name: tag.name, exact: true }); await expect(one.getByRole('link', { name: tag.name })).toHaveAttribute('href', `#/tag/${tag.id}`); await expect(one.getByLabel('Name', { exact: true })).toHaveCount(0)
  await one.getByLabel('What counts, and what doesn’t').fill('On a string'); await press(one.getByRole('button', { name: 'Save' })); await expect.poll(() => sent.at(-1)?.body).toMatchObject({ name: 'Kites', about: 'On a string' }); await shot('linked')
  await press(shots.first()); const dialog = page.getByRole('dialog'); await press(dialog.getByRole('button', { name: `Keep as an example of ${tag.name}` })); await expect(dialog.getByRole('status')).toContainText('Kept as an example'); expect(kept).toEqual([{ scene: 901, seconds: 10, shows: true, note: null }])
})

test('one of the tags is added to a plugin’s list from the list itself', async ({ page }, info) => {
  await open(page); const [kite, other] = ((await (await page.request.get('/api/v1/tags')).json()).tags as { id: number; name: string; parents: number[] }[]).filter(t => !t.parents.length)
  const { press, sent, shot, list } = await listed(page, info.project.name, kite.id)
  await page.goto('/#/screen/sorter/things'); await page.reload(); await expect(list).toBeVisible(); await shot('add')
  await press(page.getByRole('button', { name: 'Add to Things' })); const dialog = page.getByRole('dialog', { name: 'Things' })
  // All tags at once: what is in the list already is behind it.
  await expect(dialog.getByRole('button', { name: 'All tags' })).toHaveAttribute('aria-pressed', 'true'); await dialog.getByLabel('Find a tag or one of the list').fill(other.name); await shot('adding')
  await press(dialog.getByRole('tree', { name: 'Tags' }).getByRole('button', { name: new RegExp(`^${other.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`) }).first())
  await expect(page.getByRole('region', { name: other.name, exact: true })).toBeVisible(); expect(sent.filter(s => s.name === 'add-thing').map(s => s.body)).toMatchObject([{ name: other.name, tag: other.id }])
  await press(page.getByRole('link', { name: 'All of them' })); await expect(list.getByRole('link', { name: new RegExp(`^${other.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}, `) })).toBeVisible()
})

test('what was answered on a plugin’s page is looked at and changed, one or many at once', async ({ page }, info) => {
  const { press, sent, shot, given, shots, undo } = await listed(page, info.project.name)
  await page.goto('/#/screen/sorter/things/' + encodeURIComponent('{"thing":"kite"}')); await page.reload()
  await expect(shots.first()).toBeVisible()
  // A wrong one is changed where it is looked at, and stays in sight with what it is now.
  await press(shots.nth(1)); const dialog = page.getByRole('dialog', { name: 'Answer 2' }), mine = dialog.getByRole('listitem'); await expect(mine).toHaveText([/^Kites yes/, /^Balls no/]); await shot('answer')
  await press(dialog.getByRole('group', { name: 'Is it Kites?' }).getByRole('button', { name: 'No' })); await expect(mine.first()).toContainText('no'); expect(sent.at(-1)).toMatchObject({ name: 'change', body: { thing: 'kite', scene: 902, revision: 1, says: { kite: 'no' } } })
  await press(dialog.getByRole('button', { name: 'Take away Balls' })); await expect(mine).toHaveCount(1); expect(sent.at(-1)!.body).toMatchObject({ says: {}, clear: ['ball'], revision: 2 })
  // Said of what is under it, so there is nothing of its own to take away.
  await press(dialog.getByRole('button', { name: 'Previous' })); await expect(page.getByRole('dialog', { name: 'Answer 1', exact: true })).toContainText('comes from what else you said'); await press(page.getByRole('dialog').getByRole('button', { name: 'Close' }))
  await expect(shots.nth(1)).toContainText('Now no'); await expect(given.getByRole('button', { name: 'No 1' })).toBeVisible()
  // Many at once, which are taken back at once.
  await press(given.getByRole('button', { name: 'Choose several' })); await press(shots.nth(2)); await press(shots.nth(4)); const many = page.getByRole('group', { name: 'What was chosen' }); await expect(many).toContainText('2'); await shot('many')
  // In sight over the pictures, and not behind the bar of a phone.
  const over = await many.evaluate(e => { const r = e.getBoundingClientRect(), t = document.elementFromPoint(r.left + r.width / 2, r.bottom - 12); return r.bottom <= innerHeight && e.contains(t) }); expect(over).toBe(true)
  await press(many.getByRole('button', { name: 'Take away' })); await expect(shots.filter({ hasText: 'Taken away' })).toHaveCount(2); await expect(given.getByRole('button', { name: 'Yes 27' })).toBeVisible(); await press(undo); await expect(shots.filter({ hasText: 'Taken away' })).toHaveCount(0); await expect(given.getByRole('button', { name: 'Yes 29' })).toBeVisible(); await expect(undo).toHaveCount(0)
  await given.getByRole('combobox', { name: 'Order' }).selectOption('Odd first'); await expect(shots.first().locator('img')).toHaveAttribute('src', /scenes\/930\//); await press(given.getByRole('button', { name: 'No 1' })); await expect(shots).toHaveCount(1)
})

test('a plugin’s review page: answer with one tap or a few choices, undo, and nothing is lost when saving fails', async ({ page }, info) => {
  test.slow()
  // Played here, like the page above. The pictures are drawn boxes.
  await open(page); const tv = info.project.name === 'tv', press = async (b: Locator) => { if (tv) { await b.focus(); await page.keyboard.press('Enter') } else await b.click() }
  type In = { request: string; scene: number; at: number; says?: Record<string, string>; receipt?: string; waiting?: { scene: number }[] }
  const saved = new Map<string, In>(), got: { name: string; b: In }[] = []; let down = false
  const page1 = (kind?: string, order = 'First to last') => ({ id: 'sort', name: 'Sort pictures', about: '', by: 'Sorter', shape: 'review', values: { ...(kind ? { kind } : {}), order }, controls: [{ block: 'pick', id: 'controls.0', title: 'Sort by', value: 'kind', from: { ask: 'kinds', list: 'kinds', id: 'id', name: 'name' }, now: kind ?? null }, { block: 'choice', id: 'controls.1', title: 'Order', value: 'order', of: ['First to last', 'Last to first'], now: order }], main: [{ block: 'review', id: 'main.0', next_with: { last: order === 'Last to first' }, ask: { next: 'next', choices: 'choices', save: 'save', skip: 'skip', undo: 'undo' }, key: 'choice', with: kind ? { kind } : {}, waits: !kind }] })
  await page.route('**/api/v1/me', async route => { const r = await route.fetch(); await route.fulfill({ response: r, json: { ...(await r.json()), screens: [{ plugin: 'sorter', id: 'sort', name: 'Sort pictures', offers: [] }] } }) })
  await page.route('**/api/v1/screens/sorter/sort/query', route => route.fulfill({ json: page1(route.request().postDataJSON().values.kind, route.request().postDataJSON().values.order) }))
  await page.route('**/api/v1/scenes/*/frame?*', route => { const n = +/scenes\/(\d+)/.exec(route.request().url())![1]; return n === 903 && /at=10/.test(route.request().url()) ? route.fulfill({ status: 404, json: { error: { code: 'not_found', message: 'No' } } }) : route.fulfill({ contentType: 'image/svg+xml', body: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="hsl(${(n * 47) % 360} 30% 45%)"/><text x="80" y="52" text-anchor="middle" fill="#fff">${n}</text></svg>` }) })
  await page.route('**/api/v1/plugins/sorter/api/*', route => {
    const name = route.request().url().split('/').pop()!, b = route.request().postDataJSON() as In; got.push({ name, b })
    if (name === 'kinds') return route.fulfill({ json: { kinds: [{ id: 'toys', name: 'Toys' }, { id: 'colours', name: 'Colours' }] } })
    if (name === 'choices') return route.fulfill({ json: { groups: ['Red', 'Blue'].map(c => ({ name: c, choices: ['kite', 'ball', 'hat', 'car'].map(t => ({ choice: `${c}-${t}`, name: `${c} ${t}` })) })), sets: [{ name: 'A kite', says: { kite: 'yes' } }, { name: 'No kite', says: { kite: 'no' } }, { name: 'Unsure', says: { kite: 'unsure' } }, { name: 'Red kite and blue ball', says: { 'Red-kite': 'yes', 'Blue-ball': 'yes' } }] } })
    if (name === 'next') { const had = new Set([...[...saved.values()].map(s => s.scene), ...b.waiting!.map(w => w.scene)]); return route.fulfill({ json: { items: Array.from({ length: 8 }, (_, i) => 901 + i).filter(s => !had.has(s)).sort((x, y) => ((b as { last?: boolean }).last ? y - x : x - y)).slice(0, 6).map(scene => ({ views: [{ scene, at: 10 }, { scene, at: 20 }] })) } }) }
    if (down) return route.fulfill({ status: 502, json: { error: { code: 'plugin_failed', message: 'The plugin didn’t answer' } } })
    if (name === 'undo') saved.delete(b.receipt!); else saved.set(b.request, b)
    return route.fulfill({ json: name === 'undo' ? {} : { receipt: b.request } })
  })
  await page.goto('/#/screen/sorter/sort'); await page.reload()
  await expect(page.getByText('Choose something above to begin.')).toBeVisible()
  await page.getByLabel('Sort by').selectOption({ label: 'Toys' }); await expect(page).toHaveURL(/toys/)
  const at = (n: number) => expect(page.locator('.look > .pic.ready img')).toHaveAttribute('src', new RegExp(`scenes/${n}/frame.*exact=true`)), answer = page.getByRole('group', { name: 'Answer', exact: true }), save = answer.getByRole('button', { name: /^Save/ }), undo = answer.getByRole('button', { name: 'Undo' })
  await at(901); await expect(save).toBeDisabled(); await noSideScroll(page)
  expect(got.filter(g => g.name === 'choices')).toHaveLength(1)
  // Another order drops what waited, and going back brings the first again.
  await page.getByLabel('Order').selectOption('Last to first'); await at(908); await page.getByLabel('Order').selectOption('First to last'); await at(901)
  // One tap answers and goes on.
  await page.waitForTimeout(400); await press(page.getByRole('button', { name: /^No kite/ })); await at(902); await expect.poll(() => [...saved.values()].map(s => [s.scene, s.at, s.says])).toEqual([[901, 10, { kite: 'no' }]])
  // Choices of two groups go together, and changing the group keeps the first. Another picture of the scene is what is judged.
  await press(page.getByRole('button', { name: 'Red kite', exact: true })); await press(page.getByRole('group', { name: 'Kinds of choices' }).getByRole('button', { name: /^Blue/ })); await press(page.getByRole('button', { name: 'Blue ball', exact: true })); await press(page.getByRole('button', { name: 'Blue hat', exact: true }))
  const mine = page.getByRole('list', { name: 'Your answer so far' }); await expect(mine.getByRole('listitem')).toHaveCount(3)
  await press(mine.getByRole('button', { name: 'Blue ball: Yes. Change' })); await press(mine.getByRole('button', { name: 'Take out Blue hat' })); await press(page.getByRole('button', { name: 'At 0:20' })); await at(902)
  await noSideScroll(page); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/review-${info.project.name}.png` })
  // The picture stays in sight while choosing, and the bar never lies over the last choice.
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight)); const [low, bar] = await Promise.all([page.getByRole('button', { name: 'Keep for the next ones' }).boundingBox(), answer.boundingBox()]); expect(low!.y + low!.height).toBeLessThanOrEqual(bar!.y + 1); if (page.viewportSize()!.width < 760) { await expect(page.locator('.look > .pic')).toBeInViewport({ ratio: .75 }); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/review-low-${info.project.name}.png` }) }
  await press(save)
  await expect.poll(() => [...saved.values()].at(-1)).toMatchObject({ scene: 902, at: 20, says: { 'Red-kite': 'yes', 'Blue-ball': 'no' } })
  // A picture that can't be shown can't be judged. Another one of the scene can.
  await expect(page.getByText('This picture can’t be shown.', { exact: false })).toBeVisible(); await expect(page.getByRole('button', { name: /^A kite/ })).toBeDisabled()
  await press(page.getByRole('button', { name: 'At 0:20' })); await at(903)
  // Undo brings back the picture with what was said.
  await press(undo); await at(902); await expect(mine.getByRole('listitem')).toHaveCount(2); expect([...saved.values()].map(s => s.scene)).toEqual([901]); await press(save); await expect.poll(() => saved.size).toBe(2)
  await press(answer.getByRole('button', { name: 'Skip' })); await at(904); expect(got.at(-1)!.name).toMatch(/skip|next/)
  // While saving fails one can go on. After a reload it is sent again, once.
  await expect.poll(() => saved.size).toBe(3); down = true; await page.waitForTimeout(400); await press(page.getByRole('button', { name: /^A kite/ })); await at(905); await expect(page.getByText('One answer isn’t saved yet.', { exact: false })).toBeVisible(); await expect(undo).toBeDisabled()
  const word = got.filter(g => g.name === 'save').at(-1)!.b.request; await page.reload(); await at(905); down = false; await press(page.getByRole('button', { name: 'Try again' }))
  await expect.poll(() => saved.get(word)?.scene).toBe(904); await expect(page.getByText('saved yet', { exact: false })).toHaveCount(0)
  // Kept choices are there for the next picture.
  await press(page.getByRole('button', { name: 'Red ball', exact: true })); await press(page.getByRole('button', { name: 'Keep for the next ones' })); await press(save); await at(906); await expect(mine.getByRole('listitem')).toHaveCount(1)
  if (!tv && page.viewportSize()!.width >= 1080) { await page.getByRole('heading', { name: 'Sort pictures' }).click(); await page.keyboard.press('s'); await at(907) } else { await press(answer.getByRole('button', { name: 'Skip' })); await at(907) }
  await press(save); await at(908); await press(save); await expect(page.getByText('Nothing more to look at for now.')).toBeVisible()
})

test('a picture from a scene becomes an example of a tag, and is changed, taken away and put back', async ({ page }) => {
  await open(page); 
  // All clients share the library, and each has a tag of its own here.
  const all = (await (await page.request.get('/api/v1/tags')).json()).tags.map((t: { name: string }) => t.name).sort() as string[], name = all[test.info().config.projects.findIndex(p => p.name === test.info().project.name) % all.length]
  await page.goto('/#/scene/4'); await page.getByRole('tab', { name: 'Moments' }).click()
  await page.getByRole('button', { name: 'Example of a tag' }).click()
  const box = page.getByRole('dialog', { name: 'Add an example' }), img = box.locator('.shot1 img')
  await expect(img).toBeVisible(); expect((await img.boundingBox())!.height).toBeGreaterThan(150); await box.getByRole('button', { name: '1 second on' }).click(); await expect(img).toHaveAttribute('src', /at=1(\.\d)?&/); await noSideScroll(page)
  await box.getByRole('button', { name: 'Save' }).click(); await expect(box.getByRole('alert')).toHaveText('Choose a tag first')
  // The scene's own are there to press, and typing finds any.
  await expect(box.locator('.from button').first()).toBeVisible(); await box.getByLabel('Another tag').fill(name); await box.locator('.sug button').first().click(); await expect(box.getByRole('alert')).toBeHidden()
  await expect(box.locator('.ec')).toHaveText(name)
  await box.getByRole('button', { name: 'Only looks like it' }).click(); await box.getByLabel('Note').fill('A lake')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/example-add-${test.info().project.name}.png` })
  await box.getByRole('button', { name: 'Save' }).click(); await expect(box).toBeHidden()
  await page.getByRole('status').getByRole('link', { name, exact: true }).click()

  const part = page.getByRole('region', { name: 'Examples' }), one = part.locator('.exone'), look = page.getByRole('dialog', { name: 'Example' })
  await expect(part.getByRole('heading', { name: 'Only looks like it' })).toBeVisible(); await expect(one).toHaveCount(1); await expect(one).toContainText('A lake')
  // A picture of one's own comes beside it.
  await part.locator('input[type=file]').setInputFiles({ name: 'own.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64') })
  await expect(part.getByRole('heading', { name: 'Shows it' })).toBeVisible(); await expect(one).toHaveCount(2)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/example-tag-${test.info().project.name}.png` })
  await one.filter({ hasText: 'A lake' }).click(); await expect.poll(() => look.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(100); await expect(look.getByRole('link', { name: 'Go to the scene' })).toHaveAttribute('href', /#\/scene\/4\/\d+$/); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/example-look-${test.info().project.name}.png` })
  await look.getByLabel('Note').fill('By the sea'); await look.getByRole('button', { name: 'It does show it' }).click(); await expect(look).toBeHidden()
  await expect(part.getByRole('heading', { name: 'Only looks like it' })).toBeHidden(); await expect(one.filter({ hasText: 'By the sea' })).toBeVisible()
  await one.filter({ hasText: 'By the sea' }).click(); await look.getByRole('button', { name: 'Remove' }).click(); await expect(one).toHaveCount(1)
  await part.getByRole('button', { name: 'Undo' }).click(); await expect(one).toHaveCount(2)
  // As it was, for the tests after this.
  for (let n = 1; n >= 0; n--) { await one.first().click(); await look.getByRole('button', { name: 'Remove' }).click(); await expect(one).toHaveCount(n) }
})

test('the cover in the player is as sharp as the window is wide', async ({ page }) => {
  const scene = await page.request.get('/api/v1/scenes/1').then(r => r.json()); expect(scene.cover).toBeTruthy()
  const asked: string[] = []; page.on('request', r => { if (r.url().includes(`/pictures/${scene.cover}?`)) asked.push(new URL(r.url()).searchParams.get('w')!) })
  await page.goto('/#/scene/1'); await expect.poll(() => asked.length).toBeGreaterThan(0)
  const want = await page.evaluate(() => (innerWidth * devicePixelRatio > 1200 ? '2560' : '960'))
  await expect.poll(() => asked).toContain(want)
})

test('a small photo is made sharper, wipes in, and goes back and forth', async ({ page }) => {
  test.slow()
  // The made-up library has no plugin, so what the server says about sharper pictures is played here.
  const people = (await page.request.get('/api/v1/performers').then(r => r.json())).items as { id: number; picture: string | null }[]
  const real = await page.request.get('/api/v1/performers/1').then(r => r.json()), other = people.find(p => p.picture && p.picture !== real.picture)!.picture!, src = `/api/v1/pictures/${other}`
  let state = 'small', done = false, changed = false, wrongly = false; const sent: string[] = []
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [{ kind: 'better-picture', plugin: 'sharp', name: 'Sharp' }] } }) })
  await page.route(/\/better-pictures\/performer\/1$/, route => { if (state === 'making' && done) state = wrongly ? 'failed' : 'kept'; const both = state === 'kept' || state === 'ready'; return route.fulfill({ json: { state, waits: state === 'making' ? 'The computer that makes it is setting up the plugin' : null, note: null, src: both ? src : null, original: both ? real.picture : null, changed: both && changed } }) })
  await page.route(/\/better-pictures\/performer$/, route => { state = 'making'; done = false; if (wrongly) setTimeout(() => (done = true), 2500); sent.push(JSON.stringify(route.request().postDataJSON())); return route.fulfill({ json: { queued: 1 } }) })
  await page.route(/\/better-pictures\/performer\/answer$/, route => { state = 'kept'; sent.push(JSON.stringify(route.request().postDataJSON())); return route.fulfill({ json: { run: 1, kept: 1 } }) })
  await page.route(/\/better-pictures\/performer\/1\/original$/, route => { state = 'ready'; sent.push('original'); return route.fulfill({ json: { run: 2, kept: 0 } }) })
  await page.goto('/#/performer/1')
  const edit = page.getByRole('button', { name: 'Edit', exact: true }), box = page.getByRole('dialog', { name: 'Edit performer' })
  await expect(edit).toBeVisible(); await expect(page.getByRole('button', { name: 'Improve photo' })).toHaveCount(0)
  await edit.click(); if (process.env.SHOT) { await expect(box.getByRole('button', { name: 'Improve photo' })).toBeVisible(); await page.screenshot({ path: `${process.env.SHOT}/sharper-edit-${test.info().project.name}.png` }) }
  await box.getByRole('button', { name: 'Improve photo' }).click(); await expect(box).toHaveCount(0)
  await page.mouse.move(2, 2) // The line follows a mouse that rests where the photo comes.
  await expect(page.getByText('is setting up the plugin')).toBeVisible(); await expect(page.getByRole('button', { name: 'Stop', exact: true })).toBeVisible()
  // It comes by itself and is in use: nothing has to be answered.
  done = true
  const line = page.getByRole('slider', { name: /^Compare/ })
  await expect(line).toHaveAttribute('aria-valuetext', 'Sharper', { timeout: 15_000 }); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-one-${test.info().project.name}.png` })
  await line.focus(); await page.keyboard.press('Enter'); await expect(line).toHaveAttribute('aria-valuetext', 'Original')
  await page.keyboard.press('ArrowLeft'); await expect(line).toHaveAttribute('aria-valuenow', '95'); await page.keyboard.press(' '); await expect(line).toHaveAttribute('aria-valuenow', '0')
  await page.getByRole('button', { name: 'Back to the original' }).click(); await expect(line).toHaveAttribute('aria-valuetext', 'Original')
  await page.getByRole('button', { name: 'Use the sharper one' }).click(); await expect(line).toHaveAttribute('aria-valuetext', 'Sharper')
  await page.getByRole('button', { name: 'Close', exact: true }).click(); await expect(line).toHaveCount(0)
  // Later it is found in the Edit window, and nothing about it is on the page.
  await page.goto('/#/performers'); await page.goto('/#/performer/1'); await expect(edit).toBeVisible(); await expect(line).toHaveCount(0); await expect(page.getByRole('button', { name: 'Back to the original' })).toHaveCount(0)
  await edit.click(); await expect(box.getByRole('button', { name: 'Back to the original photo' })).toBeVisible(); await expect(box.getByRole('button', { name: 'Make it again' })).toHaveCount(0)
  // What was made is still there to look at, without going back to the original.
  await box.getByRole('button', { name: 'Compare', exact: true }).click(); await expect(box).toHaveCount(0); await expect(line).toBeInViewport(); await expect(line).toHaveAttribute('aria-valuetext', 'Sharper')
  await line.focus(); await page.keyboard.press('Enter'); await expect(line).toHaveAttribute('aria-valuetext', 'Original'); await page.getByRole('button', { name: 'Close', exact: true }).click(); await edit.click()
  await box.getByRole('button', { name: 'Back to the original photo' }).click(); await box.getByRole('button', { name: 'Use the sharper photo' }).click(); await expect(box.getByRole('button', { name: 'Back to the original photo' })).toBeVisible()
  // Other settings since: it can be made again. If that goes wrong it says so, on the page where one waited for it.
  changed = wrongly = true; await page.goto('/#/performers'); await page.goto('/#/performer/1'); await edit.click()
  await box.getByRole('button', { name: 'Make it again' }).click(); await expect(box).toHaveCount(0); await expect(page.getByText('It couldn’t be made sharper')).toBeVisible({ timeout: 15_000 })
  expect(sent).toEqual(['{"ids":[1],"again":true}', 'original', '{"keep":[1]}', 'original', '{"keep":[1]}', '{"ids":[1],"again":true}'])
})

test('many small photos are made sharper, come in one by one, and each can go back', async ({ page, hasTouch }) => {
  test.slow()
  const people = ((await page.request.get('/api/v1/performers').then(r => r.json())).items as { id: number; name: string; picture: string | null }[]).filter(p => p.picture).slice(0, 4) as { id: number; name: string; picture: string }[]
  expect(people.length).toBeGreaterThan(2)
  // One was made some other day. The rest is asked for here, and one more is there each time the page asks.
  const all = people.map((p, i) => ({ id: p.id, name: p.name, picture: p.picture, src: `/api/v1/pictures/${people[(i + 1) % people.length].picture}`, width: 900, height: 1200, used: true })), sent: string[] = []
  let there = 1, asked = false
  await page.route('**/api/v1/better-pictures', route => { if (asked && there < all.length) there++; return route.fulfill({ json: { by: 'Sharp', unknown: 0, waits: null, performers: { small: asked ? 0 : all.length - 1, making: asked ? all.length - there : 0, made: there }, scenes: { small: 0, making: 0, made: 0 } } }) })
  await page.route(/\/better-pictures\/(performer|scene)(\?.*|\/answer|\/\d+\/original)?$/, route => {
    const r = route.request(), u = new URL(r.url())
    if (u.pathname.endsWith('/original')) { sent.push(u.pathname.split('/').at(-2)!); return route.fulfill({ json: { run: 5, kept: 0 } }) }
    if (u.pathname.endsWith('/answer')) { sent.push(JSON.stringify(r.postDataJSON())); return route.fulfill({ json: { run: 6, kept: 1 } }) }
    if (r.method() === 'POST') { asked = true; return route.fulfill({ json: { queued: all.length - 1 } }) }
    const items = u.pathname.endsWith('performer') ? all.slice(0, there).reverse() : []
    return route.fulfill({ json: { items, total: items.length } })
  })
  await page.goto('/#/results/sharper')
  const cards = page.locator('.shrev article'); await expect(cards).toHaveCount(1)
  await page.getByRole('button', { name: /^Improve (it|them)$/ }).click()
  await expect(page.getByText(/^Making \d photos? sharper$/)).toBeVisible()
  // The newest is first, wipes in, and then shows the sharper one.
  await expect(cards).toHaveCount(all.length, { timeout: 20_000 }); await expect(cards.first().getByRole('link')).toHaveText(all.at(-1)!.name)
  const first = cards.first().getByRole('slider'); await expect(first).toHaveAttribute('aria-valuetext', 'Sharper', { timeout: 15_000 }); await noSideScroll(page)
  await expect(page.getByText(/^Making/)).toHaveCount(0)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-many-${test.info().project.name}.png` })
  // A tap changes from one to the other. With a mouse the line follows it, and goes when it leaves.
  if (hasTouch) { await first.tap(); await expect(first).toHaveAttribute('aria-valuetext', 'Original'); await first.tap() }
  else { const b = (await first.boundingBox())!; await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2); await expect.poll(async () => +(await first.getAttribute('aria-valuenow'))!).toBeGreaterThan(40); await page.mouse.move(2, 2) }
  await expect(first).toHaveAttribute('aria-valuetext', 'Sharper')
  const name = all.at(-1)!.name, id = all.at(-1)!.id
  await page.getByRole('button', { name: `Back to the original: ${name}` }).click(); await expect(first).toHaveAttribute('aria-valuetext', 'Original')
  await page.getByRole('button', { name: `Use the sharper one: ${name}` }).click(); await expect(first).toHaveAttribute('aria-valuetext', 'Sharper')
  expect(sent).toEqual([String(id), `{"keep":[${id}]}`])
  await page.getByRole('tab', { name: 'Covers' }).click(); await expect(page.getByText('Nothing made sharper yet')).toBeVisible(); await expect(page.getByText('No small covers')).toHaveCount(0)
})

test('covers are made sharper on a scene and for a selection, whatever their size', async ({ page }) => {
  test.slow() // Three pages and four windows, one after the other.
  const sharp = { kind: 'better-picture', plugin: 'sharp', name: 'Sharp' }, asked: Record<string, unknown>[] = []
  let state = 'fine'
  await page.route('**/api/v1/me', async route => { if (route.request().method() !== 'GET') return route.continue(); const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, made_by: [sharp] } }) })
  const scene = await page.request.get('/api/v1/scenes/1').then(r => r.json()), other = (await page.request.get('/api/v1/performers/1').then(r => r.json())).picture as string
  await page.route(/\/better-pictures\/scene\/1$/, route => route.fulfill({ json: { state, waits: null, note: null, src: state === 'kept' ? `/api/v1/pictures/${other}` : null, original: state === 'kept' ? scene.cover : null, changed: false } }))
  // Once it is made, the scene has the other cover.
  await page.route(/\/api\/v1\/scenes\/1$/, async route => { const r = await route.fetch(), j = await r.json(); await route.fulfill({ response: r, json: { ...j, cover: state === 'kept' ? other : j.cover } }) })
  let made = false, old = true
  await page.route(/\/better-pictures\/(scene|performer)$/, route => { const b = route.request().postDataJSON(); asked.push(b); if (b.again && b.ids) { state = 'making'; setTimeout(() => (state = 'kept'), 1200) } return route.fulfill({ json: { queued: made ? (b.changed ? 1 : 0) : b.small ? 1 : 2, small: 1, before: made ? 2 : 0, changed: made && old ? 1 : 0, without: 0 } }) })
  await page.goto('/#/scene/1')
  await page.getByRole('button', { name: 'Edit', exact: true }).first().click(); await expect(page.getByRole('button', { name: 'Improve cover' })).toBeVisible(); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-row-${test.info().project.name}.png` })
  await page.getByRole('button', { name: 'Improve cover' }).click()
  const cover = page.getByRole('slider', { name: /^Compare the cover/ }); await cover.scrollIntoViewIfNeeded() // It wipes in once it is seen.
  await expect(cover).toHaveAttribute('aria-valuetext', 'Sharper', { timeout: 15_000 }); await expect(page.getByRole('button', { name: 'Back to the original' })).toBeVisible(); await noSideScroll(page)
  await expect(page.locator('video').first(), 'the player has the new cover too').toHaveAttribute('poster', new RegExp(other))
  // The page opened again, the two can still be compared, from the Edit window.
  await page.reload(); await expect(page.getByRole('button', { name: 'Edit', exact: true })).toBeVisible(); await expect(cover).toHaveCount(0); await page.getByRole('button', { name: 'Edit', exact: true }).click()
  await page.getByRole('dialog', { name: 'Edit scene' }).getByRole('button', { name: 'Compare', exact: true }).click(); await expect(cover).toBeInViewport(); await expect(cover).toHaveAttribute('aria-valuetext', 'Sharper')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-scene-${test.info().project.name}.png` })
  expect(asked.pop()).toEqual({ ids: [1], again: true })
  for (const [at, what] of [['scenes', 'covers'], ['performers', 'photos']]) {
    await page.goto(`/#/${at}`); await page.getByRole('button', { name: 'Select several' }).click()
    const cards = page.locator(at === 'scenes' ? '.grid .card' : '.people .person'); await cards.nth(0).click(); await cards.nth(1).click()
    if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-bar-${at}-${test.info().project.name}.png` })
    await page.locator('#bulk').getByRole('button', { name: `Improve ${what}` }).click()
    const box = page.getByRole('dialog', { name: `Improve ${what}` }); await expect(box.getByText(`Make 2 ${what} sharper`)).toBeVisible()
    await box.getByRole('checkbox', { name: 'smaller than 700 pixels' }).check(); expect((await box.boundingBox())!.height, 'no taller than what it says').toBeLessThan(420); await expect(box.getByText(`Make 1 of 2 ${what} sharper`)).toBeVisible(); await noSideScroll(page)
    if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/sharper-ask-${at}-${test.info().project.name}.png` })
    await box.getByRole('button', { name: 'Start' }).click()
    await expect(page.getByRole('status').filter({ hasText: 'being made sharper' }).getByRole('link', { name: 'See them come in' })).toBeVisible()
    const last = asked.pop()!; expect((last.ids as number[]).length).toBe(2); expect(last).toMatchObject({ small: true, changed: false }); expect(last.count).toBeUndefined()
  }
  // Those made before are passed over, but for the ones the plugin would make otherwise now.
  made = true
  const again = async () => {
    await page.goto('/#/scenes'); await expect(page.getByRole('heading', { name: /^Scenes/, level: 1 })).toBeVisible(); await page.goto('/#/performers'); await expect(page.getByRole('heading', { name: /^Performers/, level: 1 })).toBeVisible(); await page.getByRole('button', { name: 'Select several' }).click()
    await page.locator('.people .person').nth(0).click(); await page.locator('.people .person').nth(1).click()
    await page.locator('#bulk').getByRole('button', { name: 'Improve photos' }).click()
  }
  await again()
  const box = page.getByRole('dialog', { name: 'Improve photos' }); await expect(box.getByText('Make 1 of 2 photos sharper')).toBeVisible()
  await expect(box.getByRole('checkbox', { name: 'the plugin changed since' })).toBeChecked(); await noSideScroll(page)
  await box.getByRole('button', { name: 'Start' }).click(); await expect(box).toHaveCount(0); expect(asked.pop()).toMatchObject({ changed: true })
  old = false; await again(); await expect(box.getByText('They are sharper already')).toBeVisible(); await expect(box.getByRole('checkbox')).toHaveCount(0); await expect(box.getByRole('button', { name: 'Start' })).toBeDisabled()
})

/** Signs in as a device of its own: a mood belongs to the sign-in, and all clients here share one otherwise. */
async function ownDevice(page: Page, baseURL: string) {
  await page.context().clearCookies()
  expect((await page.request.post('/api/v1/sessions', { headers: { origin: baseURL }, data: { name: 'Robin', password: 'made-up password' } })).ok()).toBe(true)
}
const mine = (info: { project: { name: string }; retry: number; repeatEachIndex: number }, what: string) => `${what} ${info.project.name} ${info.retry} ${info.repeatEachIndex}`

test('a mood is made, used everywhere on this device, and left again', async ({ page, baseURL }, info) => {
  test.slow(); await ownDevice(page, baseURL!)
  const headers = { origin: baseURL! }, name = mine(info, 'Calm'), count = async (data: unknown, more = {}) => ((await (await page.request.post('/api/v1/scenes/query', { headers: { ...headers, ...more }, data })).json()) as { total: number }).total
  const tags = ((await (await page.request.get('/api/v1/tags')).json()) as { tags: { id: number; name: string; scenes: number }[] }).tags.filter(t => t.scenes > 5 && t.scenes < 60), [never, only] = tags
  await open(page); const everything = (await total(page).textContent())!
  // Two presses from any page: here to make the first one, or to see those there are.
  const button = page.locator('#bar .moodb'), menu = page.locator('#moods')
  await button.click(); await expect(menu).toBeVisible(); await expect(menu).toBeInViewport({ ratio: 1 }); await noSideScroll(page); await page.keyboard.press('Escape'); await expect(menu).toBeHidden()
  await page.goto('/#/moods/new'); await expect(page.getByRole('heading', { name: 'New mood' })).toBeVisible()
  const save = page.getByRole('button', { name: 'Save and use' }); await expect(save).toBeDisabled()
  await page.getByLabel('Name of the mood').fill(name); const icons = page.getByRole('group', { name: 'Icon' }); await icons.getByRole('button', { name: 'Leaf' }).click(); await expect(icons.locator('[aria-pressed=true]')).toHaveAccessibleName('Leaf')
  const list = (l: string) => page.getByLabel(`${l}: find a tag, performer or studio`)
  await list('Never').fill(never.name); await page.locator('.mlist .sug button').filter({ hasText: 'Tag' }).filter({ hasText: never.name }).first().click()
  await expect(page.getByRole('list', { name: 'Never' })).toContainText(never.name)
  const left = page.locator('.left'); await expect(left).toHaveText(/^Leaves \d+ scenes$/); const n = (await left.textContent())!.match(/\d+/)![0]; expect(+n).toBeLessThan(+everything)
  await noSideScroll(page); await save.click()
  // Every list follows, and the button says which mood it is.
  await expect(page).toHaveURL(/#\/scenes$/); await expect(total(page)).toHaveText(n); await expect(button).toHaveAccessibleName(new RegExp(`Mood: ${name}$`)); await expect(button.locator('use')).toHaveAttribute('href', '#i-mood-leaf')
  expect(await count({})).toBe(+n); expect(await count({}, { 'alcova-mood': 'none' })).toBe(+everything)
  expect(await count({ filter: { field: 'tags', op: 'any', value: [never.id] } })).toBe(0)
  // A scene outside it, by its address.
  const out = ((await (await page.request.post('/api/v1/scenes/query', { headers: { ...headers, 'alcova-mood': 'none' }, data: { filter: { field: 'tags', op: 'any', value: [never.id] }, limit: 1 } })).json()) as { items: { id: number }[] }).items[0].id
  await page.goto('/#/scene/' + out); await expect(page.getByText('Not in this mood')).toBeVisible(); await expect(page.locator('.player')).toHaveCount(0)
  await page.getByRole('button', { name: 'Show anyway' }).click(); await expect(page.locator('.scene h1')).toBeVisible(); await expect(page.getByText('Not in this mood')).toHaveCount(0)
  // Without the mood it is there at once.
  await page.goto('/#/scenes'); await page.goto('/#/scene/' + out); await expect(page.getByText('Not in this mood')).toBeVisible()
  if (await button.isVisible()) { await button.click(); await menu.getByRole('button', { name: 'No mood' }).click(); await expect(page.locator('.scene h1')).toBeVisible(); await button.click(); await menu.getByRole('button', { name, exact: true }).click(); await expect(button).toHaveAccessibleName(new RegExp(`Mood: ${name}$`)) }
  // Looking after the library is about all of it, and says so.
  await page.goto('/#/health'); await expect(page.getByText('This page shows the whole library, whatever mood is on.')).toBeVisible()
  // Changing it finds what it leaves out itself.
  await page.goto('/#/moods'); const row = page.locator('.set1').filter({ has: page.getByRole('heading', { name, exact: true }) }); await expect(row).toContainText('in use')
  await row.getByRole('link', { name: 'Change ' + name }).click(); await page.getByRole('button', { name: 'Remove ' + never.name }).click(); await expect(left).toHaveText('Choose something for Only or Never')
  await list('Only').fill(never.name); await page.locator('.mlist .sug button').filter({ hasText: 'Tag' }).filter({ hasText: never.name }).first().click(); await expect(left).toHaveText(/^Leaves [1-9]/); await list('Only').fill(only.name)
  await page.locator('.mlist .sug button').filter({ hasText: 'Tag' }).filter({ hasText: only.name }).first().click(); await expect(page.getByRole('list', { name: 'Only' }).locator('li')).toHaveCount(2)
  await page.getByRole('button', { name: 'Save', exact: true }).click(); await expect(page).toHaveURL(/#\/settings\/moods$/); await expect(row).toContainText('in use')
  await page.goto('/#/scenes'); await expect(total(page)).not.toHaveText(n); await expect(total(page)).not.toHaveText(everything)
  // Left again with two presses. The button then says Mood, or shows a profile if another test made one meanwhile.
  await button.click(); await menu.getByRole('button', { name: 'No mood' }).click(); await expect(menu).toBeHidden(); await expect(total(page)).toHaveText(everything); await expect(button).not.toHaveAccessibleName(/Mood: /); await expect(button).not.toHaveClass(/\bon\b/); await expect(button.locator('use')).not.toHaveAttribute('href', '#i-mood-leaf')
  await page.goto('/#/moods'); await row.getByRole('button', { name: 'Remove ' + name }).click(); await row.getByRole('button', { name: 'Remove this mood' }).click(); await expect(row).toHaveCount(0)
})

test('a profile is made, has only what is within its limit, and is left again', async ({ page, baseURL }, info) => {
  test.slow(); await ownDevice(page, baseURL!)
  const headers = { origin: baseURL! }, name = mine(info, 'Den'), rows = page.locator('#s-switch .set1'), row = rows.filter({ has: page.getByRole('heading', { name, exact: true }) })
  const tags = ((await (await page.request.get('/api/v1/tags')).json()) as { tags: { id: number; name: string; scenes: number }[] }).tags.filter(t => t.scenes > 5 && t.scenes < 60), [never] = tags
  const out = ((await (await page.request.post('/api/v1/scenes/query', { headers, data: { filter: { field: 'tags', op: 'any', value: [never.id] }, limit: 1 } })).json()) as { items: { id: number }[] }).items[0].id
  await open(page); const everything = (await total(page).textContent())!
  await page.goto('/#/settings/profiles'); const first = (await rows.first().locator('h3').textContent())!; await expect(rows.first()).toContainText('This device is in it'); await expect(rows.first().getByRole('button')).toHaveCount(0); await noSideScroll(page)
  await page.getByRole('link', { name: 'Make a profile' }).click()
  await page.getByLabel('Name of the profile').fill(name); await page.getByRole('group', { name: 'Icon' }).getByRole('button', { name: 'Sofa' }).click(); await expect(page.locator('.left')).toHaveText('No limit: everything you see is in it')
  await page.getByLabel('Never: find a tag, performer or studio').fill(never.name); await page.locator('.mlist .sug button').filter({ hasText: 'Tag' }).filter({ hasText: never.name }).first().click()
  const left = page.locator('.left'); await expect(left).toHaveText(/^Leaves \d+ scenes$/); const n = (await left.textContent())!.match(/\d+/)![0]; expect(+n).toBeLessThan(+everything); await noSideScroll(page)
  // The filters can say more, and come back here.
  await page.getByRole('button', { name: 'Open the filters' }).click(); await expect(page.getByRole('region', { name: 'Changing a profile' })).toContainText(name)
  if (page.viewportSize()!.width < 1080) { await expect(page.locator('#side h2')).toBeInViewport(); await closeFilters(page) }
  await page.getByRole('button', { name: 'Use this filter' }).click()
  await expect(page.getByLabel('Name of the profile')).toHaveValue(name); await expect(left).toHaveText(`Leaves ${n} scenes`)
  await page.getByRole('button', { name: 'Save', exact: true }).click(); await expect(row).toContainText(`${n} scenes`)
  // In it, the rest isn't there, and nothing says so.
  // From the bar, where the button shows its icon and the list its name. With a mood on, the button says that.
  const button = page.locator('#bar .moodb'), choices = page.locator('#moods'), who = choices.locator('.profs button')
  await button.click(); await expect(who.filter({ hasText: first })).toHaveAttribute('aria-pressed', 'true'); await expect(choices).toBeInViewport({ ratio: 1 }); await expect(choices.getByRole('link', { name: 'Change profiles' })).toBeVisible(); await noSideScroll(page)
  await who.filter({ hasText: name }).click(); await expect(total(page)).toHaveText(n); await expect(button).toHaveAccessibleName('Profile: ' + name); await expect(button.locator('use')).toHaveAttribute('href', '#i-mood-sofa'); await expect(button).toHaveText('')
  await button.click(); await expect(who.filter({ hasText: name })).toHaveAttribute('aria-pressed', 'true'); await expect(choices.getByRole('link', { name: 'Change profiles' })).toBeVisible(); await page.keyboard.press('Escape')
  expect((await page.request.get('/api/v1/scenes/' + out)).status()).toBe(404)
  await page.goto('/#/settings/profiles'); await expect(row).toContainText('This device is in it'); await expect(row).not.toContainText('scenes'); await expect(page.getByRole('link', { name: 'Make a profile' })).toBeVisible()
  // It can be changed from within, but not what it shows. Editing goes off at once.
  await expect(page.locator('#bar')).toBeVisible(); await row.getByRole('link', { name: 'Change ' + name }).click(); await expect(page.getByText('What a profile shows is chosen in one without a limit')).toBeVisible(); await expect(page.getByLabel('Never: find a tag, performer or studio')).toHaveCount(0); await noSideScroll(page)
  await page.getByRole('switch', { name: 'Allow changes' }).click(); await page.getByRole('button', { name: 'Save', exact: true }).click(); await expect(row).toContainText('no editing')
  await expect.poll(async () => (await (await page.request.get('/api/v1/me')).json()).can_edit).toBe(false)
  await page.goto('/#/settings/account'); await expect(page.getByRole('heading', { name: 'Signed-in devices' })).toBeVisible(); await expect(page.getByLabel('New password')).toBeVisible()
  await page.goto('/#/settings/profiles'); await page.getByRole('button', { name: 'Switch to ' + first, exact: true }).click(); await expect(total(page)).toHaveText(everything); await expect(button).toHaveAccessibleName('Profile: ' + first)
  // Changed and removed from one's own.
  await page.goto('/#/settings/profiles'); await row.getByRole('link', { name: 'Change ' + name }).click(); await page.getByRole('button', { name: 'Remove ' + never.name }).click(); await page.getByRole('switch', { name: 'Allow changes' }).click(); await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(row).toContainText('Everything you see'); await expect(row).not.toContainText('no editing')
  await row.getByRole('button', { name: 'Remove ' + name }).click(); await row.getByRole('button', { name: 'Remove this profile' }).click(); await expect(row).toHaveCount(0)
})

test('a filter is saved as a mood, and a mood is changed with all the filters', async ({ page, baseURL }, info) => {
  test.slow(); await ownDevice(page, baseURL!)
  const name = mine(info, 'Short'), side = page.locator('#side'), left = page.locator('.left'), headers = { origin: baseURL! }
  await open(page); const everything = (await total(page).textContent())!; await filters(page)
  await expect(side.getByRole('button', { name: 'Save as mood' })).toHaveCount(0)
  await side.getByLabel('Not watched yet').check(); await side.getByRole('button', { name: 'Save as mood' }).click()
  await expect(page.getByRole('heading', { name: 'New mood' })).toBeVisible(); await expect(page.locator('.says')).toHaveText('Not watched yet'); await expect(left).toHaveText(/^Leaves \d/)
  await page.getByLabel('Name of the mood').fill(name); await page.getByRole('button', { name: 'Save', exact: true }).click(); await expect(page).toHaveURL(/#\/settings\/moods$/)
  const row = page.locator('.set1').filter({ has: page.getByRole('heading', { name, exact: true }) }); await expect(row).toBeVisible(); await expect(row).not.toContainText('in use')
  // In the panel it can be anything. One's own filter is there again after that.
  await row.getByRole('link', { name: 'Change ' + name }).click(); await page.getByRole('button', { name: 'Open the filters' }).click()
  const bar = page.getByRole('region', { name: 'Changing a mood' }); await expect(bar).toContainText(name); await expect(bar).toContainText(/Leaves \d/)
  if (page.viewportSize()!.width < 1080) await expect(side.locator('h2')).toBeInViewport()
  await side.getByRole('button', { name: '4K', exact: true }).click(); await page.reload(); await expect(bar).toContainText(name); if (page.viewportSize()!.width < 1080 && await side.locator('h2').isVisible() && await page.evaluate(() => document.documentElement.classList.contains('open'))) await closeFilters(page)
  await noSideScroll(page); await bar.getByRole('button', { name: 'Use this filter' }).click();
  await expect(page.getByRole('heading', { name: 'Change mood' })).toBeVisible(); await expect(page.locator('.says li')).toHaveText(['4K', 'Not watched yet'])
  await page.getByRole('button', { name: 'Save', exact: true }).click(); await expect(row).toBeVisible()
  const kept = ((await (await page.request.get('/api/v1/me/moods')).json()) as { moods: { id: number; name: string; filter: unknown }[] }).moods.find(m => m.name === name)!
  expect(JSON.stringify(kept.filter)).toContain('height'); await page.request.delete('/api/v1/me/moods/' + kept.id, { headers })
  await page.goto('/#/scenes'); await expect(bar).toHaveCount(0); await expect(total(page)).not.toHaveText(everything); expect(await page.evaluate(() => sessionStorage['alcova.scenes'])).toContain('"unplayed":true')
})

test('a scene gets sparks where the video is, for everyone in it or one of them, and each can be taken back', async ({ page }, info) => {
  await open(page); const headers = { origin: new URL(page.url()).origin }
  const post = async (path: string, data: unknown) => (await page.request.post('/api/v1' + path, { headers, data })).json(), get = async (path: string) => (await page.request.get('/api/v1' + path)).json()
  const all: { id: number; performers: { id: number; name: string }[] }[] = (await post('/scenes/query', { limit: 200 })).items, mine = all.filter(s => s.performers.length > 1)
  // The clients share an account and run at the same time, so each has a scene of its own.
  const n = info.config.projects.findIndex(p => p.name === info.project.name); expect(mine.length).toBeGreaterThan(n); const { id } = mine[n]
  for (const s of await get('/me/sparks?scene=' + id)) await page.request.delete('/api/v1/me/sparks/' + s.id, { headers })
  const given = async (): Promise<[number | null, number | null][]> => (await get('/me/sparks?scene=' + id)).map((s: { seconds: number | null; performer: number | null }) => [s.seconds, s.performer])
  await page.goto('/#/scene/' + id); const video = page.locator('.player video'), player = page.locator('.player'); await expect(video).toBeAttached()
  // Not every test browser plays the video, so where it is, is said here.
  await video.evaluate((v: HTMLVideoElement) => { let at = 2; Object.defineProperties(v, { paused: { get: () => false, configurable: true }, currentTime: { get: () => at, set: (t: number) => { at = t }, configurable: true } }); (window as unknown as { to: (t: number) => void }).to = t => (at = t) })
  const button = page.locator('.rrow .spark'), faces = player.getByRole('group'), was = Number((await button.getAttribute('aria-label'))!.match(/\d+/)![0]), count = (n: number) => expect(button).toHaveAccessibleName(`Give a spark, ${was + n} given`)
  const press = () => (info.project.name === 'tv' ? button.focus().then(() => page.keyboard.press('Enter')) : button.click())
  // Two in a row are one question, and the answer is for both.
  await press(); await press(); await count(2); await expect(faces).toHaveAccessibleName('Who was it for?'); await expect(player.locator('.fleck')).toHaveCount(1); await noSideScroll(page)
  await expect.poll(given).toEqual([[2, null], [2, null]])
  const cast = (await get('/scenes/' + id)).cast as { id: number; name: string }[], one = faces.getByRole('button', { name: 'For ' + cast[0].name })
  await expect(faces.getByRole('button')).toHaveCount(cast.length + 1); await one.click(); await expect(one).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(given).toEqual([[2, cast[0].id], [2, cast[0].id]]); await expect(faces).toHaveCount(0)
  // By key, further on: a mark of its own. Undo takes back that one only.
  await page.evaluate(() => { (window as unknown as { to: (t: number) => void }).to(40); (document.activeElement as HTMLElement)?.blur() }); await page.keyboard.press('o'); await count(3); await expect(player.locator('.fleck')).toHaveCount(2)
  await expect.poll(given).toHaveLength(3); await faces.getByRole('button', { name: 'Undo' }).click(); await count(2); await expect(faces).toHaveCount(0); await expect.poll(given).toHaveLength(2)
  await page.reload(); await count(2); await expect(player.locator('.fleck')).toHaveCount(1)
  for (const s of await get('/me/sparks?scene=' + id)) await page.request.delete('/api/v1/me/sparks/' + s.id, { headers })
})

test('a performer gets a spark on their own page, and one that cannot be saved is said and not counted', async ({ page }, info) => {
  await open(page); const people = (await (await page.request.get('/api/v1/performers')).json()).items as { id: number }[], { id } = people[info.config.projects.findIndex(p => p.name === info.project.name) % people.length]
  await page.goto('/#/performer/' + id); const button = page.locator('.rrow .spark'), undo = page.locator('.rrow').getByRole('button', { name: 'Undo' }); await expect(button).toBeVisible()
  // The number also counts what the other clients do in scenes, so only the change is looked at.
  const was = Number((await button.getAttribute('aria-label'))!.match(/\d+/)![0]), count = (n: number) => expect(button).toHaveAccessibleName(`Give a spark, ${was + n} given`), press = () => (info.project.name === 'tv' ? button.focus().then(() => page.keyboard.press('Enter')) : button.click())
  const sent = page.waitForRequest(r => r.url().endsWith('/me/sparks') && r.method() === 'POST'); await press(); expect((await sent).postDataJSON()).toMatchObject({ performer: id }); await count(1); await noSideScroll(page)
  const gone = page.waitForResponse(r => /\/me\/sparks\/\d+$/.test(r.url()) && r.request().method() === 'DELETE'); await undo.click(); expect((await gone).status()).toBe(204); await count(0); await expect(undo).toHaveCount(0)
  await page.route('**/api/v1/me/sparks', r => r.fulfill({ status: 400, json: { error: { code: 'invalid', message: 'Made up', field: null } } }))
  await press(); await expect(page.getByText('Your spark couldn’t be saved. Made up')).toBeVisible(); await count(0)
})

test('where sparks are is shown with the scene and with the performer, and played from there', async ({ page }, info) => {
  await open(page); const headers = { origin: new URL(page.url()).origin }
  const post = async (path: string, data: unknown) => (await page.request.post('/api/v1' + path, { headers, data })).json(), get = async (path: string) => (await page.request.get('/api/v1' + path)).json()
  const all: { id: number; title: string; duration: number; performers: { id: number }[] }[] = (await post('/scenes/query', { limit: 200 })).items
  // In a long video more counts as the same place.
  const mine = all.filter(s => s.performers.length > 1 && s.duration < 1400)
  // Not the scenes of the test before, which can run at the same time.
  const n = info.config.projects.length + info.config.projects.findIndex(p => p.name === info.project.name); expect(mine.length).toBeGreaterThan(n); const { id, title, performers } = mine[n]
  const clear = async () => { for (const s of await get('/me/sparks?scene=' + id)) await page.request.delete('/api/v1/me/sparks/' + s.id, { headers }) }
  await clear(); const was = (await get('/scenes/' + id)).my.sparks as number, word = `${info.project.name}-${Date.now()}`
  for (const [i, seconds] of [5, 6.5, 18].entries()) await post('/me/sparks', { request: word + i, scene: id, seconds })
  await page.goto('/#/scene/' + id); const tab = page.getByRole('tab', { name: /^Sparks/ }); await expect(tab).toContainText(String(was + 3)); await tab.click()
  const panel = page.getByRole('tabpanel', { name: /^Sparks/ }), places = panel.locator('.card'); await expect(places).toHaveCount(2); await expect(places.locator('.many')).toHaveText(['2', '1']); await noSideScroll(page)
  await places.nth(1).getByRole('link', { name: '1 spark at 0:18' }).click(); await expect.poll(() => page.locator('.player video').evaluate((v: HTMLVideoElement) => Math.round(v.currentTime))).toBeGreaterThanOrEqual(15); await expect(page).toHaveURL(new RegExp(`#/scene/${id}$`))
  // One more, given on this page, is there without opening it again.
  await page.locator('.rrow .spark').click(); await expect(places.locator('.many')).toHaveText(['2', '2'])
  // On the line of the player too: pointing at a spark shows its own picture and the face it was for, and pressing it goes to a little before.
  const first = (await get('/me/sparks?scene=' + id)).find((s: { seconds: number }) => s.seconds === 5).id as number, cast = (await get('/scenes/' + id)).cast as { id: number; picture: string | null }[], named = cast.find(c => c.id === performers[0].id && c.picture)
  if (named) await page.request.put('/api/v1/me/sparks/whose', { headers, data: { sparks: [first], performer: named.id } })
  await page.route(/\/me\/sparks\/\d+\/picture/, r => r.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270"/>' }))
  await page.reload(); const player = page.locator('.player'), bolt = player.locator('.fleck').first(), card = player.locator('.tip .spot'), line = player.getByRole('slider', { name: 'Position' }); await expect(player.locator('.fleck')).toHaveCount(2); await expect(player.locator('.glow')).toHaveCount(2)
  await line.scrollIntoViewIfNeeded(); await player.hover({ position: { x: 60, y: 60 } }); const spot = (await bolt.boundingBox())!, along = (await line.boundingBox())!, x = spot.x + spot.width / 2, y = along.y + along.height / 2
  await page.mouse.move(x, y); await expect(card).toBeVisible(); await expect(card.locator('img').first()).toHaveAttribute('src', `/api/v1/me/sparks/${first}/picture?at=2&w=480`); await expect(player.locator('.tip .word')).toContainText('0:05'); await expect(player.locator('.tip .word')).toContainText('2 sparks')
  await expect(card.locator('.photo')).toHaveCount(named ? 1 : 0); await noSideScroll(page)
  await page.mouse.move(along.x + along.width * 0.9, y); await expect(card).toBeHidden(); await expect(player.locator('.tip')).toBeVisible()
  await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); await expect.poll(() => player.locator('video').evaluate((v: HTMLVideoElement) => v.currentTime)).toBeLessThan(5); await expect(line).toHaveAttribute('aria-valuenow', /^[2-4]$/); await expect(card).toBeHidden()
  await page.goto('/#/performer/' + performers[0].id); const one = page.locator('.places').getByRole('link', { name: `2 sparks at 0:05 in ${title}` }); await expect(page.getByRole('heading', { name: 'Sparks', exact: true })).toBeVisible()
  const more = page.getByRole('button', { name: 'Show more' }); if (!(await one.count()) && (await more.count())) await more.click(); await expect(one).toBeVisible(); await noSideScroll(page)
  await one.click(); await expect(page).toHaveURL(new RegExp(`#/scene/${id}/2$`)); await clear()
})
