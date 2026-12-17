// The panel on the page: point at each thing once, correct it if needed, save.
(async () => {
  document.getElementById('snx-host')?.remove(); globalThis.__snxStop?.()
  const FIELDS = { title: 'Title', date: 'Date', performers: 'Performers', studio: 'Studio', tags: 'Tags', details: 'Description', image: 'Image' }
  const tell = m => chrome.runtime.sendMessage(m), host = location.hostname
  const state = await tell({ do: 'state', host })
  const old = state.recipe, fields = structuredClone(old?.fields ?? {}), picked = {}
  let steps = state.steps ?? null, active = null, typing = null

  const box = document.createElement('div'); box.id = 'snx-host'; box.style.cssText = 'all:initial;position:fixed;right:16px;bottom:16px;z-index:2147483647'
  const root = box.attachShadow({ mode: 'open' })
  root.innerHTML = `<style>
    :host{color-scheme:dark} .p{width:340px;max-height:80vh;overflow:auto;font:14px/1.4 system-ui;color:#e8eaee;background:#1c1f25;border:1px solid #333844;border-radius:10px;box-shadow:0 8px 30px #000a;padding:12px}
    h2{font-size:15px;margin:0 0 8px} .r{display:grid;grid-template-columns:92px 1fr;gap:8px;align-items:center;margin:4px 0} button,input{font:inherit;color:inherit;background:#262a32;border:1px solid #333844;border-radius:6px;padding:5px 8px;min-width:0}
    button{cursor:pointer} button:focus-visible,input:focus-visible{outline:2px solid #e9a23b} .r button{text-align:left} .on{border-color:#e9a23b;color:#e9a23b} .shaky{border-color:#ef7f72} .f{display:flex;gap:8px;margin-top:10px;flex-wrap:wrap} .m{color:#9aa1ae;font-size:13px;margin:6px 0;min-height:18px} .m button{margin:4px 4px 0 0}
    @media (max-width:600px){ .p{box-sizing:border-box;width:100vw;max-height:55vh;border-radius:14px 14px 0 0;border-width:1px 0 0;padding:14px 14px calc(14px + env(safe-area-inset-bottom))} button,input{font-size:16px;min-height:44px} .m{font-size:15px} .r{grid-template-columns:116px 1fr} .r input{box-sizing:border-box;width:100%}
      .p:not(.busy) .f{position:sticky;bottom:calc(-14px - env(safe-area-inset-bottom));background:#1c1f25;padding:10px 0;margin:0}
      .p.busy .rows,.p.busy .f,.p.busy h2{display:none} .p:not(.busy) .stop{display:none} } @media (min-width:601px){ .stop{display:none} }</style>
    <div class="p" role="dialog" aria-label="Read this page"><h2></h2><div class="rows"></div><div class="m" role="status"></div><button class="stop">Done</button><div class="f"><button class="rec"></button><button class="save">Save</button><button class="close">Close</button></div></div>
    <div class="marks"></div>`
  const small = matchMedia('(max-width:600px)'), fit = () => { const s = box.style; s.right = s.bottom = small.matches ? '0' : '16px' }
  fit(); small.addEventListener('change', fit)
  document.documentElement.append(box)
  const $ = c => root.querySelector(c), say = t => $('.m').textContent = t
  const show = v => Array.isArray(v) ? v.join(', ') : v ?? ''
  $('h2').textContent = old ? `${host}: saved scraper` : `New scraper for ${host}`
  let now = old ? SN.run(document, old) : { values: {}, shaky: [] }

  function mark(els, color = '#e9a23b') {
    $('.marks').replaceChildren(...els.map(e => { const b = e.getBoundingClientRect(), d = document.createElement('div'); d.style.cssText = `position:fixed;pointer-events:none;left:${b.left - 3}px;top:${b.top - 3}px;width:${b.width}px;height:${b.height}px;border:3px solid ${color};border-radius:4px`; return d }))
  }
  function draw() {
    $('.p').classList.toggle('busy', !!active)
    $('.rows').replaceChildren(...Object.entries(FIELDS).map(([f, label]) => {
      const r = document.createElement('div'); r.className = 'r'
      const b = document.createElement('button'); b.textContent = label; b.dataset.field = f; b.classList.toggle('on', active === f); b.onclick = () => { active = active === f ? null : f; mark(picked[f]?.els ?? []); say(active ? `Click the ${label.toLowerCase()} on the page.` : ''); draw() }
      const i = document.createElement('input'); i.value = show(now.values[f]); i.dataset.value = f; i.setAttribute('aria-label', label); i.classList.toggle('shaky', !!old && now.shaky.includes(f) && !picked[f]); i.readOnly = f !== 'title' && f !== 'studio'
      i.onchange = () => { if (picked[f]) { picked[f].fix = { value: SN.clean(i.value) }; learn(f) } }
      r.append(b, i); return r
    }))
    $('.rec').textContent = steps ? `Stop recording (${steps.length})` : 'Record clicks'; $('.rec').classList.toggle('on', !!steps)
  }
  function learn(f) {
    const { els, fix } = picked[f]
    fields[f] = old?.fields[f] ? SN.refine(document, f, old.fields[f], els, fix) : SN.learn(document, f, els, fix)
    const v = fields[f][0] && SN.read(document, f, fields[f][0]); now.values[f] = v
    if (!v) { delete fields[f]; say("That can't be found again reliably. Try clicking right on the text."); return draw() }
    say(Array.isArray(v) ? `${v.length} found. Click one to add or remove it.` : fields[f].length < 2 ? 'Saved with only one way to find it.' : '')
    if (f === 'date' && !fix?.order) {
      const two = SN.ambiguous(SN.textOf(els[0]))
      if (two) { say('Which date is it? '); for (const [order, d] of Object.entries(two)) { const b = document.createElement('button'); b.textContent = new Date(d + 'T12:00').toLocaleDateString(undefined, { dateStyle: 'long' }); b.dataset.order = order; b.onclick = () => { picked.date.fix = { order }; learn('date') }; $('.m').append(b, ' ') } }
    }
    draw()
  }
  const inside = e => e.composedPath().includes(box)
  const real = e => e.composedPath()[0]
  function over(e) { if (active && !inside(e)) mark(SN.LISTS.includes(active) ? SN.alike(real(e)) : [real(e)]) }
  async function click(e) {
    if (inside(e)) return
    if (active) {
      e.preventDefault(); e.stopImmediatePropagation()
      let el = real(e); const f = active, have = picked[f]
      if (f === 'image' && el.localName !== 'img') el = el.querySelector('img') ?? el
      if (SN.LISTS.includes(f) && have) { const a = el.closest('a[href]') ?? el; have.els = have.els.includes(a) ? have.els.filter(x => x !== a) : [...have.els, a] }
      else picked[f] = { els: SN.LISTS.includes(f) ? SN.alike(el) : [el] }
      if (!SN.LISTS.includes(f)) active = null
      mark(picked[f].els, '#7cc48d'); return learn(f)
    }
    if (!steps || !e.isTrusted) return
    const el = real(e); if (/^(input|textarea|select)$/.test(el.localName) && !/^(submit|button|checkbox|radio|image)$/.test(el.type)) return
    const t = el.closest('a,button,input,select,label,[role=button],[onclick]') ?? el, text = SN.textOf(t) || t.value || '', typed = [...steps].reverse().find(s => s.do === 'fill')?.typed
    const s = { do: 'click', ways: SN.target(document, el), text: text.slice(0, 40), maybe: /\b(18|21|enter|agree|accept|cookies?|adult)\b/i.test(text) || undefined }
    if (typed && text.toLowerCase() === typed.toLowerCase()) { s.named = true; s.like = [t.localName, ...[...t.classList].slice(0, 1).map(c => CSS.escape(c))].join('.') }
    else if (steps.some(x => x.named) || !steps.some(x => x.do === 'fill')) s.after = !s.maybe || undefined
    push(s)
  }
  function push(s) { steps = [...steps, s]; tell({ do: 'steps', steps }); draw() }
  function input(e) { if (steps && !inside(e) && /^(text|search|)$/.test(real(e).type ?? '')) typing = real(e) }
  function flush() { if (typing) { const e = typing; typing = null; const s = { do: 'fill', ways: SN.target(document, e).filter(w => w.css), typed: SN.clean(e.value), text: 'search box' }; steps = [...steps.filter(x => x.do !== 'fill'), s]; tell({ do: 'steps', steps }); draw() } }
  function key(e) { if (e.key === 'Escape' && active) { active = null; mark([]); draw() } if (e.key === 'Enter' && steps && !inside(e) && typing) { const t = typing; flush(); push({ do: 'enter', ways: SN.target(document, t).filter(w => w.css), text: 'Enter' }) } }
  const before = e => { if (!inside(e)) flush() }
  const moved = () => { if (active && picked[active]) mark(picked[active].els, '#7cc48d'); else mark([]) }
  const on = [['scroll', moved], ['mouseover', over], ['pointerdown', before], ['click', click], ['input', input], ['keydown', key]]
  for (const [n, f] of on) addEventListener(n, f, true)
  globalThis.__snxStop = () => { for (const [n, f] of on) removeEventListener(n, f, true); box.remove() }

  $('.rec').onclick = async () => { if (steps) { flush(); const keep = steps; picked.steps = keep; steps = null; await tell({ do: 'steps', steps: null }); say(`${keep.length} steps recorded.`) } else { steps = []; picked.steps = null; await tell({ do: 'steps', steps }); sessionStorage.snxStart = location.href; say('Now click through the site as usual.') } draw() }
  $('.save').onclick = async () => {
    const s = steps ?? picked.steps ?? old?.steps ?? []
    await tell({ do: 'save', recipe: { host, start: sessionStorage.snxStart ?? old?.start ?? location.origin + '/', steps: s, fields, sample: { url: location.href, values: now.values } } })
    steps = null; say(`Saved ${Object.keys(fields).length} fields${s.length ? ` and ${s.length} steps` : ''}.`); draw()
  }
  $('.stop').onclick = () => { active = null; mark([]); draw() }
  $('.close').onclick = () => globalThis.__snxStop()
  if (old && now.shaky.length) say('Outlined in red: check these, the page may have changed.')
  draw()
})()
