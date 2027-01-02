import { execFileSync, spawn } from 'node:child_process'
import { resolve } from 'node:path'
import { readFileSync } from 'node:fs'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, unlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, noSideScroll, test, total } from './base'
import { helperPlugin } from './helper-plugin'
test('a new server is set up with the link it printed, then asks for the password', async ({ page, context }) => {
  await helperPlugin(page); await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Almost there' })).toBeVisible()
  await page.goto('/#/setup/wrong')
  await page.getByLabel('Name').fill('Robin'); await page.getByLabel('Password').fill('made-up password'); await page.getByRole('button', { name: 'Get started' }).click()
  await expect(page.getByRole('alert')).toContainText('no longer works')
  await page.goto('/' + readFileSync('test-library/log', 'utf8').match(/#\/setup\/\S+/)![0])
  await page.reload()
  await page.getByLabel('Name').fill('Robin'); await page.getByLabel('Password').fill('made-up password'); await page.getByRole('button', { name: 'Get started' }).click()
  // Its library came from Stash, so it isn't asked for folders. Every step can be passed as it is.
  await expect(page.getByRole('heading', { name: 'When new videos arrive' })).toBeVisible(); await expect(page.getByRole('button', { name: 'Back' })).toBeVisible()
  for (const next of ['Continue', 'Skip for now', 'Continue', 'Start making my library', 'Continue without', 'Continue', 'Open my library', 'Skip']) await page.getByRole('button', { name: next, exact: true }).click()
  await expect(page.locator('#main .card').first()).toBeVisible()
  await page.goto('/#/settings/account'); await page.getByRole('button', { name: 'Sign out' }).click()
  // The account page has such a heading and a name too, so this waits until it is gone.
  await expect(page.locator('.door').getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await page.getByLabel('Name').fill('robin'); await page.getByLabel('Password').fill('wrong'); await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByRole('alert')).toContainText('wrong')
  await page.getByLabel('Password').fill('made-up password'); await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.locator('#main .card').first()).toBeVisible()
  await context.storageState({ path: 'test-results/signed-in.json' })
})

// A server of its own, with nothing in it.
test('an empty server is set up with a folder, goes on where it was after a reload, and opens its library', async ({ browser }) => {
  test.slow()
  const at = mkdtempSync(join(tmpdir(), 'alcova-new-')), videos = join(at, 'videos'), base = 'http://127.0.0.1:8653'
  mkdirSync(join(at, 'data')); mkdirSync(videos)
  // Files with the same content are one video, so each has something of its own at its end.
  const one = readFileSync(join('test-library/videos', readdirSync('test-library/videos', { recursive: true }).map(String).find(f => f.endsWith('.mp4'))!))
  for (const n of [1, 2, 3]) writeFileSync(join(videos, `evening ${n}.mp4`), Buffer.concat([one, Buffer.from([0, 0, 0, 8 + n, 0x66, 0x72, 0x65, 0x65, ...Array(n).fill(n)])]))
  let said = ''
  const server = spawn(process.env.ALCOVA!, ['--data', join(at, 'data'), 'serve', '--listen', '127.0.0.1:8653']); server.stdout.on('data', d => { said += d })
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } }), page = await context.newPage()
  try {
    await expect.poll(() => said).toMatch(/#\/setup\/\S+/)
    const wrong: string[] = []; page.on('pageerror', e => wrong.push(e.message)); page.on('request', r => { if (/^https?:/.test(r.url()) && !r.url().startsWith(base)) wrong.push(r.url()) })
    const title = (name: string) => expect(page.getByRole('heading', { level: 1, name })).toBeVisible(), press = (name: string) => page.getByRole('button', { name, exact: true }).click()
    const fits = async () => { for (const width of [360, 820, 1440]) { await page.setViewportSize({ width, height: 844 }); await noSideScroll(page) } await page.setViewportSize({ width: 390, height: 844 }) }
    const ask = async (path: string) => (await page.request.get(base + '/api/v1' + path)).json()
    const helper = await helperPlugin(page); helper.offered = false
    await page.goto(`${base}/${said.match(/#\/setup\/\S+/)![0]}`)
    await title('Welcome to Alcova'); await fits()
    await page.getByLabel('Name').fill('Robin'); await page.getByRole('switch', { name: "Don't ask me to sign in" }).click(); await expect(page.getByLabel('Password')).toHaveCount(0); await press('Get started')
    await title('Where are your videos?'); await expect(page.getByRole('button', { name: 'Add videos later' })).toBeVisible(); await fits()
    await page.getByRole('button', { name: 'In folders' }).click(); await title('Add your folders')
    await page.getByLabel('Folder on the server').fill(videos); await press('Open'); await expect(page.locator('.folders')).toContainText('3 videos directly in here'); await press('Use this folder')
    await expect(page.getByText('3 videos', { exact: true })).toBeVisible({ timeout: 20_000 }); await fits()
    // The videos are read, but no pictures are made before that was chosen.
    await expect.poll(async () => (await ask('/jobs')).waiting.find((w: { kind: string }) => w.kind === 'pictures')?.count).toBe(3)
    await press('Continue'); await title('When new videos arrive')
    await expect(page.getByRole('heading', { name: /^Going through all your videos takes / })).toBeVisible({ timeout: 30_000 }); await expect(page.locator('.arch .tree4 path').first()).toBeAttached(); await expect(page.locator('.arch .wall')).toHaveCount(0); await press('Hourly'); await fits()
    await page.reload(); await title('When new videos arrive'); await expect(page.getByRole('button', { name: 'Hourly' })).toHaveAttribute('aria-pressed', 'true')
    // A key by hand: one that doesn't work isn't kept. Nobody is asked about the videos before it was chosen what happens then.
    await press('Continue'); await title('Fill in the details'); await expect(page.getByRole('button', { name: 'Skip for now' })).toBeVisible(); await fits()
    await press('Another database'); await page.getByLabel('Address').fill('http://127.0.0.1:8651/graphql'); await page.getByLabel('API key for it').fill('wrong'); await press('Save key'); await expect(page.getByRole('alert')).toContainText("doesn't accept the key")
    await page.getByLabel('API key for it').fill('made-up-key'); await press('Save key'); await expect(page.getByText('The key works')).toBeVisible(); await press('Continue'); await title('When a new video is found')
    await expect(page.getByRole('radio', { name: /^Fill in what is certain/ })).toBeChecked(); await expect(page.getByText('3 videos were found already that have no details yet. Alcova starts with them after this step.')).toBeVisible(); await fits()
    const still = async () => (await ask('/new-scenes')).scenes.filter((s: { state: string }) => s.state === 'new').length; expect(await still()).toBe(3); await page.getByRole('radio', { name: /^Ask me first/ }).click(); await expect(page.getByRole('radio', { name: /^Ask me first/ })).toBeChecked()
    // Without any tags of its own a library would get none, so they are added, unless one says no.
    const tags = page.getByRole('switch', { name: "Add tags you don't have yet" }); await expect(tags).toBeChecked(); await tags.click(); await expect(page.getByText("You have no tags yet, so videos won't get any.")).toBeVisible(); await tags.click(); await expect(tags).toBeChecked()
    // Nothing is asked anywhere before this page is left.
    expect(await still()).toBe(3); await fits()
    await press('Continue'); await expect.poll(still).toBe(0); expect(await ask('/settings')).toMatchObject({ new_files: 'ask', new_tags: true })
    await title('What Alcova makes'); await page.getByRole('switch', { name: 'Timeline pictures' }).click(); await press('5 s'); await fits()
    expect((await ask('/libraries'))[0].folders).toHaveLength(1)
    await press('Continue'); await title('Making those files'); await press('Gently'); await expect(page.getByText('at most a quarter')).toBeVisible(); await fits()
    // Somewhere else, and then not after all.
    await press('Choose another folder'); await expect(page.getByRole('button', { name: 'Start making my library' })).toHaveCount(0); await press('Cancel')
    await press('Back'); await title('What Alcova makes'); await press('Continue')
    // The plugin: the list can't be read, then it is wanted, and only then installed.
    await press('Start making my library'); await title('Want a hand with moments?'); await expect(page.getByRole('heading', { name: "Alcova's plugins can't be shown now" })).toBeVisible(); await expect(page.getByRole('button', { name: 'Continue', exact: true })).toBeVisible()
    helper.offered = true; await press('Look again'); const wants = page.getByRole('switch', { name: 'Auto Seek' }); await expect(wants).not.toBeChecked(); await expect(page.getByRole('button', { name: 'Continue without' })).toBeVisible(); await fits()
    await wants.click(); await expect(page.getByRole('heading', { name: 'What it may do' })).toBeVisible(); await fits(); expect(helper.installed).toBe(false); await press('Allow and install')
    await title('Where should Auto Seek run?'); await expect(page.getByRole('radio', { name: /^On this server/ })).toBeChecked(); await expect(page.getByRole('radio', { name: /^On this server/ })).toContainText('Python 3.12')
    // On another computer: a line to run there, and it says when that connected.
    await page.getByRole('radio', { name: /^On another computer/ }).click(); await expect(page.getByRole('button', { name: 'Continue', exact: true })).toBeDisabled(); await page.getByLabel('What do you call that computer?').fill('Upstairs'); await press('Connect it')
    await expect(page.locator('.cmd')).toContainText(`curl -fsSL ${base}/api/v1/work/join/MADEUP | sh`); await press('Windows (beta)'); await expect(page.locator('.cmd')).toContainText('on=windows'); await expect(page.getByText('This page was opened as 127.0.0.1')).toBeVisible(); await fits()
    helper.joins = true; await expect(page.getByRole('status').filter({ hasText: 'Connected' })).toBeVisible(); await fits(); expect(helper.changes).toEqual([{ on: true }, { place: 'away', workers: [1] }])
    // The test goes on without the page, and what it suggests is taken.
    await press('Continue'); await title('Find what suits your hardware'); await expect(page.getByRole('button', { name: 'Skip the test' })).toBeVisible(); await page.getByRole('switch', { name: 'Run on new scenes by itself' }).click(); await press('Try the speed'); await expect(page.getByText('Trying Accurate')).toBeVisible(); await fits()
    await press('Continue'); await title('Make it yours'); await expect.poll(() => helper.changes.at(-1), { timeout: 20_000 }).toEqual({ settings: { model: 'Accurate', look_every: '10 seconds' } }); expect(helper.tests).toBe(1)
    await press('Back'); await title('Want a hand with moments?'); await expect(wants).toBeChecked(); await press('Continue'); await press('Continue'); await expect(page.getByText('In use')).toBeVisible(); await fits()
    await press('Continue'); await title('Make it yours'); await page.getByRole('button', { name: /^Midnight/ }).click(); await expect(page.locator('html')).toHaveAttribute('data-theme', 'midnight'); await fits()
    await press('Continue'); await title('Ready, Robin'); await expect(page.locator('.step')).toContainText('3 videos in 1 folder'); await expect(page.locator('.step')).toContainText('every hour'); await expect(page.locator('.step')).toContainText('Auto Seek, on Upstairs'); await fits()
    // This address means nothing on a phone, so there is no code for it, and on a phone nothing about it.
    await expect(page.getByText("use this computer's address")).toBeHidden(); await page.setViewportSize({ width: 1440, height: 844 }); await expect(page.getByText("use this computer's address")).toBeVisible(); await expect(page.getByRole('img', { name: /^QR code/ })).toHaveCount(0); await page.setViewportSize({ width: 390, height: 844 })
    await page.getByRole('button', { name: /^Change: 3 videos/ }).click(); await title('Add your folders')
    for (const next of ['Continue', 'Continue', 'Continue', 'Continue', 'Continue', 'Start making my library', 'Continue', 'Continue', 'Continue']) await press(next)
    // The made-up covers give way to one's own, but not where others may look on.
    // The three videos here are the same film with the same cover, so each gets another.
    await page.route('**/api/v1/scenes/query', async r => { const page = await (await r.fetch()).json(); page.items.forEach((s: { cover: string }, i: number) => { s.cover = `own${i}` }); await r.fulfill({ json: page }) })
    await page.route('**/api/v1/pictures/own*', r => r.fulfill({ path: 'test-library/sprite.jpg' }))
    const covers = page.locator('.arch .cards u[style*="/api/v1/pictures/"]')
    await title('Make it yours'); await page.getByRole('switch', { name: 'Start in SFW mode' }).click(); await press('Continue'); await page.waitForTimeout(3000); await expect(covers).toHaveCount(0)
    await press('Back'); await page.getByRole('switch', { name: 'Start in SFW mode' }).click(); await press('Continue'); await expect(covers).toHaveCount(3, { timeout: 30_000 }); await page.unrouteAll({ behavior: 'wait' })
    await press('Open my library')
    await expect(page.getByRole('dialog', { name: 'Take a quick look around?' })).toContainText('Five stops'); await press('Skip'); await expect(page.getByRole('dialog')).toHaveCount(0)
    await expect(page.locator('#main .card')).toHaveCount(3); await page.reload(); await expect(page.locator('#main .card')).toHaveCount(3)
    expect(await ask('/settings')).toMatchObject({ check: 'hourly', sprites: false, moment_seconds: 5, power: 'low' })
    expect((await ask('/me')).setup).toBeNull(); expect(wrong).toEqual([])
  } finally { await context.close(); server.kill(); await new Promise(r => server.once('exit', r)); rmSync(at, { recursive: true, force: true }) }
})

