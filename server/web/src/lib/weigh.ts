import { filled, none, parts, type Choice, type Part, type View } from './filter'
/** What has to be counted to say what one part does: it by itself, and everything but it. */
export type Weighed = { /** Where it is: the set, then the keys of the groups down to it */ at: string; alone: View; /** Only for one that counts now */ without?: View; /** Not inside a group */ top: boolean }
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v))
export const place = (at: string, p: Part) => at + '/' + p.key
/** Only this part of it, however the others go together with it. */
function alone(v: View, s: Choice, key: string): View {
  const one: Choice = { ...copy(s), mode: s.mode === 'file' ? 'file' : undefined, not: false, off: false }
  for (const p of parts(one)) if (!!p.off !== (p.key !== key)) p.turn!()
  return { ...v, q: '', sets: [one], cur: 0, at: undefined }
}
function without(v: View, set: number, keys: string[]): View {
  const w = copy(v); let s = w.sets[set]
  for (const k of keys.slice(0, -1)) s = parts(s).find(p => p.key === k)!.group!
  parts(s).find(p => p.key === keys.at(-1))!.turn!()
  return w
}
/** Every part, also those in groups, with what to count for it. What is typed in the search is one too, at `q`. */
export function weigh(v: View): Weighed[] {
  const out: Weighed[] = []
  const walk = (s: Choice, set: number, at: string, keys: string[], on: boolean) => { for (const p of parts(s)) {
    const here = place(at, p), path = [...keys, p.key], counts = on && !p.off
    if (!p.group || filled(p.group)) out.push({ at: here, alone: alone(v, s, p.key), ...(counts ? { without: without(v, set, path) } : {}), top: !keys.length })
    if (p.group) walk(p.group, set, here, path, counts)
  } }
  v.sets.forEach((s, i) => walk(s, i, String(i), [], true))
  if (v.q.trim()) out.push({ at: 'q', alone: { ...v, sets: [none()], cur: 0, at: undefined }, without: { ...copy(v), q: '' }, top: true })
  return out
}
/** How long a bar is, from 0 to 1. Each ten times more is as much longer, so that 12 is still seen beside 12,000. */
export const long = (n: number, most: number) => (n > 0 && most > 0 ? Math.min(1, Math.log1p(n) / Math.log1p(most)) : 0)
/** The part that keeps the most away, if there is one: without it there would be `more`. */
export function tightest(all: { at: string; top: boolean; more?: number }[]): string | null {
  const some = all.filter(w => w.top && w.more != null), most = Math.max(0, ...some.map(w => w.more!)), first = some.filter(w => w.more === most)
  return some.length > 1 && most > 0 && first.length === 1 ? first[0].at : null
}
/** Every group with two or three parts, to be drawn by itself: what all its parts share, and each of them as if they all had to fit and nothing else was asked. */
export function inside(v: View): { at: string; whole: View; parts: (Weighed & { key: string })[] }[] {
  const out: ReturnType<typeof inside> = []
  const walk = (s: Choice, at: string) => { for (const p of parts(s)) if (p.group) {
    const here = place(at, p), n = parts(p.group).length, whole: View = { ...v, q: '', sets: [{ ...copy(p.group), mode: undefined, not: false, off: false }], cur: 0, at: undefined }
    // Two files can each have a part of what one has to have whole: circles would leave those out.
    if ((n === 2 || n === 3) && p.group.mode !== 'file') out.push({ at: here, whole, parts: weigh(whole).filter(w => w.top).map(w => ({ ...w, key: w.at.slice(2) })) })
    walk(p.group, here)
  } }
  v.sets.forEach((s, i) => walk(s, String(i)))
  return out
}
/** Four parts or more can't be told apart as circles, but the one that keeps the most away can be drawn against all the others together.
 *  Without the one is what the others share, and the others keep away what is only in the one. */
export function against<T extends { alone: number; more?: number }>(all: T[], now: number): { one: T; rest: { alone: number; more: number } } | null {
  const some = all.filter(p => p.more != null)
  if (some.length < 2) return null
  const one = some.reduce((a, b) => (b.more! > a.more! ? b : a))
  return { one, rest: { alone: now + one.more!, more: one.alone - now } }
}
/** Circles around a middle that all of them cover, like the petals of a flower: where each is, and how far to both sides of its outermost point its edge is free of the others, in radians. */
export function petals(n: number, x: number, y: number, r: number, out: number): { x: number; y: number; turn: number; free: number }[] {
  const half = Math.PI / n, far = out * Math.cos(half) + Math.sqrt(r * r - (out * Math.sin(half)) ** 2), free = Math.atan2(far * Math.sin(half), far * Math.cos(half) - out)
  // One at the top, or two beside each other there.
  return Array.from({ length: n }, (_, i) => { const turn = -Math.PI / 2 + (n % 2 ? 0 : half) + 2 * half * i; return { x: x + out * Math.cos(turn), y: y + out * Math.sin(turn), turn, free } })
}
/** For a drawing of two or three circles: how many are in each area, by the places of the circles it is in, such as `02` for only the first and the last.
 *  The counts of the bars are enough: without one of three is what the other two share. One that is switched off counts for nothing. */
export function areas(all: { alone: number; more?: number }[], now: number): Record<string, number> {
  const on = all.map((p, i) => ({ i, alone: p.alone, rest: now + (p.more ?? 0), on: p.more != null })).filter(p => p.on), out: Record<string, number> = {}
  const put = (key: string, n: number) => { out[key] = Math.max(0, n) }
  if (on.length > 1) for (const p of on) {
    const others = on.filter(x => x !== p)
    // Shared with each other one, less what all of them share.
    const shared = others.map(o => (on.length === 2 ? now : on.find(x => x !== p && x !== o)!.rest))
    put(String(p.i), p.alone - shared.reduce((a, b) => a + b, 0) + (on.length === 3 ? now : 0))
    if (on.length === 3) put(others.map(o => o.i).join(''), p.rest - now)
  }
  if (on.length) put(on.map(p => p.i).join(''), now)
  return out
}
