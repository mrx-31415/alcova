import { expect, noSideScroll, phone, test, open } from './base'
import type { Page } from '@playwright/test'

/** The pages of a plugin that asks, with pairs made of who is in the library. What is picked goes to the server. */
async function pairs(page: Page, kind = 'performer', many = 3) {
  await open(page)
  const all = await page.evaluate(async kind => {
    const r = await (await fetch('/api/v1/scenes/query', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ limit: 150 }) })).json()
    const of = new Map<number, { id: number; name: string; picture: null; scenes: unknown[] }>()
    for (const s of r.items) for (const x of kind === 'studio' ? [s.studio].filter(Boolean) : s.performers) { const o = of.get(x.id) ?? { id: x.id, name: x.name, picture: null, scenes: [] }; if (o.scenes.length < 4) o.scenes.push(s); of.set(x.id, o) }
    return [...of.values()].slice(0, 8)
  }, kind)
  const waiting = Array.from({ length: Math.min(many, all.length >> 1) }, (_, i) => ({ left: all[2 * i], right: all[2 * i + 1], scene: null }))
  const sent: { path: string; body: Record<string, unknown> | null }[] = []
  await page.route('**/api/v1/me', async r => { if (r.request().method() !== 'GET') return r.fallback(); const a = await r.fetch(); await r.fulfill({ response: a, json: { ...(await a.json()), screens: [{ plugin: 'matchups', id: kind, name: 'Matchups', icon: 'versus', offers: [] }] } }) })
  await page.route('**/api/v1/screens/matchups/**', r => r.fulfill({ json: { id: kind, name: 'Matchups', about: '', by: 'Matchups', shape: 'compare', values: {}, controls: [], main: [{ block: 'compare', id: 'main.0', kind }] } }))
  await page.route('**/api/v1/me/pairs?**', r => { const done = sent.filter(s => s.body?.left).map(s => `${s.body!.left} ${s.body!.right}`), left = waiting.filter(p => !done.includes(`${p.left.id} ${p.right.id}`)); return r.fulfill({ json: { pairs: left, total: left.length, picked: 0 } }) })
  await page.route('**/api/v1/me/pairs/skip', r => { sent.push({ path: 'skip', body: r.request().postDataJSON() }); return r.fulfill({ status: 204 }) })
  page.on('request', r => { if (r.url().includes('/me/picks')) sent.push({ path: r.url().includes('picks?') ? 'clear' : r.method(), body: r.method() === 'POST' ? r.postDataJSON() : null }) })
  // The ladder, simply by picks won. What the server makes of picks has its own tests.
  await page.route('**/api/v1/me/ladder?**', r => {
    const since = sent.slice(sent.findLastIndex(s => s.path === 'clear') + 1), taken = since.filter(s => s.path === 'DELETE').length, picks = since.filter(s => s.path === 'POST'), left = taken ? picks.slice(taken) : picks, of = new Map<number, { won: number; lost: number; same: number; last: string; cups: number }>()
    for (const { body: b } of left) for (const [id, w] of [[b!.left, 'left'], [b!.right, 'right']] as [number, string][]) { const o = of.get(id) ?? { won: 0, lost: 0, same: 0, last: '', cups: 0 }; if (b!.cup && (b!.says === w || b!.says === 'tie')) o.cups++; if (b!.says === 'tie') { o.same++; o.last += 's' } else if (b!.says === w) { o.won++; o.last += 'w' } else { o.lost++; o.last += 'l' } of.set(id, o) }
    const rungs = [...of].map(([id, o]) => ({ id, name: all.find(x => x.id === id)?.name ?? `Number ${id}`, picture: null, rating: null, favorite: false, ...o })).sort((a, b) => b.won - b.lost - a.won + a.lost)
    return r.fulfill({ json: { rungs, of: 40, rated: 0 } })
  })
  await page.route('**/api/v1/me/ladder/ratings?**', r => r.fulfill({ json: { changes: [{ id: all[1].id, name: all[1].name, place: 1, now: null, rating: 100 }, { id: all[0].id, name: all[0].name, place: 2, now: 60, rating: 20 }], kept: 1, few: 0, to_stash: true } }))
  await page.route('**/api/v1/me/ladder/ratings', r => { sent.push({ path: 'rate', body: r.request().postDataJSON() }); return r.fulfill({ status: 204 }) })
  await page.goto('/#/scenes'); await page.reload(); await page.goto(`/#/screen/matchups/${kind}`)
  return { waiting, sent }
}