test('a new server brings a Stash library along: found, copied while the setup goes on, with its covers from Stash\'s folder', async ({ browser }) => {
  test.slow()
  const at = mkdtempSync(join(tmpdir(), 'alcova-new-')), base = 'http://127.0.0.1:8653'
  mkdirSync(join(at, 'data'))
  // A long name without a place to break it.
  const lib = join(at, 'averylongfoldernamewithoutanyspacesorhyphensinit'); for (const d of ['videos', 'blobs']) cpSync(`test-library/${d}`, join(lib, d), { recursive: true, preserveTimestamps: true })
  // What Stash made of one of its videos.
  const some = await (await fetch('http://127.0.0.1:8652/graphql', { method: 'POST', headers: { 'content-type': 'application/json', apikey: 'made-up-key' }, body: JSON.stringify({ query: 'query AlcovaMade{x}' }) })).json()
  const hash = some.data.findScenes.scenes[0].files[0].fingerprints.find((p: { type: string }) => p.type === 'oshash').value
  mkdirSync(join(lib, 'generated/vtt'), { recursive: true }); writeFileSync(join(lib, 'generated/vtt', `${hash}_sprite.jpg`), 'x')
  let said = ''
  const server = spawn(process.env.ALCOVA!, ['--data', join(at, 'data'), 'serve', '--listen', '127.0.0.1:8653']); server.stdout.on('data', d => { said += d })
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } }), page = await context.newPage()
  try {
    await expect.poll(() => said).toMatch(/#\/setup\/\S+/)
    const wrong: string[] = []; page.on('pageerror', e => wrong.push(e.message))
    const title = (name: string) => expect(page.getByRole('heading', { level: 1, name })).toBeVisible(), press = (name: string) => page.getByRole('button', { name, exact: true }).click()
    const fits = async () => { for (const width of [360, 820, 1440]) { await page.setViewportSize({ width, height: 844 }); await noSideScroll(page) } await page.setViewportSize({ width: 390, height: 844 }) }
    const ask = async (path: string) => (await page.request.get(base + '/api/v1' + path)).json()
    const pick = async (folder: string) => { await page.getByLabel('Folder on the server').fill(folder); await press('Open'); await press('Use this folder') }
    await page.goto(`${base}/${said.match(/#\/setup\/\S+/)![0]}`)
    await page.getByLabel('Name').fill('Robin'); await page.getByRole('switch', { name: "Don't ask me to sign in" }).click(); await press('Get started')
    // What is nearby is made up: the computer this runs on may have a Stash of its own.
    await page.route('**/stash/find', r => r.fulfill({ json: r.request().postDataJSON().network ? [{ address: 'stash:9999', needs_key: true, here: false }, { address: '127.0.0.1:8652', needs_key: true, here: true }] : [] }))
    await page.getByRole('button', { name: 'In Stash' }).click(); await title('Connect to Stash'); const nearby = page.getByRole('group', { name: 'Stash nearby' }); await expect(nearby).toContainText('No Stash found nearby')
    await press('Look on my network'); await nearby.getByRole('button', { name: /^127/ }).click(); await expect(page.getByLabel('Address of Stash')).toHaveValue('127.0.0.1:8652'); await fits()
    await page.getByLabel('Address of Stash').fill('127.0.0.1:8652'); await page.getByLabel('API key').fill('wrong'); await press('Connect'); await expect(page.getByRole('alert')).toContainText('API key')
    await page.getByLabel('API key').fill('made-up-key'); await press('Connect')
    // Looking for its folders may take a few seconds.
    await expect(page.getByRole('heading', { level: 1, name: 'Found your library' })).toBeVisible({ timeout: 20_000 })
    // Its folder is called something else here, so it isn't copied before that is known.
    const pictures = page.getByRole('group', { name: 'Covers and photos' }); await expect(pictures).toContainText('it calls /blobs', { timeout: 20_000 }); await fits()
    await press('Copy my library'); await expect(page.getByRole('alert')).toContainText('Show where /stash is first')
    await press('Show where it is'); await pick(join(lib, 'videos')); await expect(page.getByText('149 of 150 files tried are there')).toBeVisible()
    await pictures.getByRole('button', { name: 'Choose the folder' }).click(); await pick(join(lib, 'videos')); await expect(pictures.getByRole('alert')).toContainText('aren’t in this folder')
    // The folder it is in will do too.
    await pick(lib); await expect(pictures).toContainText(`Shown straight from Stash's folder, so nothing has to be copied: ${join(lib, 'blobs')}`); await fits()
    const made = page.getByRole('group', { name: 'Previews and timelines' }); await expect(made).toContainText('Stash made them already for 1 of '); await expect(made).toContainText(join(lib, 'generated'))
    await made.getByRole('button', { name: 'Another folder for these' }).click(); await pick(join(lib, 'videos')); await expect(made.getByRole('alert')).toContainText('Nothing Stash made'); await made.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByText('What Stash skips, Alcova skips too (4)')).toBeVisible(); await expect(page.getByText(/^Stash skips files that fit/)).toBeVisible()
    // It is read while this is looked at, but only added once that is asked for.
    await expect.poll(async () => existsSync(join(at, 'data/archive')) && readdirSync(join(at, 'data/archive')).some(f => f.endsWith('.part')), { timeout: 30_000 }).toBe(true); expect(await ask('/stash')).toMatchObject({ copy: null, copied: null })
    await press('Copy my library'); await title('And after that?')
    for (const [way, says] of [['Move over for good', 'Keeps working as before'], ['Sync both ways', 'It goes to Stash too'], ['Keep Alcova up to date', 'Stash isn’t touched']]) { await page.getByRole('radio', { name: way }).click(); await expect(page.getByRole('radiogroup')).toContainText(says) }
    await fits(); expect((await ask('/stash')).then).toBeNull(); await press('Continue'); await title('When new videos arrive')
    // Measured before the copy, so it is known before choosing.
    await expect(page.getByRole('heading', { name: /^Going through all your videos takes / })).toBeVisible(); await expect(page.getByRole('button', { name: 'Hourly' })).toBeEnabled(); await page.reload(); await title('When new videos arrive')
    await expect.poll(async () => (await ask('/stash')).copy?.state, { timeout: 60_000 }).toBe('done')
    await press('Back'); await title('Your library is here'); await fits()
    await press('Continue'); await title('When new videos arrive'); await press('Continue'); await title('Fill in the details')
    // The keys Stash has can be used without typing them. One that no longer works says so, and none is ever sent here.
    const answers: string[] = []; page.on('response', async r => { if (r.url().includes('/services')) answers.push(await r.text().catch(() => '')) })
    await expect(page.getByRole('group', { name: 'Keys in Stash' })).toContainText('For Made-up database and Gone database'); await fits(); await press('Use them')
    await expect(page.getByText('Works, with the key from Stash')).toBeVisible(); await expect(page.getByRole('alert')).toContainText("The key from Stash didn't work"); await expect(page.getByRole('group', { name: 'Keys in Stash' })).toHaveCount(0); await fits()
    expect(answers.length).toBeGreaterThan(0); expect(answers.join()).not.toMatch(/made-up-key|old-key/)
    await press('Continue'); await title('When a new video is found'); await expect(page.getByRole('switch', { name: "Add tags you don't have yet" })).not.toBeChecked(); await expect(page.getByText('Videos only get the tags you had in Stash.').or(page.getByText(/^You have \d+ tags?\. Videos only get those\.$/))).toBeVisible()
    await helperPlugin(page)
    for (const next of ['Continue', 'Continue', 'Start making my library', 'Continue without', 'Continue']) await press(next)
    await title('Ready, Robin'); await expect(page.locator('.step')).toContainText('What is certain is filled in'); await expect(page.locator('.step')).toContainText('150 videos from Stash. Kept up to date from Stash, every hour'); await press('Open my library'); await press('Skip')
    // The covers are there, and none was copied.
    await expect.poll(() => page.locator('#main .card img').first().evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0)
    expect(await ask('/stash')).toMatchObject({ generated: join(lib, 'generated'), own: { own: false, there: true, waiting: 0 }, sync: { on: true, every_minutes: 60, send: { on: false } } })
    // Stash's skipping came along, and can be stopped.
    await page.goto(base + '/#/settings/libraries'); const rules = page.getByRole('group', { name: 'Skipped by where they are' }); await expect(rules.getByRole('listitem')).toHaveCount(2); await expect(page.getByRole('textbox', { name: 'Skip files and folders named' })).toHaveValue('*~Orig.mp4, *~Orig.mkv'); await noSideScroll(page)
    await rules.getByRole('button', { name: /private/ }).first().click(); await expect(rules.getByRole('listitem')).toHaveCount(1); expect((await ask('/settings')).skip_patterns).toHaveLength(1)
    const own = join(at, 'data/pictures'); expect(existsSync(own) ? readdirSync(own, { recursive: true }).filter(f => String(f).length > 30) : []).toEqual([])
    await page.goto(base + '/#/settings/stash'); await expect(page.getByText(/^Covers and photos: shown from /)).toBeVisible(); await noSideScroll(page)
    await press('See what it does'); await expect(page.getByRole('group', { name: 'Before you move' })).toContainText(/covers and photos .*are copied to Alcova first/)
    expect(wrong).toEqual([])
  } finally { await context.close(); server.kill(); await new Promise(r => server.once('exit', r)); rmSync(at, { recursive: true, force: true }) }
})

