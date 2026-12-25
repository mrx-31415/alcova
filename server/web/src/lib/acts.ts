import type { Schemas } from './api'

/** What a plugin saw in a video, worked out for showing it: which row is on when, and where one goes on from. */
export type Row = Schemas['Track']
export type Part = { row: number; from: number; to: number }

export const colour = (r?: { color?: string | null }) => r?.color ?? 'var(--accent)'
export const on = (r: Row, t: number) => r.blocks.some(([a, b]) => t >= a && t < b)
export const score = (r: Row, t: number, step: number) => r.scores[Math.min(r.scores.length - 1, Math.max(0, Math.round(t / (step || 1))))] ?? -1

/** Where its name goes to next: the stretch after `t`, and after the last one the first again. */
export function next(r: Row, t: number) {
  const all = r.blocks.map((b, i) => (i || r.first == null ? b[0] : r.first))
  return all.find(x => x > t + 0.5) ?? all[0] ?? r.first ?? 0
}

/** One line for the whole video: what there is most of at each time. It stays with a row while that lasts, and goes to
 *  another once that one was surer for half a minute, so two at the same time don't make it flicker. */
export function mostly(rows: Row[], step: number, length: number): Part[] {
  const out: Part[] = [], need = Math.max(1, Math.round(Math.min(30, length / 20) / (step || 1)))
  let now = -1, rival = -1, since = 0, lead = 0
  if (!(step > 0)) return out
  for (let t = 0; t < length; t += step) {
    const mid = Math.min(length, t + step / 2)
    let best = -1
    rows.forEach((r, i) => { if (on(r, mid) && (best < 0 || score(r, t, step) > score(rows[best], t, step))) best = i })
    if (best < 0) { now = rival = -1; continue }
    let from = t
    if (now < 0 || !on(rows[now], mid)) { now = best; rival = -1 }
    else if (best === now) rival = -1
    else {
      if (best !== rival) { rival = best; since = t; lead = 0 }
      if (++lead >= need) {
        now = best; rival = -1; from = since
        const last = out.at(-1)
        if (last) { last.to = Math.min(last.to, from); if (last.to <= last.from) out.pop() }
      }
    }
    const to = Math.min(length, t + step), last = out.at(-1)
    if (last && last.row === now && last.to >= from) last.to = to
    else out.push({ row: now, from, to })
  }
  return out
}

/** Times to write under the video, as many as fit. */
export function marks(length: number, width: number) {
  const step = [10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600].find(s => (s / length) * width >= 58) ?? 7200
  return Array.from({ length: Math.max(0, Math.ceil(length / step) - 1) }, (_, i) => (i + 1) * step).filter(t => (1 - t / length) * width > 24)
}
