/** What the review page of a plugin works with. The requests are described in docs/v1/plugin-screens.md. */
export type Says = Record<string, string>
export type View = { scene: number; at: number; rating?: { says: Says; revision: number }; /** What is probably in it, the likeliest first */ likely?: Pack[] }
export type Tally = { counts: { name: string; n: number; /** A goal */ of?: number }[]; say?: string }
export type Item = { views: View[]; /** How the plugin found it, in its own word */ how?: string }
export type Pack = { name: string; says: Says; /** How likely it is the whole answer, from 0 to 1 */ sure?: number; /** What it looks like, the same each time. The first is shown */ pictures?: { scene: number; at: number; /** Only this much of it: left, top, right and bottom, from 0 to 1 */ part?: number[] }[] }
export type Choice = { id: string; name: string; /** The ids of what it is under */ parents?: string[]; pictures?: Pack['pictures'] }
export type Group = { name: string; choices: Choice[] }
/** Something said that isn't saved for certain yet. It is sent again with the same `request`, so it can't count twice. */
export type Job = { ask: string; input: Record<string, unknown> & { request: string; scene: number; at: number }; item: Item; view: number; says: Says; /** What was looked at. Its picture only comes back there */ about?: string }

/** Not crypto.randomUUID: that isn't there on a plain http address in the house. */
export const word = () => [...crypto.getRandomValues(new Uint8Array(12))].map(b => b.toString(16).padStart(2, '0')).join('')
export const picture = (v: View) => `/api/v1/scenes/${v.scene}/frame?at=${v.at}&exact=true&large=true`
const ROUND = ['yes', 'no', 'unsure']
/** Pressed again, yes becomes no, then unsure, then yes. */
export const turned = (v: string) => ROUND[(ROUND.indexOf(v) + 1) % ROUND.length]
export const spoken = (v: string) => (v[0] ?? '').toUpperCase() + v.slice(1).replaceAll('-', ' ')
export const without = (s: Says, id: string): Says => Object.fromEntries(Object.entries(s).filter(([k]) => k !== id))
/** The groups with the ids under one name, whatever the plugin calls them. */
export const groupsOf = (all: { name: string; choices: Record<string, unknown>[] }[], key: string): Group[] =>
  all.map(g => ({ name: g.name, choices: g.choices.map(c => ({ id: String(c[key]), name: String(c.name), ...(Array.isArray(c.parents) ? { parents: c.parents.map(String) } : {}), ...(Array.isArray(c.pictures) ? { pictures: c.pictures as Pack['pictures'] } : {}) })) })).filter(g => g.choices.length)
/** Those with something to see, of scenes that aren't there yet. */
export function fresh(got: Item[], had: Iterable<number>): Item[] {
  const seen = new Set(had)
  return got.filter(i => { const s = i.views[0]?.scene; if (s == null || seen.has(s)) return false; seen.add(s); return true })
}
export const inputOf = (more: Record<string, string>, v: View, says?: Says) =>
  ({ ...more, request: word(), scene: v.scene, at: v.at, ...(says ? { says, ...(v.rating ? { revision: v.rating.revision } : {}) } : {}) })
/** After undo a picture may have the rating from before, which can have a new revision. */
export const rated = (i: Item, view: number, rating?: View['rating']): Item => ({ views: i.views.map((v, n) => (n === view && rating ? { ...v, rating } : v)) })
/** What to say after so many misses in a row. One is common on a busy computer, and the next try mostly works. */
export const trying = (e: unknown, missed: number) => missed < 2 ? '' : missed < 5 ? 'This takes longer than usual. Trying again.' : `${(e as Error).message}. Trying again.`
/** Whether sending it again could help. An answer that says no stays no. */
export const again = (e: unknown) => { const s = (e as { status?: number }).status; return !s || s >= 500 || s === 429 || s === 401 }
/** What another page or a reload left unsent. */
export function left(text: string | null): Job[] {
  try { const l = JSON.parse(text ?? '[]'); return Array.isArray(l) ? l.filter(j => typeof j?.ask === 'string' && typeof j?.input?.request === 'string' && Array.isArray(j?.item?.views)) : [] } catch { return [] }
}

/** Which of what is likely was chosen: all it says was said, and no other that was chosen says more about the same. */
export function lit(all: Pack[], says: Says): boolean[] {
  const on = all.map(p => Object.entries(p.says).every(([k, v]) => says[k] === v))
  return all.map((p, i) => on[i] && !all.some((q, j) => on[j] && within(p, q)))
}
const within = (p: Pack, q: Pack) => Object.keys(p.says).length < Object.keys(q.says).length && Object.entries(p.says).every(([k, v]) => q.says[k] === v)
/** Chooses one, or takes it back. What another chosen one says too stays, and the lesser of two about the same takes the place of the greater. */
export function pressed(all: Pack[], says: Says, i: number): Says {
  const on = lit(all, says), out = { ...says }, gone = all.filter((q, j) => on[j] && (j === i || within(all[i], q)))
  for (const q of gone) for (const k of Object.keys(q.says)) if (!all.some((o, j) => on[j] && !gone.includes(o) && k in o.says)) delete out[k]
  return on[i] ? out : { ...out, ...all[i].says }
}
/** From here on an answer is offered to only confirm: all of those together should be right about 19 times in 20. */
const SURE = 0.9
export const certain = (likely?: Pack[]): Pack | undefined => likely?.find(p => (p.sure ?? 0) >= SURE)
export const keyOf = (p: Pack) => JSON.stringify(Object.entries(p.says).sort(([a], [b]) => (a < b ? -1 : 1)))
/** What is likely in the next picture, where one that was there already keeps its place. The others fill the gaps, the likeliest first. */
export function placed(before: string[], next: Pack[]): Pack[] {
  const out: (Pack | undefined)[] = next.map(() => undefined), rest: Pack[] = []
  for (const p of next) { const i = before.indexOf(keyOf(p)); if (i >= 0 && i < out.length) out[i] = p; else rest.push(p) }
  return out.map(p => p ?? rest.shift()!)
}
/** Without the small picture of one of the likely ones. */
export const undressed = (i: Item, key: string): Item => ({ ...i, views: i.views.map(v => (v.likely ? { ...v, likely: v.likely.map(p => (keyOf(p) === key ? { ...p, pictures: undefined } : p)) } : v)) })
/** The small picture on a button. */
export const face = (p: NonNullable<Pack['pictures']>[number]) => `/api/v1/scenes/${p.scene}/frame?at=${p.at}&exact=true${p.part?.length === 4 ? `&part=${p.part.join(',')}` : ''}`
/** The part of a picture around a point, left, top, right and bottom from 0 to 1, as wide against its height as the buttons are.
 * `size` is how much of the largest that fits, and it stays within the picture. */
export function spanned(x: number, y: number, size: number, wide: number, shape = 4 / 3): number[] {
  const w = Math.min(1, shape / wide) * size, h = (w * wide) / shape, from = (at: number, of: number) => Math.min(Math.max(0, at - of / 2), 1 - of), l = from(x, w), t = from(y, h)
  return [l, t, l + w, t + h].map(n => Math.min(1, Math.max(0, Math.round(n * 1e4) / 1e4)))
}