test('a Stash that no longer runs is brought along from its database file, and what came over is kept', async ({ browser }) => {
  test.slow()
  const at = mkdtempSync(join(tmpdir(), 'alcova-new-')), base = 'http://127.0.0.1:8653', lib = join(at, 'home/.stash')
  mkdirSync(join(at, 'data')); for (const d of ['videos', 'blobs']) cpSync(`test-library/${d}`, join(lib, d), { recursive: true, preserveTimestamps: true })
  cpSync('test-library/stash.sqlite', join(lib, 'stash-go.sqlite')); writeFileSync(join(lib, 'notes.sqlite'), 'not a database')
  let said = ''
  const server = spawn(process.env.ALCOVA!, ['--data', join(at, 'data'), 'serve', '--listen', '127.0.0.1:8653'], { env: { ...process.env, HOME: join(at, 'home') } }); server.stdout.on('data', d => { said += d })
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } }), page = await context.newPage()
  try {
    await expect.poll(() => said).toMatch(/#\/setup\/\S+/)
    const wrong: string[] = []; page.on('pageerror', e => wrong.push(e.message))
    const title = (name: string) => expect(page.getByRole('heading', { level: 1, name })).toBeVisible({ timeout: 20_000 }), press = (name: string) => page.getByRole('button', { name, exact: true }).click()
    const fits = async (shot = '') => { for (const width of [360, 820, 1440]) { await page.setViewportSize({ width, height: 844 }); await noSideScroll(page); if (shot && process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/${shot}-${width}.png`, fullPage: true }) } await page.setViewportSize({ width: 390, height: 844 }) }
    const ask = async (path: string) => (await page.request.get(base + '/api/v1' + path)).json()
    await page.route('**/stash/find', r => r.fulfill({ json: [] }))
    // The computer this runs on may have a Stash of its own, which is none of this test's business.
    await page.route('**/stash/files', async r => { const a = await r.fetch(); await r.fulfill({ response: a, json: (await a.json()).filter((f: { path: string }) => f.path.startsWith(at)) }) })
    await page.goto(`${base}/${said.match(/#\/setup\/\S+/)![0]}`)
    // Whoever moves has a password from the start, like anyone else.
    await page.getByLabel('Name').fill('Robin'); await page.getByLabel('Password').fill('made-up password'); await press('Get started')
    await page.getByRole('button', { name: 'In Stash' }).click(); await title('Connect to Stash'); await press("My Stash doesn't run any more"); await title("Choose Stash's database")
    const found = page.getByRole('group', { name: 'Databases of Stash' }); await expect(found.getByRole('button')).toHaveCount(1, { timeout: 20_000 }); await expect(found.getByRole('button')).toContainText(join(lib, 'stash-go.sqlite')); await expect(found.getByRole('button')).toContainText(/\d+ videos, last changed/); await fits('file')
    // Another can be looked for. One that isn't Stash's says so.
    await press('Choose another file'); await page.getByLabel('Folder on the server').fill(lib); await press('Open'); await expect(page.getByRole('button', { name: 'Use this folder' })).toHaveCount(0); await fits('browse')
    await page.getByRole('button', { name: /^notes\.sqlite/ }).click(); await expect(page.getByRole('alert')).toBeVisible(); await press('Cancel')
    await found.getByRole('button').click(); await title('Found your library')
    // Its videos have another name here than in Stash, and are found beside its database without asking.
    await expect(page.getByText(`Here it is ${join(lib, 'videos')}. 100 of 100 files tried are there`)).toBeVisible(); await expect(page.getByRole('group', { name: 'Covers and photos' })).toContainText(join(lib, 'blobs'), { timeout: 20_000 }); await fits('found')
    await press('Copy my library'); await title('And after that?'); await expect(page.getByRole('radio', { name: 'Move over for good' })).toBeChecked(); await expect(page.getByRole('radio', { name: 'Sync both ways' })).toBeDisabled(); await press('Continue'); await title('When new videos arrive')
    await expect.poll(async () => (await ask('/stash')).left != null, { timeout: 60_000 }).toBe(true)
    await press('Back'); await title('Your library is here'); const table = page.getByRole('table', { name: 'What came over' }); await expect(table.getByRole('row', { name: /^Scenes/ })).toContainText('150'); await expect(page.getByText(/^Every value was compared with Stash, in \d+ comparisons, and nothing differed\.$/)).toBeVisible(); await fits('report')
    // The last page has it too, as nobody would go back for it.
    const at1 = (step: string | null) => page.evaluate(async s => (await fetch('/api/v1/server/setup', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ step: s }) })).ok, step)
    expect(await at1('ready')).toBe(true); await page.reload(); await title('Ready, Robin'); await expect(page.getByText('150 videos from Stash. Copied from Stash, and on its own from then on')).toBeVisible(); await page.getByText('What came over from Stash: 150 scenes, and nothing differed').click(); await expect(table).toBeVisible(); await fits('ready')
    // It stays under Settings, also now that Stash is left for good.
    expect(await at1(null)).toBe(true); await page.goto(base + '/#/settings/stash'); await page.reload()
    await expect(page.getByText('Alcova is the only home now')).toBeVisible(); await expect(table).toBeVisible(); await fits('kept')
    // Whoever left the page while it ran finds the way from Background work.
    await page.goto(base + '/#/settings/work'); await page.getByText('Moved for good from Stash').locator('..').getByRole('link', { name: 'See what came over' }).click(); await expect(table).toBeVisible()
    expect(readFileSync(join(lib, 'stash-go.sqlite')).equals(readFileSync('test-library/stash.sqlite'))).toBe(true); expect(wrong).toEqual([])
  } finally { await context.close(); server.kill(); await new Promise(r => server.once('exit', r)); rmSync(at, { recursive: true, force: true }) }
})

// What the others count on from the next test, without trying it all: a key for the made-up database, and one look at the files.
if (process.env.SHORT_START) test('the library is made ready for the others', async ({ playwright, baseURL }) => {
  const api = await playwright.request.newContext({ baseURL, storageState: 'test-results/signed-in.json', extraHTTPHeaders: { origin: baseURL! } })
  expect((await api.put('/api/v1/services', { data: { endpoint: 'http://127.0.0.1:8651/graphql', key: 'made-up-key' } })).ok()).toBe(true)
  expect((await api.post('/api/v1/scans', { data: {} })).status()).toBe(202)
  await expect.poll(async () => (await (await api.get('/api/v1/scans')).json()).length, { timeout: 25_000 }).toBeGreaterThan(0)
  await api.dispose()
})

// Alone, before the others: they count on 150 scenes.
test('a new folder is read by itself, and shows up without reloading', async ({ browser }) => {
  test.slow()
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), list = await context.newPage(), page = await context.newPage()
  await list.goto('/'); await expect(total(list)).toHaveText('150')
  await list.evaluate(() => ((window as any).same = true))
  await page.goto('/#/settings/libraries')
  const videos = (await page.locator('.library .path').first().textContent())!, more = videos.replace(/videos$/, 'more')
  await expect(page.locator('.first-look')).toContainText('If Stash was told to skip some')
  await page.getByRole('button', { name: 'Add folder' }).click()
  await page.getByLabel('Folder on the server').fill(more); await page.getByRole('button', { name: 'Open', exact: true }).click()
  await expect(page.locator('.folders')).toContainText('deeper')
  await page.getByRole('button', { name: 'Use this folder' }).click()
  await expect(page.locator('.library')).toContainText('151 scenes', { timeout: 30_000 })
  await page.goto('/#/settings/work'); await expect(page.getByText('Nothing to do')).toBeVisible({ timeout: 60_000 })
  await list.bringToFront(); await expect(total(list)).toHaveText('151', { timeout: 15_000 })
  expect(await list.evaluate(() => (window as any).same)).toBe(true)
  await list.locator('#q').fill('fresh start')
  const card = list.locator('.card').first()
  await expect(total(list)).toHaveText('1'); await expect(card.locator('img')).toHaveJSProperty('complete', true)
  // It is listed before its preview is made. Once that is done, the list knows when it is asked for again.
  const id = await card.getAttribute('data-id'), words = list.locator('#q')
  await expect.poll(async () => (await (await page.request.get(`/api/v1/scenes/${id}`)).json()).has_preview, { timeout: 30_000 }).toBe(true)
  await words.fill(''); await expect(total(list)).toHaveText('151'); await words.fill('fresh start'); await expect(total(list)).toHaveText('1'); await expect(card.locator('.cover')).toHaveClass(/can-preview/)
  await card.hover(); await expect(card.locator('video')).toHaveCount(1)
  // Pausing, and the other settings, are kept.
  await page.bringToFront()
  const pause = page.getByRole('switch', { name: 'Pause' })
  await pause.click(); await expect(pause).toHaveAttribute('aria-checked', 'true'); await page.reload(); await expect(pause).toHaveAttribute('aria-checked', 'true')
  await pause.click(); await expect(pause).toHaveAttribute('aria-checked', 'false')
  await page.goto('/#/settings/libraries')
  await page.getByLabel('Skip files and folders named').fill('*.part'); await page.getByRole('button', { name: 'Save' }).click(); await expect(page.getByRole('status')).toContainText('Saved')
  await page.goto('/#/scene/9')
  await page.locator('.rrow:visible').getByRole('button', { name: 'Find details', exact: true }).click()
  const withoutKey = page.getByRole('dialog', { name: 'Find details' })
  await expect(withoutKey).toContainText('add a database key in Settings under Metadata')
  await withoutKey.getByRole('button', { name: 'Cancel' }).click()
  // Nothing was asked yet. With a key for the made-up service, one click fills in everything, and one takes it back.
  await page.goto('/#/settings/metadata')
  await page.getByRole('button', { name: 'Another database' }).click()
  await page.getByLabel('Address').fill('http://127.0.0.1:8651/graphql')
  const key = page.getByLabel('API key for it'), keep = page.getByRole('button', { name: 'Save key' })
  await key.fill('wrong'); await keep.click(); await expect(page.getByRole('alert')).toContainText("doesn't accept the key")
  await key.fill('made-up-key'); await keep.click(); await expect(page.getByRole('status')).toContainText('The key works')
  const men = page.getByRole('checkbox', { name: 'Men', exact: true })
  await men.uncheck(); await page.reload(); await expect(men).not.toBeChecked(); await men.check(); await expect(page.getByRole('checkbox', { name: 'Trans men' })).toBeChecked()
  await page.goto('/#/new')
  const fresh = page.locator('.nw', { hasText: 'Fresh start.mp4' })
  await fresh.getByRole('button', { name: 'Find details' }).click()
  const filled = page.locator('.nw', { hasText: 'The Morning Ferry' })
  await expect(filled).toContainText('Nell Harrow'); await expect(filled).toContainText('the same file'); await expect(filled.locator('.asked .used')).toHaveText('127.0.0.1')
  await filled.locator('a.nfile').click(); await expect(page.locator('a.db.on')).toHaveAttribute('href', /:8651\/scenes\/file-/); await page.goBack()
  await expect(page.getByRole('status')).toContainText('1 scene filled in, with new: Nell Harrow')
  await list.locator('#q').fill('nell harrow'); await expect(total(list)).toHaveText('1')
  await page.getByRole('button', { name: 'Undo all' }).click()
  const ready = page.locator('.npart', { hasText: 'Ready to add' })
  await expect(ready).toContainText("a performer you don't have yet: Nell Harrow"); await expect(total(list)).toHaveText('0')
  // It is found among all scenes too, as one whose match waits at that database.
  // Of the other 150, one is linked elsewhere, and nothing is known of the rest.
  const ask = async (name: string, how: string) => { const side = list.locator('#side'); await side.getByRole('searchbox', { name: 'Find a filter' }).fill('match'); await side.getByRole('button', { name, exact: true }).click(); await side.getByLabel('How', { exact: true }).selectOption({ label: how }); await side.getByRole('button', { name: 'Add', exact: true }).click() }
  await list.locator('#q').fill(''); await expect(total(list)).toHaveText('151'); await ask('On 127.0.0.1', 'a match is waiting'); await expect(total(list)).toHaveText('1'); await expect(list.locator('#side .chip')).toHaveText('On 127.0.0.1: a match is waiting')
  await list.locator('#side').getByRole('button', { name: 'Clear', exact: true }).click(); await ask('On any database', 'no lookup known'); await expect(total(list)).toHaveText('149'); await list.locator('#side').getByRole('button', { name: 'Clear', exact: true }).click(); await list.locator('#q').fill('nell harrow'); await expect(total(list)).toHaveText('0')
  await ready.getByRole('button', { name: 'Add', exact: true }).click(); await expect(filled).toContainText('Chosen by you')
  await filled.getByRole('button', { name: 'Undo' }).click(); await expect(ready).toBeVisible()
  const its = (await ready.locator('a.nfile').getAttribute('href'))!
  await ready.getByRole('checkbox').click(); await page.getByRole('button', { name: 'Leave as it is' }).click(); await expect(ready).toHaveCount(0)
  // It can also be looked up from its own page.
  await page.goto('/' + its)
  const here = page.locator('.dbs')
  await expect(here.locator('.db.off')).toContainText('Not linked'); await here.getByRole('button', { name: 'Look up at 127.0.0.1' }).click()
  await expect(here).toContainText('Filled in what was empty'); await expect(here.locator('.db.on')).toContainText('127.0.0.1Linked just now'); await expect(page.locator('.facts2 h1')).toHaveText('The Morning Ferry')
  await expect(page.locator('.weblinks h2')).toContainText('Links')
  await here.getByRole('button', { name: 'Undo' }).click(); await expect(here.getByRole('button', { name: 'Look up at 127.0.0.1' })).toBeVisible()
  // Edited with what a database found, plus a tag of one's own, and taken back.
  await page.getByRole('button', { name: 'Edit', exact: true }).click()
  const ed = page.getByRole('dialog', { name: 'Edit scene' })
  await ed.getByRole('button', { name: 'Find details' }).click()
  await expect(ed.locator('.cand .lens').first()).toContainText(/Your file \d+:\d\d\s*This match \d+:\d\d/); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/lengths.png` })
  await ed.locator('.cand').first().getByRole('button', { name: 'Use this' }).click()
  await expect(ed.getByLabel('Title')).toHaveValue('The Morning Ferry'); await expect(ed.locator('.ef.got').first()).toContainText('From 127.0.0.1')
  await ed.getByLabel('Add to tags').fill('Harbour test'); await ed.getByLabel('Add to tags').press('Enter')
  await ed.getByRole('button', { name: /^Save/ }).click(); await expect(ed).toHaveCount(0)
  await expect(page.locator('.facts2 h1')).toHaveText('The Morning Ferry'); await expect(page.locator('.tagged')).toContainText('Harbour test'); await expect(page.locator('.cast')).toContainText('Nell Harrow')
  await page.locator('.rrow').getByRole('button', { name: 'Undo' }).click(); await expect(page.locator('.under')).not.toContainText('Harbour test')
  // Many at once from the list: chosen, found, and undone as one.
  await page.goto('/#/'); await page.locator('#q').fill('fresh start'); await expect(total(page)).toHaveText('1')
  await page.getByRole('button', { name: 'Select several' }).click(); await page.locator('main .card').first().click()
  const bar = page.getByRole('region', { name: 'Selected' }); await expect(bar).toContainText('1 selected')
  await bar.getByRole('button', { name: 'Find details' }).click()
  const fd = page.getByRole('dialog', { name: 'Find details' }); await fd.getByRole('button', { name: 'Tags' }).click(); await fd.getByRole('button', { name: 'Start' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Details found for 1 of 1 scene' })).toBeVisible(); await expect(bar).toHaveCount(0)
  // Its results say what changed in each scene, and each can be undone by itself.
  await page.getByRole('link', { name: 'See what changed' }).click(); await expect(page.locator('main h1:visible')).toHaveText('Found details')
  const row = page.locator('.chc', { hasText: 'The Morning Ferry' }); await expect(row.locator('.chst')).toHaveText('Changed')
  await expect(row.locator('.chf')).toContainText('Title'); await expect(row.locator('.chf')).toContainText('from 127.0.0.1'); await expect(row).toContainText('Matched at 127.0.0.1')
  await row.getByRole('button', { name: 'Undo' }).click(); await expect(page.locator('.chc .chst')).toHaveText('Undone')
  await page.goto('/#/'); await page.locator('#q').fill('morning ferry'); await expect(total(page)).toHaveText('0')
  await page.locator('#q').fill(''); await expect(total(page)).toHaveText('151')
  // The rest of the library is linked in the background, and taken back again.
  await page.goto('/#/settings/metadata')
  const linking = page.locator('.set1', { hasText: 'Link scenes' })
  await expect(linking).toContainText(/\d+ scenes aren't linked/)
  await linking.getByRole('button', { name: /^Link scenes at/ }).click()
  // Only one has the length the made-up database knows.
  await expect(linking).toContainText('Linked 1 scene last time', { timeout: 30_000 })
  await expect(page.locator('.set1', { hasText: 'Tag categories' })).toContainText(/\d+ of \d+ tags have one/)
  const before = await linking.locator('small').first().textContent()
  await linking.getByRole('button', { name: /^Undo linking/ }).click(); await expect(linking.getByRole('button', { name: /^Undo linking/ })).toHaveCount(0)
  await expect(linking.locator('small').first()).not.toHaveText(before!)
  // A second database, put first by dragging its handle.
  await page.getByRole('button', { name: 'Another database' }).click()
  await page.getByLabel('Address').fill('http://127.0.0.1:8651/graphql?second'); await key.fill('made-up-key'); await keep.click(); await expect(page.getByRole('status')).toContainText('The key works')
  const order = async () => (await (await page.request.get('/api/v1/services')).json()).filter((s: { has_key: boolean }) => s.has_key).map((s: { endpoint: string }) => s.endpoint)
  expect(await order()).toEqual(['http://127.0.0.1:8651/graphql', 'http://127.0.0.1:8651/graphql?second'])
  const grips = page.locator('.keys1 .grip'); await grips.nth(1).scrollIntoViewIfNeeded()
  const from = (await grips.nth(1).boundingBox())!, to = (await grips.nth(0).boundingBox())!
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2); await page.mouse.down()
  await page.mouse.move(to.x + to.width / 2, to.y + 4, { steps: 5 }); await page.mouse.up()
  await expect.poll(order).toEqual(['http://127.0.0.1:8651/graphql?second', 'http://127.0.0.1:8651/graphql'])
  await grips.nth(0).focus(); await page.keyboard.press('ArrowDown')
  await expect.poll(order).toEqual(['http://127.0.0.1:8651/graphql', 'http://127.0.0.1:8651/graphql?second'])
  // By its address: the page may still show the order from before.
  await page.locator('[data-keyed$="?second"]').getByRole('button', { name: 'Remove key for 127.0.0.1' }).click(); await expect(grips).toHaveCount(0); expect(await order()).toEqual(['http://127.0.0.1:8651/graphql'])
  // Its file goes. The made-up library has another one like that, which other tests need, so nothing is removed here.
  unlinkSync(more + '/deeper/Fresh start.mp4')
  await page.goto('/#/settings/libraries')
  // It counts the files while it looks, and says how many there were and how long it took.
  await page.getByRole('button', { name: 'Look now' }).click()
  await expect(page.getByText(/^\d+ files checked in [\d.]+ s$/)).toBeVisible()
  // The made-up library says the same about its files as the disk does. Otherwise they would be read again later, during
  // other tests, and get their real lengths instead of the made-up ones those tests count on.
  const last = (await (await page.request.get('/api/v1/scans')).json())[0].found
  expect([last.changed, last.waiting], 'nothing rewritten or still being written').toEqual([0, 0])
  await page.getByRole('button', { name: 'Show them' }).click(); await expect(total(page)).toHaveText('2')
  await page.goto('/#/settings/libraries')
  await page.getByRole('button', { name: 'Remove them' }).click(); await expect(page.getByRole('button', { name: 'Remove 2', exact: true })).toBeVisible()
  await page.goto('/#/scenes'); await expect(total(page)).toHaveText('151')
  // Taking the folder away again.
  await page.goto('/#/settings/libraries')
  await page.getByRole('button', { name: 'Remove ' + more }).click(); await expect(page.locator('.before-removing')).toContainText('The files stay')
  await page.getByRole('button', { name: 'Remove 1 scene' }).click()
  await expect(page.locator('.library')).toContainText('150 scenes')
  await context.close()
})

test('who is hidden among performers is one’s own setting, and the list says so', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/settings/taste'); const women = page.locator('.settings').getByRole('checkbox', { name: 'Women', exact: true }); await women.uncheck()
  await page.goto('/#/performers'); await expect(page.locator('.person')).toHaveCount(1)
  // The filters start from the setting, and can show them for now.
  const side = page.locator('#side'), panelWomen = side.getByRole('checkbox', { name: 'Women', exact: true })
  await expect(panelWomen).not.toBeChecked(); await panelWomen.check(); await expect(page.locator('.person')).toHaveCount(6)
  await side.getByRole('button', { name: 'Clear' }).click(); await expect(page.locator('.person')).toHaveCount(1)
  // Back on the list before the setting is saved, the list still follows it.
  await page.route('**/api/v1/me', async r => { if (r.request().method() === 'PATCH') await new Promise(done => setTimeout(done, 700)); await r.continue() })
  await page.goto('/#/settings/taste'); await women.check(); await page.goto('/#/performers'); await expect(page.locator('.person')).toHaveCount(6)
  await context.close()
})

test('finds details from a scene page on a phone and undoes the date and cover together', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json', viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true })
  const page = await context.newPage()
  const read = async () => (await page.request.get('/api/v1/scenes/9')).json()
  const row = page.locator('.rrow:visible')
  const find = row.getByRole('button', { name: 'Find details', exact: true })
  const d = page.getByRole('dialog', { name: 'Find details' })
  const search = async (words: string) => { await d.getByRole('textbox').fill(words); await d.getByRole('button', { name: 'Search', exact: true }).click() }
  try {
    await page.goto('/#/scene/9')
    await expect(find).toBeVisible()
    const before = await read()
    expect(before.title).toBeTruthy(); expect(before.date).toBeNull()
    await find.click()
    await expect(d.getByRole('button', { name: 'Search', exact: true })).toBeEnabled()
    await search('there is no scene by these words')
    await expect(d.getByRole('status')).toHaveText(/Nothing found/)
    await search('golden kites')
    await expect(d.getByRole('button', { name: /^Compare A Field of Kites/ })).toHaveCount(2)
    await d.getByRole('button', { name: 'Compare A Field of Kites', exact: true }).click()
    await expect(d.getByRole('checkbox', { name: 'Title', exact: true })).not.toBeChecked()
    await search('http://127.0.0.1:8651/scenes/kites')
    const date = d.getByRole('checkbox', { name: 'Released', exact: true }), cover = d.getByRole('checkbox', { name: 'Cover', exact: true })
    await expect(date).toBeChecked(); await expect(cover).not.toBeChecked()
    await expect(d.getByRole('checkbox', { name: 'Title', exact: true })).not.toBeChecked()
    await expect(d.getByText(/\d+ × \d+ px/)).toHaveCount(2)
    await noSideScroll(page)
    expect(await d.locator('.ebody').evaluate(e => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(1)
    for (const other of await d.getByRole('checkbox').all()) if (await other.isChecked()) await other.uncheck()
    await date.check(); await cover.check()
    await d.getByRole('button', { name: 'Take changes' }).click()
    await expect(d).toHaveCount(0)
    const after = await read()
    expect(after.title).toBe(before.title); expect(after.date).toBe('2023-04-05'); expect(after.cover).not.toBe(before.cover)
    await row.getByRole('button', { name: 'Undo' }).click()
    await expect.poll(async () => { const s = await read(); return [s.date, s.cover] }).toEqual([before.date, before.cover])
    await find.click(); await expect(d.getByRole('button', { name: 'Search', exact: true })).toBeEnabled()
    await search('there is no scene by these words')
    await expect(d.getByRole('status')).toHaveText(/Nothing found/)
    await d.getByRole('button', { name: 'Cancel' }).click()
  } finally { await context.close() }
})

test('finds performer details with a remote and undoes the field and photo together', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json', viewport: { width: 1920, height: 1080 }, userAgent: 'Mozilla/5.0 (Android; TV) Chrome/130.0 Safari/537.36' })
  const page = await context.newPage()
  const read = async () => (await page.request.get('/api/v1/performers/1')).json()
  const row = page.locator('.rrow:visible'), d = page.getByRole('dialog', { name: 'Find details' })
  const find = row.getByRole('button', { name: 'Find details', exact: true })
  const press = (key: string) => page.keyboard.press(key)
  const open = async () => { await find.focus(); await press('Enter') }
  try {
    await page.goto('/#/performer/1')
    await expect(find).toBeVisible()
    const before = await read()
    await open()
    const birth = d.getByRole('checkbox', { name: 'Born', exact: true })
    const eyes = d.getByRole('checkbox', { name: 'Eyes', exact: true })
    const photo = d.getByRole('checkbox', { name: 'Photo', exact: true })
    await expect(birth).toBeFocused(); await expect(birth).not.toBeChecked()
    await expect(eyes).toBeChecked(); await expect(photo).not.toBeChecked()
    await expect(d.getByText(/\d+ × \d+ px/)).toHaveCount(2)
    // Keep only Eyes and Photo, using the remote from the first offered field.
    const options = d.getByRole('checkbox')
    for (const box of await options.all()) {
      await expect(box).toBeFocused()
      const label = await box.getAttribute('aria-label')
      if (label === 'Photo' || (label !== 'Eyes' && await box.isChecked())) await press('Enter')
      await press('ArrowDown')
    }
    const take = d.getByRole('button', { name: 'Take changes' })
    if (!await take.evaluate(e => e === document.activeElement)) await press('ArrowRight')
    await expect(take).toBeFocused(); await press('Enter')
    await expect(d).toHaveCount(0)
    const after = await read()
    expect(after.birthdate).toBe(before.birthdate); expect(after.eye_color).toBe('Green'); expect(after.picture).not.toBe(before.picture)
    await row.getByRole('button', { name: 'Undo' }).click()
    await expect.poll(async () => { const p = await read(); return [p.eye_color, p.picture] }).toEqual([before.eye_color, before.picture])
  } finally { await context.close() }
})

test('find details lets one of several photos be chosen, on a phone too', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json', viewport: { width: 390, height: 844 } }), page = await context.newPage()
  const d = page.getByRole('dialog', { name: 'Find details' }), row = page.locator('.rrow:visible')
  const photo = async () => (await (await page.request.get('/api/v1/performers/4')).json()).picture
  try {
    await page.goto('/#/performer/4'); await row.getByRole('button', { name: 'Find details', exact: true }).click()
    const all = d.getByRole('checkbox', { name: /^Photo \d of 3$/ }), before = await photo()
    await expect(all).toHaveCount(3); await expect(d.getByRole('region', { name: 'Photo' })).toContainText('900 × 600 px')
    for (const box of await all.all()) { await expect(box).toBeEnabled(); await expect(box).not.toBeChecked() }
    await all.nth(1).check(); await all.nth(2).check(); await expect(all.nth(1)).not.toBeChecked()
    expect(await d.evaluate(e => e.scrollWidth <= e.clientWidth)).toBe(true)
    const [sent] = await Promise.all([page.waitForRequest(r => r.method() === 'PATCH'), d.getByRole('button', { name: 'Take changes' }).click()])
    expect(sent.postDataJSON()).toMatchObject({ photo_from_match: true, match_picture: expect.stringMatching(/^[0-9a-f]{32}$/) })
    await expect(d).toHaveCount(0); expect(await photo()).not.toBe(before)
    await row.getByRole('button', { name: 'Undo' }).click(); await expect.poll(photo).toBe(before)
  } finally { await context.close() }
})

test('find details can retry and reviews an intervening edit before saving', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  const lookup = '**/api/v1/performers/4/look-up'
  const d = page.getByRole('dialog', { name: 'Find details' }), eyes = d.getByRole('checkbox', { name: 'Eyes', exact: true })
  const find = page.locator('.rrow:visible').getByRole('button', { name: 'Find details', exact: true })
  const take = d.getByRole('button', { name: 'Take changes' })
  let run: number | undefined
  const headers = { origin: baseURL! }
  try {
    await page.route(lookup, r => r.fulfill({ status: 502, json: { error: { code: 'service_down', message: 'The database is down' } } }), { times: 1 })
    await page.goto('/#/performer/4'); await find.click()
    await expect(d.getByRole('alert')).toHaveText('The database is down')
    await d.getByRole('button', { name: 'Search', exact: true }).click(); await expect(eyes).toBeChecked()
    const edit = await page.request.patch('/api/v1/performers/4', { headers, data: { eye_color: 'Blue' } })
    expect(edit.ok()).toBe(true); run = (await edit.json()).run
    await take.click()
    await expect(d.getByRole('status')).toContainText('The details changed')
    await expect(eyes).not.toBeChecked()
    await expect(d.getByRole('region', { name: 'Eyes', exact: true })).toContainText('Blue')
    await d.getByRole('button', { name: 'Cancel' }).click()
    await page.route(lookup, async r => {
      const ms = await (await r.fetch()).json()
      await r.fulfill({ json: ms.map((m: { found: { name: string } }) => ({
        ...m, has_picture: false, found: { name: m.found.name.toUpperCase().replace(' ', '  '), aliases: [], links: [] },
      })) })
    }, { times: 1 })
    await find.click()
    await expect(d.getByRole('status')).toHaveText('Nothing differs.')
    await expect(take).toHaveCount(0)
  } finally {
    if (run) expect((await page.request.post(`/api/v1/runs/${run}/undo`, { headers, data: {} })).ok()).toBe(true)
    await context.close()
  }
})

test('finds details from a tag page and undoes the description and other name together', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, storageState: 'test-results/signed-in.json', viewport: { width: 390, height: 844 } })
  const page = await context.newPage()
  const read = async () => (await page.request.get('/api/v1/tags/2')).json()
  const tag = page.locator('.tagtop:visible'), d = page.getByRole('dialog', { name: 'Find details' })
  try {
    await page.goto('/#/tag/2')
    await expect(tag.getByRole('heading', { name: 'Beach' })).toBeVisible()
    const before = await read()
    expect(before.details).toBeNull()
    await tag.getByRole('button', { name: 'Find details' }).click()
    await expect(d.getByRole('checkbox', { name: 'Description', exact: true })).toBeChecked()
    await d.getByRole('checkbox', { name: 'Other names: Shore', exact: true }).check()
    const category = d.getByRole('checkbox', { name: 'Category', exact: true })
    if (await category.isVisible()) await category.uncheck()
    await noSideScroll(page)
    await d.getByRole('button', { name: 'Take changes' }).click()
    await expect(tag.locator('.about1')).toHaveText('Where the sand meets the water.')
    await expect(tag.locator('.aka')).toContainText('Shore')
    await expect.poll(read).toMatchObject({ name: before.name, aliases: [...before.aliases, 'Shore'], category: before.category, parents: before.parents, children: before.children })
    await page.locator('.strip:visible').getByRole('button', { name: 'Undo', exact: true }).click()
    await expect(tag.locator('.about1')).toHaveCount(0)
    await expect.poll(read).toEqual(before)
  } finally { await context.close() }
})

test('a performer is changed by hand, with a new photo, and it can all be undone', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/performer/4'); await expect(page.locator('.id h1')).toHaveText('Dora Vale')
  await page.getByRole('button', { name: 'Edit' }).click()
  const d = page.getByRole('dialog', { name: 'Edit performer' })
  // A database is asked by their name; what it says fills what is empty.
  await d.getByRole('button', { name: 'Find details' }).click()
  const hit = d.locator('.cand', { hasText: 'Dora Vale' }).first(); await expect(hit.locator('img')).toBeVisible()
  await hit.getByRole('button', { name: 'Use this' }).click()
  await expect(d.getByLabel('Eyes')).toHaveValue('Green'); await expect(d.locator('.ef.got', { hasText: 'Eyes' })).toContainText('From')
  const png = await page.evaluate(() => { const c = document.createElement('canvas'); c.width = 30; c.height = 40; c.getContext('2d')!.fillRect(0, 0, 30, 40); return c.toDataURL('image/png').split(',')[1] })
  await d.locator('input[type=file]').setInputFiles({ name: 'drawn.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') })
  await d.getByLabel('Other names').fill('Dora V'); await d.getByLabel('Other names').press('Enter')
  await d.getByLabel('Height').fill('165'); await d.getByLabel('Measurements').fill('32B-24-34'); await d.getByLabel('Born').fill('1993-02-01')
  await d.getByRole('group', { name: 'Breasts' }).getByRole('button', { name: 'Natural' }).click()
  await d.getByLabel('Tags').fill('lighth'); await d.locator('.sug button', { hasText: 'Lighthouse' }).click()
  await d.getByLabel('Weight').fill('a lot'); await d.getByRole('button', { name: 'Save' }).click(); await expect(d.getByRole('alert')).toHaveText('Only whole numbers there')
  await d.getByLabel('Weight').fill(''); await d.getByRole('button', { name: 'Save' }).click()
  await expect(d).toHaveCount(0)
  await expect(page.locator('.aka')).toContainText('Dora V'); await expect(page.locator('.sizes')).toContainText('32B'); await expect(page.locator('.sizes')).toContainText('Natural')
  await expect(page.locator('.hero > .photo img')).toBeVisible(); await expect(page.locator('.quick')).toContainText('165 cm')
  await expect(page.locator('.facts').nth(1)).toContainText('Green'); await expect(page.locator('.links a').first()).toHaveAttribute('href', /\/performers\/dora$/)
  await page.goto('/#/performers'); await page.getByRole('searchbox', { name: 'Find a performer' }).fill('dora v'); await expect(page.locator('.person')).toHaveCount(1)
  await page.goto('/#/performer/4'); await expect(page.locator('.aka')).toContainText('Dora V')
  // Undo is offered only right after saving; Changes has it later.
  await page.getByRole('button', { name: 'Edit' }).click(); await d.getByLabel('Name', { exact: true }).fill('Dora Valley'); await d.getByRole('button', { name: 'Save' }).click()
  await expect(page.locator('.id h1')).toHaveText('Dora Valley')
  await page.locator('.rrow .strip').getByRole('button', { name: 'Undo' }).click(); await expect(page.locator('.id h1')).toHaveText('Dora Vale'); await expect(page.locator('.aka')).toContainText('Dora V')
  await context.close()
})

test('details are found for many performers at once, and undone one by one', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  // Dora is linked by now; her hair is taken away, so there is something to fill in.
  await page.goto('/#/performer/4'); await page.getByRole('button', { name: 'Edit' }).click()
  const d = page.getByRole('dialog', { name: 'Edit performer' }); await d.getByLabel('Hair').fill(''); await d.getByRole('button', { name: 'Save' }).click(); await expect(d).toHaveCount(0)
  await page.goto('/#/performers'); await expect(page.locator('.person')).toHaveCount(6)
  await page.locator('.head .sel select:visible').selectOption('name'); await expect(page.locator('.person .name').first()).toHaveText('Ada Birch')
  await page.getByRole('button', { name: 'Select several' }).click()
  const bulk = page.getByRole('region', { name: 'Selected' })
  await page.locator('.person', { hasText: 'Ada Birch' }).click(); await expect(page.locator('.person.picked1')).toHaveCount(1); await expect(page).toHaveURL(/#\/performers$/)
  await bulk.getByRole('button', { name: 'All 6' }).click(); await expect(bulk).toContainText('6 selected')
  await bulk.getByRole('button', { name: 'Find details' }).click()
  const f = page.getByRole('dialog', { name: 'Find details' }); await expect(f).toContainText('6 performers'); await f.getByRole('button', { name: 'Start' }).click()
  await expect(page.getByRole('status')).toContainText('Details found for 1 of 6 performers', { timeout: 15_000 })
  // It can be closed, and stays closed.
  await page.getByRole('status').getByRole('button', { name: 'Close' }).click(); await expect(page.getByRole('status')).toHaveCount(0)
  await page.reload(); await expect(page.locator('.person').first()).toBeVisible(); await expect(page.getByRole('status')).toHaveCount(0)
  // Also in another browser, which has none of what this one keeps.
  const cookies = (await context.storageState()).cookies, elsewhere = await browser.newContext({ storageState: { cookies, origins: [] } }), other = await elsewhere.newPage(), told = other.waitForResponse(r => r.url().endsWith('/performers/find-details'))
  await other.goto('/#/performers'); await expect(other.locator('.person').first()).toBeVisible(); expect((await (await told).json()).last.performers).toBe(6); await expect(other.getByRole('status')).toHaveCount(0)
  // Closed in this browser before the account knew of it: it stays closed, and the account learns it.
  const last = (await (await other.request.get('/api/v1/performers/find-details')).json()).last.run as number
  const site = { Origin: new URL(other.url()).origin }
  expect((await other.request.patch('/api/v1/me', { headers: site, data: { settings: { closed: null } } })).ok()).toBe(true)
  await other.reload(); await expect(other.getByRole('status')).toContainText('Details found for 1 of 6')
  const learnt = other.waitForRequest(r => r.method() === 'PATCH' && r.url().endsWith('/me'))
  await other.evaluate(run => { localStorage['alcova.closed-runs'] = JSON.stringify([run]) }, last); await other.reload()
  expect((await learnt).postDataJSON()).toEqual({ settings: { closed: { performers: last } } }); await expect(other.getByRole('status')).toHaveCount(0); await elsewhere.close()
  await page.goto('/#/changes'); await page.locator('main a', { hasText: 'Found performer details' }).first().click()
  await expect(page.locator('main h1:visible')).toHaveText('Found performer details')
  const dora = page.locator('.chc', { hasText: 'Dora Vale' }); await expect(dora).toContainText('Hair'); await expect(dora).toContainText('Red')
  // Ada has another birthdate there, so it isn't certain.
  await page.getByRole('group', { name: 'Show' }).getByRole('button', { name: /Suggestions/ }).click(); await expect(page.locator('.chc', { hasText: 'Ada Birch' })).toContainText('Not certain')
  await page.getByRole('group', { name: 'Show' }).getByRole('button', { name: /^All/ }).click()
  await dora.getByRole('button', { name: 'Undo' }).click(); await expect(dora).toContainText('Put back as it was')
  await page.goto('/#/performer/4'); await expect(page.locator('.facts').nth(1)).not.toContainText('Red')
  await context.close()
})

test('someone who lacks a birthday is found, all of them are chosen, and once filled in they leave the list', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  const d = page.getByRole('dialog', { name: 'Edit performer' }), people = page.locator('.person'), born = async (v: string) => { await page.getByRole('button', { name: 'Edit', exact: true }).click(); const was = await d.getByLabel('Born').inputValue(); await d.getByLabel('Born').fill(v); await d.getByRole('button', { name: 'Save' }).click(); await expect(d).toHaveCount(0); return was }
  await page.goto('/#/performer/5'); await expect(page.locator('.id h1')).toBeVisible(); const name = await page.locator('.id h1').textContent(), was = await born('')
  // A second one, so choosing all is more than choosing the first.
  await page.goto('/#/performer/6'); await expect(page.locator('.id h1')).not.toHaveText(name!); const other = await page.locator('.id h1').textContent(), wasOther = await born('')
  await page.goto('/#/performers'); await expect(people).toHaveCount(6)
  await page.locator('#side').getByRole('group', { name: 'Details missing' }).getByRole('button', { name: 'Birthday' }).click()
  await expect(people.filter({ hasText: name! })).toBeVisible(); await expect.poll(() => people.count()).toBeLessThan(6); const n = await people.count(); expect(n).toBeGreaterThan(1); const ids = await people.evaluateAll(all => all.map(p => +(p as HTMLElement).dataset.id!))
  // Choosing all asks for just those shown. Only the question is looked at; nothing is started.
  let asked: { query: Record<string, unknown> } | null = null
  await page.route('**/api/v1/performers/find-details', async r => { if (r.request().method() !== 'POST') return r.fallback(); asked = r.request().postDataJSON(); await r.fulfill({ status: 202, json: { performers: 0 } }) })
  await page.getByRole('button', { name: 'Select several' }).click(); await people.first().click()
  const bulk = page.getByRole('region', { name: 'Selected' }); await bulk.getByRole('button', { name: `All ${n}` }).click()
  await expect(bulk).toContainText(`${n} selected`); await bulk.getByRole('button', { name: 'Find details' }).click(); await page.getByRole('dialog', { name: 'Find details' }).getByRole('button', { name: 'Start' }).click()
  await expect.poll(() => asked).not.toBeNull()
  const all = await page.request.post('/api/v1/performers/query', { headers: { origin: new URL(page.url()).origin }, data: asked!.query }); expect((await all.json()).items.map((p: { id: number }) => p.id).sort()).toEqual(ids.sort())
  await people.filter({ hasText: name! }).click(); await expect(page.locator('.id h1')).toHaveText(name!); await born(was || '1990-01-01')
  await page.goBack(); await expect(page.locator('#main .head:visible .chip')).toHaveText(['Missing: Birthday']); await expect(people.filter({ hasText: name! })).toHaveCount(0); await expect(people).toHaveCount(n - 1)
  await people.filter({ hasText: other! }).click(); await expect(page.locator('.id h1')).toHaveText(other!); await born(wasOther || '1990-01-01')
  await context.close()
})

test('the settings are a file, shown in colour, changed, refused when wrong, and kept', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/settings/system/config'); await expect(page.locator('main h2:visible')).toHaveText('System')
  const file = page.locator('.toml pre'); await expect(file.locator('.t-sec', { hasText: '[settings]' })).toBeVisible(); await expect(file.locator('.t-com').first()).toContainText("Alcova's settings")
  await expect(page.getByRole('link', { name: 'Download' })).toHaveAttribute('href', '/api/v1/config/file')
  await page.getByRole('button', { name: 'Edit' }).click(); const box = page.getByRole('textbox', { name: 'Config file', exact: true })
  await box.fill((await box.inputValue()) + '\nwhat = is this\n'); await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('alert')).toContainText('line'); await expect(box).toBeVisible()
  await box.fill((await box.inputValue()).replace('\nwhat = is this\n', '\n# kept by the test\n')); await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('status')).toHaveText('Saved, and in use'); await expect(file.locator('.t-com', { hasText: 'kept by the test' })).toBeVisible()
  // A file from elsewhere is shown to check before it is used.
  await page.getByLabel('Upload a config file').setInputFiles({ name: 'old.toml', mimeType: 'text/plain', buffer: Buffer.from('[settings]\ncheck = "never"\n') })
  await expect(page.getByRole('status')).toContainText('old.toml is here to check'); await expect(box).toHaveValue('[settings]\ncheck = "never"\n')
  await page.getByRole('button', { name: 'Cancel' }).click(); await expect(file).toContainText('kept by the test')
  await context.close()
})

test('how long clips of moments are is chosen or typed, and whether long moments are whole', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/settings/work'); const length = page.locator('#s-moment-length'), typed = length.getByRole('spinbutton'), whole = page.locator('#s-whole-moments')
  await expect(length.getByRole('button', { name: '10 s' })).toHaveAttribute('aria-pressed', 'true'); await expect(typed).toHaveValue('10')
  await typed.fill('12'); await typed.press('Enter'); await expect(length.locator('[aria-pressed=true]')).toHaveCount(0); await expect(whole.getByRole('button', { name: 'First 12 s' })).toHaveAttribute('aria-pressed', 'true')
  await typed.fill('1'); await typed.press('Enter'); await page.reload(); await expect(typed).toHaveValue('12')
  await whole.getByRole('button', { name: 'All of it' }).click(); await expect(whole.getByRole('button', { name: 'All of it' })).toHaveAttribute('aria-pressed', 'true')
  await length.getByRole('button', { name: '10 s' }).click(); await expect(typed).toHaveValue('10'); await whole.getByRole('button', { name: 'First 10 s' }).click(); await noSideScroll(page)
  // A clip made with that length is shown with what would change, and then made again.
  const id = await page.evaluate(async () => (await (await fetch('/api/v1/moments', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ scene: 11, seconds: 1, title: 'Kite' }) })).json()).moment.id)
  await expect.poll(async () => (await page.request.get(`/api/v1/moments/${id}/clip`)).status(), { timeout: 60_000 }).toBe(200)
  await typed.fill('4'); await typed.press('Enter'); const again = page.locator('#s-remake-clips'), dry = again.getByRole('group', { name: 'What would change' })
  await expect(whole.getByRole('button', { name: 'First 4 s' })).toBeVisible(); await again.getByRole('button', { name: 'See what would change' }).click()
  await expect(dry).toContainText('from 10 to 4 s'); const kite = dry.locator('details').filter({ hasText: 'Kite' }); await kite.locator('summary').click()
  await expect(kite.getByRole('listitem').filter({ hasText: 'Kite' })).toContainText('10 s → 4 s'); await noSideScroll(page)
  await dry.getByRole('button', { name: /^Make \d+ clips? again$/ }).click(); await expect(again.getByRole('status')).toContainText('again in the background')
  await expect.poll(async () => (await (await page.request.get('/api/v1/moments/clips/remake')).json()).clips, { timeout: 60_000 }).toBe(0)
  await again.getByRole('button', { name: 'See what would change' }).click(); await expect(again.getByRole('status')).toContainText('Every clip Alcova made has the length set above')
  expect(await page.evaluate(async id => (await fetch(`/api/v1/moments/${id}`, { method: 'DELETE' })).ok, id)).toBe(true); await length.getByRole('button', { name: '10 s' }).click(); await expect(typed).toHaveValue('10')
  await context.close()
})

test('what Alcova makes is moved to another folder, and back', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  const disk = mkdtempSync(join(tmpdir(), 'alcova-disk-'))
  await page.goto('/#/settings/storage'); await expect(page.locator('main h2:visible').first()).toHaveText('Storage')
  const all = page.locator('#s-all'), covers = page.locator('#s-pictures'); await expect(covers).toContainText('files'); await noSideScroll(page)
  const data = (await all.locator('.path').textContent())!; await expect(page.getByRole('button', { name: 'Back to the data folder' })).toHaveCount(0)
  await all.getByRole('button', { name: 'Choose a folder for everything' }).click(); await expect(all).toContainText('Choose an empty folder')
  const path = all.getByRole('textbox', { name: 'Folder on the server' }), use = all.getByRole('button', { name: 'Use this folder' }); await expect(use).toBeVisible()
  await path.fill(data); await all.getByRole('button', { name: 'Open' }).click(); await use.click(); await expect(all.getByRole('alert')).toContainText('data folder')
  await path.fill(disk); await all.getByRole('button', { name: 'Open' }).click(); await use.click()
  await expect(all.locator('.path')).toHaveText(disk, { timeout: 30_000 }); await expect(page.getByText('Moving files')).toHaveCount(0); await noSideScroll(page)
  expect(readdirSync(join(disk, 'pictures')).length).toBeGreaterThan(0)
  // Pictures come from there now.
  await page.goto('/#/scenes'); const card = page.locator('.card img').first(); await expect(card).toBeVisible(); await expect.poll(() => card.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0)
  await page.goto('/#/settings/storage'); await page.getByRole('button', { name: 'Covers and photos back to the data folder' }).click()
  await expect(covers.locator('.path')).toHaveText(data, { timeout: 30_000 }); await expect(all.locator('.path')).toContainText('More than one folder'); expect(existsSync(join(disk, 'pictures'))).toBe(false)
  await all.getByRole('button', { name: 'Back to the data folder' }).click(); await expect(all.locator('.path')).toHaveText(data, { timeout: 30_000 })
  await expect.poll(() => readdirSync(disk)).toEqual([]); rmSync(disk, { recursive: true })
  await context.close()
})

test('tags are changed, merged and tidied, and all of it is undone', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/tag/8'); await expect(page.locator('.tline h1')).toHaveText('Rainy')
  await page.getByRole('button', { name: 'Edit' }).click()
  const d = page.getByRole('dialog', { name: 'Edit tag' })
  await d.getByLabel('Category').fill('Weather'); await d.getByLabel('Other names').fill('Wet'); await d.getByLabel('Other names').press('Enter')
  await d.getByLabel('Above it').fill('pla'); await d.locator('.sug button', { hasText: 'Place' }).click()
  // What is above it can't also go below it, and two tags can't have one name.
  await d.getByLabel('Below it').fill('mood'); await expect(d.locator('.sug')).toContainText('No tag has that name'); await d.getByLabel('Below it').fill('')
  await d.getByLabel('Name', { exact: true }).fill('beach'); await d.getByRole('button', { name: 'Save' }).click(); await expect(d.getByRole('alert')).toHaveText('Another tag has this name. Merge them instead')
  await d.getByLabel('Name', { exact: true }).fill('Rainy'); await d.getByRole('button', { name: 'Save' }).click(); await expect(d).toHaveCount(0)
  await expect(page.locator('.tfacts')).toContainText('Weather'); await expect(page.locator('.aka')).toContainText('Wet'); await expect(page.locator('.trel')).toContainText('Place')
  await page.getByRole('status').getByRole('button', { name: 'Undo' }).click(); await expect(page.locator('.tfacts')).not.toContainText('Weather')
  // Several merged into one; the one that goes takes everything with it, and comes back.
  await page.goto('/#/tags'); await page.getByRole('button', { name: 'Select several' }).click()
  for (const n of ['Sunset', 'Morning']) await page.locator('.tile', { hasText: n }).locator('.tname').click()
  await page.locator('#bulk').getByRole('button', { name: 'Merge' }).click()
  const m = page.getByRole('dialog', { name: 'Merge 2 tags' }); await m.getByLabel(/Sunset/).check(); await m.getByRole('button', { name: 'Merge' }).click()
  await expect(page.locator('.tile', { hasText: 'Morning' })).toHaveCount(0); await expect(page.locator('main h1:visible')).toContainText('14')
  await page.getByRole('status').getByRole('link', { name: 'See what changed' }).click()
  await expect(page.locator('main')).toContainText('Merged tags'); await expect(page.locator('main')).toContainText('Morning')
  await page.goBack(); await page.getByRole('status').getByRole('button', { name: 'Undo' }).click(); await expect(page.locator('.tile', { hasText: 'Morning' })).toBeVisible()
  // Tidy up lists what may be untidy, and deletes what is chosen.
  await page.getByRole('link', { name: 'Tidy up' }).click()
  const loose = page.getByRole('region', { name: 'Not in the tree' }); await expect(loose).toContainText('Red door')
  await loose.getByRole('button', { name: /Red door/ }).click(); await loose.getByRole('button', { name: 'Delete 1' }).click()
  await page.getByRole('dialog', { name: 'Delete 1 tag' }).getByRole('button', { name: 'Delete' }).click()
  await expect(loose).not.toContainText('Red door'); await page.getByRole('status').getByRole('button', { name: 'Undo' }).click(); await expect(loose).toContainText('Red door')
  // Tags the service has are linked to it, take its names, and are sorted in its categories.
  await expect(page.locator('.svc1')).toContainText('Compared with the 6 tags of')
  // Several groups that are one tag there are merged at once, and put back at once.
  const one = page.getByRole('region', { name: /^One tag on/ }); await expect(one.locator('.tidyrow')).toHaveCount(2)
  // The marked one stays, and another can be marked. The window for one group starts with that one.
  const row = one.locator('.tidyrow').first(), names = row.locator('.stay1 button'), other = (await names.nth(1).textContent())!.trim(); await expect(names.nth(0)).toHaveAttribute('aria-pressed', 'true')
  await names.nth(1).click(); await expect(names.nth(1)).toHaveAttribute('aria-pressed', 'true'); await expect(names.nth(0)).toHaveAttribute('aria-pressed', 'false'); await row.getByRole('button', { name: 'Merge', exact: true }).click()
  await expect(page.getByRole('dialog').getByRole('radio', { checked: true })).toHaveAccessibleName(new RegExp('^' + other)); await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click(); await names.nth(0).click()
  await one.getByRole('button', { name: 'Choose all' }).click(); await one.getByRole('button', { name: 'Merge 2' }).click()
  await expect(page.getByRole('status')).toContainText('Merged 2 groups'); await expect(one).toHaveCount(0)
  await page.getByRole('status').getByRole('button', { name: 'Undo' }).click(); await expect(one.locator('.tidyrow')).toHaveCount(2)
  const also = page.getByRole('region', { name: /^Also on/ }); await expect(also.locator('.tidyrow')).toHaveCount(8)
  await expect(also.getByRole('link', { name: 'Sunsets' })).toHaveAttribute('href', 'http://127.0.0.1:8651/tags/t2')
  await also.getByRole('button', { name: 'Choose all' }).click(); await also.getByRole('button', { name: 'Link 8' }).click()
  await expect(page.getByRole('status')).toContainText('Linked 8 tags'); await expect(also).toHaveCount(0)
  await page.goto('/#/tags'); await page.getByRole('button', { name: 'Tree' }).click()
  const tree = page.getByRole('tree', { name: 'Tags' })
  await tree.getByRole('button', { name: 'Open Scene' }).click(); await tree.getByRole('button', { name: 'Open Location' }).click()
  await expect(tree.getByRole('treeitem').filter({ hasText: 'Beach' })).toBeVisible(); await tree.getByRole('button', { name: 'Open Time of day' }).click(); await expect(tree).toContainText('Sunsets')
  await page.goto('/#/changes'); await page.getByRole('link', { name: /Linked tags/ }).first().click(); await page.getByRole('button', { name: 'Undo' }).first().click()
  await page.goto('/#/tags'); await page.getByRole('button', { name: 'Groups' }).click(); await expect(page.locator('.tile', { hasText: 'Sunset' })).toHaveText(/^Sunset\d/)
  await context.close()
})

test('a moment is added on its scene, edited, found by its length, removed, put back and removed', async ({ browser }) => {
  const context = await browser.newContext({ storageState: 'test-results/signed-in.json' }), page = await context.newPage()
  await page.goto('/#/scene/11'); await page.getByRole('tab', { name: 'Moments' }).click(); const marks = page.locator('section.marks')
  await marks.getByRole('button', { name: 'Add a moment' }).click()
  const d = page.getByRole('dialog', { name: 'Add a moment' }); await expect(d.getByLabel('Add a tag')).toBeFocused(); if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/moment-add.png` })
  await expect(d.getByLabel('Start, time')).toHaveValue(/^0:0\d\.\d$/)
  await d.getByLabel('Start, time').fill('0:10'); await d.getByLabel('Start, time').press('Enter')
  await d.getByRole('button', { name: 'Add an end' }).click(); await expect(d.getByLabel('End, time')).toHaveValue('0:20.0')
  for (let i = 0; i < 5; i++) await d.getByRole('slider', { name: 'End, far' }).press('ArrowLeft'); await expect(d.getByLabel('End, time')).toHaveValue('0:15.0')
  await d.getByLabel('Title').fill('Kite'); await d.getByLabel('Add a tag').fill('boa'); await d.locator('.sug button', { hasText: 'Boat' }).click()
  await d.getByLabel('Add a tag').fill('pic'); await d.locator('.sug button', { hasText: 'Picnic' }).click()
  await d.getByRole('button', { name: 'Make Picnic the main tag' }).click(); await expect(d.locator('.ec').first()).toContainText('Picnic')
  await d.getByRole('button', { name: 'Save' }).click(); await expect(d).toHaveCount(0)
  await expect(marks.locator('.mk')).toHaveCount(1); await expect(marks.locator('.mk .len')).toHaveText('0:10–0:15')
  // A quick one beside it: only its tag, kept by the server at the start, where the video is. Then it goes again.
  await page.locator('.player').getByRole('button', { name: 'Add a moment (a)' }).click(); const q = page.getByRole('dialog', { name: 'Quick moment' })
  await q.getByLabel('Tag', { exact: true }).fill('beach'); await q.getByLabel('Tag', { exact: true }).press('Enter'); await expect(q).toHaveCount(0)
  await expect(marks.locator('.mk')).toHaveCount(2); await expect(marks.locator('.mk .what').first()).toHaveText('Beach'); await expect(page.locator('.player .tick2')).toHaveCount(2)
  await marks.getByRole('button', { name: /^Edit Beach at/ }).click(); await page.getByRole('dialog', { name: 'Edit moment' }).getByRole('button', { name: 'Remove', exact: true }).click(); await expect(marks.locator('.mk')).toHaveCount(1)
  // Earlier by a tenth of a second at a time, and the title goes: then its main tag names it.
  await marks.getByRole('button', { name: 'Edit Kite at 0:10' }).click()
  const e = page.getByRole('dialog', { name: 'Edit moment' })
  await expect(e.getByLabel('Start, time')).toHaveValue('0:10.0')
  for (let i = 0; i < 3; i++) await e.getByRole('slider', { name: 'Start, near' }).press('ArrowLeft')
  await expect(e.getByLabel('Start, time')).toHaveValue('0:09.7'); await e.getByLabel('Title').fill('')
  await e.getByRole('button', { name: 'Save' }).click(); await expect(e).toHaveCount(0)
  await expect(marks.locator('.mk .what')).toHaveText('Picnic')
  // On the Moments page, by its own length.
  await page.goto('/#/moments'); await page.locator('#side').getByLabel('Moment length from').fill('5'); await page.locator('#side').getByLabel('Moment length from').press('Enter')
  const card = page.locator('.mark1:visible')
  await expect(card).toHaveCount(1); await expect(card).toContainText('Picnic')
  await card.getByRole('button', { name: 'Edit Picnic' }).click()
  await page.getByRole('dialog', { name: 'Edit moment' }).getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(card).toHaveCount(0); await page.getByRole('status').getByRole('button', { name: 'Undo' }).click(); await expect(card).toHaveCount(1)
  // And from its scene, which is how it was before.
  await page.goto('/#/scene/11'); await marks.getByRole('button', { name: /^Edit Picnic/ }).click()
  await page.getByRole('dialog', { name: 'Edit moment' }).getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(marks.locator('.mk')).toHaveCount(0); await expect(page.getByRole('status')).toContainText('Moment removed')
  await context.close()
})

