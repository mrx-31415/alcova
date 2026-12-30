/** What the review page of a plugin works with. The requests are described in docs/v1/plugin-screens.md. */
export type Says = Record<string, string>
export type View = { scene: number; at: number; rating?: { says: Says; revision: number } }
export type Item = { views: View[]; /** How the plugin found it, in its own word */ how?: string }
export type Pack = { name: string; says: Says }
export type Group = { name: string; choices: { id: string; name: string }[] }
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
  all.map(g => ({ name: g.name, choices: g.choices.map(c => ({ id: String(c[key]), name: String(c.name) })) })).filter(g => g.choices.length)
/** Those with something to see, of scenes that aren't there yet. */
export function fresh(got: Item[], had: Iterable<number>): Item[] {
  const seen = new Set(had)
  return got.filter(i => { const s = i.views[0]?.scene; if (s == null || seen.has(s)) return false; seen.add(s); return true })
}
export const inputOf = (more: Record<string, string>, v: View, says?: Says) =>
  ({ ...more, request: word(), scene: v.scene, at: v.at, ...(says ? { says, ...(v.rating ? { revision: v.rating.revision } : {}) } : {}) })
/** After undo a picture may have the rating from before, which can have a new revision. */
export const rated = (i: Item, view: number, rating?: View['rating']): Item => ({ views: i.views.map((v, n) => (n === view && rating ? { ...v, rating } : v)) })
/** Whether sending it again could help. An answer that says no stays no. */
export const again = (e: unknown) => { const s = (e as { status?: number }).status; return !s || s >= 500 || s === 429 || s === 401 }
/** What another page or a reload left unsent. */
export function left(text: string | null): Job[] {
  try { const l = JSON.parse(text ?? '[]'); return Array.isArray(l) ? l.filter(j => typeof j?.ask === 'string' && typeof j?.input?.request === 'string' && Array.isArray(j?.item?.views)) : [] } catch { return [] }
}
