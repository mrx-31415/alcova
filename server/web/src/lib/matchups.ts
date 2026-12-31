/** Who meets whom (docs/v1/plugin-picks.md#modes). Everything here is plain data in, plain data out: the page keeps the state, and keeps the
 * one from before for Undo. */
export type One = { id: number; name: string; picture?: string | null; scenes: number; favorite: boolean; rating?: number | null }
export type Two = [left: number, right: number]
export type Said = 'left' | 'right' | 'tie' | 'later'
/** `met` is who was picked last of every two, 0 for both the same, by `two()`. `ladder` is best first. */
export type World = { all: One[]; by: Map<number, One>; ladder: number[]; picks: Map<number, number>; met: Map<string, number>; later: Set<string>; /** Pairs a plugin made ahead, best first */ given: Two[] }
export type Mode = 'mixed' | 'new' | 'quick' | 'climb' | 'crown' | 'cup'

type Base = { /** Who was asked about last, the newest last */ last: number[]; had: string[]; n: number }
export type Mixed = Base & { mode: 'mixed' | 'new' | 'quick'; /** The time of a quick round is up */ over?: boolean }
export type Climb = { mode: 'climb'; id: number; order: number[]; /** Their place is from `lo` up to and with `hi`, counted in `order` without them */ lo: number; hi: number; /** Left out of the ones to meet */ not: number[]; n: number; done: boolean }
export type Crown = { mode: 'crown'; id: number; left: number[]; of: number; n: number; streak: number; kings: number[]; met: string[] }
export type Cup = { mode: 'cup'; size: number; order: number[]; /** Who is still in, two and two */ round: number[]; /** Winners of this round so far */ through: number[]; /** Every winner, in the order of the matches */ won: number[]; n: number; earlier: number; lost: number; /** What was said in the final */ final?: Said }
export type Run = Mixed | Climb | Crown | Cup

/** The same two, whichever side they are on. */
export const two = (a: number, b: number) => (a < b ? `${a},${b}` : `${b},${a}`)
/** From 0 up to 1, the same for the same numbers, so that a page and its Undo agree. */
export function dice(...n: number[]) { let h = 2166136261; for (const x of n) { h = Math.imul(h ^ (x & 0xffff), 16777619); h = Math.imul(h ^ (x >>> 16), 16777619) } h ^= h >>> 13; h = Math.imul(h, 1540483477); return ((h ^ (h >>> 15)) >>> 0) / 4294967296 }
/** So that who is likelier isn't always on the left. */
const mixed = (a: number, b: number): Two => (dice(a + b, a ^ b) < 0.5 ? [a, b] : [b, a])

/** Where someone stands, from 0 to 1: by the ladder, or guessed from the rating or favourite until they are on it. */
export function guess(w: World, id: number, at = w.ladder.indexOf(id)) {
  if (at >= 0) return w.ladder.length < 2 ? 0.5 : 1 - at / (w.ladder.length - 1)
  const o = w.by.get(id)
  return o?.rating ? o.rating / 100 : o?.favorite ? 0.8 : 0.45
}
/** Everyone in question, by how they would stand now. */
export function order(w: World): number[] {
  const at = new Map(w.ladder.map((id, i) => [id, i])), v = new Map(w.all.map(o => [o.id, guess(w, o.id, at.get(o.id) ?? -1)]))
  return w.all.map(o => o.id).sort((a, b) => v.get(b)! - v.get(a)! || (at.get(a) ?? 1e9) - (at.get(b) ?? 1e9) || w.by.get(b)!.scenes - w.by.get(a)!.scenes || a - b)
}
/** How well someone is likely known, so that a question about them can be answered at a glance. */
const known = (o: One) => (o.favorite ? 2 : 0) + (o.rating ? 1.5 : 0) + Math.log10(1 + o.scenes)

/** This many picks and someone has a place that is worth something. */
export const PLACED = 3
export const placed = (w: World) => w.all.filter(o => (w.picks.get(o.id) ?? 0) >= PLACED).length

const start = (mode: Mixed['mode']): Mixed => ({ mode, last: [], had: [], n: 0 })
export const begin = { mixed: () => start('mixed'), new: () => start('new'), quick: () => start('quick'), climb, crown, cup }

