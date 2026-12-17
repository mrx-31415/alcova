// Starts the panel on a page, remembers recipes, and runs them in a background tab.
const FILES = ['core.js', 'panel.js']
const inject = tab => chrome.scripting.executeScript({ target: { tabId: tab }, files: FILES })
const call = async (tab, func, ...args) => (await chrome.scripting.executeScript({ target: { tabId: tab }, func, args }))[0]?.result
const sleep = ms => new Promise(r => setTimeout(r, ms))
const recipes = async () => (await chrome.storage.local.get('recipes')).recipes ?? {}

globalThis.start = async tab => { await chrome.storage.session.set({ ['rec' + tab]: undefined }); await inject(tab) }
chrome.action.onClicked.addListener(async t => {
  // Ask for this one site, once. It must come first: browsers only allow asking during the press.
  // Without it, reading works, but recording stops at the next page.
  try { await chrome.permissions.request({ origins: [new URL(t.url).origin.replace(/:\d+$/, '') + '/*'] }) } catch {}
  await start(t.id)
})

// While clicks are being recorded, the panel comes back after each page change.
chrome.tabs.onUpdated.addListener(async (tab, change) => {
  if (change.status !== 'complete') return
  const k = 'rec' + tab; if ((await chrome.storage.session.get(k))[k]) inject(tab).catch(() => {})
})
chrome.runtime.onMessage.addListener((m, from, reply) => {
  const k = 'rec' + from.tab?.id
  const jobs = {
    state: async () => ({ steps: (await chrome.storage.session.get(k))[k], recipe: (await recipes())[m.host] }),
    steps: () => chrome.storage.session.set({ [k]: m.steps }),
    save: async () => { const r = await recipes(); r[m.recipe.host] = m.recipe; await chrome.storage.local.set({ recipes: r }); await chrome.storage.session.remove(k) },
  }
  if (!jobs[m.do]) return
  jobs[m.do]().then(reply, e => reply({ error: String(e) }))
  return true
})

async function settled(tab, ms = 20000) {
  const end = Date.now() + ms
  for (let calm = 0; Date.now() < end;) {
    const t = await chrome.tabs.get(tab)
    const size = t.status === 'complete' ? await call(tab, () => document.readyState === 'complete' && document.body?.innerHTML.length).catch(() => 0) : 0
    if (size && size === settled.last) { if (++calm >= 2) return } else calm = 0
    settled.last = size; await sleep(150)
  }
  throw Error('the page did not finish loading')
}
const CHECK = () => /captcha|challenge|turnstile/i.test(location.pathname) || /verify (that )?you are (a )?human|are you a robot|just a moment/i.test((document.title + ' ' + document.body.innerText).slice(0, 1500))

/** Runs a recipe. `at` is a page to read, or with recorded steps, `query` is what to look for. */
globalThis.run = async (host, { at, query, keep } = {}) => {
  const recipe = (await recipes())[host]; if (!recipe) throw Error('no recipe for ' + host)
  const steps = at ? recipe.steps.filter(s => s.maybe || s.after) : recipe.steps
  const tab = (await chrome.tabs.create({ url: at ?? recipe.start, active: false })).id
  try {
    const look = async () => { await settled(tab); if (await call(tab, CHECK)) throw Error('the site asks for a human check: open it yourself') ; await chrome.scripting.executeScript({ target: { tabId: tab }, files: ['core.js'] }) }
    await look()
    for (const [i, s] of steps.entries()) {
      let done
      for (const end = Date.now() + (s.maybe ? 1500 : 8000); !done && Date.now() < end; await sleep(200)) done = await call(tab, (s, query) => {
        const ways = s.named ? s.ways.filter(w => w.css).length ? s.ways.filter(w => w.css) : s.ways : s.ways
        if (s.named) { // the one that is called what we are looking for
          const want = SN.clean(query).toLowerCase(), all = [...document.querySelectorAll(s.like)], hit = all.find(e => SN.textOf(e).toLowerCase() === want)
          if (!hit) return; hit.click(); return true
        }
        const e = SN.find(document, ways); if (!e) return
        if (s.do === 'fill') { e.focus(); Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), 'value').set.call(e, query); e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })) }
        else if (s.do === 'enter') { const go = e.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true })); if (go) e.form?.requestSubmit() }
        else e.click()
        return true
      }, s, query ?? '').catch(() => undefined)
      if (!done && !s.maybe) throw Error(s.named ? `"${query}" was not in the results` : `step ${i + 1} (${s.text || s.do}) was not found`)
      if (done) { await sleep(250); await look() }
    }
    const r = await call(tab, f => SN.run(document, { fields: f }), recipe.fields)
    return { ...r, url: (await chrome.tabs.get(tab)).url }
  } finally { if (!keep) chrome.tabs.remove(tab).catch(() => {}) }
}
