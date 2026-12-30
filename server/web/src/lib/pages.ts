import { api, on, picture, poster, type Schemas } from './api'
/** Pages start loading when a link is pressed, or rested on with a mouse, and a page seen a moment ago shows at once.
 * What is asked is the same as the pages ask, so a page finds its answer already on the way. */
type Kept = { at: number; p: Promise<unknown>; v?: unknown }
const kept = new Map<string, Kept>()
// An answer this new counts as the page's own question: pressing comes a few hundred milliseconds before the page.
const FRESH = 4000
const key = (path: string, body?: unknown) => path + (body === undefined ? '' : ' ' + JSON.stringify(body))

/** The answer, reused when the same was asked a moment ago. */
export function ask<T>(path: string, body?: unknown): Promise<T> {
  const k = key(path, body), was = kept.get(k)
  if (was && Date.now() - was.at < FRESH) return was.p as Promise<T>
  const p = body === undefined ? api.get<T>(path) : api.post<T>(path, body)
  const it: Kept = { at: Date.now(), p, v: was?.v }
  kept.set(k, it)
  p.then(v => (it.v = v), () => { if (kept.get(k) === it) kept.delete(k) })
  // The oldest go: a few dozen pages is plenty to go back through.
  if (kept.size > 60) kept.delete(kept.keys().next().value!)
  return p
}
/** Takes an answer fetched earlier as if it was asked for now. */
export function seed(path: string, p: Promise<unknown>) { const it: Kept = { at: Date.now(), p }; kept.set(path, it); p.then(v => (it.v = v), () => { if (kept.get(path) === it) kept.delete(path) }) }
/** What the same question answered last time, to show while it is asked again. */
export const known = <T>(path: string, body?: unknown) => kept.get(key(path, body))?.v as T | undefined

/** The scenes on a performer's, tag's or studio's page, newest first. Tags and studios count what is below them. */
export const scenesOf = (field: 'performers' | 'tags' | 'studio', id: number, below = true, offset = 0) =>
  ({ filter: { field, op: 'any', value: [id], ...(field === 'performers' ? {} : { children: below }) }, sort: 'date', desc: true, ...(offset ? { offset } : {}), limit: 60 })

/** After a change, nothing kept is shown again: it may be what was changed. */
export const forget = () => kept.clear()
let changes = 0
on.changed = () => { changes++; forget() }
// A change counts from when it is sent: a list back in view meanwhile knows, and waits for it before asking again.
const saving = new Set<Promise<unknown>>()
on.changing = answer => { changes++; saving.add(answer); answer.catch(() => {}).finally(() => saving.delete(answer)) }
/** When the changes being sent now are done, whether they worked or not. */
export const saved = () => Promise.allSettled([...saving])
/** How many changes were made here, one's own settings included. */
export const edits = () => changes
/** For a list kept behind the other pages: whether anything changed since it last looked, here or in the library.
 * One's own settings count too. */
export function since(revision: () => number) {
  let rev = revision(), ch = changes
  return () => {
    const r = revision(), c = changes
    // The library's revision is learnt a moment after the app opens: that first one isn't a change.
    const was = (rev > 0 && r !== rev) || c !== ch
    rev = r; ch = c
    return was
  }
}

// The sizes the pages give their pictures, so the browser picks the same file it will show.
const CARD = '(max-width:760px) 94vw, 400px', PHOTO = '(max-width:760px) 94vw, 380px'
const fetched = new Set<string>()
/** Fetches a picture before the page shows it. */
function fetchPicture(hash: string | null | undefined, sizes: string | null) {
  if (!hash || fetched.has(hash + sizes)) return
  if (fetched.size > 2000) fetched.clear()
  fetched.add(hash + sizes)
  const l = document.createElement('link')
  l.rel = 'preload'; l.as = 'image'
  if (sizes) { l.setAttribute('imagesrcset', [480, 960, 1440].map(w => `${picture(hash, w)} ${w}w`).join()); l.setAttribute('imagesizes', sizes) }
  else l.href = poster(hash)
  l.onload = l.onerror = () => l.remove()
  document.head.append(l)
}
// The first cards fill the screen; the rest load as they are scrolled to.
const cards = (r: Schemas['Page']) => r.items.slice(0, 8).forEach(c => fetchPicture(c.cover, CARD))

/** Who is most often in a studio's scenes, as its page asks. */
export const mostOften = (studio: number) => ({ filter: { field: 'studio', op: 'any', value: [studio], children: true }, limit: 6 })

/** Starts loading the page a link leads to, and the pictures at its top. */
export function warm(hash: string) {
  const [, page, n] = hash.split('/'), id = Number(n)
  if (!Number.isInteger(id) || id <= 0) return
  const quiet = <T>(p: Promise<T>, then: (v: T) => void = () => {}) => p.then(then).catch(() => {})
  if (page === 'scene') quiet(ask<Schemas['Scene']>('/scenes/' + id), s => fetchPicture(s.cover, null))
  else if (page === 'performer') { quiet(ask<Schemas['Performer']>('/performers/' + id), p => fetchPicture(p.picture, PHOTO)); quiet(ask<Schemas['Page']>('/scenes/query', scenesOf('performers', id)), cards) }
  else if (page === 'tag') { quiet(ask('/tags/' + id)); quiet(ask<Schemas['Page']>('/scenes/query', scenesOf('tags', id)), cards) }
  else if (page === 'collection') { quiet(ask('/collections/' + id)); quiet(ask<Schemas['Page']>(`/collections/${id}/scenes`), cards) }
  else if (page === 'studio') {
    quiet(ask('/studios/' + id)); quiet(ask<Schemas['Page']>('/scenes/query', scenesOf('studio', id)), cards)
    quiet(ask<Schemas['Facets']>('/scenes/facets', mostOften(id)), f => f.performers.forEach(p => quiet(ask<Schemas['Performer']>('/performers/' + p.id), x => fetchPicture(x.picture, '140px'))))
  }
}

/** Listens for presses and mouse rests on links to pages. */
export function listen() {
  const link = (e: Event) => (e.target as Element | null)?.closest?.('a[href^="#/"]')?.getAttribute('href')
  let rest = 0
  addEventListener('pointerdown', e => { const h = link(e); if (h) warm(h) }, { capture: true, passive: true })
  addEventListener('pointerover', e => {
    if (e.pointerType !== 'mouse') return
    clearTimeout(rest)
    const h = link(e)
    // Passing over a link on the way somewhere else isn't a choice yet.
    if (h) rest = window.setTimeout(() => warm(h), 70)
  }, { passive: true })
  addEventListener('focusin', e => { const h = link(e); if (h) warm(h) })
}