test('saved filters open imported scenes and keep each page separate', async ({ browser }) => {
  const page = await browser.newPage({ storageState: 'test-results/signed-in.json' })
  const side = page.locator('#side'), saved = side.getByRole('group', { name: 'Saved filters' })
  const button = (name: string) => saved.getByRole('button', { name, exact: true })
  await page.goto('/')
  await button('Saved filters').click(); await button('At the beach').click()
  await expect(side.getByRole('button', { name: 'Remove At the beach' })).toBeVisible()
  for (const [path, label] of [['performers', 'Favourites'], ['tags', 'With moments'], ['moments', 'Not watched yet']]) {
    await page.goto('/#/' + path)
    const choice = side.getByLabel(label, { exact: true })
    await choice.check()
    await button('Save current filter').click(); await saved.getByLabel('Filter name').fill('My list'); await button('Save').click()
    await expect(button('My list')).toBeVisible()
    await expect(button('At the beach')).toHaveCount(0)
    await choice.uncheck(); await button('My list').click()
    await expect(choice).toBeChecked()
    await button('Saved filters').click(); await button('Manage My list').click()
    await button('Delete').click(); await button('Delete').click()
    await expect(button('Saved filters')).toBeEnabled()
    await expect(button('My list')).toHaveCount(0)
  }
  await page.close()
})

