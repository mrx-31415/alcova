/** Where things are in the wheel that opens around a finger. */
export type Spot = { x: number; y: number }
export type Ring = Spot & { size: number; spots: Spot[] }
/** So many fit around one that a phone still shows their names. */
export const MOST = 8
const GAP = 6, /** For the name above it */ HEAD = 52

/** Which are shown at once. When there are more, the last place turns to the others. */
export function paged<T>(all: T[], page: number): { shown: T[]; more: boolean } {
  if (all.length <= MOST) return { shown: all, more: false }
  const n = MOST - 1, pages = Math.ceil(all.length / n)
  return { shown: all.slice((page % pages) * n, (page % pages) * n + n), more: true }
}
/** `n` squares around a point, the first on top and on with the clock. It is as small as it can be without two of them touching, longer
 * where the screen has room, and moves in from the edge. */
export function ring(n: number, at: Spot, wide: number, high: number): Ring {
  const size = Math.round(Math.min(130, Math.max(72, Math.min(wide, high - HEAD) * .23)))
  const most = { x: (wide - size) / 2 - GAP, y: (high - HEAD - size) / 2 - GAP }
  const spots = (r: number) => Array.from({ length: n }, (_, i) => { const a = (i / n) * 2 * Math.PI; return { x: Math.sin(a) * Math.min(most.x, r), y: -Math.cos(a) * Math.min(most.y, r) } })
  const apart = (all: Spot[]) => [{ x: 0, y: 0 }, ...all].every((p, i, l) => l.slice(i + 1).every(q => Math.max(Math.abs(p.x - q.x), Math.abs(p.y - q.y)) >= size + GAP - .5))
  let r = size + GAP
  while (r < Math.max(most.x, most.y) && !apart(spots(r))) r += 4
  const all = spots(r), rx = Math.min(most.x, r) + size / 2 + GAP, ry = Math.min(most.y, r) + size / 2 + GAP, within = (v: number, from: number, to: number) => Math.min(Math.max(v, from), Math.max(from, to))
  const x = within(at.x, rx, wide - rx), y = within(at.y, ry + HEAD, high - ry)
  return { x, y, size, spots: all.map(p => ({ x: x + p.x, y: y + p.y })) }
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
