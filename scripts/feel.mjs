#!/usr/bin/env node
// How fast Alcova feels, in a browser on the made-up library: node scripts/feel.mjs PROGRAM [ROUNDS] [--json FILE] [--than FILE] [--where]
//
// Measures from the press to the picture on the screen: choosing a filter, jumping down the list, opening a scene, the first
// picture of a video after Play, and going Back. Each round has a browser that has never been here (cold), and then does the
// same again (warm). The scenes and filters are the same ones each time. Build PROGRAM with --release, close what else is
// busy, and compare only runs from one computer: about 3 minutes for 25 rounds.
// --json keeps the numbers, and --than compares with ones kept before. Slower means the median is both 20% and 10 ms more; only
// what is slower in two runs in a row is worth looking into.
//
// --where says what the time of each step went on, the biggest first, from the browser's own record of its work. Every moment of
// a step counts once: what the page was working on, or else what it was waiting for. Keeping that record takes time too, so
// these numbers aren't for comparing with ones made without it.
//
// Server is the time the server took over the questions of that step, seen from the browser. Page is the rest: the browser's
// own work, waiting for the screen, and pictures. Sent is what came over the network and was complete; a video that is still
// coming in isn't in it.
import { execFileSync, spawn } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, openSync, rmSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { loadavg, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
const here = resolve(import.meta.dirname), args = process.argv.slice(2), option = name => args.includes(name) ? args.splice(args.indexOf(name), 2)[1] : null, json = option('--json'), than = option('--than'), where = args.includes('--where') && !!args.splice(args.indexOf('--where'), 1)
const [given, count = '25'] = args, rounds = +count
if (!given || !(rounds >= 1)) { console.error('node scripts/feel.mjs PROGRAM [ROUNDS] [--json FILE] [--than FILE] [--where]'); process.exit(2) }
if (where && (json || than)) { console.error('--where is for looking, not for comparing: leave out --json and --than'); process.exit(2) }
const before = than && JSON.parse(readFileSync(than, 'utf8')).rows
const { chromium } = createRequire(join(here, '../server/web/package.json'))('@playwright/test')
const program = resolve(given), dir = mkdtempSync(join(tmpdir(), 'alcova-feel-')), lib = join(dir, 'library'), port = 8656, base = `http://127.0.0.1:${port}`
const sql = q => execFileSync('python3', ['-c', 'import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.executescript(sys.argv[2]); c.commit()', join(lib, 'data/alcova.db'), q])
let server, browser
const stop = async () => { await browser?.close().catch(() => {}); if (server && server.exitCode == null) { const gone = new Promise(ok => server.once('exit', ok)); server.kill(); await gone } rmSync(dir, { recursive: true, force: true }) }

/** Runs in the page: does something, and waits until what was asked for has been drawn. */
const measure = async ([act, done]) => {
  const drawn = () => new Promise(ok => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => ok(performance.now()); c.port2.postMessage(0) }))
  const run = f => Function('state', f), state = {}
  performance.clearResourceTimings(); performance.setResourceTimingBufferSize(2000)
  performance.clearMarks(); performance.mark('feel:start'); const t = performance.now(); run(act)(state)
  let end = t; const ready = run(done)
  while (!ready(state)) { if (performance.now() - t > 15000) throw new Error('it took more than 15 s: ' + done); end = await drawn() }
  end = await drawn(); performance.mark('feel:end')
  const asked = performance.getEntriesByType('resource').filter(r => r.startTime >= t && r.responseEnd && r.responseEnd <= end + 1), api = asked.filter(r => /\/api\/v1\/(?!pictures|events)/.test(r.name))
  // Questions that overlap count once.
  let busy = 0, till = 0
  for (const r of api.map(r => [r.requestStart, r.responseEnd]).sort((a, b) => a[0] - b[0])) { busy += Math.max(0, r[1] - Math.max(r[0], till)); till = Math.max(till, r[1]) }
  const waits = (l, kind) => l.map(r => ({ kind, name: new URL(r.name).pathname.replace('/api/v1', '').replace(/\/\d+/g, '/…'), from: r.startTime - t, to: r.responseEnd - t, thought: r.responseStart - r.requestStart, came: r.responseEnd - r.responseStart }))
  return { all: end - t, server: busy, sent: asked.reduce((n, r) => n + r.transferSize, 0), waits: [...waits(api, 'question'), ...waits(asked.filter(r => r.name.includes('/pictures/')), 'picture')] }
}
/** What the browser calls its work, and what that is. Anything else takes after what it is part of. */
const WORK = [
  ['Style and layout', /^(UpdateLayoutTree|RecalculateStyles|Layout|LayoutShift|HitTest|InvalidateLayout|.*computeIntersections)$/],
  ['Drawing', /^(PrePaint|Paint|PaintImage|Layerize|UpdateLayer|UpdateLayerTree|Commit|CompositeLayers|Draw.*)$/],
  ['Script', /^(EvaluateScript|FunctionCall|EventDispatch|TimerFire|FireAnimationFrame|FireIdleCallback|RunMicrotasks|ParseHTML|XHR.*|v8\..*|V8\..*|MinorGC|MajorGC|BlinkGC.*)$/],
]
const kindOf = name => WORK.find(w => w[1].test(name))?.[0]
/** Shares a step out: every moment goes to what the page's main thread was busy with, or else to what it waited for. */
function shared(events, waits) {
  const start = events.find(e => e.name === 'feel:start'), end = events.find(e => e.name === 'feel:end' && e.pid === start?.pid)
  if (!start || !end) throw new Error('the browser kept no record of a step')
  const out = {}, add = (k, us) => { if (us > 0) out[k] = (out[k] ?? 0) + us / 1000 }
  const work = events.filter(e => e.ph === 'X' && e.pid === start.pid && e.tid === start.tid && e.dur > 0 && e.ts < end.ts && e.ts + e.dur > start.ts).map(e => ({ name: e.name, from: Math.max(e.ts, start.ts), to: Math.min(e.ts + e.dur, end.ts) })).sort((a, b) => a.from - b.from || b.to - a.to)
  let at = start.ts; const inside = []
  const idle = (from, to) => {
    // For questions first: a picture is only asked for once the answer is there.
    const cuts = [from, to, ...waits.flatMap(w => [start.ts + w.from * 1000, start.ts + w.to * 1000])].filter(x => x >= from && x <= to).sort((a, b) => a - b)
    for (let i = 1; i < cuts.length; i++) { const m = (cuts[i - 1] + cuts[i]) / 2, on = k => waits.some(w => w.kind === k && start.ts + w.from * 1000 < m && m < start.ts + w.to * 1000); add(on('question') ? 'Waiting for an answer' : on('picture') ? 'Waiting for pictures' : 'Waiting for the screen', cuts[i] - cuts[i - 1]) }
  }
  const upTo = to => { if (to <= at) return; if (inside.length) add(inside.at(-1).kind, to - at); else idle(at, to); at = to }
  for (const e of work) {
    while (inside.length && inside.at(-1).to <= e.from) { upTo(inside.at(-1).to); inside.pop() }
    upTo(e.from); inside.push({ to: Math.min(e.to, inside.at(-1)?.to ?? Infinity), kind: kindOf(e.name) ?? inside.at(-1)?.kind ?? 'The browser itself' })
  }
  while (inside.length) { upTo(inside.at(-1).to); inside.pop() }
  upTo(end.ts)
  return out
}
const number = "document.querySelector('#main .head h1 .n').textContent"
const seen = "e => e && e.checkVisibility() && e.getBoundingClientRect().bottom > 0 && e.getBoundingClientRect().top < innerHeight"
const covers = `(() => { const c = [...document.querySelectorAll('#main .grid .card')].filter(${seen}); return c.length > 0 && c.every(e => { const i = e.querySelector('img'); return !i || (i.complete && i.naturalWidth) }) })()`
const tag = name => `[...document.querySelectorAll('#side li .yes')].find(b => b.querySelector('.what').textContent === ${JSON.stringify(name)}).click()`
const steps = {
  'Choose a filter': n => [`state.was = ${number}; ${tag(n % 2 ? 'Beach' : 'City')}`, `return ${number} !== state.was && ${covers}`],
  'Jump down the list': () => ["scrollTo(0, 1e6)", `return scrollY > 2000 && ${covers}`],
  'Open a scene': () => ["document.querySelector('#main .card[data-id=\"4\"] .cover').click()", "return !!document.querySelector('.facts2 h1')?.textContent && !!document.querySelector('.player')"],
  'First picture of a video': () => ["document.querySelector('.player video').requestVideoFrameCallback(() => { state.shown = true }); document.querySelector('.player .big').click()", 'return state.shown'],
  'Back to the list': () => ['history.back()', `return !document.querySelector('.facts2') && location.hash.startsWith('#/scenes') && ${covers}`],
}
const took = Object.fromEntries(Object.keys(steps).map(k => [k, { cold: [], warm: [] }]))
try {
  execFileSync('python3', [join(here, '../server/fixtures/library.py'), program, lib], { stdio: 'ignore' })
  // The browser that comes with the tests has no H.264, so the scene that is played gets a video it does have.
  const film = join(dir, 'film.webm')
  execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=1280x720:rate=24:duration=30', '-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', '-b:v', '2M', film])
  const file = JSON.parse(execFileSync('python3', ['-c', "import sqlite3,sys,json; print(json.dumps(sqlite3.connect(sys.argv[1]).execute(\"SELECT r.path||'/'||iif(d.path='','',d.path||'/')||f.name FROM scenes s JOIN files f ON f.id=s.file_id JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id WHERE s.id=4\").fetchone()[0]))", join(lib, 'data/alcova.db')]).toString())
  // The file is a link to one that other scenes share.
  rmSync(file); copyFileSync(film, file)
  sql("UPDATE files SET container='webm',video_codec='vp9',audio_codec=NULL,duration=30,height=720,width=1280 WHERE id=(SELECT file_id FROM scenes WHERE id=4); UPDATE scenes SET date='2030-01-01' WHERE id=4; INSERT OR REPLACE INTO server_settings VALUES('check','\"never\"'); DELETE FROM jobs;")
  // Only twelve covers come with the library, and a browser keeps those. Here every scene has its own.
  mkdirSync(join(dir, 'covers')); execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=960x540:rate=1:duration=150', '-q:v', '3', join(dir, 'covers/%d.jpg')])
  const hashes = Array.from({ length: 150 }, (_, i) => { const from = join(dir, `covers/${i + 1}.jpg`), b = readFileSync(from), h = createHash('md5').update(b).digest('hex'), to = join(lib, 'data/pictures', h.slice(0, 2)); mkdirSync(to, { recursive: true }); copyFileSync(from, join(to, h)); return h })
  sql(hashes.map((h, i) => `INSERT OR IGNORE INTO pictures VALUES('${h}',960,540,1); UPDATE scenes SET cover='${h}' WHERE id=${i + 1};`).join(''))
  const log = join(dir, 'log'), out = openSync(log, 'w')
  server = spawn(program, ['--data', join(lib, 'data'), 'serve', '--listen', `127.0.0.1:${port}`], { stdio: ['ignore', out, out] })
  for (let i = 0; ; i++) { if (await fetch(base + '/api/v1/status').then(r => r.ok, () => false)) break; if (i > 200 || server.exitCode != null) throw new Error('the server didn’t start:\n' + readFileSync(log, 'utf8')); await new Promise(ok => setTimeout(ok, 50)) }
  browser = await chromium.launch(); const options = { viewport: { width: 1440, height: 900 }, baseURL: base, /** For the measuring itself, which runs text as code */ bypassCSP: true }
  const first = await browser.newContext(options), p = await first.newPage()
  await p.goto('/' + readFileSync(log, 'utf8').match(/#\/setup\/\S+/)[0]); await p.getByLabel('Name').fill('Robin'); await p.getByLabel('Password').fill('made-up password'); await p.getByRole('button', { name: 'Get started' }).click(); await p.getByLabel('Name').waitFor({ state: 'detached' })
  // The rest of the setup is ended as someone would who skips it: its steps change more often than this does.
  if (!await p.evaluate(async () => (await fetch('/api/v1/server/setup', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: '{"step":null}' })).ok)) throw new Error("the setup couldn't be ended")
  await p.goto('/#/'); await p.reload(); await p.locator('#main .card').first().waitFor()
  const signedIn = await first.storageState(); await first.close(); signedIn.origins = []
  console.log(`${execFileSync(program, ['--version']).toString().trim()}, Chromium ${browser.version()}, ${rounds} rounds, load ${loadavg()[0].toFixed(1)} at the start`)
  for (let n = 0; n < rounds; n++) {
    const context = await browser.newContext({ ...options, storageState: signedIn }), page = await context.newPage()
    const settle = async () => { await page.waitForLoadState('networkidle'); await page.waitForTimeout(120) }
    const home = async () => { await page.goto('/#/scenes'); await page.waitForFunction(`${covers} && document.querySelectorAll('#side li .yes').length > 5`); await settle() }
    const step = async (name, how) => {
      if (where) await browser.startTracing(page, { categories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'blink.user_timing', 'v8'] })
      const one = await page.evaluate(measure, steps[name](n))
      if (where) one.on = shared(JSON.parse((await browser.stopTracing()).toString()).traceEvents, one.waits)
      took[name][how].push(one); await settle()
    }
    await home()
    for (const how of ['cold', 'warm']) {
      await step('Choose a filter', how); await page.evaluate(`${tag(n % 2 ? 'Beach' : 'City')}`); await settle()
      await step('Jump down the list', how); await page.evaluate('scrollTo(0, 0)'); await settle()
      await step('Open a scene', how); await step('First picture of a video', how); await page.evaluate("document.querySelector('.player video').pause()")
      await step('Back to the list', how)
    }
    await context.close()
  }
  const at = (l, q) => { const s = [...l].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.ceil(s.length * q) - 1)] }
  const against = r => { const b = before?.find(b => b.name === r.name && b.how === r.how); if (!b) return ''; const more = r.median - b.median; return ` |${ms(b.median)} ms${more > 10 && more > b.median * .2 ? '  slower' : more < -10 && more < -b.median * .2 ? '  faster' : ''}` }
  const ms = x => x.toFixed(0).padStart(6), rows = []
  console.log(`\n${''.padEnd(32)}median    95%  |  server   page  |   sent${before ? '  |  before' : ''}`)
  for (const [name, both] of Object.entries(took)) for (const [how, l] of Object.entries(both)) {
    const of = f => l.map(f), r = { name, how, median: at(of(x => x.all), .5), p95: at(of(x => x.all), .95), server: at(of(x => x.server), .5), page: at(of(x => x.all - x.server), .5), sent: at(of(x => x.sent), .5), runs: l.length }
    rows.push(r); console.log(`${(name + ', ' + how).padEnd(32)}${ms(r.median)}${ms(r.p95)} ms |${ms(r.server)}${ms(r.page)} ms |${(r.sent / 1024).toFixed(1).padStart(7)} KB${against(r)}`)
  }
  if (where) {
    const middle = l => at(l, .5), costs = [], asked = new Map()
    for (const [name, both] of Object.entries(took)) for (const [how, l] of Object.entries(both)) {
      for (const k of new Set(l.flatMap(x => Object.keys(x.on)))) costs.push({ name: `${name}, ${how}`, k, took: middle(l.map(x => x.on[k] ?? 0)), all: middle(l.map(x => x.all)) })
      for (const w of l.flatMap(x => x.waits)) { const k = w.kind === 'picture' ? 'A picture' : w.name; asked.set(k, [...(asked.get(k) ?? []), w]) }
    }
    console.log('\nWhere it goes, the biggest first\n')
    for (const c of costs.filter(c => c.took >= 5).sort((a, b) => b.took - a.took).slice(0, 20)) console.log(`${ms(c.took)} ms ${(c.took / c.all * 100).toFixed(0).padStart(4)}%  ${c.k.padEnd(24)}${c.name}`)
    console.log(`\n${'What the server is asked'.padEnd(32)}until it answers    sending   times`)
    for (const [k, l] of [...asked].sort((a, b) => middle(b[1].map(w => w.thought)) - middle(a[1].map(w => w.thought)))) console.log(`${k.padEnd(32)}${middle(l.map(w => w.thought)).toFixed(1).padStart(13)} ms${middle(l.map(w => w.came)).toFixed(1).padStart(8)} ms${String(l.length).padStart(8)}`)
  }
  console.log(`\nLoad ${loadavg()[0].toFixed(1)} at the end.`)
  if (json) writeFileSync(json, JSON.stringify({ rounds, rows }, null, 1) + '\n')
} catch (e) { console.error(e.message); process.exitCode = 1 } finally { await stop() }
