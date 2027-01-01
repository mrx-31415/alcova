import type { Schemas } from './api'
import { says } from './speed-tests'
type Line = Schemas['SpeedLine']; type Run = Schemas['SpeedRunAbout']
/** What is drawn of one request. Across it is 0 to 100, one step for each run; down it is 2 at the highest and 28 at nothing. */
export type Drawn = { line: string; area: string; dots: { i: number; x: number; y: number; kind: 'one' | 'disturbed' | 'faster' | 'slower' }[]; /** Where the limit is, if it is near */ limit: number | null }
export const across = (i: number, n: number) => (n > 1 ? (100 * i) / (n - 1) : 50)
export function draw(l: Line, runs: readonly Run[]): Drawn {
  const all = runs.flatMap((r, i) => { const p = l.points.find(p => p.run === r.id); return p ? [{ p, i, calm: !r.disturbed }] : [] }), calm = all.filter(a => a.calm)
  // A disturbed run can take many times as long, which would flatten the rest. It is drawn at the edge then.
  const high = Math.max(...(calm.length ? calm : all).map(a => a.p.ms), 0), limit = l.asked.limit_ms ?? null, near = limit != null && limit <= high * 3, most = Math.max(high, near ? limit : 0) || 1
  const y = (ms: number) => 28 - 26 * Math.min(1, ms / most), x = (i: number) => across(i, runs.length), at = calm.map(a => `${x(a.i).toFixed(2)} ${y(a.p.ms).toFixed(2)}`)
  return {
    line: at.length > 1 ? 'M' + at.join('L') : '', area: at.length > 1 ? `M${x(calm[0].i).toFixed(2)} 28L${at.join('L')}L${x(calm.at(-1)!.i).toFixed(2)} 28Z` : '', limit: near ? y(limit) : null,
    dots: all.flatMap(a => { const v = a.p.change?.verdict, kind = !a.calm ? 'disturbed' : v === 'faster' || v === 'slower' ? v : calm.length === 1 ? 'one' : null; return kind ? [{ i: a.i, x: x(a.i), y: y(a.p.ms), kind }] : [] }),
  }
}
/** The last clear change, such as "−52% faster on 3 Jan, 0.5.0". */
export function lately(l: Line, runs: readonly Run[], day: (at: number) => string): string {
  const p = l.points.findLast(p => p.change), r = p && runs.find(r => r.id === p.run)
  return p && r ? `${says(p.change)} on ${day(r.at)}, ${r.version}` : ''
}
/** The places where another version begins. */
export const versions = (runs: readonly Run[]) => runs.flatMap((r, i) => (i && r.version !== runs[i - 1].version ? [{ i, version: r.version }] : []))
