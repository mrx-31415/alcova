import type { Schemas } from './api'
type Branch = Schemas['ScanBranch']
/** A part of the tree, from the limb it is on to its own end. Angles are from straight up, to the right. */
export type Limb = { key: string; on: string; x1: number; y1: number; x: number; y: number; from: number; to: number; thick: number; leaf: number; label: string; /** It is almost where it belongs */ near?: boolean; reading: boolean; /** Nothing was found in it */ bare: boolean; bad: boolean }

/** How far it is from a point to the edge of the arch: two round corners at the top, as large as fit. */
export function reach(x: number, y: number, angle: number, w: number, h: number) {
  const r = Math.min(w / 2, h), inside = (x: number, y: number) => x > 0 && x < w && y > 0 && y < h && (y > r || x > r && x < w - r || Math.hypot(x < r ? x - r : x - (w - r), y - r) < r)
  let d = 0
  while (d < w + h && inside(x + Math.sin(angle) * d, y - Math.cos(angle) * d)) d += 3
  return d
}
/** One tree of all folders that are looked through. Several are branches of one trunk. */
export const joined = (trees: Schemas['ScanTree'][]): Branch | null => !trees.length ? null : trees.length === 1 ? trees[0].tree : {
  name: '', videos: trees.reduce((n, t) => n + t.tree.videos, 0), reading: trees.some(t => t.tree.reading), unreadable: false, more: 0,
  folders: trees.map(t => ({ ...t.tree, name: t.path.split(/[\\/]/).filter(Boolean).pop() ?? t.path, folders: t.tree.folders.slice(0, 7), more: t.tree.more + Math.max(0, t.tree.folders.length - 7) })),
}
/** Folders in which nothing was found, and those that couldn't be read. */
export function troubles(trees: Schemas['ScanTree'][]) {
  const top = joined(trees), all = top?.folders ?? []
  const bad = [...top?.unreadable ? [trees[0].path] : [], ...all.flatMap(f => [...f.unreadable ? [f.name] : [], ...f.folders.filter(x => x.unreadable).map(x => `${f.name}/${x.name}`)])]
  return { bad, empty: all.filter(f => !f.videos && !f.unreadable && !f.folders.some(x => x.unreadable)).map(f => f.name) }
}
const WIDE = 1.45
export function grow(trees: Schemas['ScanTree'][], w: number, h: number, below: number): Limb[] {
  const top = joined(trees)
  if (!top) return []
  const done = trees.every(t => t.done), most = Math.max(1, top.videos), size = Math.min(w, h * 1.4) / 420
  const x0 = w / 2, y0 = h - below, stem = (h - below) * .16, thick = (b: Branch, max: number) => (1.4 + max * Math.sqrt(b.videos / most)) * Math.max(.7, size)
  const limb = (b: Branch, key: string, on: string, p: Pick<Limb, 'x1' | 'y1' | 'x' | 'y' | 'from' | 'to'>, max: number, leaf: number): Limb => ({ key, on, ...p, thick: b.videos ? thick(b, max) : 1.4, leaf: b.videos ? leaf : 0, label: '', reading: !done && b.reading, bare: !b.videos && !b.unreadable, bad: b.unreadable })
  const out = [limb(top, '/', '', { x1: x0, y1: y0, x: x0, y: y0 - stem, from: 0, to: 0 }, 11, 0)]
  const cy = y0 - stem, all = top.folders, rooms = all.map(f => Math.max(1.6, f.folders.length)), sum = rooms.reduce((a, b) => a + b, 0)
  // A few branches don't have to reach all around.
  const half = Math.min(WIDE, .32 * Math.max(1, sum) * .5 + .25)
  let seen = 0
  all.forEach((f, i) => {
    const from = -half + 2 * half * seen / sum, own = 2 * half * rooms[i] / sum, mid = all.length === 1 ? 0 : from + own / 2, far = reach(x0, cy, mid, w, h); seen += rooms[i]
    // Branches beside each other end at different heights, so their names have room.
    const d = far * (f.folders.length ? i % 2 ? .5 : .62 : i % 2 ? .66 : .8), x = x0 + Math.sin(mid) * d, y = cy - Math.cos(mid) * d, key = '/' + f.name
    out.push(limb(f, key, '/', { x1: x0, y1: cy, x, y, from: mid * .35, to: mid }, 8, (f.folders.length ? 2.5 : 4) + 7 * Math.sqrt(f.videos / most) * size))
    f.folders.forEach((t, j) => {
      const a = from + own * (j + .5) / f.folders.length, r = reach(x0, cy, a, w, h) * (j % 2 ? .8 : .91)
      out.push(limb(t, `${key}/${t.name}`, key, { x1: x, y1: y, x: x0 + Math.sin(a) * r, y: cy - Math.cos(a) * r, from: mid, to: a }, 5, 2.2 + 8 * Math.sqrt(t.videos / most) * size))
    })
  })
  // The largest are named, where the name doesn't run into another or over the edge.
  const named: Limb[] = [], wide = (s: string) => s.length * 6.6
  const short = (s: string) => { const n = s.split('/').pop()!; return n.length > 16 ? n.slice(0, 15) + '…' : n }
  for (const f of all.filter(f => f.videos).sort((a, b) => b.videos - a.videos)) {
    const l = out.find(l => l.key === '/' + f.name)!, name = short(f.name), n = wide(name) / 2, y = l.y - l.leaf - 10
    if (named.length > 6 || reach(l.x, y, Math.PI / 2, w, h) < n + 6 || reach(l.x, y, -Math.PI / 2, w, h) < n + 6 || named.some(o => Math.abs(o.x - l.x) < n + wide(o.label) / 2 + 8 && Math.abs(o.y - o.leaf - 10 - y) < 16)) continue
    l.label = name; named.push(l)
  }
  return out
}
