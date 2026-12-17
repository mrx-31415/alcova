// Turns a click on an element into ways to find the same thing on other pages, and runs them.
// A recipe is plain data: it can say where to look and what to click, never what code to run.
globalThis.SN ??= (() => {
  const clean = s => (s ?? '').replace(/\s+/g, ' ').trim()
  const textOf = e => clean(e.innerText ?? e.textContent)
  const esc = s => CSS.escape(s)
  const q = (root, css) => { try { return [...root.querySelectorAll(css)] } catch { return [] } }

  // Generated names change with every release of a site, so they make poor landmarks.
  const lasting = c => c.length > 2 && c.length < 40 && !/^(css|sc|jsx|svelte|emotion)-/.test(c) && !/\d{3,}/.test(c) && !/_[a-z0-9]{4,8}_\d+$/i.test(c)
    && !/(^|[-_])(active|hover|open|selected|current|loaded|visible|hidden|show|first|last)($|[-_])/i.test(c)
    && !(/\d/.test(c) && /[A-Z]/.test(c)) && !/[:/[\]]/.test(c)

  /** Ways to name one element, best first. */
  function names(e) {
    const tag = e.localName, out = []
    for (const a of ['itemprop', 'data-testid', 'data-test', 'data-role']) if (e.getAttribute(a)) out.push(`${tag}[${a}="${esc(e.getAttribute(a))}"]`)
    if (e.id && lasting(e.id) && !/\d/.test(e.id)) out.push('#' + esc(e.id))
    const cls = [...e.classList].filter(lasting)
    if (cls.length > 1) out.push(tag + cls.slice(0, 3).map(c => '.' + esc(c)).join(''))
    for (const c of cls.slice(0, 3)) out.push(tag + '.' + esc(c))
    out.push(tag)
    return [...new Set(out)]
  }
  const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i])

  /** Short selectors that match exactly `want` (in page order) on this page. */
  function selectors(doc, want, last, from, max = 4) {
    const out = [], add = css => { if (out.length < max && !out.includes(css) && same(q(doc, css), want)) out.push(css) }
    for (const l of last) add(l)
    for (let a = from, depth = 0; a && a !== doc.documentElement && depth < 8; a = a.parentElement, depth++)
      for (const n of names(a)) for (const l of last) { add(`${n} ${l}`); if (a.parentElement && depth < 3) for (const m of names(a.parentElement).slice(0, 2)) add(`${m} > ${n} ${l}`) }
    return out
  }

  // "Released: 3 May 2021": the words just before a value are often the most lasting landmark.
  const LABEL = /^[\p{L}][\p{L} /&().-]{1,28}:?$/u
  function labelOf(e) {
    for (let x = e, up = 0; x?.parentElement && up < 4; x = x.parentElement, up++) {
      for (let p = x.previousSibling; p; p = p.previousSibling) {
        const t = clean(p.textContent)
        if (!t || t === ',') continue
        const colon = /([\p{L}][\p{L} ]{1,28}):$/u.exec(t)
        if (colon && t.length < 60) return colon[1]
        if (p.nodeType === 1 && LABEL.test(t) && /^(dt|th|label|strong|b|span|h[2-6])$/.test(p.localName)) return t.replace(/:$/, '')
        break
      }
    }
    const own = /^([\p{L}][\p{L} ]{1,28}):\s*\S/u.exec(textOf(e))
    return own?.[1]
  }
  function byLabel(doc, label) {
    const want = label.toLowerCase(), w = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
    for (let n; (n = w.nextNode());) {
      const t = clean(n.data).toLowerCase()
      if (t !== want && !t.startsWith(want + ':')) continue
      if (n.parentElement.closest('script,style,nav,option')) continue
      // The value is the rest of the smallest block that has more than the label in it.
      for (let b = n.parentElement, up = 0; b && up < 4; b = b.parentElement, up++) {
        const all = textOf(b), at = all.toLowerCase().indexOf(want), rest = clean(all.slice(at + want.length).replace(/^\s*:/, ''))
        if (/^[\p{L}][\p{L} ]{1,27}:/u.test(rest)) return // straight on to the next label: this one is empty
        if (rest) return { block: b, rest }
        if (b.nextElementSibling && textOf(b.nextElementSibling)) return { block: b.nextElementSibling, rest: textOf(b.nextElementSibling) }
      }
    }
  }

  /** What all links of one kind share: "/performers/anna-b" gives "/performers/". */
  function kind(a) {
    const raw = a.getAttribute('href'); if (!raw) return
    let u; try { u = new URL(raw, a.baseURI) } catch { return }
    const parts = u.pathname.split('/').filter(Boolean)
    if (parts.length > 1) return `/${parts[0]}/`
    const k = [...u.searchParams.keys()][0]
    return k && u.pathname + '?' + k + '='
  }

  const MONTHS = 'jan feb mar apr may jun jul aug sep oct nov dec'.split(' ')
  /** Dates found in a text, as yyyy-mm-dd. 05/06/2021 is ambiguous, so `order` says which is meant. */
  function date(s, order) {
    const iso = (y, m, d) => { y = +y < 100 ? 2000 + +y : +y; const t = new Date(Date.UTC(y, m - 1, d)); return t.getUTCMonth() === m - 1 && y > 1950 && y < 2100 ? t.toISOString().slice(0, 10) : undefined }
    let m
    if ((m = /\b(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})(?!\d)/.exec(s))) return iso(m[1], +m[2], +m[3])
    if ((m = /\b(\d{1,2})(?:st|nd|rd|th)?[ .-]+([a-z]{3})[a-z]*\.?,?[ -]+(\d{4})\b/i.exec(s)) && MONTHS.includes(m[2].toLowerCase())) return iso(m[3], MONTHS.indexOf(m[2].toLowerCase()) + 1, +m[1])
    if ((m = /\b([a-z]{3})[a-z]*\.? +(\d{1,2})(?:st|nd|rd|th)?,? +(\d{4})\b/i.exec(s)) && MONTHS.includes(m[1].toLowerCase())) return iso(m[3], MONTHS.indexOf(m[1].toLowerCase()) + 1, +m[2])
    if ((m = /\b(\d{1,2})[-/.](\d{1,2})[-/.](\d{4}|\d{2})\b/.exec(s))) return order === 'mdy' || (!order && +m[2] > 12) ? iso(m[3], +m[1], +m[2]) : iso(m[3], +m[2], +m[1])
  }
  function ambiguous(s) { const a = date(s, 'dmy'), b = date(s, 'mdy'); return a && b && a !== b ? { dmy: a, mdy: b } : undefined }

  const LISTS = ['performers', 'tags']
  const item = e => textOf(e).replace(/[,.]$/, '').trim()

  /** One click on a name means everyone on that line: the same kind of link, side by side. */
  function alike(e) {
    const a = e.closest('a[href]'), k = a && kind(a); if (!k) return [a ?? e]
    for (let b = a.parentElement, up = 0; b && b !== b.ownerDocument.body && up < 3; b = b.parentElement, up++) {
      const l = q(b, 'a[href]').filter(x => kind(x) === k && item(x))
      if (new Set(l.map(x => x.href)).size > 1) return l.length <= 60 && (up < 1 || l.every(x => x.className === a.className)) ? l : [a]
    }
    return [a]
  }
  const split = s => s.split(/\s*[,|•·]\s*|\s+&\s+/).map(clean).filter(x => x && x.length < 60)

  function read(doc, field, w) {
    const list = LISTS.includes(field)
    let v
    if (w.meta) v = clean(q(doc, `meta[property="${w.meta}"],meta[name="${w.meta}"],meta[itemprop="${w.meta}"]`)[0]?.content)
    else if (w.label) {
      const f = byLabel(doc, w.label); if (!f) return
      if (list) { const links = w.kind ? q(f.block.localName === 'a' ? f.block.parentElement : f.block, 'a[href]').filter(a => kind(a) === w.kind).map(item) : []; v = links.length ? links : w.kind ? [] : split(f.rest) }
      else v = f.rest
    } else if (w.css) {
      const e = q(doc, w.css)
      if (list) v = (w.kind ? e.filter(a => kind(a) === w.kind) : e).map(item)
      else if (field === 'image') v = e[0] && (e[0].currentSrc || e[0].src || e[0].poster || /url\(["']?(.*?)["']?\)/.exec(e[0].style.backgroundImage)?.[1])
      else v = e.map(textOf).find(Boolean)
    }
    if (list) { v = [...new Set((v ?? []).filter(Boolean))]; return v.length ? v : undefined }
    if (!v) return
    if (w.after && v.includes(w.after)) v = clean(v.slice(v.indexOf(w.after) + w.after.length))
    if (w.before && v.includes(w.before)) v = clean(v.slice(0, v.lastIndexOf(w.before)))
    if (field === 'date') v = date(v, w.order)
    return v || undefined
  }

  /** Learns what to cut from how the person corrected the text. */
  function cuts(full, wanted) {
    const at = full.toLowerCase().indexOf(wanted.toLowerCase()); if (!wanted || at < 0) return
    const before = full.slice(0, at), after = full.slice(at + wanted.length), out = {}
    if (before.trim()) out.after = before
    if (after.trim()) out.before = /^\s*\S+(\s+\S+)?/.exec(after)[0]
    return out
  }

  /** The ways to find what was clicked. Each gives exactly the clicked value on this page. */
  function learn(doc, field, els, fix = {}) {
    els = [...els].sort((a, b) => a.compareDocumentPosition(b) & 4 ? -1 : 1)
    const out = [], list = LISTS.includes(field)
    if (list) {
      const links = els.map(e => e.closest('a[href]')), k = links.every(Boolean) && kind(links[0])
      if (k) els = links
      const want = JSON.stringify([...new Set(els.map(item))])
      const ok = w => { if (JSON.stringify(read(doc, field, w)) === want) out.push(w) }
      const label = labelOf(els[0]); if (label) { ok({ label, ...(k && { kind: k }) }); if (!k) ok({ label }) }
      const all = k ? q(doc, 'a[href]').filter(a => kind(a) === k) : []
      if (k && same(all, els)) ok({ css: 'a[href]', kind: k })
      const last = [...new Set(names(els[0]))]
      for (const css of selectors(doc, els, last, els[0].parentElement)) ok({ css, ...(k && { kind: k }) })
      if (k) for (let a = els[0].parentElement, d = 0; a && a !== doc.body && d < 7; a = a.parentElement, d++) for (const n of names(a).slice(0, 3)) if (out.length < 6) ok({ css: n + ' a[href]', kind: k })
      return dedupe(out)
    }
    const e = els[0], full = field === 'image' ? '' : textOf(e)
    const extra = field === 'date' ? (fix.order ? { order: fix.order } : {}) : (fix.value ? cuts(full, fix.value) ?? {} : {})
    const goal = field === 'image' ? undefined : field === 'date' ? date(full, fix.order) : fix.value || full
    const ok = w => { const v = read(doc, field, w); if (v && (goal === undefined || v === goal)) out.push(w) }
    const label = field !== 'title' && field !== 'image' && labelOf(e); if (label) ok({ label, ...extra })
    for (const css of selectors(doc, [e], names(e), e.parentElement)) ok({ css, ...extra })
    if (!out.some(w => w.css)) { // several look alike: the first one, if that is it
      for (const n of names(e)) if (q(doc, n)[0] === e) { ok({ css: n, ...extra }); break }
    }
    for (const m of q(doc, 'meta[content]')) {
      const n = m.getAttribute('property') || m.getAttribute('name') || m.getAttribute('itemprop'), c = clean(m.content); if (!n || !goal || out.length > 6) continue
      if (field === 'date' ? date(c) === goal : c === goal) ok({ meta: n })
      else if (field === 'title' && c.includes(goal)) ok({ meta: n, ...cuts(c, goal) })
    }
    if (field === 'image' && q(doc, 'meta[property="og:image"]')[0]?.content) out.unshift({ meta: 'og:image' })
    return dedupe(out)
  }
  const dedupe = l => [...new Map(l.map(w => [JSON.stringify(w), w])).values()]

  /** Reads a page. `shaky` lists fields where the ways disagree or the usual one found nothing. */
  function run(doc, recipe) {
    const values = {}, shaky = []
    for (const [field, ways] of Object.entries(recipe.fields)) {
      const found = ways.map(w => read(doc, field, w)), votes = new Map()
      found.forEach((v, i) => { if (v) { const k = JSON.stringify(v), o = votes.get(k) ?? { v, n: 0, i }; o.n++; votes.set(k, o) } })
      const best = [...votes.values()].sort((a, b) => b.n - a.n || a.i - b.i)[0]
      if (best) values[field] = best.v
      if (!found[0] || votes.size > 1) shaky.push(field)
    }
    return { values, shaky }
  }
  /** A second example: keep only the ways that are right on both pages. */
  function refine(doc, field, ways, els, fix) {
    const here = learn(doc, field, els, fix), goal = JSON.stringify(here[0] && read(doc, field, here[0]))
    const both = ways.filter(w => JSON.stringify(read(doc, field, w)) === goal)
    return both.length ? both : dedupe([...here, ...ways])
  }

  /** How to find something to click again. */
  function target(doc, e) {
    e = e.closest('a,button,input,select,label,[role=button],[onclick]') ?? e
    const t = textOf(e) || clean(e.value && e.type !== 'text' && e.type !== 'search' ? e.value : ''), ways = []
    if (t && t.length < 40) ways.push({ text: t, tag: e.localName })
    for (const css of selectors(doc, [e], names(e), e.parentElement, 3)) ways.push({ css })
    const first = names(e).map(n => ({ n, l: q(doc, n) })).find(x => x.l[0] === e); if (!ways.some(w => w.css) && first) ways.push({ css: first.n })
    return ways
  }
  const shown = e => e.checkVisibility?.() ?? true
  function find(doc, ways) {
    for (const w of ways) { const l = q(doc, w.css ?? w.tag).filter(e => shown(e) && (!w.text || textOf(e) === w.text || e.value === w.text)); if (l[0]) return l[0] }
  }
  return { clean, textOf, item, alike, learn, refine, read, run, date, ambiguous, target, find, kind, LISTS }
})()
undefined // Firefox refuses a script whose last value it cannot copy