/** The next two of this run, or null when it is over. */
export function ask(s: Run, w: World): Two | null {
  if ('had' in s) return s.over ? null : open(s, w)
  if (s.mode === 'climb') { const o = s.done ? null : rival(s); return o == null ? null : mixed(s.id, o) }
  if (s.mode === 'crown') return s.left.length ? [s.id, s.left[0]] : null
  const i = s.through.length * 2
  return s.round.length > 1 && i + 1 < s.round.length ? [s.round[i], s.round[i + 1]] : null
}
/** The run after an answer. */
export function after(s: Run, w: World, [l, r]: Two, says: Said): Run {
  if ('had' in s) return { ...s, last: [...s.last, l, r].slice(-12), had: [...s.had, two(l, r)], n: s.n + (says === 'later' ? 0 : 1) }
  const won = says === 'left' ? l : says === 'right' ? r : 0
  if (s.mode === 'climb') return climbed(s, l === s.id ? r : l, says === 'later' ? null : won === s.id ? 1 : won ? -1 : 0)
  if (s.mode === 'crown') return crowned(s, w, l === s.id ? r : l, says, won)
  // Both the same, or not now: the one higher up goes on.
  return through({ ...s, n: s.n + (says === 'later' ? 0 : 1), final: s.round.length === 2 ? says : undefined }, w, won || (s.order.indexOf(l) <= s.order.indexOf(r) ? l : r))
}

function open(s: Mixed, w: World): Two | null {
  const had = new Set(s.had), last = s.last, free = (a: number, b: number) => a !== b && !had.has(two(a, b)) && !w.met.has(two(a, b)) && !w.later.has(two(a, b))
  if (s.mode !== 'new') { const g = w.given.find(([a, b]) => w.by.has(a) && w.by.has(b) && !had.has(two(a, b)) && !w.later.has(two(a, b)) && !last.slice(-2).some(x => x === a || x === b)); if (g) return g }
  if (w.all.length < 2) return null
  const at = new Map(w.ladder.map((id, i) => [id, i])), n = (o: One) => w.picks.get(o.id) ?? 0
  // Nobody comes back soon, unless there are only a few.
  for (const turn of [last, last.slice(-2), []]) {
    if (turn === last && w.all.length <= last.length + 4) continue
    // First one that needs picks: in New faces who has fewest, otherwise mostly those who are likely known.
    const first = w.all.filter(o => !turn.includes(o.id)).map(o => ({ o, v: (s.mode === 'new' ? (n(o) < PLACED ? 100 - 10 * n(o) : -n(o)) + Math.log10(1 + o.scenes) : known(o) / (1 + n(o) / 2)) * (0.75 + dice(o.id, s.n, s.had.length) / 2) }))
      .sort((a, b) => b.v - a.v || a.o.id - b.o.id)
    // Then who is close to them, so that the answer isn't clear beforehand. In New faces that is best someone with a place.
    for (const { o: a } of first.slice(0, 40)) {
      const mine = guess(w, a.id, at.get(a.id) ?? -1)
      let best: One | null = null, most = -Infinity
      for (const b of w.all) {
        if (turn.includes(b.id) || !free(a.id, b.id)) continue
        const v = (s.mode === 'new' ? 1 + Math.min(n(b), PLACED) : 0.5 + known(b)) / (1 + 6 * Math.abs(mine - guess(w, b.id, at.get(b.id) ?? -1))) * (0.8 + dice(a.id, b.id, s.n) * 0.4)
        if (v > most) { most = v; best = b }
      }
      if (best) return mixed(a.id, best.id)
    }
  }
  return null
}

/** One climbs: each pick halves where their place can be. */
function climb(w: World, id: number): Climb { const l = (w.ladder.length > 2 ? w.ladder.filter(x => w.by.has(x) || x === id) : order(w)).filter(x => x !== id); return { mode: 'climb', id, order: l, lo: 0, hi: l.length, not: [], n: 0, done: !l.length } }
/** Who to meet: the one in the middle of what is left, or next to it when that one was left out. */
function rival(s: Climb): number | null {
  const mid = (s.lo + s.hi) >> 1
  for (let d = 0; d < s.hi - s.lo; d++) for (const i of [mid - d, mid + d]) if (i >= s.lo && i < s.hi && !s.not.includes(s.order[i])) return s.order[i]
  return null
}
function climbed(s: Climb, other: number, won: 1 | 0 | -1 | null): Climb {
  const i = s.order.indexOf(other)
  const next: Climb = won == null ? { ...s, not: [...s.not, other] } : won > 0 ? { ...s, hi: i, n: s.n + 1 } : won < 0 ? { ...s, lo: i + 1, n: s.n + 1 } : { ...s, lo: i, hi: i, n: s.n + 1 }
  return { ...next, done: next.lo >= next.hi || rival(next) == null }
}

