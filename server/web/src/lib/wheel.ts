/** Where things are in the wheel that opens around a finger. */
export type Spot = { x: number; y: number }
export type Ring = Spot & { size: number; spots: Spot[] }
/** What is on one side of it, or all around */
export type Side = { name?: string; ids: string[] }
/** So many fit around one that a phone still shows their names. */
export const MOST = 8
const GAP = 6, /** For the name above it */ HEAD = 52

/** Which are shown at once. When there are more, the last place turns to the others. */
export function paged<T>(all: T[], page: number, most = MOST): { shown: T[]; more: boolean } {
  if (all.length <= most) return { shown: all, more: false }
  const n = most - 1, pages = Math.ceil(all.length / n)
  return { shown: all.slice((page % pages) * n, (page % pages) * n + n), more: true }
}
const sized = (wide: number, high: number) => Math.round(Math.min(130, Math.max(72, Math.min(wide, high - HEAD) * .23)))
const within = (v: number, from: number, to: number) => Math.min(Math.max(v, from), Math.max(from, to))
/** `n` squares around a point, the first on top and on with the clock. It is as small as it can be without two of them touching, longer
 * where the screen has room, and moves in from the edge. */
export function ring(n: number, at: Spot, wide: number, high: number): Ring {
  const size = sized(wide, high)
  const most = { x: (wide - size) / 2 - GAP, y: (high - HEAD - size) / 2 - GAP }
  const spots = (r: number) => Array.from({ length: n }, (_, i) => { const a = (i / n) * 2 * Math.PI; return { x: Math.sin(a) * Math.min(most.x, r), y: -Math.cos(a) * Math.min(most.y, r) } })
  const apart = (all: Spot[]) => [{ x: 0, y: 0 }, ...all].every((p, i, l) => l.slice(i + 1).every(q => Math.max(Math.abs(p.x - q.x), Math.abs(p.y - q.y)) >= size + GAP - .5))
  let r = size + GAP
  while (r < Math.max(most.x, most.y) && !apart(spots(r))) r += 4
  const all = spots(r), rx = Math.min(most.x, r) + size / 2 + GAP, ry = Math.min(most.y, r) + size / 2 + GAP
  const x = within(at.x, rx, wide - rx), y = within(at.y, ry + HEAD, high - ry)
  return { x, y, size, spots: all.map(p => ({ x: x + p.x, y: y + p.y })) }
}
/** How many go below each other in a column. */
const TITLE = 30
export const tall = (wide: number, high: number) => within(Math.floor((high - HEAD - TITLE - GAP) / (sized(wide, high) + GAP)), 2, 5)
/** A column on each side of a point, the left one first in `spots`, with a place for the name above each. */
export function columns(left: number, right: number, at: Spot, wide: number, high: number): Ring & { heads: Spot[] } {
  const size = sized(wide, high), step = size + GAP, aside = Math.min(step + 14, (wide - size) / 2 - GAP), half = (n: number) => (n * step) / 2
  const most = half(Math.max(left, right, 1)), x = within(at.x, aside + size / 2 + GAP, wide - aside - size / 2 - GAP), y = within(at.y, most + HEAD + TITLE, high - most)
  const column = (n: number, dx: number) => Array.from({ length: n }, (_, i) => ({ x: x + dx, y: y - half(n) + step * (i + .5) }))
  return { x, y, size, spots: [...column(left, -aside), ...column(right, aside)], heads: [{ x: x - aside, y: y - half(left) }, { x: x + aside, y: y - half(right) }] }
}
/** The others below what this is under, one side for each of two: the one with the most first, so that a material stays on one side whatever is made of it. */
export function beside(id: string, all: Map<string, { name: string; parents?: string[] }>, kids: Map<string, string[]>): Side[] {
  const up = [...new Set(all.get(id)?.parents)].filter(p => p !== id && (kids.get(p)?.length ?? 0) > 1).sort((a, b) => kids.get(b)!.length - kids.get(a)!.length || (a < b ? -1 : 1)).slice(0, 2), had = new Set([id])
  return up.map(p => ({ name: all.get(p)?.name, ids: kids.get(p)!.filter(k => !had.has(k) && had.add(k)) })).filter(s => s.ids.length)
}
/** What a finger is on: the number of one around it, -1 for the middle, or nothing when it left the wheel. */
export function under(r: Ring, at: Spot): number | undefined {
  const far = (p: Spot) => Math.hypot(p.x - at.x, p.y - at.y)
  let best = -1, least = far(r)
  r.spots.forEach((p, i) => { if (far(p) < least) { least = far(p); best = i } })
  return least <= r.size ? best : undefined
}
/** What is below each, in the order they came. One that is under itself by some way round isn't followed for ever, as it opens one at a time. */
export function below(all: { id: string; parents?: string[] }[]): Map<string, string[]> {
  const there = new Set(all.map(c => c.id)), out = new Map<string, string[]>()
  for (const c of all) for (const p of new Set(c.parents)) if (there.has(p) && p !== c.id) out.set(p, [...(out.get(p) ?? []), c.id])
  return out
}
