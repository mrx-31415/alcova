import type { Schemas } from './api'
/** What the time was for. `of` is a kind of request, `rest` what nothing accounts for. */
export type Kind = Schemas['Busy'] | 'of' | 'rest'
export type Flame = { name: string; ms: number; kind: Kind; count?: number; children: Flame[] }
export type Block = { name: string; ms: number; kind: Kind; count?: number; /** From 0 to 1 */ left: number; width: number; depth: number; /** How to get there from the top */ path: string[] }
export const KINDS: Record<Kind, string> = { wait: 'Waiting', work: 'Alcova itself', database: 'Database', plugin: 'Plugin', frame: 'Cutting frames', of: 'Requests', rest: 'Not measured' }
/** 0.4 ms, 23 ms, 1.2 s, 9.2 min */
export const short = (ms: number): string => ms < 9.95 ? `${ms.toFixed(1)} ms` : ms < 999.5 ? `${Math.round(ms)} ms` : ms < 59_950 ? `${(ms / 1000).toFixed(1)} s` : `${(ms / 60_000).toFixed(1)} min`

/** Parts never take more than the whole: questions can be asked while another is answered. */
function within(all: number, parts: Flame[]): Flame[] {
  const sum = parts.reduce((n, p) => n + p.ms, 0)
  return parts.filter(p => p.ms > 0).map(p => sum > all ? scaled(p, all / sum) : p).sort((a, b) => b.ms - a.ms)
}
const scaled = (f: Flame, by: number): Flame => ({ ...f, ms: f.ms * by, children: f.children.map(c => scaled(c, by)) })
/** All requests: each kind, what its time was for, and the questions to the database. */
export function everything(requests: readonly (Schemas['RequestTook'] & { /** Its address, where it is called something else */ at?: string })[]): Flame {
  const children = requests.map((r): Flame => {
    const other = (r.at ?? r.request.split(' ')[1] ?? '').startsWith('/plugins/') ? 'plugin' : 'frame'
    const leaf = (kind: Kind, ms: number, children: Flame[] = []): Flame => ({ name: KINDS[kind], ms, kind, children })
    const parts = within(r.total_ms, [
      leaf('wait', r.waited.total_ms), leaf(other, r.outside.total_ms), leaf('work', r.own.total_ms),
      leaf('database', r.database.total_ms, within(r.database.total_ms, r.queries.map(q => ({ name: q.sql, ms: q.total_ms, kind: 'database', count: q.count, children: [] })))),
    ])
    const rest = r.total_ms - parts.reduce((n, p) => n + p.ms, 0)
    return { name: r.request, ms: r.total_ms, kind: 'of', count: r.count, children: rest > r.total_ms * 0.01 ? [...parts, leaf('rest', rest)] : parts }
  }).sort((a, b) => b.ms - a.ms)
  return { name: 'Everything', ms: children.reduce((n, c) => n + c.ms, 0), kind: 'of', count: requests.reduce((n, r) => n + r.count, 0), children }
}
/** Places for a tree, with the one at `zoom` as wide as it gets and those it is part of above it. What would be too narrow to see is left out. */
export function lay(top: Flame, zoom: readonly string[] = [], least = 0.004): Block[] {
  const out: Block[] = []
  const put = (f: Flame, left: number, width: number, path: string[]) => {
    out.push({ name: f.name, ms: f.ms, kind: f.kind, count: f.count, left, width, depth: path.length, path })
    let at = left
    for (const c of f.children) { const w = f.ms ? width * c.ms / f.ms : 0; if (w >= least) put(c, at, w, [...path, c.name]); at += w }
  }
  let f = top, path: string[] = []
  for (const name of zoom) {
    const next = f.children.find(c => c.name === name)
    // It may be gone since.
    if (!next) break
    out.push({ name: f.name, ms: f.ms, kind: f.kind, count: f.count, left: 0, width: 1, depth: path.length, path })
    f = next; path = [...path, name]
  }
  put(f, 0, 1, path)
  return out
}
/** One request as it went: what goes on inside something else, or beside it, is below it. */
export function timeline(r: Pick<Schemas['Recording'], 'request' | 'ms' | 'spans'>, least = 0.002): Block[] {
  const all = Math.max(r.ms, 0.01), out: Block[] = [{ name: r.request, ms: r.ms, kind: 'of', left: 0, width: 1, depth: 0, path: [] }]
  const open: number[] = []
  r.spans.forEach((s, i) => {
    const to = s.from_ms + s.ms
    let depth = open.findIndex(end => end <= s.from_ms + 0.005)
    if (depth < 0) depth = open.length
    open.length = depth; open.push(to)
    const left = Math.min(1, s.from_ms / all), width = Math.min(1 - left, Math.max(s.ms / all, least))
    if (width > 0) out.push({ name: s.sql ?? KINDS[s.part], ms: s.ms, kind: s.part, left, width, depth: depth + 1, path: [String(i)] })
  })
  return out
}
/** Sorted by a column; rows that are alike there stay in the order they came. */
export function sorted<T>(rows: readonly T[], of: (row: T) => string | number, down: boolean): T[] {
  return [...rows].sort((a, b) => { const x = of(a), y = of(b), n = typeof x === 'string' ? x.localeCompare(String(y)) : x - Number(y); return down ? -n : n })
}