export const CHALLENGERS = 10
/** How likely someone is to take the crown: where they stand, and what says they could be better than that. */
function threat(w: World, id: number) { const o = w.by.get(id)!; return guess(w, id) + (o.favorite ? 1 : 0) + (o.rating ? Math.max(0, o.rating - 50) / 50 : 0) + Math.log10(1 + o.scenes) / 2 + ((w.picks.get(id) ?? 0) < PLACED ? 0.6 : 0) }
/** The best one meets ten others, the most dangerous last. Who wins has the crown. */
function crown(w: World, king = order(w)[0]): Crown {
  const v = new Map(w.all.filter(o => o.id !== king).map(o => [o.id, threat(w, o.id)])), unmet = (id: number) => (w.met.has(two(king, id)) ? 0 : 1)
  const left = [...v.keys()].sort((a, b) => unmet(b) - unmet(a) || v.get(b)! - v.get(a)! || a - b).slice(0, CHALLENGERS).sort((a, b) => v.get(a)! - v.get(b)!)
  return { mode: 'crown', id: king, left, of: left.length, n: 0, streak: 0, kings: king ? [king] : [], met: [] }
}
function crowned(s: Crown, w: World, other: number, says: Said, won: number): Crown {
  const left = s.left.filter(x => x !== other)
  if (says === 'later') return { ...s, left, of: s.of - 1 }
  const n = s.n + 1, met = [...s.met, two(s.id, other)]
  if (won !== other) return { ...s, left, n, met, streak: s.streak + (won ? 1 : 0) }
  // Who has the crown now needn't meet those they met before.
  const rest = left.filter(x => !w.met.has(two(other, x)))
  return { ...s, id: other, left: rest, of: s.of - (left.length - rest.length), n, met, streak: 1, kings: [...s.kings, other] }
}

export const SIZES = [8, 16, 32]
export const fits = (w: World) => SIZES.filter(n => w.all.length >= n)
/** Who loses is out. Neighbours meet first, so that no match is clear beforehand. `luck`: anyone, instead of the best. */
function cup(w: World, size: number, luck = 0): Cup {
  const all = order(w), at = new Map(all.map((id, i) => [id, i]))
  const who = (luck ? [...all].sort((a, b) => dice(a, luck) - dice(b, luck)) : all).slice(0, size).sort((a, b) => at.get(a)! - at.get(b)!)
  return settle({ mode: 'cup', size: who.length, order: who, round: who, through: [], won: [], n: 0, earlier: 0, lost: 0 }, w)
}
function through(s: Cup, w: World, won: number): Cup {
  const i = s.through.length * 2, l = [...s.through, won], lost = s.round[i] === won ? s.round[i + 1] : s.round[i]
  const all = [...s.won, won]
  return settle(l.length * 2 >= s.round.length ? { ...s, round: l, through: [], won: all, lost } : { ...s, through: l, won: all, lost }, w)
}
/** What was picked before isn't asked again. Except the final: that one is always asked. */
function settle(s: Cup, w: World): Cup {
  const i = s.through.length * 2, won = s.round.length > 2 ? w.met.get(two(s.round[i], s.round[i + 1])) : 0
  return won ? through({ ...s, earlier: s.earlier + 1 }, w, won) : s
}
export const over = (s: Run) => (s.mode === 'climb' ? s.done : s.mode === 'crown' ? !s.left.length : s.mode === 'cup' ? s.round.length < 2 : !!s.over)
export const FINALS: Record<number, string> = { 2: 'Final', 4: 'Semi-finals', 8: 'Quarter-finals' }
export type Match = { a?: number; b?: number; won?: number }
/** Every match of a tournament, a list for each round. Who isn't known yet is left out. */
export function board(s: Cup): Match[][] {
  const out: Match[][] = []
  for (let now: (number | undefined)[] = s.order, i = 0; now.length > 1; ) { const m = Array.from({ length: now.length >> 1 }, (_, k) => ({ a: now[2 * k], b: now[2 * k + 1], won: s.won[i + k] })); out.push(m); i += m.length; now = m.map(x => x.won) }
  return out
}
/** Who the slots stand for: those likely known best. They stay the same while picking. */
export const slots = (w: World, n = 100) => [...w.all].sort((a, b) => known(b) - known(a) || a.id - b.id).slice(0, n)
/** How much of these has a place, from 0 to 1. Every pick counts for a third. */
export const filled = (w: World, of: One[]) => (of.length ? of.reduce((n, o) => n + Math.min(PLACED, w.picks.get(o.id) ?? 0), 0) / (PLACED * of.length) : 0)