test('choosing between two, one pair after another', async ({ page }) => {
  const { waiting, sent } = await pairs(page), [a, b] = waiting, tv = test.info().project.name === 'tv', side = (n: string) => page.getByRole('button', { name: `Pick ${n}`, exact: true })
  await expect(page.getByRole('heading', { name: 'Who would you rather see more of?' })).toBeVisible()
  await expect(side(a.left.name)).toBeInViewport({ ratio: 0.7 }); await expect(side(a.right.name)).toBeInViewport({ ratio: 0.7 }); await noSideScroll(page)
  await expect(page.getByRole('button', { name: 'Both the same' })).toBeInViewport({ ratio: 1 })
  if (process.env.SHOT) { await page.waitForTimeout(500); await page.screenshot({ path: `${process.env.SHOT}/versus-${test.info().project.name}.png` }) }
  const ladder = page.getByRole('complementary', { name: 'Your ladder' }); await expect(ladder).toContainText('0 of 40')
  // Looking closer at a scene is no pick.
  const look = page.getByRole('group', { name: `Scenes of ${a.left.name}` }).getByRole('button').first()
  await look.click(); await expect(look).toHaveAttribute('aria-pressed', 'true')
  // The one that was pressed stays, also when its clip is through.
  await page.waitForTimeout(2500); await expect(look).toHaveAttribute('aria-pressed', 'true')
  if (tv) { await side(a.left.name).focus(); await page.keyboard.press('ArrowRight'); await expect(side(a.right.name)).toBeFocused(); await page.keyboard.press('Enter') } else await side(a.right.name).click()
  await expect(side(b.left.name)).toBeVisible()
  await expect.poll(() => sent.filter(s => s.path === 'POST').map(s => [s.body!.left, s.body!.right, s.body!.says])).toEqual([[a.left.id, a.right.id, 'right']])
  await expect(page.getByText('1 pick so far')).toBeVisible()
  // Both are on the ladder now, who was picked first, and the next two play already.
  await expect(ladder).toContainText('2 of 40'); await expect(ladder.locator('[data-rung]').first()).toHaveAttribute('data-rung', String(a.right.id))
  if (process.env.SHOT) { await page.waitForTimeout(900); await page.screenshot({ path: `${process.env.SHOT}/versus-next-${test.info().project.name}.png` }) }
  // Taken back, it is asked again.
  await page.getByRole('button', { name: 'Undo' }).click()
  await expect(side(a.left.name)).toBeVisible(); expect(sent.at(-1)!.path).toBe('DELETE'); await expect(page.getByText('pick so far')).toHaveCount(0)
  await page.waitForTimeout(400); await page.getByRole('button', { name: 'Not now' }).click(); await expect(side(b.left.name)).toBeVisible()
  await page.waitForTimeout(400); await page.getByRole('button', { name: 'Both the same' }).click(); await expect(side(waiting[2].left.name)).toBeVisible()
  await expect.poll(() => sent.at(-1)).toMatchObject({ path: 'POST', body: { says: 'tie' } }); expect(sent.at(-2)).toMatchObject({ path: 'skip', body: { left: a.left.id } })
  if (!phone(page) && !tv && test.info().project.name.startsWith('desktop')) { await page.waitForTimeout(400); await page.keyboard.press('ArrowLeft'); await expect.poll(() => sent.at(-1)!.body?.says).toBe('left') }
  // Without more made ahead, it goes on with others.
  await expect(page.getByRole('button', { name: /^Pick / })).toHaveCount(2)
})