test('Stash is connected, previewed, copied in the background, and the copy is undone under Changes', async ({ browser }) => {
  const page = await browser.newPage({ storageState: 'test-results/signed-in.json', viewport: { width: 390, height: 844 } })
  const before = await (await page.request.post('/api/v1/scenes/query', { data: { limit: 1 } })).json()
  await page.goto('/#/settings/stash')
  await page.getByLabel('Stash address').fill('127.0.0.1:8652/graphql/')
  await page.getByLabel('API key').fill('wrong')
  await page.getByRole('button', { name: 'Connect' }).click()
  await expect(page.getByRole('alert')).toContainText('API key')
  await page.getByLabel('API key').fill('made-up-key')
  await page.getByRole('button', { name: 'Connect' }).click()
  // The preview: what is there, where its folder is here, and what stays behind. Nothing is written yet.
  await expect(page.locator('.counts').getByText('150', { exact: true })).toBeVisible()
  const here = page.getByLabel('Here', { exact: true })
  await expect(here).toHaveValue('/stash')
  await expect(page.getByText(/^0 of \d+ files tried are there/)).toBeVisible()
  await page.getByRole('button', { name: 'Browse folders' }).click()
  await page.getByLabel('Folder on the server').fill(resolve('test-library'))
  await page.getByRole('button', { name: 'Open', exact: true }).click()
  await page.locator('.folders').getByRole('button', { name: 'videos', exact: true }).click()
  await page.getByRole('button', { name: 'Use this folder' }).click()
  await expect(here).toHaveValue(resolve('test-library/videos'))
  await expect(page.getByText("149 of 150 files tried are there.")).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Stays in Stash' })).toBeVisible()
  expect((await (await page.request.get('/api/v1/stash')).json()).copied).toBeNull()
  const secret = await (await page.request.get('/api/v1/stash')).text()
  expect(secret).not.toContain('made-up-key')
  await page.getByRole('button', { name: 'Copy everything' }).click()
  // Leaving and coming back finds the same copy, done or still going, and doesn't start another.
  await page.goto('/#/settings/look')
  await page.goto('/#/settings/stash')
  await expect(page.getByRole('status')).toHaveText('Copied from Stash', { timeout: 30_000 })
  await page.reload()
  await expect(page.getByRole('status')).toHaveText('Copied from Stash')
  expect((await (await page.request.get('/api/v1/stash')).json()).copy.route).toBe('download')
  const row = page.getByRole('row', { name: /^Scenes/ })
  await expect(row.getByRole('cell')).toHaveText(['0', '150', '0'])
  expect((await (await page.request.post('/api/v1/scenes/query', { data: { limit: 1 } })).json()).total).toBe(before.total)
  // Kept in sync from then on: a sync right away finds nothing new and writes nothing; turned off, none starts by itself.
  const keep = page.getByRole('switch', { name: 'Keep in sync' })
  await expect(keep).toHaveAttribute('aria-checked', 'true')
  await expect(page.getByText(/^Next sync at /)).toBeVisible()
  await page.getByRole('button', { name: 'Sync now' }).click()
  await expect(page.getByText(/^Synced .* Nothing changed in Stash\.$/)).toBeVisible({ timeout: 30_000 })
  await keep.click()
  await expect(keep).toHaveAttribute('aria-checked', 'false')
  await expect(page.getByText(/^Next sync/)).toHaveCount(0)
  await expect(page.getByLabel('How often')).toHaveCount(0)
  // Sending back: a dry run of what changed here, and only then does it go to Stash.
  const send = page.getByRole('switch', { name: 'Two-way sync' })
  await expect(send).toHaveAttribute('aria-checked', 'false')
  const tag = (await (await page.request.get('/api/v1/tags')).json()).tags[0]
  expect(await page.evaluate(async ([id, name]) => (await fetch(`/api/v1/tags/${id}`, { method: 'PATCH', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name }) })).status, [tag.id, tag.name + ' sent'])).toBe(200)
  await page.reload()
  await expect(page.getByText('Not in sync: 1 change here isn’t in Stash.')).toBeVisible()
  await send.click()
  const dry = page.getByLabel('What would go to Stash')
  await expect(dry.getByText(`${tag.name} → ${tag.name} sent`)).toBeVisible()
  await expect(dry.getByText('Goes to Stash')).toBeVisible()
  await page.getByRole('button', { name: 'Send these, and keep sending' }).click()
  await expect(send).toHaveAttribute('aria-checked', 'true')
  await expect(page.getByText(/^Sent 1 change /)).toBeVisible({ timeout: 30_000 })
  await expect(page.getByText(/^In sync as of the sync /)).toBeVisible()
  // The old name goes back the same way, so both sides end as they began for the tests after this one.
  expect(await page.evaluate(async ([id, name]) => (await fetch(`/api/v1/tags/${id}`, { method: 'PATCH', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name }) })).status, [tag.id, tag.name])).toBe(200)
  await page.reload()
  await expect(page.getByText('Not in sync: 1 change here goes with the next sync.')).toBeVisible()
  await page.getByRole('button', { name: 'Sync now' }).click()
  await expect(page.getByText(/^In sync as of the sync /)).toBeVisible({ timeout: 30_000 })
  await send.click()
  await expect(send).toHaveAttribute('aria-checked', 'false')
  // Moving for good says first what it does, and can be cancelled. Then Alcova has its own copy of what Stash made.
  await page.getByRole('button', { name: 'See what it does' }).click()
  const move = page.getByRole('group', { name: 'Before you move' })
  await expect(move.getByLabel(/^Copy \d+ files with previews and pictures \(/)).toBeChecked()
  await expect(move.getByText(/^What changed in Stash since the sync /)).toBeVisible()
  await noSideScroll(page)
  await move.getByRole('button', { name: 'Cancel' }).click()
  await expect(move).toHaveCount(0)
  // Clips of moments are made anew unless they are to be copied. The made-up Stash has none, so the answer says it has.
  await page.route('**/api/v1/stash/leave', async r => { const b = await (await r.fetch()).json(); await r.fulfill({ json: { ...b, files: b.files + 40, bytes: b.bytes + 9e6, clips: 40, clip_bytes: 9e6, new_clip_bytes: 24e6 } }) })
  await page.getByRole('button', { name: 'See what it does' }).click()
  const kinds = move.getByRole('group', { name: 'Clips of moments' }), files = async () => Number((await move.getByText(/^Copy \d+ files/).innerText()).match(/\d+/)![0])
  await expect(kinds.getByRole('button', { name: 'Make new ones' })).toHaveAttribute('aria-pressed', 'true'); await expect(move).toContainText('about 24 MB'); const some = await files()
  await noSideScroll(page); await kinds.getByRole('button', { name: 'Copy Stash’s' }).click(); await expect(move).toContainText('Kept as they are, 9.0 MB'); expect(await files()).toBe(some + 40)
  await page.unroute('**/api/v1/stash/leave'); await move.getByRole('button', { name: 'Cancel' }).click()
  await page.getByRole('button', { name: 'See what it does' }).click()
  await move.getByRole('button', { name: 'Move for good' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Alcova is the only home now' })).toBeVisible({ timeout: 30_000 })
  await expect(page.getByText(/^\d+ files with previews and pictures came along\./)).toBeVisible()
  await expect(keep).toHaveCount(0)
  await noSideScroll(page)
  const left = await (await page.request.get('/api/v1/stash')).json()
  expect([left.has_key, left.sync, left.left.skipped]).toEqual([false, null, 0])
  // The same Stash can be connected again, and then waits to be told to sync.
  await page.getByRole('button', { name: 'Connect again' }).click()
  await page.getByLabel('API key').fill('made-up-key')
  await page.getByRole('button', { name: 'Connect', exact: true }).click()
  await expect(keep).toHaveAttribute('aria-checked', 'false')
  await noSideScroll(page)
  await page.getByRole('link', { name: 'Review or undo' }).click()
  await expect(page.getByText('Brought from Stash')).toBeVisible()
  await page.getByRole('button', { name: 'Undo all' }).click()
  await expect(page.getByText('all of it was undone')).toBeVisible()
  expect((await (await page.request.get('/api/v1/stash')).json()).copied).toBeNull()
  expect(await page.evaluate(async () => (await fetch('/api/v1/stash/key', { method: 'DELETE' })).status)).toBe(204)
  await page.close()
})

// docs/guide.md, step by step. Another person can't be added in the app yet, so the one who can only look is put in beside it.
const people = (sql: string) => execFileSync('python3', ['-c', 'import sqlite3,sys\nc=sqlite3.connect(sys.argv[1],timeout=30); c.execute("PRAGMA foreign_keys=ON"); c.execute(sys.argv[2]); c.commit()', 'test-library/data/alcova.db', sql])
for (const who of ['the administrator', 'someone who can only look'] as const) test(`the user guide can be followed by ${who}`, async ({ browser }) => {
  test.slow()
  const edits = who === 'the administrator'
  const context = await browser.newContext(edits ? { storageState: 'test-results/signed-in.json' } : {}), page = await context.newPage()
  // A step that can't be done says which, instead of using up the whole test.
  page.setDefaultTimeout(10_000)
  const press = (name: string | RegExp, on = page.locator('body')) => on.getByRole('button', { name, exact: typeof name === 'string' }).first().click()
  try {
    if (!edits) {
      people("INSERT INTO people(name,password,role,can_edit,created_at) SELECT 'Guest',password,'member',0,0 FROM people WHERE id=1")
      await page.goto('/'); await page.getByLabel('Name').fill('Guest'); await page.getByLabel('Password').fill('made-up password'); await press('Sign in')
    } else await page.goto('/')
    const cards = page.locator('#main .card'), side = page.locator('#side'), menu = page.locator('#menu'); await expect(cards.first()).toBeVisible()
    const all = await total(page).textContent()

    // Browse
    await page.getByLabel('Sort', { exact: true }).selectOption({ label: 'Date added' }); await press(/^Sort direction/)
    await page.locator('#q').fill('harbour'); await expect(total(page)).not.toHaveText(all!); await page.locator('#q').fill(''); await expect(total(page)).toHaveText(all!)
    await page.goto('/#/scene/11'); await press('Favourite'); await expect(page.getByRole('button', { name: 'Favourite' })).toHaveAttribute('aria-pressed', 'true'); await press('Favourite')

    // Filter
    await page.goto('/#/scenes'); const tags = side.locator('details').filter({ has: page.locator('summary', { hasText: /^\s*Tags(?! of)/ }) }); if ((await tags.getAttribute('open')) == null) await tags.locator('summary').click(); await press(/^Beach/, side); await expect(total(page)).not.toHaveText(all!); await press('Exclude Boat', side)
    await press('Or a second filter…', side); await press(/^Forest/, side); await expect(page.locator('#main .head .or').first()).toHaveText('or')

    // Save a filter. The list stays open after saving, and closes when one is used.
    const listed = async () => { const t = side.locator('.saved .toggle'); if ((await t.getAttribute('aria-expanded')) !== 'true') await t.click() }
    await press('Save current filter', side); await side.getByLabel('Filter name').fill('From the guide'); await press('Save', side)
    await press('Clear', side); await expect(total(page)).toHaveText(all!)
    await listed(); await press('From the guide', side); await expect(total(page)).not.toHaveText(all!)
    const seen = side.locator('details').filter({ has: page.locator('summary', { hasText: /^\s*Watched/ }) }); if ((await seen.getAttribute('open')) == null) await seen.locator('summary').click()
    await side.getByLabel('Not watched yet', { exact: true }).check(); await expect(side.getByText('Edited')).toBeVisible()
    const list = side.getByRole('button', { name: 'Manage From the guide' }); await listed(); await list.click(); await press('Update', side); await press('Update', side); await expect(side.getByText('Edited')).toHaveCount(0)
    await listed(); await list.click(); await press('Delete', side); await press('Delete', side); await expect(side.getByText('From the guide')).toHaveCount(0); await press('Clear', side)

    // Play
    await page.goto('/#/scene/11'); const player = page.locator('.player'), video = player.locator('video'); await expect(player).toBeVisible()
    for (const n of ['Back 10 seconds', 'Forward 10 seconds', 'Full screen (f)']) await expect(player.getByRole('button', { name: n })).toBeAttached()
    await player.click({ position: { x: 120, y: 200 } }); await expect.poll(() => video.evaluate(v => (v as HTMLVideoElement).paused)).toBe(false)
    await player.click({ position: { x: 120, y: 200 } }); await expect.poll(() => video.evaluate(v => (v as HTMLVideoElement).paused)).toBe(true)

    if (!edits) {
      // The rest isn't there for someone who can only look, not in the menu either.
      for (const n of [/^Add a moment/, 'Edit', 'Find details']) await expect(page.getByRole('button', { name: n })).toHaveCount(0)
      await page.locator('.menub').first().click(); await expect(menu.getByRole('link', { name: 'Settings' })).toBeVisible()
      await expect(menu.getByRole('link', { name: /^Library/ })).toHaveCount(0)
      await page.goto('/#/tags'); await expect(page.locator('.tile').first()).toBeVisible(); await expect(page.getByRole('link', { name: 'Tidy up' })).toHaveCount(0)
      await page.goto('/#/settings/account'); await expect(page.getByRole('heading', { name: 'Account' }).first()).toBeVisible()
      for (const n of ['Folders and files', 'Metadata']) await expect(page.locator('#main').getByRole('link', { name: n })).toHaveCount(0)
      return
    }

    // Add a moment
    await page.getByRole('tab', { name: 'Moments' }).click()
    const marks = page.locator('section.marks'), had = await marks.locator('.mk').count()
    await player.hover(); await press('Add a moment (a)', player); const quick = page.getByRole('dialog', { name: 'Quick moment' })
    await quick.getByLabel('Tag', { exact: true }).fill('beach'); await press('Save', quick); await expect(marks.locator('.mk')).toHaveCount(had + 1)
    await press(/^Edit Beach at/, marks); const whole = page.getByRole('dialog', { name: 'Edit moment' }); await expect(whole.getByRole('button', { name: 'Here' }).first()).toBeVisible(); await press('Remove', whole)
    await expect(marks.locator('.mk')).toHaveCount(had); await press('Undo', page.getByRole('status').filter({ hasText: 'Moment removed' })); await expect(marks.locator('.mk')).toHaveCount(had + 1)
    await press(/^Edit Beach at/, marks); await press('Remove', whole); await expect(marks.locator('.mk')).toHaveCount(had)

    // Fix a match: not sure what it is, then the wrong one, looked up again from its page.
    await page.goto('/#/new'); const one = page.getByRole('region', { name: /^Review / }); await expect(page.getByText(/^(Is this it\?|Nothing found)/).first()).toBeVisible()
    await one.getByRole('textbox', { name: /^Other words for/ }).fill('golden kites'); await press('Search', one)
    await expect(one).toContainText('Match 1 of 2'); if ((await one.locator('.cand').textContent())!.includes('part two')) await press('Show the other match', one)
    // Help is offered with the first match there is, once, and stays behind the question mark.
    const help = page.getByRole('region', { name: 'Help', exact: true })
    const tour = page.locator('.tour'), first = /Say this just came in|This is your file/, before = await one.locator('.fn').textContent()
    await page.emulateMedia({ reducedMotion: 'reduce' }); await press('Show me', help); await expect(tour).toContainText(first, { timeout: 15000 }); await expect(help).toHaveCount(0)
    for (const n = +(await tour.locator('small').textContent())!.split(' of ')[1], i = { at: 2 }; i.at <= n; i.at++) { await press('Next', tour); await expect(tour).toContainText(`${i.at} of ${n}`, { timeout: 15000 }) }
    await press('Done', tour); await expect(tour).toHaveCount(0); await expect(one.locator('.fn')).toHaveText(before!); await page.reload(); await expect(one).toBeVisible(); await expect(help).toHaveCount(0)
    await press('Help with choosing a match'); await expect(tour).toContainText(first, { timeout: 15000 }); await page.keyboard.press('Escape'); await expect(page.locator('.tour')).toHaveCount(0); await expect(page.getByRole('button', { name: 'Help with choosing a match' })).toBeFocused()
    if ((await one.locator('.cand').textContent())!.includes('part two')) await press('Show the other match', one)
    await expect(one.getByRole('button', { name: 'Yes, use it' })).toBeDisabled(); await expect(one.getByRole('button', { name: 'Keep it without details' })).toBeVisible()
    const at = (await one.locator('a.nfile').getAttribute('href'))!, file = (await one.locator('.fn').textContent())!
    await press(/Ada Birch/, one); await press('Yes, use it', one); await expect(page.locator('.npart', { hasText: 'Filled in' }).locator(`a[href="${at}"]`)).toBeVisible()

    // Undo a change
    await page.locator('.menub').first().click(); await menu.getByRole('link', { name: /^Library/ }).click(); await page.getByRole('tab', { name: 'Changes' }).click(); await page.locator('.chr').first().click()
    await expect(page.locator('.chst').first()).toHaveText('Changed'); await expect(page.getByRole('button', { name: 'Undo all' })).toBeVisible(); await press('Undo', page.locator('.chc').first())
    await expect(page.locator('.chst').first()).toHaveText('Undone')
    await page.goto('/' + at); await press('Edit'); const edit = page.getByRole('dialog', { name: 'Edit scene' })
    await edit.getByLabel('Look up').fill('golden kites'); await press('Find details', edit); await press('Use this', edit); await expect(edit.getByRole('button', { name: /^Save/ })).toBeVisible(); await press('Cancel', edit)
    // As it was, for the tests after this one: nothing found for it.
    await page.goto('/#/new'); const waiting = page.locator('.iti-all'); if (await waiting.count()) { await waiting.locator('summary').click(); await waiting.getByRole('button', { name: file, exact: true }).click() }
    const again = page.getByRole('region', { name: `Review ${file}`, exact: true }); await press('No, search myself', again)
    await again.getByRole('textbox', { name: /^Other words for/ }).fill('zzzzz'); await press('Search', again); await expect(again).toContainText('Nothing found for those words')

    // Tidy up tags
    await page.goto('/#/tags'); await page.getByRole('link', { name: 'Tidy up' }).click()
    const loose = page.getByRole('region', { name: 'Not in the tree' }); await press(/Red door/, loose); await press('Delete 1', loose); await press('Delete', page.getByRole('dialog', { name: 'Delete 1 tag' }))
    await expect(page.getByRole('link', { name: 'See what changed' })).toBeVisible(); await press('Undo', page.getByRole('status')); await expect(loose).toContainText('Red door')

    // Add videos, and look up details: up to the last step, as other tests do that.
    await page.goto('/#/settings/libraries'); await press('Add folder'); await expect(page.getByRole('button', { name: 'Use this folder' })).toBeVisible()
    for (const n of ['Every 5 minutes', 'Look now']) await expect(page.getByRole('button', { name: n })).toBeVisible()
    await press(/^Remove /, page.locator('.library')); await expect(page.locator('.before-removing')).toContainText('with their ratings and history'); await press('Keep')
    await page.goto('/#/settings/metadata'); await press(/^Add key for/); await expect(page.getByRole('button', { name: 'Save key' })).toBeVisible()
    for (const n of ['Fill in', 'Ask me', 'Do nothing']) await expect(page.getByRole('group', { name: 'When a scan finds new files' }).getByRole('button', { name: n })).toBeVisible()
    await page.goto('/#/scenes'); await press('Select several'); await cards.first().click(); await press('Find details'); await expect(page.getByRole('dialog', { name: 'Find details' }).getByRole('button', { name: 'Start' })).toBeEnabled()
  } finally { await context.close(); if (!edits) people("DELETE FROM people WHERE name='Guest'") }
})
