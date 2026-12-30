import type { Page } from '@playwright/test'
/** Makes up a plugin that finds moments, for the page only: nothing is fetched from the internet, installed or run.
 *  `state` is what the page asked for so far. */
export async function helperPlugin(page: Page) {
  const asks = { adds: ['moments'], reads: ['scene.video'], store: 2_000_000_000, sites: ['models.example'], gpu: true }, options = ['Fast', 'Accurate'].flatMap((model, i) => ['10 seconds', '5 seconds'].map((look_every, j) => ({ settings: { model, look_every }, seconds: 600 + 900 * i + 500 * j })))
  const state = { offered: true, installed: false, joins: false, changes: [] as Record<string, unknown>[], tests: 0 }
  let has: Record<string, unknown> = { id: 'auto-seek', name: 'Auto Seek', version: '1.0.0', state: 'off', problem: null, asks, granted: asks, settings: { model: 'Fast', look_every: '10 seconds' }, help: {}, choices: { model: ['Fast', 'Accurate'], look_every: ['10 seconds', '5 seconds'] }, trial: true, scans: { new_scenes: false, keep: 'ask' }, selection: { query: {}, limit: null }, media: 0, media_bytes: 0, store_bytes: 0, place: 'here', workers: [], source: null, before: null, runtime: 'python-3.12' }
  let polls = 0, worker: { id: number; name: string } | null = null
  const offer = { id: 'auto-seek', name: 'Auto Seek', version: '1.0.0', about: 'Finds moments', page: null, changes: '', asks, offer: 'install', cant: null, withdrawn: null }, api = (path: string) => (u: URL) => u.pathname === '/api/v1' + path
  const sources = () => ({ file: 'plugins.toml', problem: null, sources: [{ address: 'https://plugins.example/list.toml', name: 'Auto Seek', built_in: true, read_at: 1, problem: null, plugins: state.offered ? [offer] : [] }] })
  await page.route(api('/plugin-sources'), r => r.fulfill({ json: sources() })); await page.route(api('/plugin-sources/look'), r => r.fulfill({ json: sources() }))
  await page.route(api('/plugins'), r => r.fulfill({ json: state.installed ? [has] : [] }))
  await page.route(api('/plugins/auto-seek/install'), r => { state.installed = true; return r.fulfill({ json: has }) })
  await page.route(api('/plugins/auto-seek'), r => { const c = r.request().postDataJSON(); state.changes.push(c); const { on, settings, ...rest } = c; has = { ...has, ...rest, ...(on != null && { state: on ? 'on' : 'off' }), settings: { ...(has.settings as object), ...settings } }; return r.fulfill({ json: has }) })
  await page.route(api('/plugins/auto-seek/trial'), r => {
    const trial = (x: object) => r.fulfill({ json: { state: 'no', done: null, note: null, held: null, error: null, tried: [], ...x } })
    if (r.request().method() === 'POST') { state.tests++; polls = 1; return trial({ state: 'waiting' }) }
    return !polls ? trial({}) : ++polls < 4 ? trial({ state: 'running', done: polls * .25, note: 'Trying Accurate' }) : trial({ tried: [{ machine: worker?.name ?? null, with: 'the processor', at: Math.floor(Date.now() / 1000), options, suggested: 2 }] })
  })
  await page.route(api('/workers'), r => {
    if (r.request().method() === 'POST') { worker = { id: 1, name: r.request().postDataJSON().name }; return r.fulfill({ json: { ...worker, code: 'MADEUP', until: 2_000_000_000, path: '/api/v1/work/join/MADEUP' } }) }
    return r.fulfill({ json: worker ? [{ ...worker, created_at: 1, seen_at: state.joins ? 1 : null, job: null, joined: state.joins, state: null, system: state.joins ? { os: 'linux', arch: 'x86_64', gpu: 'A made-up card' } : {}, asleep: false, wakes: false, waking: null, folders: [], load: null }] : [] })
  })
  return state
}