test('a pick the server didn’t get is sent again, also after a reload', async ({ page }) => {
  const { waiting } = await pairs(page, 'studio', 2), got: string[] = []
  let down = true
  await page.route('**/api/v1/me/picks', r => { got.push(r.request().postDataJSON().request); return down ? r.abort() : r.fallback() })
  await page.getByRole('button', { name: `Pick ${waiting[0].left.name}`, exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('One pick isn’t saved yet')
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/versus-studio-${test.info().project.name}.png` })
  down = false; const ok = page.waitForResponse(r => r.url().endsWith('/me/picks') && r.ok()); await page.reload(); await ok
  expect(new Set(got).size).toBe(1); await expect(page.getByRole('alert')).toHaveCount(0)
})

test('the first two don’t wait for the rest, and what is pressed meanwhile counts', async ({ page }) => {
  const { waiting: [a, b], sent } = await pairs(page), side = (n: string) => page.getByRole('button', { name: `Pick ${n}`, exact: true })
  await expect(side(a.left.name)).toBeVisible()
  let go = () => {}, held = new Promise<void>(r => (go = r)); const y = () => side(a.left.name).evaluate(e => Math.round(e.getBoundingClientRect().top + scrollY))
  await page.route('**/api/v1/me/pairs/from', async r => { await held; await r.fallback() })
  await page.reload(); const faces = page.getByRole('button', { name: 'New faces' })
  // What comes later moves nothing under a finger.
  await expect(side(a.left.name)).toBeVisible(); await expect(faces).toBeDisabled(); await page.waitForTimeout(900); const at = await y()
  go(); await expect(faces).toBeEnabled(); await page.waitForTimeout(900); expect(Math.abs((await y()) - at)).toBeLessThan(3)
  held = new Promise<void>(r => (go = r)); await page.reload(); await expect(side(a.left.name)).toBeVisible(); await expect(faces).toBeDisabled()
  await side(a.left.name).click(); expect(sent.filter(s => s.path === 'POST')).toHaveLength(0)
  go(); await expect(side(b.left.name)).toBeVisible()
  await expect.poll(() => sent.filter(s => s.path === 'POST').map(s => [s.body!.left, s.body!.right, s.body!.says])).toEqual([[a.left.id, a.right.id, 'left']])
})

test('a busy server is asked again without a word at first', async ({ page }) => {
  const { waiting: [a] } = await pairs(page); let asked = 0; await expect(page.getByRole('button', { name: `Pick ${a.left.name}`, exact: true })).toBeVisible()
  await page.route('**/api/v1/me/pairs/from', r => (++asked < 3 ? r.fulfill({ status: 503, json: { error: { code: 'busy', message: 'Busy' } } }) : r.fallback()))
  await page.route('**/api/v1/me/pairs?**', r => (asked < 3 ? r.abort() : r.fallback()))
  await page.reload()
  await expect(page.getByText('This takes longer than usual. Trying again.')).toBeVisible(); await expect(page.getByRole('alert')).toHaveCount(0)
  await expect(page.getByRole('button', { name: `Pick ${a.left.name}`, exact: true })).toBeVisible({ timeout: 15000 }); await expect(page.getByText('Trying again')).toHaveCount(0)
})

test('ratings are only set after seeing which', async ({ page }) => {
  const { waiting, sent } = await pairs(page), a = waiting[0]
  await page.getByRole('button', { name: `Pick ${a.right.name}`, exact: true }).click()
  await page.getByRole('button', { name: 'Set ratings from this…' }).click()
  const d = page.getByRole('dialog', { name: 'Set ratings from your ladder' })
  await expect(d.getByRole('row').nth(1)).toContainText('10.0'); await expect(d.getByRole('row').nth(2)).toContainText('6.0'); await expect(d).toContainText('go to Stash too'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/versus-rate-${test.info().project.name}.png` })
  // A key for the page behind it picks nothing.
  await page.keyboard.press('s'); expect(sent.some(s => s.path === 'rate' || s.path === 'skip')).toBe(false)
  await d.getByRole('button', { name: 'Set 2 ratings' }).click(); await expect(d).toHaveCount(0); await expect(page.getByText('2 ratings set from your ladder')).toBeVisible()
  expect(sent.at(-1)).toMatchObject({ path: 'rate', body: { changes: [{ id: a.right.id, now: null, rating: 100 }, { id: a.left.id, now: 60, rating: 20 }] } })
})

