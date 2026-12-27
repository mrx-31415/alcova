/** The sums behind going through unsure moments one at a time: what is shown around one, and where its lines may go. */
export type Times = { seconds: number; end?: number | null }
export type Span = { from: number; to: number }
const tenth = (t: number) => Math.round(t * 10) / 10
/** The part of the video in the row of pictures: the moment, and enough around it to see it begin and end. */
export function around(m: Times, length: number | null): Span {
  const end = m.end ?? m.seconds + 10, pad = Math.min(45, Math.max(4, (end - m.seconds) * 0.3))
  return { from: tenth(Math.max(0, m.seconds - pad)), to: tenth(Math.min(length || Infinity, end + pad)) }
}
/** The pictures of that part: where each begins, and the time it shows, in its middle. */
export function pictures(s: Span, n: number): { from: number; at: number }[] {
  const step = (s.to - s.from) / n
  return Array.from({ length: n }, (_, i) => ({ from: tenth(s.from + i * step), at: tenth(s.from + (i + 0.5) * step) }))
}
/** What plays round and round: all of the moment, or the first seconds of one without an end. */
export const whole = (m: Times, length: number | null): Span => ({ from: m.seconds, to: m.end ?? Math.min(length || Infinity, tenth(m.seconds + 10)) })
/** Where to begin to see how a moment ends. */
export const ending = (m: Times) => Math.max(m.seconds, tenth((m.end ?? m.seconds) - 3))
/** The moment with one of its lines somewhere else. They never cross, and stay in the video. */
export function moved(m: Times, which: 'start' | 'end', t: number, length: number | null): { seconds: number; end: number | null } {
  const end = m.end ?? null, last = length || Infinity, least = 0.5
  if (which === 'end') return { seconds: m.seconds, end: tenth(Math.min(last, Math.max(t, m.seconds + least))) }
  return { seconds: tenth(Math.max(0, Math.min(t, end == null ? last - least : end - least))), end }
}
/** The pictures with this place among them too, and some room beyond it. */
export function wider(s: Span, t: number, length: number | null): Span {
  const pad = Math.min(45, (s.to - s.from) * 0.15)
  return { from: t < s.from ? tenth(Math.max(0, t - pad)) : s.from, to: t > s.to ? tenth(Math.min(length || Infinity, t + pad)) : s.to }
}
/** Whether a line is so near the edge of the pictures that one can't see past it. */
export const tight = (s: Span, m: Times, length: number | null) => {
  const room = (s.to - s.from) * 0.08
  return (m.seconds - s.from < room && s.from > 0) || (m.end != null && s.to - m.end < room && s.to < (length || Infinity))
}
/** How often it was right for each word, those answered most first. */
export function score(all: { name: string; yes: boolean }[]): { name: string; yes: number; of: number }[] {
  const by = new Map<string, { name: string; yes: number; of: number }>()
  for (const a of all) { const s = by.get(a.name) ?? { name: a.name, yes: 0, of: 0 }; s.of++; if (a.yes) s.yes++; by.set(a.name, s) }
  return [...by.values()].sort((a, b) => b.of - a.of)
}
