import { filled, none, parts, type Choice, type Part, type View } from './filter'
/** What has to be counted to say what one part does: it by itself, and everything but it. */
export type Weighed = { /** Where it is: the set, then the keys of the groups down to it */ at: string; alone: View; /** Only for one that counts now */ without?: View; /** Not inside a group */ top: boolean }
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v))
export const place = (at: string, p: Part) => at + '/' + p.key
/** Only this part of it, however the others go together with it. */
function alone(v: View, s: Choice, key: string): View {
  const one: Choice = { ...copy(s), mode: undefined, not: false, off: false }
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