test('ratings follow the picks, until someone turns that off', async ({ page }) => {
  const { sent } = await pairs(page), name = test.info().project.name, rung = (id: number, rating: number) => ({ id, name: `Number ${id}`, picture: null, won: 2, lost: 1, same: 0, last: 'wwl', rating, favorite: false, cups: 0 }); let on = true, rated = 0
  await page.route('**/api/v1/me/ladder?**', r => { if (sent.some(s => s.path === 'POST')) rated ||= 12; return r.fulfill({ json: { rungs: [rung(1, 100), rung(2, 60), rung(3, 20)], of: 40, rated, follows: on } }) })
  await page.route('**/api/v1/me/ladder/follow', r => { const b = r.request().postDataJSON(); on = b.on; sent.push({ path: 'follow', body: b }); return r.fulfill({ status: 204 }) })
  await page.reload(); const picks = page.getByRole('button', { name: /^Pick / }); await expect(picks).toHaveCount(2)
  await picks.first().click(); await expect(page.getByText('12 ratings follow your picks now')).toBeVisible(); await noSideScroll(page)
  await page.getByRole('button', { name: 'Ratings…' }).click(); const d = page.getByRole('dialog', { name: 'Set ratings from your ladder' }), flip = d.getByRole('switch', { name: 'Follow my picks' })
  await expect(flip).toHaveAttribute('aria-checked', 'true'); await expect(d).toContainText('12 ratings come from your picks now'); await expect(d.getByRole('table')).toHaveCount(0)
  if (name.startsWith('desktop')) expect((await d.boundingBox())!.height).toBeLessThan(420)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/versus-follow-${name}.png` })
  await flip.click(); await expect(flip).toHaveAttribute('aria-checked', 'false'); expect(sent.at(-1)).toMatchObject({ path: 'follow', body: { kind: 'performer', on: false } }); await expect(d.getByRole('table')).toBeVisible(); await noSideScroll(page)
  await d.getByRole('button', { name: 'Cancel' }).click(); await expect(page.getByRole('button', { name: 'Set ratings from this…' })).toBeVisible()
})

test('modes and who comes up', async ({ page }) => {
  test.slow() // It goes through every mode, which is half the usual time on a computer with nothing else to do.
  await pairs(page, 'performer', 0); const name = test.info().project.name, picks = page.getByRole('button', { name: /^Pick / }), modes = page.getByRole('group', { name: 'How to choose' })
  await expect(picks).toHaveCount(2)
  // Two clips under each other where there is room, one on a phone, where the two are under each other.
  await expect(async () => {
    const [l, r] = await Promise.all([0, 1].map(async i => (await picks.nth(i).boundingBox())!))
    if (phone(page)) expect(r.y).toBeGreaterThan(l.y + l.height - 1); else { expect(r.x).toBeGreaterThan(l.x + l.width - 1); expect(l.height).toBeGreaterThan(l.width * 0.7) }
  }).toPass()
  await noSideScroll(page)
  // On a phone both end above the buttons, also with a line about how a climb goes, and the other pages are in the row.
  const fits = async (as: string) => {
    await page.evaluate(() => scrollTo(0, 0)); await page.waitForTimeout(500); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/versus-fits-${as}-${name}.png` })
    const end = async () => { const b = await picks.nth(1).boundingBox(); return b ? b.y + b.height : 1e9 }, top = await page.getByRole('group', { name: 'Answer' }).getByRole('button').first().boundingBox()
    await expect.poll(end).toBeLessThan(top!.y + 1)
  }
  const clips = page.locator('.vsnow .vsclip'), size = page.viewportSize()!
  await picks.first().click(); await expect(page.getByText('1 pick so far')).toBeAttached(); await fits('mixed')
  // They have their height from the first moment they are drawn, not some time after.
  if (!phone(page) && name.startsWith('desktop')) {
    await page.addInitScript(() => { const seen: number[] = []; Object.assign(window, { seen }); const at = () => { const c = document.querySelector('.vsnow .vsclip'); if (c) seen.push(c.getBoundingClientRect().height); requestAnimationFrame(at) }; requestAnimationFrame(at) })
    await page.reload(); await expect(clips.first()).toBeVisible(); await page.waitForTimeout(500)
    expect(Math.min(...await page.evaluate(() => (window as unknown as { seen: number[] }).seen))).toBeGreaterThan(100)
    await expect(picks.first()).toBeVisible()
  }
  // In a low window one large clip each, instead of two small ones.
  if (!phone(page) && name.startsWith('desktop')) { for (const [width, height, many] of [[1253, 600, 2], [1440, 780, 4], [1440, 900, 4]]) { await page.setViewportSize({ width, height }); await expect(clips).toHaveCount(many); await fits(`${height}`); const beside = (await page.locator('.vsaside').boundingBox())!; expect(beside.y + beside.height).toBeLessThan(height); await expect.poll(async () => (await clips.first().boundingBox())?.height ?? 0).toBeGreaterThan(188); await noSideScroll(page) } await page.setViewportSize(size) }
  // One climbs until their place is found.
  await modes.getByRole('button', { name: 'Climb' }).click()
  const setup = page.getByRole('region', { name: 'Climb' }), first = setup.locator('.faces button').first(), who = (await first.locator('b').textContent())!
  if (process.env.SHOT) { await page.waitForTimeout(300); await page.screenshot({ path: `${process.env.SHOT}/versus-climb-${name}.png` }) }
  await first.click(); await expect(setup).toHaveCount(0); await expect(page.getByText(`${who} climbs`)).toBeVisible()
  await fits('climb')
  const result = page.getByRole('region', { name: 'Result' })
  for (let i = 0; i < 9 && !(await result.isVisible()); i++) { await expect(page.getByRole('button', { name: `Pick ${who}`, exact: true })).toBeVisible(); await page.waitForTimeout(400); await page.getByRole('button', { name: `Pick ${who}`, exact: true }).click(); await page.waitForTimeout(500) }
  await expect(result).toContainText(`${who}`); await expect(result).toContainText('on your ladder'); await noSideScroll(page)
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/versus-ends-${name}.png` })
  // Back from the result to the pick that led to it.
  await page.getByRole('button', { name: 'Undo' }).click(); await expect(page.getByRole('button', { name: `Pick ${who}`, exact: true })).toBeVisible()
  await modes.getByRole('button', { name: 'Hold the crown' }).click(); await page.getByRole('button', { name: /^Start with/ }).click(); await expect(page.getByText('has the crown')).toBeVisible()
  // Only some come up, and that is kept.
  await modes.getByRole('button', { name: 'Everyone' }).click(); const only = page.getByRole('region', { name: 'Who comes up' })
  await only.getByRole('button', { name: 'Not favourites' }).click(); await expect(only.getByRole('status')).toContainText('can come up'); await expect(picks).toHaveCount(2)
  if (process.env.SHOT) { await page.waitForTimeout(300); await page.screenshot({ path: `${process.env.SHOT}/versus-who-${name}.png` }) }
  await page.route('**/api/v1/me/pairs/from', r => (r.request().postDataJSON().scenes === 25 ? r.fulfill({ json: { all: [], met: [], later: [] } }) : r.fallback()))
  await only.getByRole('button', { name: '25 or more' }).click(); await expect(page.getByText('There are fewer than two to choose between')).toBeVisible()
  await page.reload(); await modes.getByRole('button', { name: 'Not favourites · 25+ scenes' }).click(); await only.getByRole('button', { name: 'Everyone again' }).click(); await expect(picks).toHaveCount(2)
})

test('slots fill up, a quick round, a tournament and the whole ladder', async ({ page }) => {
  test.setTimeout(300_000) // Many picks, one after another.
  const { sent } = await pairs(page, 'tag', 0), name = test.info().project.name, picks = page.getByRole('button', { name: /^Pick / }), modes = page.getByRole('group', { name: 'How to choose' }), far = page.getByRole('region', { name: 'How far you are' })
  const shot = async (n: string) => { if (process.env.SHOT) { await page.waitForTimeout(350); await page.screenshot({ path: `${process.env.SHOT}/versus-${n}-${name}.png` }) } }, pick = async () => { const n = sent.filter(s => s.path === 'POST').length; await page.waitForTimeout(380); await picks.first().click(); await expect.poll(() => sent.filter(s => s.path === 'POST').length).toBe(n + 1) }
  await expect(far).toContainText('0.0%'); await expect(far.locator('.vsfull')).toHaveCount(0)
  await pick(); await expect(far.locator('.vspct')).not.toHaveText('0.0%'); await pick(); await expect(far).toContainText('×2'); await noSideScroll(page); await shot('fill')
  // A minute for points.
  await modes.getByRole('button', { name: 'Quick round' }).click(); await shot('quickset'); await page.getByRole('region', { name: 'Quick round' }).getByRole('button', { name: 'Start' }).click()
  const quick = page.getByRole('group', { name: 'Quick round' }); await expect(quick).toBeVisible(); for (let i = 0; i < 4; i++) await pick()
  await expect(quick.locator('.vspts')).not.toHaveText('0'); await expect(quick).toBeInViewport({ ratio: 0.9 }); await noSideScroll(page); await shot('quick')
  await page.evaluate(() => { const now = Date.now; Date.now = () => now() + 61000 })
  const result = page.getByRole('region', { name: 'Result' }); await expect(result).toContainText('New best score!'); await expect(result).toContainText('4 picks'); await expect(picks).toHaveCount(0); await shot('quickend')
  await modes.getByRole('button', { name: 'Tournament' }).click(); await page.getByRole('region', { name: 'Tournament' }).getByRole('button', { name: 'Start' }).click()
  await page.getByRole('button', { name: 'Show all matches' }).click(); const board = page.getByRole('region', { name: 'The tournament' }); await expect(board).toContainText('Semi-finals'); await noSideScroll(page); await pick(); await shot('board')
  for (let i = 0; i < 7 && !(await result.isVisible()); i++) { await pick(); await page.waitForTimeout(350) }
  await expect(result).toContainText('Won the tournament'); await expect(board).toBeVisible(); expect(sent.filter(s => s.body?.cup)).toHaveLength(1); expect(sent.findLast(s => s.path === 'POST')!.body!.cup).toBe(8); await noSideScroll(page); await shot('champion')
  // The whole ladder, with how each did, and back.
  await modes.getByRole('link', { name: 'Ladder' }).click(); const whole = page.getByRole('region', { name: 'The whole ladder' }); await expect(whole).toContainText('placed'); await expect(whole.locator('.vsstep')).toHaveCount(3); await noSideScroll(page); await shot('whole')
  const won = whole.getByRole('listitem').filter({ has: page.getByRole('img', { name: '1 tournament won' }) }); await expect(won).toHaveCount(1)
  await whole.getByRole('button', { name: 'Trophies' }).click(); await expect(whole.getByRole('listitem')).toHaveCount(1); await whole.getByRole('button', { name: 'Everyone' }).click()
  const line = whole.getByRole('listitem').first(); await line.getByRole('button', { name: /^How / }).click(); await expect(line.locator('.vsmet a').first()).toContainText('–'); await expect(line.getByRole('link', { name: 'Open their page' })).toBeVisible({ visible: phone(page) }); await noSideScroll(page); await shot('record')
  await whole.getByRole('button', { name: 'Need picks' }).click(); await whole.getByRole('searchbox').fill('zzzz'); await expect(whole).toContainText('Nobody fits'); await whole.getByRole('searchbox').fill(''); await whole.getByRole('button', { name: 'Everyone' }).click()
  await line.getByRole('button', { name: 'Climb' }).click(); await expect(page.getByText('climbs')).toBeVisible(); await expect(whole).toHaveCount(0)
  await page.goBack(); await expect(whole).toBeVisible(); await whole.getByRole('button', { name: 'Start over…' }).click(); const sure = page.getByRole('dialog', { name: 'Start over' }); await expect(sure).toContainText('can’t be undone'); await shot('over')
  await sure.getByRole('button', { name: /^Remove/ }).click(); await expect(far).toContainText('0.0%'); expect(sent.at(-1)!.path).toBe('clear'); await expect(picks).toHaveCount(2)
})
